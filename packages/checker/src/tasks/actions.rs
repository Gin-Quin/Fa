//! Workers: `Worker { … }` declares a handle, as `@Cell { … }` does, whose contents belong to one
//! queue. A call through the handle is an action: it goes into this queue with values of its own, and
//! the caller waits for a task. A call through `self` stays an ordinary one, inside the action.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashSet, VecDeque};

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{
	Block, Expression, ExpressionKind, Field, FieldMode, ModuleId, PathStep, Statement, Target,
	TaskType, Type,
};
use crate::codes;
use crate::functions::MethodCall;
use crate::graph::cycles;
use crate::identity::identity;
use crate::iteration::place;
use crate::scopes::{Body, LocalKind, Started};
use crate::statements::initialize;
use crate::values::{Effects, Value};

use super::starts::{Launch, call_result};

/// The workers that each worker can wait for, by their declarations.
type Waits = BTreeMap<usize, BTreeMap<usize, Wait>>;

/// The method that waits, and the one that it waits for.
struct Wait {
	method: usize,
	called: usize,
	/// The worker existed before the one that waits for it: it comes from a field that nothing changes.
	/// Such waits alone never make a cycle, since each one leads to an older worker.
	is_older: bool,
}

impl<'tree> Checker<'tree> {
	/// A type inside this one whose values can't go to a worker, or from it, since it can run on
	/// another thread. Then the reason.
	fn kept_inside(&self, ty: Type) -> Option<(Type, &'static str)> {
		let is_native = self.target == Target::Native;
		let mut found = None;
		// The fields of another worker are checked with its own type.
		let enters = |held| !self.types.is_worker(held);
		self.types.visits_type([ty], enters, |held| {
			let reason = match held {
				Type::Function(_) => "can use the values of the code that wrote it",
				Type::Task(_) | Type::Subscription => "belongs to the code that started it",
				Type::Pointer(_) => "designates memory that nothing protects",
				Type::Object(object) if self.types.is_worker(Type::Cell(object)) => {
					"never leaves its worker: the others only have the handle"
				}
				Type::Cell(_) if !is_native && !self.types.is_worker(held) => {
					"shares its contents, which only native threads can do"
				}
				_ if self.types.destructor(held).is_some() => "has one owner, which releases it",
				_ => return false,
			};
			found = Some((held, reason));
			true
		});
		found
	}

	fn crosses(&mut self, ty: Type, place: &str, span: SourceSpan) -> Option<()> {
		let Some((held, reason)) = self.kept_inside(ty) else {
			return Some(());
		};
		let message = format!("{place} can't hold {}, which {reason}", self.describe(held));
		self.error(codes::WORKER_BOUNDARY, message, span);
		None
	}

	/// Whether the body is that of a method of a worker, which receives its contents.
	pub(crate) fn is_action(&self, body: &Body) -> bool {
		(body.locals.first()).is_some_and(|receiver| {
			let is_worker =
				|ty| matches!(ty, Type::Object(id) if self.types.is_worker(Type::Cell(id)));
			receiver.name == "self" && receiver.value_type.is_some_and(is_worker)
		})
	}

	/// The requirements of an action: what its caller provides stays with this one.
	pub(crate) fn check_action(
		&mut self,
		method: usize,
		body: &Body<'tree>,
		requirements: &[usize],
	) -> Option<()> {
		let entry = &self.functions[method];
		let is_private = entry.name.starts_with('#');
		let (Some(&first), true) = (requirements.first(), self.is_action(body) && !is_private)
		else {
			return Some(());
		};
		let message = format!(
			"`{}` runs in its worker, which receives nothing from the code around its calls. Give it the value as an argument",
			entry.name
		);
		self.error(codes::WORKER_BOUNDARY, message, self.span(first));
		None
	}

	/// The field of a worker that a step of a path enters. That of a union can enter several.
	pub(crate) fn worker_fields(&self, step: &PathStep) -> Vec<u64> {
		let fields = match step {
			PathStep::Field(Type::Object(object), field) => vec![(*object, *field)],
			PathStep::Shared(shared) => {
				let choices = shared.choices.iter();
				choices
					.map(|choice| (choice.object, choice.field))
					.collect()
			}
			_ => return Vec::new(),
		};
		(fields.into_iter())
			.filter(|&(object, _)| self.types.is_worker(Type::Cell(object)))
			.map(|(object, field)| {
				let name = &self.types.fields(object)[field].name;
				identity((self.types.identity(Type::Object(object)), name))
			})
			.collect()
	}

