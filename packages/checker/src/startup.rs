//! Every value of a file lives in module storage. A statement of the entry
//! starts its own value where it stands. The other ones, and those that
//! something needs earlier, have an initializer, an ordinary checked function.

use std::collections::BTreeMap;
use std::rc::Rc;

use fa_parser::{Name, SourceSpan};
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use crate::access::Code;
use crate::check::{Checker, checked_body};
use crate::checked::{ExpressionKind, FunctionId, LocalId, Module, ModuleId, Selection, Type};
use crate::codes;
use crate::compile_time::Constant;
use crate::facts::Side;
use crate::identity::identity;
use crate::intervals::Interval;
use crate::observers::{Derivation, Derived};
use crate::references::ModuleReference;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax::{self, View};
use crate::values::{Value, Wants};

mod order;
mod patterns;
mod references;

#[derive(Default)]
pub struct Globals {
	values: HashMap<Name, Declaration>,
	references: HashMap<Name, ModuleReference>,
	names: Vec<Name>,
	modules: Vec<Stored>,
	/// Values of the entry that something needs before their statement. Each
	/// check of the program can find more of them for the next one.
	pub(crate) early: HashSet<Name>,
	/// Every name of a pattern shares one initializer for the source and defaults.
	pub(super) patterns: HashMap<usize, Vec<Name>>,
	/// Empty patterns have no name that could demand their initializer.
	pub(super) empty_patterns: BTreeMap<usize, usize>,
	/// The `watch` blocks of the modules, by scope and place in the source.
	pub(crate) watched: Vec<(usize, usize)>,
	/// Their subscriptions. Each block starts with the first value that it reads.
	blocks: Vec<ModuleId>,
	reading: Vec<(Name, Option<usize>)>,
}

struct Stored {
	name: Name,
	module: Module,
	/// What a stored function runs.
	code: Code,
	/// What a `derived` value reads.
	derivation: Option<Rc<Derivation>>,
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
	/// A later call could invalidate this reference: functions cannot read it.
	Risky(&'static str),
	Reading,
	Failed,
	Ready(Initializer),
}

#[derive(Clone, Copy)]
pub(crate) struct Initializer {
	id: ModuleId,
	ty: Type,
	interval: Option<Interval>,
}

impl Globals {
	pub(crate) fn name_of(&self, id: ModuleId) -> Name {
		self.modules[id.0 as usize].name
	}

	pub(crate) fn code(&self, id: ModuleId) -> &Code {
		&self.modules[id.0 as usize].code
	}

	pub(crate) fn derivation(&self, id: ModuleId) -> Option<&Rc<Derivation>> {
		self.modules[id.0 as usize].derivation.as_ref()
	}

	fn derive(&mut self, id: ModuleId, derivation: Rc<Derivation>) {
		let stored = &mut self.modules[id.0 as usize];
		stored.module.value_type = derivation.place;
		stored.derivation = Some(derivation);
	}

	/// The source of a pattern has no declaration of its own: nothing changes it.
	pub(crate) fn kind(&self, id: ModuleId) -> LocalKind {
		let declaration = self.values.get(&self.name_of(id));
		declaration.map_or(LocalKind::Let, |declaration| declaration.kind)
	}

	pub(crate) fn module(&self, id: ModuleId) -> &Module {
		&self.modules[id.0 as usize].module
	}

	pub(crate) fn storage(&self) -> Vec<Module> {
		self.modules.iter().map(|stored| stored.module).collect()
	}

	pub fn register(&mut self, name: Name, index: usize, kind: LocalKind, required: bool) {
		self.names.push(name);
		self.values.insert(
			name,
			Declaration {
				index,
				kind,
				required: required || self.early.contains(&name),
				state: State::Pending,
			},
		);
	}
}

impl<'tree> Checker<'tree> {
	fn store(
		&mut self,
		name: Name,
		(value_type, selection): (Type, Option<Selection>),
		initializer: Option<FunctionId>,
		code: Code,
	) -> ModuleId {
		let function = initializer.map(|id| self.functions[id.0 as usize].identity);
		let module = Module {
			// The source of a pattern has the name of its first part.
			identity: identity((self.name_identity(name), function)),
			start: name.start as usize,
			value_type,
			initializer,
			selection,
			is_constant: false,
		};
		self.globals.modules.push(Stored {
			name,
			module,
			code,
			derivation: None,
		});
		ModuleId(self.globals.modules.len() as u32 - 1)
	}

