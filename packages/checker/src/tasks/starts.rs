//! `start`: the caller evaluates the arguments, then a task runs the call. The task starts the
//! function of the call directly when it can. Otherwise a function written here receives what the
//! call uses, and does the rest of its work in the task.

use std::collections::{BTreeMap, BTreeSet};

use fa_parser::SourceSpan;

use crate::check::{Checker, checked_local};
use crate::checked::{
	Block, Body as CheckedBody, Builtin, Callee, Category, Expression, ExpressionKind,
	FunctionType, Kind, Local, LocalId, Statement, StoredCode, TaskType, Type,
};
use crate::codes;
use crate::iteration::{overlaps, place_root};
use crate::scopes::{Body, LocalKind, Started};
use crate::syntax::{self, Step, View};
use crate::values::{Effects, Value, Wants};

use super::builtins::call;
use super::owned::INSTANCE;

/// A task under construction.
pub(super) struct Launch {
	/// What the handle gives. A detached task gives nothing.
	pub gives: TaskType,
	/// The task uses no place of the code that starts it.
	pub is_detached: bool,
	/// The worker that runs the task at its turn, whose handle is its first argument.
	worker: Option<LocalId>,
	/// The instance of a component that ends a detached task.
	instance: Option<LocalId>,
	/// The code of a `start do` block is checked as a closure.
	is_block: bool,
	started: Started,
	/// The values computed for the task, which move into it.
	owned: Vec<LocalId>,
	/// The other values that the call takes.
	taken: Vec<LocalId>,
	/// The names for places inside these values. The task gives them again.
	steps: Vec<Statement>,
}

impl Launch {
	/// An action receives values of its own, as a detached task does. Its first step opens the
	/// worker.
	pub fn of_action(
		worker: LocalId,
		gives: TaskType,
		started: Started,
		opening: Statement,
	) -> Self {
		Self {
			gives,
			is_detached: true,
			worker: Some(worker),
			instance: None,
			is_block: false,
			started,
			owned: Vec::new(),
			taken: Vec::new(),
			steps: vec![opening],
		}
	}

	/// Whether the local is a value computed for the task, or a name for a place inside one.
	fn owns(&self, local: LocalId) -> bool {
		let is_name = |step: &Statement| matches!(step, Statement::Borrow { local: name, .. } if *name == local);
		self.owned.contains(&local) || self.steps.iter().any(is_name)
	}

	/// Whether the task uses this place of the code, and not a copy of its value. That of an instance
	/// uses the places of the component.
	fn borrows(&self, body: &Body, local: LocalId) -> bool {
		!self.is_detached || self.instance.is_some() && body.is_lasting(local)
	}
}

impl<'tree> Checker<'tree> {
	/// `start` of a call or of a `do` block. A statement detaches its task.
	pub(crate) fn start_expression(
		&mut self,
		body: &mut Body<'tree>,
		operand: usize,
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		self.stays_in_round(body, "`start`", span)?;
		let operand = syntax::ungrouped(self.tree, operand);
		let is_detached = wants == Wants::Discard;
		let instance = body.lookup(INSTANCE).filter(|_| is_detached);
		let wanted = match self.wanted(wants, Kind::Task) {
			Wants::Type(Type::Task(id)) => Some(self.types.task(id)),
			_ => None,
		};
		let result = match wanted {
			Some(task) if task.result.has_values() => Wants::Type(task.result),
			_ => Wants::Any,
		};
		let started = Started {
			span: self.span(operand),
			errors: Type::Never,
			writes: Vec::new(),
			is_endless: false,
			is_action: false,
		};
		let around = body.started.replace(Box::new(started));
		let value = match syntax::view(self.tree, operand) {
			View::Do(_) => {
				self.started_block(body, operand, wanted, (is_detached, instance.is_some()))
			}
			View::Call { .. } => self.expression(body, operand, result),
			View::SafeAccess { steps, .. } if matches!(steps.last(), Some((_, Step::Call(_)))) => {
				self.expression(body, operand, result)
			}
			_ => {
				self.error(
					codes::NOT_CALLABLE,
					"`start` runs a call or a `do` block in the background",
					self.span(operand),
				);
				None
			}
		};
		let started = std::mem::replace(&mut body.started, around);
		let (value, started) = (value?, *started?);
		if !value.effects.completes && !started.is_endless {
			return Some(value.at(span));
		}
		let result = call_result(&value.expression);
		let gives = if is_detached {
			self.handled(started.errors, span)?;
			TaskType {
				result: Type::Void,
				errors: Type::Never,
			}
		} else {
			let gives = TaskType {
				result,
				errors: started.errors,
			};
			(wanted.filter(|&wanted| self.gives(wanted, gives))).unwrap_or(gives)
		};
		let effects = Effects {
			completes: true,
			..value.effects
		};
		let mut launch = Launch {
			gives,
			is_detached,
			worker: None,
			instance,
			is_block: matches!(syntax::view(self.tree, operand), View::Do(_)),
			started,
			owned: Vec::new(),
			taken: Vec::new(),
			steps: Vec::new(),
		};
		let mut expression = self.launch(body, value.expression, &mut launch)?;
		expression.span = span;
		let ty = expression.value_type;
		let started = Value::new(expression.kind, ty, span).with(None, effects);
		if !is_detached || instance.is_some() {
			return Some(started);
		}
		let mut block = started.into_block();
		let detach = call(Builtin::TaskDetach, Vec::new(), Type::Void, span).expression;
		block.prepend(Statement::Expression(detach), Effects::NONE);
		Some(block.into_value(span))
	}

