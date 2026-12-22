//! Module initializers are ordinary checked functions. Check them in their own
//! scope and decide once per entry point which ones to call, and in what order.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use fa_parser::{Name, SourceSpan};

use crate::check::{Checker, checked_body};
use crate::checked::{
	Body as CheckedBody, Callee, ExpressionKind, Function, FunctionId, Local, LocalId, Statement,
	Test, Type, Visit,
};
use crate::codes;
use crate::facts::Side;
use crate::intervals::Interval;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax::{self, View};
use crate::values::Wants;

mod patterns;

#[derive(Default)]
pub struct Globals {
	values: HashMap<Name, Declaration>,
	names: Vec<Name>,
	/// Every name of a pattern shares one initializer for the source and defaults.
	pub(super) patterns: HashMap<usize, Vec<Name>>,
	pattern_sources: Vec<(FunctionId, Name)>,
	/// Empty patterns have no name that could demand their initializer.
	pub(super) empty_patterns: BTreeMap<usize, usize>,
	reading: Vec<(Name, Option<usize>)>,
}

struct Declaration {
	index: usize,
	kind: LocalKind,
	required: bool,
	state: State,
}

#[derive(Clone, Copy)]
enum State {
	Pending,
	Reading,
	Failed,
	Ready(Initializer),
}

#[derive(Clone, Copy)]
struct Initializer {
	id: FunctionId,
	ty: Type,
	interval: Option<Interval>,
}

fn initial_interval(kind: LocalKind, ty: Type, interval: Option<Interval>) -> Option<Interval> {
	if kind == LocalKind::Let && !matches!(ty, Type::Union(_)) {
		interval
	} else {
		None
	}
}

impl Globals {
	pub fn register(&mut self, name: Name, index: usize, kind: LocalKind, required: bool) {
		self.names.push(name);
		self.values.insert(
			name,
			Declaration {
				index,
				kind,
				required,
				state: State::Pending,
			},
		);
	}
}

impl<'tree> Checker<'tree> {
	pub fn global_named(&self, body: &Body, text: &str) -> Option<Name> {
		let name = self.modules.lookup(text)?;
		let value = self.globals.values.get(&name)?;
		// A standalone statement can see itself only through an earlier binding.
		if !value.required
			&& matches!(value.state, State::Pending)
			&& body.return_rule == ReturnRule::TopLevel
			&& self.globals.reading.is_empty()
			&& self.modules.owns(name)
		{
			return None;
		}
		Some(name)
	}

	/// Keep the order of ordinary standalone statements. A declaration used
	/// above its definition, from another module or from a function is shared.
	pub fn check_initializers(&mut self, statements: &[usize]) {
		for &index in statements {
			if matches!(
				syntax::view(self.tree, index),
				View::Function { .. } | View::TypeDeclaration { .. }
			) {
				continue;
			}
			for reference in syntax::identifiers(self.tree, index) {
				if let Some(name) = self.modules.lookup(self.text(reference))
					&& self.modules.owns(name)
					&& reference.end <= name.start
					&& let Some(value) = self.globals.values.get_mut(&name)
				{
					value.required = true;
				}
			}
		}
		for (index, scope) in self.globals.empty_patterns.clone() {
			self.in_scope(scope, |checker| checker.read_initializers(index, &[]));
		}
		for name in self.globals.names.clone() {
			if self.globals.values[&name].required {
				self.initializer(name);
			}
		}
	}

	/// A declaration already checked as an initializer is available at entry.
	pub fn bind_module(&mut self, body: &mut Body<'tree>, index: usize) -> bool {
		if self.globals.empty_patterns.contains_key(&index) {
			return true;
		}
		if let Some(names) = self.globals.patterns.get(&index) {
			let mut bound = false;
			for name in names.clone() {
				bound |= self.bind_module_value(body, name);
			}
			return bound;
		}
		matches!(syntax::view(self.tree, index),
			View::Declaration { name, .. } if self.bind_module_value(body, name))
	}

	fn bind_module_value(&mut self, body: &mut Body<'tree>, name: Name) -> bool {
		let Some(value) = self.globals.values.get(&name) else {
			return false;
		};
		let init = match value.state {
			State::Pending => return false,
			State::Ready(init) => Some(init),
			_ => None,
		};
		if let Some(local) = self.declare(body, name, value.kind, init.map(|i| i.ty))
			&& let Some(init) = init
		{
			self.connect(body, local, init);
		}
		true
	}

	pub fn module_local(&mut self, body: &mut Body<'tree>, name: Name) -> Option<LocalId> {
		let init = self.initializer(name)?;
		if let Some(&(local, _)) = body.modules.iter().find(|(_, id)| *id == init.id) {
			return Some(local);
		}
		let local = body.temporary(name.span(), init.ty)?;
		let kind = self.globals.values[&name].kind;
		let needs_effect = kind == LocalKind::Mutable && body.return_rule != ReturnRule::TopLevel;
		body.locals[local.0 as usize].kind = if needs_effect || !self.modules.can_write(name) {
			LocalKind::ReadOnlyModule(name)
		} else {
			kind
		};
		self.connect(body, local, init);
		Some(local)
	}