	/// A value of the modules that no code names, empty at first. It stands beside the declaration
	/// that it serves.
	pub(crate) fn hidden_value(&mut self, beside: Name, kind: LocalKind, ty: Type) -> Option<Name> {
		let name = Name::new(beside.start as usize, beside.start as usize);
		let identity = identity((self.name_identity(beside), "hidden"));
		self.globals.register(name, 0, kind, false);
		let mut body = Body::new(ReturnRule::Initializer);
		let empty = match ty {
			Type::Object(_) => self.empty_object(&mut body, ty, beside.span())?,
			_ => Value::new(ExpressionKind::Array(Vec::new()), ty, beside.span()),
		};
		let checked = checked_body(body, empty.into_block().block)?;
		let init = self.producing(identity, |checker| {
			checker.once(None, |checker| {
				let id = checker.generated_function("init", beside.span(), 0, ty, checked);
				checker.initialized(name, id, ty, None)
			})
		});
		self.set_states(&[name], State::Ready(init));
		Some(name)
	}

	fn initialized(
		&mut self,
		name: Name,
		id: FunctionId,
		ty: Type,
		interval: Option<Interval>,
	) -> Initializer {
		let id = self.store(name, (ty, None), Some(id), Code::direct(id));
		Initializer { id, ty, interval }
	}

	/// The storage of a constant that has no name.
	pub(crate) fn shared_value(
		&mut self,
		value: Value,
		constant: &Constant,
	) -> Option<Initializer> {
		let (ty, span) = (constant.ty, value.span());
		// What is known of the member doesn't describe the union.
		let interval = value.interval.filter(|_| value.value_type() == ty);
		let checked = checked_body(Body::new(ReturnRule::Initializer), value.into_block().block)?;
		let place = Name::new(span.start, span.start);
		Some(self.producing(constant.identity(&self.types), |checker| {
			checker.once(None, |checker| {
				let id = checker.generated_function("constant", span, 0, ty, checked);
				let init = checker.initialized(place, id, ty, interval);
				checker.globals.modules[init.id.0 as usize]
					.module
					.is_constant = true;
				init
			})
		}))
	}

	/// The local of a body that reads a value without a name.
	pub(crate) fn initialized_local(
		&self,
		body: &mut Body<'tree>,
		init: Initializer,
		span: SourceSpan,
	) -> Option<LocalId> {
		if let Some(&(local, _)) = body.modules.iter().find(|(_, id)| *id == init.id) {
			if body.facts.read(local).is_none() {
				self.know_module(body, local, init);
			}
			return Some(local);
		}
		let local = body.temporary(span, init.ty)?;
		body.locals[local.0 as usize].kind = LocalKind::Let;
		self.connect(body, local, init);
		Some(local)
	}

	/// The local of a body that reads a value of the modules, which can have no name.
	pub(crate) fn module_at(&mut self, body: &mut Body<'tree>, id: ModuleId) -> Option<LocalId> {
		let name = self.globals.name_of(id);
		if self.globals.values.contains_key(&name) {
			return self.module_local(body, name);
		}
		let init = Initializer {
			id,
			ty: self.globals.module(id).value_type,
			interval: None,
		};
		self.initialized_local(body, init, name.span())
	}

	pub fn global_named(&self, body: &Body, text: &str) -> Option<Name> {
		let name = self.modules.lookup(text)?;
		let value = self.globals.values.get(&name)?;
		// A standalone statement can see itself only through an earlier binding.
		if body.return_rule == ReturnRule::TopLevel && matches!(value.state, State::Reading) {
			return None;
		}
		Some(name)
	}

	/// Whether the name declares a value that the modules store.
	pub(crate) fn is_stored(&self, name: Name) -> bool {
		self.globals.values.contains_key(&name)
	}

	pub(crate) fn stored_kind(&self, name: Name) -> Option<LocalKind> {
		Some(self.globals.values.get(&name)?.kind)
	}