	/// The field of a worker that gives a value: `self.next`, an item of `self.children`, or an
	/// immutable local that received one of them.
	pub(crate) fn worker_field(&self, body: &Body, value: &Expression) -> Option<u64> {
		if !self.types.has_workers() {
			return None;
		}
		let value = match &value.kind {
			ExpressionKind::Fallback { left, right } if right.value_type == Type::Never => left,
			ExpressionKind::Copy(source) => source,
			_ => value,
		};
		let mut path = Vec::new();
		let root = place(value, Some(&mut path))?;
		let (root, paths) = body.expand_paths(&self.types, root, &path);
		let field = |path: &Vec<PathStep>| {
			let mut steps = path.iter();
			steps.find_map(|step| match step {
				PathStep::Field(..) => self.worker_fields(step).pop(),
				_ => None,
			})
		};
		let mut fields = paths.iter().map(field);
		let first = fields.next()?;
		let is_same = fields.all(|other| other == first);
		first.or(body.local(root)?.from_field).filter(|_| is_same)
	}

	/// The fields of a worker, once their types are known.
	pub(crate) fn check_worker(&mut self, worker: Type, span: SourceSpan) -> Option<()> {
		let Type::Cell(object) = worker else {
			return None;
		};
		let fields = self.types.fields(object).to_vec();
		(fields.iter()).try_for_each(|field| self.crosses(field.value_type, "A worker", span))
	}

	/// A public `state` field of a worker, which the others can read.
	pub(crate) fn shown_field(&self, worker: Type, name: &str) -> Option<usize> {
		let Type::Cell(object) = worker else {
			return None;
		};
		let (position, field) = Field::find(self.types.fields(object), name)?;
		let is_shown = self.types.is_worker(worker)
			&& field.mode == FieldMode::State
			&& !name.starts_with('#');
		is_shown.then_some(position)
	}

	/// `stock.available` outside the worker: what the last action known here left in the field.
	pub(crate) fn shown(
		&mut self,
		worker: &Value,
		field: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let Type::Cell(object) = worker.value_type() else {
			return None;
		};
		let Field {
			name, value_type, ..
		} = &self.types.fields(object)[field];
		let value_type = *value_type;
		if !self.types.is_flat(value_type) {
			let message = format!(
				"`{name}` holds {}, and a worker only shows numbers, texts, Booleans and choices between them. Give the value with a method",
				self.describe(value_type)
			);
			self.error(codes::WORKER_BOUNDARY, message, span);
			return None;
		}
		let kind = ExpressionKind::Shown(Box::new(worker.expression.clone()), field);
		Some(Value::new(kind, value_type, span).with(None, worker.effects))
	}

	/// `stock.reserve(count)`: the wait for an action, unless `start` takes its task.
	pub(crate) fn action_call(
		&mut self,
		body: &mut Body<'tree>,
		worker: &Value,
		name: Name,
		call: MethodCall,
	) -> Option<Value> {
		let (span, worker_type, text) = (call.span, worker.value_type(), self.text(name));
		self.stays_in_round(body, "An action of a worker", span)?;
		if text.starts_with('#') {
			let message =
				format!("`{text}` is private: only the worker calls it, with `self.{text}()`");
			self.error(codes::PRIVATE_MEMBER, message, name.span());
			return None;
		}
		let Type::Cell(object) = worker_type else {
			return None;
		};
		let contents = Type::Object(object);
		let function = self
			.value_method(contents, text)?
			.function(self, body, call)?;
		let worker_effects = worker.effects;
		let handle = body.temporary(worker.span(), worker_type)?;
		let (declaration, _) = initialize(self, body, handle, worker.clone(), None);

		// The action opens its worker, then runs the call of a method on this place.
		let state = body.temporary(span, contents)?;
		let opened = &mut body.locals[state.0 as usize];
		(opened.kind, opened.is_borrowed) = (LocalKind::Mutable, true);
		let receiver = self.local_value(body, state, span)?;
		let started = Started {
			span,
			errors: Type::Never,
			writes: Vec::new(),
			is_endless: false,
			is_action: true,
		};
		let around = body.started.replace(Box::new(started));
		let value = self.user_call(body, function, Some(receiver), call.arguments, span);
		let started = std::mem::replace(&mut body.started, around);
		let (mut value, started) = (value?, *started?);
		if !value.effects.completes && !started.is_endless {
			let mut block = value.into_block();
			block.prepend(declaration, worker_effects);
			return Some(block.into_value(span));
		}
		let gives = TaskType {
			result: call_result(&value.expression),
			errors: started.errors,
		};
		let entry = &self.functions[function.0 as usize];
		let parameters = entry.parameters().iter().skip(1);
		let received: Vec<_> = parameters.filter_map(|p| p.value_type).collect();
		for ty in received {
			self.crosses(ty, "What an action receives", span)?;
		}
		for ty in [gives.result, gives.errors] {
			self.crosses(ty, "What an action gives", span)?;
		}

		value.effects.completes = true;
		let effects = value.effects;
		let cell = Box::new(self.local_value(body, handle, span)?.expression);
		let opened = Value::new(
			ExpressionKind::Contents {
				cell,
				changes: true,
			},
			contents,
			span,
		);
		let step = Statement::Borrow {
			local: state,
			value: opened.expression,
		};
		let mut launch = Launch::of_action(handle, gives, started, step);
		let sent = self.launch(body, value.expression, &mut launch)?;
		let task = body.temporary(span, sent.value_type)?;
		let sent = Value::new(sent.kind, sent.value_type, span).with(None, effects);
		let (sending, _) = initialize(self, body, task, sent, None);
		if gives.errors != Type::Never {
			self.fails(body, gives.errors, Some(text), span)?;
		}
		let kind = ExpressionKind::Join {
			task: Box::new(self.local_value(body, task, span)?.expression),
			cancelled: None,
			blocks: true,
		};
		let mut block = Value::new(kind, gives.result, span).into_block();
		block.prepend(sending, effects.then(Effects::effect(false, true)));
		block.prepend(declaration, worker_effects);
		Some(block.into_value(span))
	}