	pub fn refuse_module_write<T>(&mut self, name: Name, span: SourceSpan) -> Option<T> {
		if self.modules.can_write(name) {
			self.later(
				syntax::later("a mutation effect on a module value", 3),
				span,
			);
		} else {
			self.error(
				codes::PRIVATE_WRITE,
				"Only the declaring file can change a namespace member",
				span,
			);
		}
		None
	}

	fn connect(&self, body: &mut Body<'tree>, local: LocalId, init: Initializer) {
		body.modules.push((local, init.id));
		if let Some(range) = self.fact_range(init.ty) {
			let side = Side::within(init.interval.unwrap_or(range));
			body.facts
				.declare(local, range, side, matches!(init.ty, Type::Union(_)));
		}
	}

	fn initializer(&mut self, name: Name) -> Option<Initializer> {
		let value = self.globals.values.get(&name)?;
		let index = value.index;
		match value.state {
			State::Ready(init) => return Some(init),
			State::Failed => return None,
			State::Reading => {
				let first = self
					.globals
					.reading
					.iter()
					.position(|&(n, _)| self.globals.values[&n].index == index)?;
				self.report_cycle(first);
				return None;
			}
			State::Pending => {}
		}
		let names = self
			.globals
			.patterns
			.get(&index)
			.cloned()
			.unwrap_or_else(|| vec![name]);
		for item in &names {
			self.globals.values.get_mut(item)?.state = State::Reading;
		}
		self.globals.reading.push((name, self.caller));
		let results = self.nested(name.span(), 1, |checker| {
			checker.in_declaration(name, |checker| {
				checker.once(None, |checker| checker.read_initializers(index, &names))
			})
		});
		self.globals.reading.pop();
		let mut selected = None;
		for (position, item) in names.into_iter().enumerate() {
			let init = results.as_ref().map(|items| items[position]);
			self.globals.values.get_mut(&item)?.state = init.map_or(State::Failed, State::Ready);
			if item == name {
				selected = init;
			}
		}
		selected
	}

	fn read_initializers(&mut self, index: usize, names: &[Name]) -> Option<Vec<Initializer>> {
		if let View::Destructuring {
			kind,
			pattern,
			value,
			try_span,
		} = syntax::view(self.tree, index)
		{
			let mut body = Body::new(ReturnRule::Initializer);
			let bindings = self.destructuring(&mut body, kind, pattern, value, try_span)?;
			self.check_initializer_errors(&body, value)?;
			if names.is_empty() {
				return Some(vec![]);
			}
			self.pattern_initializers(body, bindings, names, self.span(value))
		} else {
			Some(vec![self.check_initializer(index)?])
		}
	}

	/// A function waiting for its own inferred result through a module
	/// initializer cannot provide the result that would type that value.
	pub fn initializer_calls_back(&mut self, function: usize) -> bool {
		let Some(first) = self
			.globals
			.reading
			.iter()
			.position(|&(_, caller)| caller == Some(function))
		else {
			return false;
		};
		self.report_cycle(first);
		true
	}

	fn report_cycle(&mut self, first: usize) {
		for index in first..self.globals.reading.len() {
			self.cycle(self.globals.reading[index].0);
		}
	}

	fn cycle(&mut self, name: Name) {
		if self
			.diagnostics
			.iter()
			.any(|d| d.code == Some(codes::INITIALIZER_CYCLE) && d.span == name.span())
		{
			return;
		}
		let text = self.text(name);
		self.error(
			codes::INITIALIZER_CYCLE,
			format!(
				"The initializer of `{text}` depends on itself. Move a read after initialization"
			),
			name.span(),
		);
	}

	fn check_initializer(&mut self, index: usize) -> Option<Initializer> {
		let View::Declaration {
			name,
			kind,
			type_expression,
			value,
			..
		} = syntax::view(self.tree, index)
		else {
			return None;
		};
		let Some(value) = value else {
			self.error(
				codes::NO_INITIALIZER,
				"A module value needs an initializer",
				name.span(),
			);
			return None;
		};
		let mut body = Body::new(ReturnRule::Initializer);
		let written = type_expression.map(|i| self.written_type(i, false));
		let wants = written.flatten().map_or(Wants::Value, Wants::Type);
		let result = self.tail(&mut body, value, wants)?;
		self.written_twice(written, value, &result);
		self.check_initializer_errors(&body, value)?;
		let text = self.text(name);
		let (result, ty) = self.named(
			result,
			written,
			&format!("`{text}`"),
			&format!("{text}: Integer? = none"),
		)?;
		let interval = initial_interval(kind, ty, result.interval);
		self.report_unused(&body);
		let checked = checked_body(body, result.into_block().block)?;
		let id = self.generated_function("init", name.span(), 0, ty, checked);
		Some(Initializer { id, ty, interval })
	}