	/// The type of a stored value, without its initializer when the declaration says it.
	pub(crate) fn stored_type(&mut self, name: Name) -> Option<Type> {
		let index = self.globals.values.get(&name)?.index;
		if let View::Declaration {
			type_expression: Some(written),
			..
		} = syntax::view(self.tree, index)
		{
			return self.in_declaration(name, |checker| checker.written_type(written, false));
		}
		Some(self.initializer(name)?.ty)
	}

	pub(crate) fn reactive_named(&self, body: &Body, text: &str) -> Option<Name> {
		let name = self.global_named(body, text)?;
		let is_reactive = self.globals.values[&name].kind.is_reactive();
		is_reactive.then_some(name)
	}

	/// Check the values that are ready before the entry starts.
	pub fn check_initializers(&mut self) {
		for (index, scope) in self.globals.empty_patterns.clone() {
			self.in_scope(scope, |checker| checker.read_initializers(index, &[]));
		}
		for name in self.globals.names.clone() {
			if self.globals.values[&name].required {
				self.initializer(name);
			}
		}
		for (scope, index) in self.globals.watched.clone() {
			let block = identity((self.modules.scope_identity(scope), "watch"));
			self.nested(self.span(index), 1, |checker| {
				checker.in_scope(scope, |checker| {
					checker.producing(block, |checker| {
						checker.once(None, |checker| checker.watched_block(index))
					})
				})
			});
		}
	}