	/// Whether a task can give its outcome where the other one is wanted.
	fn gives(&self, wanted: TaskType, given: TaskType) -> bool {
		(wanted.result == given.result || self.types.accepts(wanted.result, given.result))
			&& self.types.accepts(wanted.errors, given.errors)
	}

	/// Nobody receives the errors of a detached task.
	fn handled(&mut self, errors: Type, span: SourceSpan) -> Option<()> {
		if errors == Type::Never {
			return Some(());
		}
		let message = format!(
			"Nothing waits for this task, and it can fail with `{}`: keep it and await it, or handle the error in a `start do` block",
			self.type_name(errors)
		);
		self.error(codes::DETACHED_ERRORS, message, span);
		None
	}

	/// The call of the block, as a function that uses the code around it.
	fn started_block(
		&mut self,
		body: &mut Body<'tree>,
		block: usize,
		wanted: Option<TaskType>,
		(is_detached, is_lent): (bool, bool),
	) -> Option<Value> {
		let expected = FunctionType {
			is_async: true,
			is_lent,
			..FunctionType::of_block(wanted.map_or(Type::Void, |task| task.result))
		};
		let inferred = (wanted.is_none() && !is_detached).then_some(Wants::Any);
		let check = |checker: &mut Self, body: &mut Body<'tree>| {
			checker.lambda(body, block, Some(&expected), inferred)
		};
		let function = if is_detached {
			check(self, body)?
		} else {
			self.lending(body, block, check)?
		};
		let Type::Function(id) = function.value_type() else {
			return None;
		};
		let signature = self.types.function(id).clone();
		self.invoke(
			body,
			&signature,
			(function, Some("start do")),
			Vec::new(),
			Effects::NONE,
			self.span(block),
		)
	}

	/// Keep the steps before the call, and give the call to a task.
	pub(super) fn launch(
		&mut self,
		body: &mut Body<'tree>,
		mut expression: Expression,
		task: &mut Launch,
	) -> Option<Expression> {
		match &mut expression.kind {
			ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => {
				self.launch_last(body, block, task)?;
				expression.value_type = block_type(block);
				Some(expression)
			}
			// The first way is an absent receiver, or another alternative of the receiver.
			ExpressionKind::If {
				then_block,
				else_block: Some(else_block),
				..
			} => {
				let is_optional = is_absent(then_block);
				if !is_optional {
					self.launch_last(body, then_block, task)?;
				}
				self.launch_last(body, else_block, task)?;
				let ty = block_type(else_block);
				if is_optional && ty != Type::Void {
					let none = Value::new(ExpressionKind::None, Type::None, expression.span);
					*then_block = none.into_block().block;
					expression.value_type = self.optional(ty);
				} else {
					if is_optional {
						then_block.result = None;
					}
					expression.value_type = ty;
				}
				Some(expression)
			}
			_ => self.launch_call(body, expression, task),
		}
	}

	fn launch_last(
		&mut self,
		body: &mut Body<'tree>,
		block: &mut Block,
		task: &mut Launch,
	) -> Option<()> {
		let last = match block.result.take() {
			Some(result) => *result,
			None => match block.statements.pop()? {
				Statement::Expression(call) => call,
				_ => return None,
			},
		};
		if let ExpressionKind::Join { blocks: true, .. } = &last.kind {
			let sent = self.sent_action(body, block, task)?;
			return end_with(block, sent);
		}
		block.statements.retain_mut(|step| match step {
			Statement::Declare { local, value } => {
				if !self.is_copied(value.value_type) && body.closure(*local).is_none() {
					task.owned.push(*local);
				}
				true
			}
			Statement::Borrow { value, .. } => {
				let root = place_root(value);
				let is_owned = root.is_some_and(|root| task.owns(root));
				if is_owned {
					task.steps.push(step.clone());
				} else if task.is_detached {
					*step = moved(body, step);
				}
				!is_owned
			}
			_ => true,
		});
		let started = self.launch(body, last, task)?;
		end_with(block, started)
	}

	fn launch_call(
		&mut self,
		body: &mut Body<'tree>,
		mut call: Expression,
		task: &mut Launch,
	) -> Option<Expression> {
		let span = call.span;
		let mut steps = Vec::new();
		if let Some(instance) = task.instance.filter(|_| task.is_block) {
			return self.started_by_instance(body, instance, call, span);
		}
		if task.is_detached && !task.is_block {
			for (operand, _) in operands(&call) {
				self.kept_closure(body, operand, false, |place| task.borrows(body, place));
				if let ExpressionKind::Closure(..) = operand.kind {
					let mut writes = body.access.captures.called(operand);
					writes.retain(|write| !task.borrows(body, write.source));
					self.reject_captured_writes(&writes);
				}
			}
			let function = match &call.kind {
				ExpressionKind::IndirectCall { callee, .. } => Some(callee.as_ref()),
				_ => None,
			};
			let mut given = operands(&call).map(|(operand, _)| operand).chain(function);
			if task.instance.is_none()
				&& given.any(|operand| self.types.holds_lent(operand.value_type))
			{
				let message = "Nothing ends this task with the component whose values it receives. Start it in the code of the component, or keep the task: `let task = start …`";
				self.error(codes::LENT_VALUE_KEPT, message, span);
				return None;
			}
		}
		self.bind_operands(body, &mut call, &mut steps, task)?;
		if task.instance.is_some() || !self.starts_directly(body, &call, task) {
			call = self.started_function(body, call, task)?;
		}
		if !task.is_detached {
			for (operand, is_captured) in operands(&call) {
				self.lend_to_task(body, operand, is_captured)?;
			}
		}
		let ty = if task.is_detached && task.worker.is_none() {
			Type::Void
		} else {
			self.types.task_type(task.gives.result, task.gives.errors)
		};
		let start = match task.instance {
			Some(instance) => {
				for (place, _) in task.started.writes.iter() {
					if body.is_lasting(*place) {
						body.give_place(&self.types, *place);
					}
				}
				let start = self.started_by_instance(body, instance, call, span)?;
				Value::new(start.kind, ty, span)
			}
			None => {
				let kind = ExpressionKind::Start {
					call: Box::new(call),
					is_action: task.worker.is_some(),
				};
				Value::new(kind, ty, span)
			}
		};
		if steps.is_empty() {
			return Some(start.expression);
		}
		let mut block = start.into_block().block;
		block.statements.splice(..0, steps);
		Some(Value::new(ExpressionKind::Sequence(block), ty, span).expression)
	}

	/// The caller evaluates the operands of the call: each is then a constant or a local.
	fn bind_operands(
		&mut self,
		body: &mut Body<'tree>,
		call: &mut Expression,
		steps: &mut Vec<Statement>,
		task: &mut Launch,
	) -> Option<()> {
		let parameters;
		let access;
		let arguments = match &mut call.kind {
			ExpressionKind::Call {
				callee: Callee::Function(id),
				arguments,
			} => {
				let function = &self.functions[id.0 as usize];
				let types = function.parameters().iter();
				parameters = types.filter_map(|parameter| parameter.value_type).collect();
				access = Some(function.signature.as_ref()?.contract.access.clone());
				arguments
			}
			ExpressionKind::Call { arguments, .. } => {
				(parameters, access) = (Vec::new(), None);
				arguments
			}
			ExpressionKind::IndirectCall { callee, arguments } => {
				let Type::Function(id) = callee.value_type else {
					return None;
				};
				let signature = self.types.function(id);
				parameters = signature.parameters.clone();
				access = Some(signature.contract.access.clone());
				self.bind_operand(body, (callee, None, false), steps, task)?;
				arguments
			}
			_ => return Some(()),
		};
		// A later argument can change the variable that an earlier one reads.
		let computed = arguments
			.iter()
			.rposition(|argument| !argument.is_settled());
		for (position, argument) in arguments.iter_mut().enumerate() {
			let mut read = Value::new(ExpressionKind::None, argument.value_type, argument.span);
			std::mem::swap(&mut read.expression, argument);
			let is_changed = access.as_ref().is_some_and(|a| a.borrows(position, &read));
			std::mem::swap(&mut read.expression, argument);
			let ty = parameters.get(position).copied();
			if task.is_detached
				&& let Some(access) = &access
			{
				let advice = if ty.is_none() && task.worker.is_some() {
					"a requirement. Give the value as an argument"
				} else if ty.is_none() {
					"a requirement. Provide it inside a `start do` block"
				} else if access.dependent(position).is_some() {
					"a reference into another argument. Give a function that receives a value"
				} else {
					""
				};
				if !advice.is_empty() {
					let (code, reason) = match task.worker {
						Some(_) => (codes::WORKER_BOUNDARY, "A worker runs this call"),
						None => (codes::DETACHED_LOAN, "Nothing waits for this task"),
					};
					let message = format!("{reason}, so it can't use {advice}");
					self.error(code, message, argument.span);
					return None;
				}
			}
			let is_derived = matches!(argument.kind, ExpressionKind::Local(local)
				if body.local(local)?.kind.is_derived());
			if !argument.is_settled()
				|| is_derived
				|| !self.is_copied(argument.value_type)
				|| computed > Some(position) && !is_changed
				|| self.reads_instance(body, argument)
			{
				self.bind_operand(body, (argument, ty, is_changed), steps, task)?;
			}
			if let ExpressionKind::Local(local) = argument.kind
				&& access.as_ref().is_some_and(|access| access.takes(position))
			{
				match task.instance {
					Some(_) => argument.wrap(ExpressionKind::Copy),
					None => task.taken.push(local),
				}
			}
			if task.is_detached
				&& access
					.as_ref()
					.is_some_and(|access| access.mutates(position))
			{
				self.keeps_change(argument, task)?;
			}
		}
		Some(())
	}

	/// A detached task has its own copy of what it receives: only a unique value moves into it.
	fn keeps_change(&mut self, argument: &Expression, task: &Launch) -> Option<()> {
		let is_lost = matches!(argument.kind, ExpressionKind::Local(local) if !task.owns(local))
			&& self.types.ownership(argument.value_type) != Category::Unique;
		if is_lost {
			let (code, advice) = match (task.worker, task.instance) {
				(Some(_), _) => (codes::WORKER_BOUNDARY, "Let the action give the new value"),
				(_, Some(_)) => {
					let advice = "Let a function of the component change it by its name";
					(codes::CAPTURE_WRITE, advice)
				}
				_ => {
					let advice = "Keep the task and await it, or write `copy` before the value";
					(codes::CAPTURE_WRITE, advice)
				}
			};
			let message = format!(
				"The task would change its own copy of this value, and the change would be lost. {advice}"
			);
			self.error(code, message, argument.span);
		}
		(!is_lost).then_some(())
	}

	/// Whether the argument is a place of the component that can change before the task reads it. The
	/// task then receives the value that it has now.
	fn reads_instance(&self, body: &Body, argument: &Expression) -> bool {
		!matches!(argument.value_type, Type::Function(_))
			&& matches!(argument.kind, ExpressionKind::Local(local) if body.is_lasting(local)
				&& (body.is_shared_place(local) || body.derived.contains_key(&local)))
	}

	/// The task needs its own value, and a structure is never copied without a word in the code.
	fn needs_copy(&mut self, body: &Body, argument: &Expression) -> Option<()> {
		let ExpressionKind::Local(local) = argument.kind else {
			return Some(());
		};
		if self.types.ownership(argument.value_type) != Category::Structure {
			return Some(());
		}
		let name = &body.local(local)?.name;
		let message = format!(
			"The component can change `{name}` before the task reads it. Write `copy {name}`, or let the function read `{name}` itself"
		);
		self.error(codes::REQUIRED_COPY, message, argument.span);
		None
	}

	fn bind_operand(
		&mut self,
		body: &mut Body<'tree>,
		(operand, parameter, is_changed): (&mut Expression, Option<Type>, bool),
		steps: &mut Vec<Statement>,
		task: &mut Launch,
	) -> Option<()> {
		let is_function = matches!(operand.value_type, Type::Function(_));
		match &mut operand.kind {
			// The task builds a function that only runs during its call.
			ExpressionKind::Closure(_, captures) => {
				for capture in captures {
					// The task computes a derived value again when it reads it.
					let is_derived = matches!(capture.kind, ExpressionKind::Local(local)
						if task.borrows(body, local) && body.local(local)?.kind.is_derived());
					if !is_derived && matches!(capture.value_type, Type::Function(_)) {
						self.bind_operand(body, (capture, None, false), steps, task)?;
					}
				}
				return Some(());
			}
			ExpressionKind::Gather(_) => return Some(()),
			ExpressionKind::Local(local) if is_function => {
				let is_direct = body.local(*local)?.direct_function;
				if is_direct && (task.borrows(body, *local) || is_built_again(body, *local)) {
					return Some(());
				}
				body.store_function(*local);
			}
			ExpressionKind::Local(_) if is_changed => return Some(()),
			ExpressionKind::Local(_) if !self.is_copied(operand.value_type) => {
				if !self.reads_instance(body, operand)
					|| self.types.ownership(operand.value_type) == Category::Unique
				{
					return Some(());
				}
				self.needs_copy(body, operand)?;
				operand.wrap(ExpressionKind::Copy);
			}
			_ => {}
		}
		let (span, ty) = (operand.span, operand.value_type);
		let kind = std::mem::replace(&mut operand.kind, ExpressionKind::None);
		let value = Value::new(kind, ty, span);
		let local = if is_changed || !task.is_detached && self.lends_place(&value) {
			let is_computed = place_root(&value.expression).is_none();
			let local = self.borrow_argument(body, value, steps)?;
			if is_changed && is_computed {
				task.owned.push(local);
			}
			local
		} else if !task.is_detached && self.matched_in_place(&value) {
			self.lend_place(body, value, steps)?
		} else {
			// A unique value moves whole. The call in the task then lends the parts that it needs.
			let declared = match self.types.ownership(ty) {
				Category::Unique => ty,
				_ => parameter.unwrap_or(ty),
			};
			let local = self.bind_argument(body, declared, value, steps)?;
			if !self.is_copied(ty) {
				task.owned.push(local);
			}
			local
		};
		*operand = self.local_value(body, local, span)?.expression;
		Some(())
	}

	/// Whether a task holds its own copy of such an argument, as every engine does.
	pub(crate) fn is_copied(&self, ty: Type) -> bool {
		self.types.members(&ty).iter().all(|member| {
			member.is_number()
				|| matches!(
					member,
					Type::None
						| Type::Enumeration(_)
						| Type::Boolean
						| Type::BooleanLiteral(_)
						| Type::String
						| Type::Literal(_)
				)
		})
	}

	/// Whether the task can start the function itself: it receives what the caller lends, and gives
	/// the outcome of the task.
	fn starts_directly(&self, body: &Body, call: &Expression, task: &Launch) -> bool {
		let outcome = match &call.kind {
			ExpressionKind::Call {
				callee: Callee::Function(id),
				..
			} => self.functions[id.0 as usize].outcome(),
			ExpressionKind::IndirectCall { callee, .. } => {
				match (&callee.kind, callee.value_type) {
					(ExpressionKind::Closure(..), Type::Function(id)) => {
						let signature = self.types.function(id);
						Some((signature.result, signature.errors))
					}
					_ => None,
				}
			}
			_ => None,
		};
		let is_lent = |operand: &Expression| {
			self.is_copied(operand.value_type)
				|| !task.is_detached
					&& matches!(operand.kind, ExpressionKind::Local(local)
						if !task.owned.contains(&local) && body.closure(local).is_none())
		};
		task.steps.is_empty()
			&& outcome == Some((task.gives.result, task.gives.errors))
			&& operands(call).all(|(operand, _)| is_lent(operand))
	}

	/// The function that does in the task what is left of the call. What it receives keeps the
	/// numbers that it has in the caller.
	fn started_function(
		&mut self,
		body: &mut Body<'tree>,
		mut call: Expression,
		task: &mut Launch,
	) -> Option<Expression> {
		let span = call.span;
		let is_async = self.mark_awaited(&mut call);
		let mut value = Value::new(call.kind, call.value_type, span);
		value.effects.completes = !task.started.is_endless;
		let result = task.gives.result;
		if result.has_values() && value.effects.completes {
			value = self.typed(body, value, Wants::Type(result), false)?;
			value = self.record_store(body, value, result)?;
		}
		let mut block = value.into_block().block;
		if !result.has_values()
			&& let Some(dropped) = block.result.take()
		{
			block.statements.push(Statement::Expression(*dropped));
		}
		let mut inputs = BTreeSet::new();
		let mut functions = BTreeMap::new();
		let mut steps = std::mem::take(&mut task.steps);
		steps.append(&mut block.statements);
		block.statements = steps;
		let mut pending = block.free_locals();
		while let Some(local) = pending.pop_first() {
			let is_built = is_built_again(body, local) || !task.borrows(body, local);
			let closure = body.closure(local).filter(|_| is_built);
			let Some(closure) = closure else {
				inputs.insert(local);
				continue;
			};
			let captured = closure.free_locals();
			let is_variable = |id: &LocalId| body.locals[id.0 as usize].kind.is_mutable();
			if captured.iter().any(is_variable) {
				body.started_functions.push((local, span));
			}
			let closure = &body.closures[&local];
			pending.extend(captured);
			functions.insert(
				local,
				Statement::Declare {
					local,
					value: closure.clone(),
				},
			);
		}
		block.statements.splice(..0, functions.into_values());
		let mut locals = vec![Local::plain(Type::Void); body.locals.len()];
		let mut is_typed = true;
		block.every_local(&mut |id| match checked_local(body, id) {
			Some(local) => locals[id.0 as usize] = local,
			None => is_typed = false,
		});
		if !is_typed {
			return None;
		}
		// A kept task uses the places of the caller, itself or through a local function, and can
		// compute a derived value. A detached one receives the present values.
		let is_given = |id: &LocalId| task.owned.contains(id) || task.taken.contains(id);
		let is_captured = |id: &LocalId| {
			let state = &body.locals[id.0 as usize];
			let is_function = state.direct_function && state.local_function.is_some();
			is_function || task.borrows(body, *id) && !is_given(id)
		};
		let (captures, mut inputs): (Vec<_>, Vec<_>) = inputs.into_iter().partition(is_captured);
		inputs.sort_by_key(|&id| Some(id) != task.worker);
		let used = (captures.iter()).filter_map(|id| body.borrowed_captures.get(id));
		let used: BTreeSet<_> = used.flat_map(BTreeMap::keys).chain(&captures).collect();
		for &id in &used {
			locals[id.0 as usize] = checked_local(body, *id)?;
		}
		for (id, local) in (0..).map(LocalId).zip(&mut locals) {
			local.names = Some(id);
			local.is_capture = false;
			local.dependent = None;
			local.projection = None;
		}
		for &id in used {
			let (root, paths) = body.expand_paths(&self.types, id, &[]);
			locals[id.0 as usize].writes_through =
				task.started.writes.iter().any(|(changed, path)| {
					*changed == root && paths.iter().any(|lent| overlaps(path, lent))
				});
		}
		for id in &captures {
			let local = &mut locals[id.0 as usize];
			local.is_capture = true;
			local.is_live = body.is_lasting(*id);
			// Only the handle of the task gives the blocks that it leaves.
			local.is_followed = local.is_live || body.locals[id.0 as usize].is_followed;
		}
		for id in &inputs {
			let local = &mut locals[id.0 as usize];
			if std::mem::take(&mut local.is_derived) {
				local.value_type = body.locals[id.0 as usize].value_type?;
			}
			// The function of a task that an instance keeps holds these values.
			local.is_taken =
				task.instance.is_none() && (is_given(id) || !self.is_copied(local.value_type));
			local.writes_through = false;
			local.is_followed = false;
		}
		let given = |ids: &[LocalId], locals: &[Local]| {
			let given = ids.iter().map(|id| {
				let ty = locals[id.0 as usize].value_type;
				Value::new(ExpressionKind::Local(*id), ty, span).expression
			});
			given.collect::<Vec<_>>()
		};
		let (captures, arguments) = (given(&captures, &locals), given(&inputs, &locals));
		let is_async = is_async || task.instance.is_some();
		let checked = CheckedBody {
			is_async,
			requirements: inputs,
			returned: None,
			modules: Vec::new(),
			stored_code: StoredCode::default(),
			locals,
			block,
			errors: task.gives.errors,
			gives_fresh: false,
			changes: Vec::new(),
			renewed: Default::default(),
		};
		let function = self.generated_function("start", span, 0, result, checked);
		let ty = self.add_signature(FunctionType {
			is_async,
			errors: task.gives.errors,
			..FunctionType::of_block(result)
		});
		let callee = Value::new(ExpressionKind::Closure(function, captures), ty, span);
		let kind = ExpressionKind::IndirectCall {
			callee: Box::new(callee.expression),
			arguments,
		};
		Some(Value::new(kind, result, span).expression)
	}
}