	/// The rules of the actions that need the whole program.
	pub(crate) fn check_actions(&mut self) {
		let methods = self
			.functions
			.iter()
			.enumerate()
			.filter_map(|(method, entry)| {
				let receiver = entry.parameters().first()?;
				let is_action = receiver.name == "self" && !entry.name.starts_with('#');
				let worker = entry.owner.filter(|_| is_action)?;
				(self.types.declares_worker(worker)).then_some((worker, method))
			});
		let methods: Vec<_> = methods.collect();
		let renewed = self.graph.iter().flat_map(|node| &node.renewed);
		let renewed: HashSet<_> = renewed.copied().collect();
		// For each worker, those that its actions can wait for, with one method of each.
		let mut waits = Waits::new();
		let mut errors = Vec::new();
		for (worker, method) in methods {
			let mut seen = HashSet::from([method]);
			let mut pending = VecDeque::from([method]);
			let mut is_refused = false;
			while let Some(function) = pending.pop_front() {
				let node = &self.graph[function];
				for action in &node.actions {
					// Another worker runs it.
					seen.insert(action.function);
					if action.is_kept
						&& let Some((other, called)) = self.action_method(action.function)
					{
						let wait = Wait {
							method,
							called,
							is_older: action.field.is_some_and(|field| !renewed.contains(&field)),
						};
						let known = waits.entry(worker).or_default().entry(other);
						match known {
							// The other kind is the one to report.
							Entry::Occupied(mut known) if known.get().is_older => {
								known.insert(wait);
							}
							Entry::Occupied(_) => {}
							Entry::Vacant(free) => {
								free.insert(wait);
							}
						}
					}
				}
				let mut used = node.reads.iter().chain(&node.writes);
				let refused = used.find_map(|&id| Some((id, self.unknown_to_worker(id)?)));
				if let Some((id, reason)) = refused.filter(|_| !is_refused) {
					is_refused = true;
					errors.push((method, function, id, reason));
				}
				let next = (node.calls.iter())
					.chain(&node.handlers)
					.chain(&node.destroys)
					.chain(&node.ends);
				pending.extend(next.filter(|&&function| seen.insert(function)));
			}
		}
		for (method, function, id, reason) in errors {
			let name = self.text(self.globals.name_of(id));
			let place = match self.functions.get(function) {
				Some(entry) if function != method => format!(" in `{}`", entry.name),
				_ => String::new(),
			};
			let message = format!(
				"`{}` runs in its worker and uses `{name}`{place}, which {reason}. Give it the value as an argument, or keep the value in the worker",
				self.functions[method].name
			);
			let span = self.functions[method].declaration.span();
			self.error(codes::WORKER_STATE, message, span);
		}
		self.check_waits(&waits);
	}