	/// A statement of the entry gives its value to the storage that functions
	/// read, unless an initializer already did.
	pub(crate) fn module_statement(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		run: impl FnOnce(&mut Self, &mut Body<'tree>) -> bool,
	) -> bool {
		if self.bind_module(body, index) {
			return true;
		}
		let names = match syntax::view(self.tree, index) {
			View::Declaration { name, .. } | View::Use { name, .. } => vec![name],
			_ => self
				.globals
				.patterns
				.get(&index)
				.cloned()
				.unwrap_or_default(),
		};
		self.set_states(&names, State::Reading);
		let reading = self.globals.reading.len();
		self.globals
			.reading
			.extend(names.first().map(|&name| (name, None)));
		let is_valid = run(self, body);
		self.globals.reading.truncate(reading);
		for name in names {
			let state = self.start_in_place(body, name);
			self.set_states(&[name], state);
		}
		is_valid
	}

	fn set_states(&mut self, names: &[Name], state: State) {
		for name in names {
			if let Some(value) = self.globals.values.get_mut(name) {
				value.state = state;
			}
		}
	}

	fn start_in_place(&mut self, body: &mut Body<'tree>, name: Name) -> State {
		let declared = body
			.lookup(self.text(name))
			.filter(|&local| body.locals[local.0 as usize].name_span == name.span());
		let Some((local, ty)) =
			declared.and_then(|local| Some((local, body.local(local)?.value_type?)))
		else {
			return State::Failed;
		};
		if let Some(code) = body.facts.references.module_risk(body, local) {
			return State::Risky(code);
		}
		let selection = if body.facts.references.contains(local) {
			let Some(selection) = self.share_reference(body, local, name) else {
				return State::Failed;
			};
			Some(selection)
		} else {
			None
		};
		let interval = body.facts.read(local).map(|side| side.interval);
		let id = self.store(name, (ty, selection), None, Code::named(body, local));
		if let Some(derivation) = body.derived.get(&local) {
			self.globals.derive(id, derivation.clone());
		}
		body.modules.push((local, id));
		State::Ready(Initializer { id, ty, interval })
	}

	/// A declaration already checked as an initializer is available at entry.
	fn bind_module(&mut self, body: &mut Body<'tree>, index: usize) -> bool {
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
			State::Pending | State::Reading => return false,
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
		let read = |is_named: &dyn Fn(ModuleId) -> bool| {
			let mut modules = body.modules.iter();
			modules
				.find(|(_, id)| is_named(*id))
				.map(|(local, _)| *local)
		};
		if let Some(init) = self.storage_named(text) {
			return read(&|id| id == init.id);
		}
		let name = self.global_named(body, text)?;
		read(&|id| self.globals.name_of(id) == name)
	}

	pub fn module_local(&mut self, body: &mut Body<'tree>, name: Name) -> Option<LocalId> {
		let mut init = self.initializer(name)?;
		let kind = self.globals.values[&name].kind;
		if let Some(&(local, _)) = body.modules.iter().find(|(_, id)| *id == init.id) {
			// A join forgets the facts of a value first read on one way.
			if body.facts.read(local).is_none() {
				init.interval = init.interval.filter(|_| kind == LocalKind::Let);
				self.know_module(body, local, init);
			}
			return Some(local);
		}
		let local = body.temporary(name.span(), init.ty)?;
		// Entry sees each freshly initialized value. A function can run
		// after any number of writes, so only immutable facts carry over.
		if (body.return_rule != ReturnRule::TopLevel || body.waits) && kind != LocalKind::Let {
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
		if self.types.holds_function(init.ty) {
			let code = self.globals.code(init.id).clone();
			body.access.knows(local, code);
		}
		if let Some(derivation) = self.globals.derivation(init.id) {
			body.derived.insert(local, derivation.clone());
		}
		self.know_module(body, local, init);
	}

	fn know_module(&self, body: &mut Body, local: LocalId, init: Initializer) {
		if let Some(range) = self.fact_range(init.ty) {
			let union = matches!(init.ty, Type::Union(_));
			let start = init.interval.filter(|_| !union).unwrap_or(range);
			let name = self.globals.name_of(init.id);
			let declared = self.globals.values.get(&name);
			let is_constant = declared.is_some_and(|value| value.kind == LocalKind::Let);
			let range = if is_constant { start } else { range };
			body.facts.declare(local, range, Side::within(start), union);
		}
	}

	fn initializer(&mut self, name: Name) -> Option<Initializer> {
		let value = self.globals.values.get(&name)?;
		let index = value.index;
		match value.state {
			State::Ready(init) => return Some(init),
			State::Failed | State::Risky(_) => return None,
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
				checker.producing(checker.name_identity(names[0]), |checker| {
					checker.once(None, |checker| checker.read_initializers(index, &names))
				})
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
		let is_derived = self.globals.values[&name].kind == LocalKind::Derived;
		let code = match is_derived {
			true => codes::DERIVED_CYCLE,
			false => codes::INITIALIZER_CYCLE,
		};
		if self
			.diagnostics
			.iter()
			.any(|d| d.code == Some(code) && d.span == name.span())
		{
			return;
		}
		let text = self.text(name);
		let message = match is_derived {
			true => format!("The `derived` value `{text}` depends on itself"),
			false => format!(
				"The initializer of `{text}` depends on itself. Move a read after initialization"
			),
		};
		self.error(code, message, name.span());
	}

	fn check_initializer(&mut self, index: usize) -> Option<Initializer> {
		let View::Declaration {
			kind,
			name,
			type_expression,
			value,
		} = syntax::view(self.tree, index)
		else {
			return None;
		};
		if kind == LocalKind::Derived {
			let mut body = Body::new(ReturnRule::Initializer);
			let Derived { ty, derivation, .. } = self.derived_value(&mut body, index)?;
			let init = self.initialized(name, derivation.compute, ty, None);
			self.globals.derive(init.id, Rc::new(derivation));
			return Some(init);
		}
		let Some(value) = value else {
			self.error(
				codes::NO_INITIALIZER,
				"A module value needs an initializer",
				name.span(),
			);
			return None;
		};
		if self.declares_lambda(name, value) {
			return None;
		}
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
		Some(self.initialized(name, id, ty, interval))
	}

	fn watched_block(&mut self, index: usize) -> Option<()> {
		let name = syntax::watch(self.tree, index);
		let mut body = Body::new(ReturnRule::Initializer);
		let block = self.watch(&mut body, index, self.span(index), false)?;
		let ty = block.value_type();
		let checked = checked_body(body, block.into_block().block)?;
		let id = self.generated_function("watch", name.span(), 0, ty, checked);
		let init = self.initialized(name, id, ty, None);
		self.globals.blocks.push(init.id);
		Some(())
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
}