	fn check_initializer_errors(&mut self, body: &Body, value: usize) -> Option<()> {
		if body.errors != Type::Never {
			self.error(
				codes::INITIALIZER_ERROR,
				"A module initializer cannot propagate errors. Handle the error with `catch`",
				self.span(value),
			);
			return None;
		}
		Some(())
	}

	pub fn startup(
		&mut self,
		functions: &mut [Function],
		entry: &mut CheckedBody,
		tests: &mut [Test],
	) {
		let initializers: HashMap<_, _> = self
			.globals
			.values
			.iter()
			.filter_map(|(&name, value)| {
				if let State::Ready(init) = value.state {
					Some((init.id, name))
				} else {
					None
				}
			})
			.chain(self.globals.pattern_sources.iter().copied())
			.collect();
		if initializers.is_empty() {
			return;
		}
		let calls: Vec<_> = functions
			.iter_mut()
			.map(|f| direct_calls(&mut f.body))
			.collect();
		let dependencies = |body: &CheckedBody, mut pending: Vec<FunctionId>| {
			let mut seen = HashSet::new();
			let mut values: BTreeSet<_> = body.modules.iter().map(|&(_, id)| id).collect();
			while let Some(call) = pending.pop() {
				if !seen.insert(call) {
					continue;
				}
				let index = call.0 as usize;
				if let Some(function) = functions.get(index) {
					values.extend(function.body.modules.iter().map(|&(_, id)| id));
					pending.extend(&calls[index]);
				}
			}
			values
		};
		let edges: HashMap<_, _> = initializers
			.keys()
			.map(|&id| {
				let index = id.0 as usize;
				(
					id,
					dependencies(&functions[index].body, calls[index].clone()),
				)
			})
			.collect();
		let mut order = Vec::new();
		let mut following: HashMap<FunctionId, Vec<FunctionId>> = HashMap::new();
		let mut remaining = HashMap::new();
		let mut ready = BTreeSet::new();
		for (&id, reads) in &edges {
			if reads.is_empty() {
				ready.insert((initializers[&id].start, id));
			}
			remaining.insert(id, reads.len());
			for &read in reads {
				following.entry(read).or_default().push(id);
			}
		}
		while let Some((_, id)) = ready.pop_first() {
			order.push(id);
			for &next in following.get(&id).into_iter().flatten() {
				let count = remaining.get_mut(&next).unwrap();
				*count -= 1;
				if *count == 0 {
					ready.insert((initializers[&next].start, next));
				}
			}
		}
		if order.len() != edges.len() {
			// Report only cycle members. A value that merely needs a member
			// of the cycle has no error of its own.
			for (&id, &count) in &remaining {
				if count > 0 && reachable(&edges, edges[&id].clone()).contains(&id) {
					self.cycle(initializers[&id]);
				}
			}
			return;
		}
		for body in std::iter::once(entry).chain(tests.iter_mut().map(|t| &mut t.body)) {
			let direct = direct_calls(body);
			let used = reachable(&edges, dependencies(body, direct));
			let bound: HashMap<_, _> = body
				.modules
				.drain(..)
				.map(|(local, id)| (id, local))
				.collect();
			for &id in &order {
				if !used.contains(&id) {
					continue;
				}
				let local = bound.get(&id).copied().unwrap_or_else(|| {
					let local = LocalId(body.locals.len() as u32);
					body.locals.push(Local {
						name: String::new(),
						value_type: functions[id.0 as usize].result,
						is_binding: false,
						is_capture: false,
						direct_function: false,
						item_of: None,
					});
					local
				});
				body.modules.push((local, id));
			}
		}
	}
}

/// A rewritten default or closure is a function like any other. Discard
/// bindings read only in code that could never be reached.
fn direct_calls(body: &mut CheckedBody) -> Vec<FunctionId> {
	let mut calls = Vec::new();
	let mut used = HashSet::new();
	body.block.any(&mut |visit| {
		match visit {
			Visit::Statement(Statement::Assign { local, .. }) => {
				used.insert(*local);
			}
			Visit::Expression(expression) => match &expression.kind {
				ExpressionKind::Local(local) | ExpressionKind::Is { local, .. } => {
					used.insert(*local);
				}
				ExpressionKind::Call {
					callee: Callee::Function(id),
					..
				}
				| ExpressionKind::Closure(id, _) => calls.push(*id),
				_ => {}
			},
			_ => {}
		}
		false
	});
	body.modules.retain(|(local, _)| used.contains(local));
	calls
}

fn reachable(
	edges: &HashMap<FunctionId, BTreeSet<FunctionId>>,
	mut seen: BTreeSet<FunctionId>,
) -> BTreeSet<FunctionId> {
	let mut pending: Vec<_> = seen.iter().copied().collect();
	while let Some(id) = pending.pop() {
		for &next in &edges[&id] {
			if seen.insert(next) {
				pending.push(next);
			}
		}
	}
	seen
}
