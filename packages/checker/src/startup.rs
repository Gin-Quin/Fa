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
mod references;

#[derive(Default)]
pub struct Globals {
	values: HashMap<Name, Declaration>,
	references: HashMap<Name, crate::references::ModuleReference>,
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

impl Globals {
	pub(crate) fn name_of(&self, id: FunctionId) -> Option<Name> {
		self.values.iter().find_map(|(&name, value)| {
			matches!(value.state, State::Ready(init) if init.id == id).then_some(name)
		})
	}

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
				if let Some(name) = self.modules.own_declaration(self.text(reference))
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
			View::Declaration { name, .. } | View::Use { name, .. } if self.bind_module_value(body, name))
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
			&& !body.modules.contains(&(local, init.id))
		{
			self.connect(body, local, init);
			self.connect_reference(body, local, name);
		}
		true
	}

	/// The local of a module value that this body already reads.
	pub(crate) fn connected_module(&self, body: &Body, text: &str) -> Option<LocalId> {
		let name = self.global_named(body, text)?;
		let mut modules = body.modules.iter();
		let (local, _) = modules.find(|(_, id)| self.globals.name_of(*id) == Some(name))?;
		Some(*local)
	}

	pub fn module_local(&mut self, body: &mut Body<'tree>, name: Name) -> Option<LocalId> {
		let mut init = self.initializer(name)?;
		if let Some(&(local, _)) = body.modules.iter().find(|(_, id)| *id == init.id) {
			return Some(local);
		}
		let local = body.temporary(name.span(), init.ty)?;
		let kind = self.globals.values[&name].kind;
		// Entry sees each freshly initialized value. A function can run
		// after any number of writes, so only immutable facts carry over.
		if body.return_rule != ReturnRule::TopLevel && kind != LocalKind::Let {
			init.interval = None;
		}
		body.locals[local.0 as usize].kind = if !self.modules.can_write(name) {
			LocalKind::ReadOnlyModule(name)
		} else {
			kind
		};
		self.connect(body, local, init);
		self.connect_reference(body, local, name)?;
		Some(local)
	}

	pub fn refuse_module_write<T>(&mut self, name: Name, span: SourceSpan) -> Option<T> {
		debug_assert!(!self.modules.can_write(name));
		self.error(
			codes::PRIVATE_WRITE,
			"Only the declaring file can change a namespace member",
			span,
		);
		None
	}

	fn connect(&self, body: &mut Body<'tree>, local: LocalId, init: Initializer) {
		body.modules.push((local, init.id));
		if let Some(range) = self.fact_range(init.ty) {
			let union = matches!(init.ty, Type::Union(_));
			let start = if union {
				range
			} else {
				init.interval.unwrap_or(range)
			};
			body.facts.declare(local, range, Side::within(start), union);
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
			if kind == fa_parser::nodes::DeclarationKind::Use {
				return self.reference_initializers(body, bindings.statements, names);
			}
			self.pattern_initializers(body, bindings, names, self.span(value))
		} else if let View::Use {
			name,
			source,
			type_expression,
			mutable,
		} = syntax::view(self.tree, index)
		{
			let mut body = Body::new(ReturnRule::Initializer);
			let (binding, _) =
				self.reference_declaration(&mut body, name, type_expression, source, mutable)?;
			self.check_initializer_errors(&body, source)?;
			self.reference_initializers(body, vec![binding], names)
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
		let interval = result.interval;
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
						is_temporary: false,
						projection: None,
						dependent: None,
						writes_through: false,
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
	if let Some(returned) = &body.returned
		&& let ExpressionKind::Local(root) = returned.owner.kind
	{
		used.insert(root);
	}
	for &(alias, _) in &body.modules {
		if used.contains(&alias)
			&& let Some(root) = body.locals[alias.0 as usize].item_of
		{
			used.insert(root);
		}
	}
	// A dependent parameter resolves its selection at entry even if the
	// implementation only reads the selected value.
	let owners: HashSet<_> = body
		.locals
		.iter()
		.filter_map(|local| match local.dependent.as_deref()?.owner {
			crate::checked::Owner::Module(id) => Some(id),
			_ => None,
		})
		.collect();
	body.modules
		.retain(|(local, id)| used.contains(local) || owners.contains(id));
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