/// Whether a lambda uses places of the component. The task then builds it with the places themselves,
/// to see what they hold at each turn.
fn is_built_again(body: &Body, lambda: LocalId) -> bool {
	let closure = body.closure(lambda);
	closure.is_some_and(|closure| {
		closure
			.free_locals()
			.iter()
			.any(|&used| body.is_lasting(used))
	})
}

/// A detached task borrows nothing: it receives the value of the place.
fn moved(body: &mut Body, borrow: &Statement) -> Statement {
	let Statement::Borrow { local, value, .. } = borrow else {
		unreachable!("a name for a place")
	};
	let state = &mut body.locals[local.0 as usize];
	state.kind = LocalKind::Let;
	state.item_of = None;
	Statement::Declare {
		local: *local,
		value: value.clone(),
	}
}

/// What a call receives, and whether a function written there captures it. The captures come first.
fn operands(call: &Expression) -> impl Iterator<Item = (&Expression, bool)> {
	let (captures, arguments): (&[_], &[_]) = match &call.kind {
		ExpressionKind::Call { arguments, .. } => (&[], arguments),
		ExpressionKind::IndirectCall { callee, arguments } => match &callee.kind {
			ExpressionKind::Closure(_, captures) => (captures, arguments),
			_ => (&[], arguments),
		},
		_ => (&[], &[]),
	};
	let captures = captures.iter().map(|capture| (capture, true));
	captures.chain(arguments.iter().map(|argument| (argument, false)))
}

fn end_with(block: &mut Block, last: Expression) -> Option<()> {
	if last.value_type == Type::Void {
		block.statements.push(Statement::Expression(last));
	} else {
		block.result = Some(Box::new(last));
	}
	Some(())
}

/// Whether the block is the way of an absent receiver.
fn is_absent(block: &Block) -> bool {
	block.statements.is_empty()
		&& (block.result.as_ref()).is_none_or(|result| result.kind == ExpressionKind::None)
}

fn block_type(block: &Block) -> Type {
	block
		.result
		.as_ref()
		.map_or(Type::Void, |result| result.value_type)
}

/// The result of the started call, without the `none` of an absent receiver.
pub(super) fn call_result(call: &Expression) -> Type {
	let last = |block: &Block| match (&block.result, block.statements.last()) {
		(Some(result), _) => call_result(result),
		(None, Some(Statement::Expression(call))) => call_result(call),
		_ => Type::Void,
	};
	match &call.kind {
		ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => last(block),
		ExpressionKind::If {
			then_block,
			else_block: Some(else_block),
			..
		} if is_absent(then_block) => last(else_block),
		_ => call.value_type,
	}
}