	/// Why an action can't use this module value.
	fn unknown_to_worker(&self, id: ModuleId) -> Option<&'static str> {
		if self.globals.kind(id) != LocalKind::Let {
			return Some("other code can change at any time");
		}
		let (_, reason) = self.kept_inside(self.globals.module(id).value_type)?;
		Some(reason)
	}

	/// The declaration of the worker and its method, for the function that an action runs.
	fn action_method(&self, action: usize) -> Option<(usize, usize)> {
		self.graph[action].calls.iter().find_map(|&method| {
			let owner = self.functions.get(method)?.owner?;
			self.types.declares_worker(owner).then_some((owner, method))
		})
	}

	/// Refuses the workers that can wait for each other: each one keeps its turn meanwhile.
	fn check_waits(&mut self, waits: &Waits) {
		let workers: Vec<_> = waits.keys().copied().collect();
		let position = |worker: &usize| workers.binary_search(worker).ok();
		let edges: Vec<Vec<_>> = (waits.values())
			.map(|others| others.keys().filter_map(position).collect())
			.collect();
		let (cycles, _) = cycles(workers.len(), |worker| &edges[worker]);
		let mut refused = HashSet::new();
		for (start, others) in waits.values().enumerate() {
			let Some(cycle) = cycles[start] else { continue };
			let first = others.iter().find_map(|(other, wait)| {
				let other = position(other).filter(|&other| cycles[other] == Some(cycle))?;
				(!wait.is_older).then_some((other, wait))
			});
			let Some((next, first)) = first.filter(|_| refused.insert(cycle)) else {
				continue;
			};
			let way = way_around(start, next, &edges);
			let mut steps = Vec::new();
			for (index, &worker) in way.iter().enumerate() {
				let next = way[(index + 1) % way.len()];
				let wait = &waits[&workers[worker]][&workers[next]];
				let name = |worker: usize, method: usize| {
					let worker = self.text(self.declared_types[workers[worker]].name);
					format!("`{worker}.{}`", self.functions[method].name)
				};
				let (method, called) = (name(worker, wait.method), name(next, wait.called));
				steps.push(format!("{method} waits for {called}"));
			}
			let message = format!(
				"These workers could wait for each other without an end, since each one keeps its turn: {}. Start the action without keeping its task, let the caller do both, or call the other worker through a field that nothing changes",
				steps.join(", and ")
			);
			let span = self.functions[first.method].declaration.span();
			self.error(codes::WORKER_CYCLE, message, span);
		}
	}

	/// The task of the action that this block sends and then waits for, without the wait.
	pub(super) fn sent_action(
		&mut self,
		body: &Body<'tree>,
		block: &mut Block,
		task: &Launch,
	) -> Option<Expression> {
		let Some(Statement::Declare {
			value: mut sent, ..
		}) = block.statements.pop()
		else {
			unreachable!("an action is sent before its wait")
		};
		if task.is_detached {
			drop_outcome(&mut sent);
			return Some(sent);
		}
		let Type::Task(wanted) = self.types.task_type(task.gives.result, task.gives.errors) else {
			unreachable!("the type of a task")
		};
		if sent.value_type == Type::Task(wanted) {
			return Some(sent);
		}
		let (kind, ty, span) = (sent.kind, sent.value_type, sent.span);
		let sent = self.converted_task(body, Value::new(kind, ty, span), wanted)?;
		Some(sent.expression)
	}
}

/// Nothing keeps the task: the last statement of its block starts it.
fn drop_outcome(sent: &mut Expression) {
	sent.value_type = Type::Void;
	if let ExpressionKind::Sequence(block) = &mut sent.kind
		&& let Some(mut last) = block.result.take()
	{
		drop_outcome(&mut last);
		block.statements.push(Statement::Expression(*last));
	}
}

/// The shortest way from a worker of a cycle to itself, through this next one.
fn way_around(start: usize, next: usize, edges: &[Vec<usize>]) -> Vec<usize> {
	let mut previous = BTreeMap::from([(next, start)]);
	let mut pending = VecDeque::from([next]);
	while let Some(worker) = pending.pop_front().filter(|&worker| worker != start) {
		for &after in &edges[worker] {
			previous.entry(after).or_insert_with(|| {
				pending.push_back(after);
				worker
			});
		}
	}
	let mut way = vec![previous[&start]];
	while way.last() != Some(&start) {
		way.push(previous[&way[way.len() - 1]]);
	}
	way.reverse();
	way
}
