//! The state of the body being checked: its locals, its scopes, the facts at the point
//! reached, what its `return` expects and the loops around the code.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use fa_parser::{Name, SourceSpan};

use crate::access::{AccessState, Write};
use crate::checked::{Expression, FieldPath, LocalId, ModuleId, ObjectId, Type};
use crate::contracts::Contract;
use crate::facts::{Condition, Facts, LoopFacts, Origin, Side};
use crate::field_facts::Observation;
use crate::functions::LocalFunction;
use crate::generics::Slot;
use crate::intervals::Interval;
use crate::iteration::{Iteration, place_root};
use crate::list_items::List;
use crate::literal_parts::LiteralParts;
use crate::membership::LiteralTest;
use crate::object_unions::Discriminant;
use crate::observers::Derivation;
use crate::references::Change;
use crate::tables::MapTest;
use crate::values::{Value, Wants, Way};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalKind {
	Parameter,
	Let,
	Binding,
	Mutable,
	/// A `mutable` value that observers follow.
	State,
	/// Computed again after a change of what it reads.
	Derived,
	/// A derived value that the code can change: a mutable property.
	Property,
	/// The binding needs either access from the declaring file or a mutation effect.
	ReadOnlyModule(Name),
}

impl LocalKind {
	pub(crate) fn is_mutable(self) -> bool {
		matches!(self, Self::Mutable | Self::State | Self::Property)
	}

	/// Whether something else computes the value.
	pub(crate) fn is_derived(self) -> bool {
		matches!(self, Self::Derived | Self::Property)
	}

	pub(crate) fn is_reactive(self) -> bool {
		matches!(self, Self::State | Self::Derived | Self::Property)
	}
}

#[derive(Clone)]
pub struct LocalState<'tree> {
	/// A spread parameter can introduce a field name absent from this source.
	pub name: Cow<'tree, str>,
	pub name_span: SourceSpan,
	pub kind: LocalKind,
	/// `None` when the value has an error: its uses then report nothing more.
	pub value_type: Option<Type>,
	/// Only immutable bindings initialized with a floating-point literal.
	pub literal_float: Option<f64>,
	/// Exact contents of a string initialized from a literal or its immutable alias.
	pub literal_string: Option<Box<str>>,
	pub is_read: bool,
	pub item_of: Option<LocalId>,
	/// The immutable owner captured when reading a literal field.
	pub discriminant: Option<Box<Discriminant>>,
	/// A value of the outermost scope of the top level is a module value, which is never
	/// reported as unused.
	pub is_module_value: bool,
	/// An anonymous declaration kept by a `provide` statement.
	pub is_provider: bool,
	/// A temporary that holds a value of the program, which does not see its changes.
	pub is_reading: bool,
	pub capture_from: Option<LocalId>,
	/// The capture holds the value that its source had when the function was made.
	pub is_snapshot: bool,
	/// It is the snapshot of a function, or the capture of one.
	pub holds_snapshot: bool,
	/// The capture names a place that the caller of an enclosing function gave.
	pub is_given: bool,
	/// Observers inside a function read this place, whose value has no places.
	pub is_followed: bool,
	/// A local function used only as a callee can read its captures at each call.
	pub direct_function: bool,
	pub local_function: Option<Box<LocalFunction>>,
	/// A component declares it, so it lasts as long as each element that names it.
	pub in_component: bool,
	/// The number of an instance on a display. Code can outlast the one around it, so each function
	/// has its own copy.
	pub is_instance: bool,
	/// It names a place, which ends with its owner.
	pub is_borrowed: bool,
	/// The field of a worker that gave the value: see [`Checker::worker_field`].
	///
	/// [`Checker::worker_field`]: crate::check::Checker::worker_field
	pub from_field: Option<u64>,
}

impl<'tree> LocalState<'tree> {
	/// Only a name written on a formal parameter can label an argument.
	pub fn parameter_name(&self) -> &'tree str {
		match self.name {
			Cow::Borrowed(name) => name,
			Cow::Owned(_) => "",
		}
	}
}

/// What a `return` of the body expects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReturnRule {
	/// The top level, which has no `return`.
	TopLevel,
	/// A module initializer can refer to other declarations in any order.
	Initializer,
	/// A field default has no enclosing function.
	FieldDefault,
	/// An exact generic argument, including all its fields and elements.
	Constant,
	/// A function with a written result type or a predicate with its fixed Boolean result.
	Written(Type),
	/// A function whose result type is not written: `return` has no value.
	NotWritten,
	/// A `watch` or a `mount` block, which gives its cleanup function or `none`: `return` has no
	/// value.
	Watch,
	/// The expression of a `derived` value has no enclosing function.
	Derived,
	/// The expression of a property has none either.
	Property,
	/// The statements of a component, which declare an instance.
	Component,
}

impl ReturnRule {
	/// The body runs again after a change of what it reads.
	pub(crate) fn observes(self) -> bool {
		matches!(self, Self::Watch | Self::Derived | Self::Property)
	}
}

/// What a `break` of the innermost loop does with a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakValue {
	/// A `for` or a `while`, which may run zero times, has no value.
	Refused,
	/// The `for` of a list literal can't be left before its end.
	Unavailable,
	/// An `@for` runs nothing: only its body is there.
	Unrolled,
	/// The other rounds of a `for parallel` run at the same time.
	Parallel,
	/// A `loop` used as a statement drops it.
	Dropped,
	/// A `loop` used as a value gives it, where `Wants` says.
	Given(Wants),
}

/// The ways out of the innermost loop body: its facts, and the join of the values of its
/// `break`s so far.
#[derive(Clone)]
pub struct Jumps {
	pub breaks: Option<Facts>,
	pub continues: Option<Facts>,
	pub break_value: BreakValue,
	pub value: Option<Way>,
	/// The final rehearsal already established the result of the loop.
	pub destination: Option<Type>,
}

impl Jumps {
	pub fn new(break_value: BreakValue, destination: Option<Type>) -> Self {
		Jumps {
			breaks: None,
			continues: None,
			break_value,
			destination,
			value: None,
		}
	}
}

/// Both walks repeat code. Only a loop will be checked again at the same depth and
/// with the same caller.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Rehearsal {
	Loop,
	Default,
}

/// A place of the code: its node or its start, and the turns of the `@for` around it.
pub(crate) type Site = (u64, usize);

/// All the loops in one outermost loop share a pass. A function called for its
/// inferred result has its own passes.
#[derive(Default)]
pub struct LoopPass {
	/// Indexed by the loop body.
	pub found: HashMap<Site, LoopFacts>,
	/// Record alternatives need a tag only if another break introduces a second shape.
	pub results: HashMap<Site, Type>,
	/// The specialization table of each generic callback that a pass met.
	pub callbacks: HashMap<(fa_parser::Name, Site), ObjectId>,
	/// What the `watch` blocks whose subscription can outlive a round change at each wait.
	pub watched: Vec<Write>,
	/// Whether the pass changed what the next one reads: loop facts changed or a result was inferred.
	pub changed: bool,
	pub rehearsing: Option<Rehearsal>,
}

impl LoopPass {
	/// Whether an outermost loop is being walked: it has its facts from its start.
	pub fn is_walking(&self) -> bool {
		!self.found.is_empty()
	}

	/// Whether a later pass checks the same code again.
	pub fn is_rehearsal(&self) -> bool {
		self.rehearsing == Some(Rehearsal::Loop)
	}
}

/// How an integer operation is computed in the current expression.
#[derive(Clone, Copy)]
pub enum OffsetRule {
	/// Code: the operation runs, with a check when the facts cannot exclude an overflow.
	Checked,
	/// A clause, which is never run: an offset is a number, exact even outside its type.
	Exact,
	/// A predicate: the operation runs and its callers read the condition as written, so the
	/// facts must exclude an overflow.
	MustFit,
}

#[derive(Clone, Default)]
struct LexicalScope<'tree> {
	providers: Vec<(Type, LocalId)>,
	locals: Vec<LocalId>,
	/// Type declarations and file aliases occupy a name without owning a local.
	declarations: Vec<&'tree str>,
	/// What the `watch` blocks that live as long as the scope can change at each wait.
	watched: Vec<Write>,
}

#[derive(Clone)]
pub struct Body<'tree> {
	/// A component receives the function: it names the places of the component around it, and
	/// copies the other values.
	pub is_lent: bool,
	/// An async context: the code can use `await`.
	pub is_async: bool,
	/// The code uses it.
	pub waits: bool,
	/// The code is a round of a `for parallel`.
	pub in_rounds: bool,
	/// An `@if` or an `@for` of the body left code out.
	pub(crate) drops_code: bool,
	/// The open scopes of an `@for` of a file: what they declare belongs to the file.
	pub(crate) unrolled: usize,
	/// The call that `start` gives to a task.
	pub started: Option<Box<Started>>,
	pub(crate) access: Box<AccessState>,
	pub locals: Vec<LocalState<'tree>>,
	/// The body reads a shared value through one local for the duration of a call.
	pub modules: Vec<(LocalId, ModuleId)>,
	/// The body around this one, while the code of a function inside it is checked.
	pub outer: Option<Box<Body<'tree>>>,
	/// The hidden locals that hold the instances of local functions.
	pub instances: HashMap<Slot, LocalId>,
	scopes: Vec<LexicalScope<'tree>>,
	/// Number of defaults expanded inside one omitted field, including nested literals.
	pub expanded_defaults: usize,
	/// While checking a parameter default, its own parameter and those after it.
	pub pending_parameters: &'tree [usize],
	/// A pattern default can read only parameters bound before it.
	pub hidden_parameters: std::ops::Range<usize>,
	/// What is known of the integer and Boolean locals at the point reached.
	pub facts: Facts,
	pub observations: Vec<Observation>,
	/// A non-escaping local function reads these captures at each call. Whether its observers
	/// follow the place of each one.
	pub borrowed_captures: HashMap<LocalId, BTreeMap<LocalId, bool>>,
	/// The closures that each use builds again: of the local functions, and of the lent arguments.
	pub closures: HashMap<LocalId, Expression>,
	/// The local functions that a task runs, with the variables that they capture.
	pub started_functions: Vec<(LocalId, SourceSpan)>,
	/// What each `derived` value of the body reads.
	pub(crate) derived: BTreeMap<LocalId, Rc<Derivation>>,
	/// The functions that write the mutable properties.
	pub(crate) setters: HashMap<LocalId, LocalId>,
	/// The mutable properties that the code in progress has changed.
	pub(crate) changed_properties: Vec<LocalId>,
	/// The code in progress took a task out of its place, and this task can display components.
	pub(crate) ends_task: bool,
	/// The fields of workers that the code changes.
	pub(crate) renewed: BTreeSet<u64>,
	/// The one whose place receives its value.
	pub(crate) set_property: Option<LocalId>,
	/// The functions captured by each local function.
	pub captured_functions: HashMap<LocalId, Vec<LocalId>>,
	pub literal_parts: LiteralParts,
	/// Tests follow the observed value through the temporary of a match.
	pub literal_tests: Vec<LiteralTest>,
	pub map_tests: Vec<MapTest>,
	pub integer_payloads: HashMap<(Origin, Interval), Side>,
	pub offsets: OffsetRule,
	pub return_rule: ReturnRule,
	/// The jumps of the innermost loop body.
	pub jumps: Option<Jumps>,
	/// What the list literal being checked knows of its items.
	pub(crate) list: Option<Box<List>>,
	/// Array places whose structure must stay fixed until their loops end.
	pub iterations: Vec<Iteration>,
	/// Writes while evaluating a destination, its indices and the following operands.
	pub selections: Option<Vec<(LocalId, FieldPath, Change)>>,
	/// What the call being checked changes, while the program has subscriptions.
	pub(crate) called: Option<Vec<Write>>,
	/// The final field being assigned. Earlier steps through the place are reads.
	pub assigned_field: Option<SourceSpan>,
	/// The first `return` without a value, for a function whose result is inferred.
	pub bare_return: Option<SourceSpan>,
	/// The errors that may leave the body: those written after `throws`, `Never` for a block
	/// without `throws`, and any for the top level and a function whose errors are inferred.
	pub declared_errors: Option<Type>,
	/// The errors that leave the body so far.
	pub errors: Type,
	/// A `return` gave a task that other code may have cancelled.
	pub returns_received: bool,
	/// The values of blocks and of `break`s whose tasks were fresh there.
	pub fresh_values: HashSet<(usize, usize)>,
	/// What covers a failure at the point reached.
	pub cover: Option<Cover>,
	/// A nested body proves its own guarantees, including those from an expected type.
	pub lambda: Option<Box<(usize, Contract)>>,
}

/// What the task of a started call does later, and its caller does not.
#[derive(Clone)]
pub struct Started {
	/// The written call. Its arguments are inside, so none has the same span.
	pub span: SourceSpan,
	pub errors: Type,
	/// The places that the task changes.
	pub writes: Vec<(LocalId, FieldPath)>,
	/// The call never completes.
	pub is_endless: bool,
	/// A worker runs the call.
	pub is_action: bool,
}

/// What covers a failing call or a `throw`.
#[derive(Clone)]
pub enum Cover {
	/// The errors covered so far leave the body.
	Try(Type),
	/// The handler receives these errors and the facts at the points of failure.
	Catch {
		errors: Type,
		failures: Box<Option<Facts>>,
	},
}

impl<'tree> Body<'tree> {
	pub fn new(return_rule: ReturnRule) -> Self {
		Body {
			is_lent: false,
			is_async: false,
			waits: false,
			in_rounds: false,
			drops_code: false,
			unrolled: 0,
			started: None,
			access: Box::default(),
			locals: Vec::new(),
			modules: Vec::new(),
			outer: None,
			instances: HashMap::default(),
			scopes: vec![LexicalScope::default()],
			expanded_defaults: 0,
			pending_parameters: &[],
			hidden_parameters: 0..0,
			facts: Facts::new(),
			observations: Vec::new(),
			borrowed_captures: HashMap::default(),
			closures: HashMap::default(),
			started_functions: Vec::new(),
			derived: BTreeMap::new(),
			setters: HashMap::default(),
			changed_properties: Vec::new(),
			ends_task: false,
			renewed: BTreeSet::new(),
			set_property: None,
			captured_functions: HashMap::default(),
			literal_parts: LiteralParts::default(),
			literal_tests: Vec::new(),
			map_tests: Vec::new(),
			integer_payloads: HashMap::default(),
			offsets: OffsetRule::Checked,
			return_rule,
			jumps: None,
			list: None,
			iterations: Vec::new(),
			selections: None,
			called: None,
			assigned_field: None,
			bare_return: None,
			declared_errors: None,
			errors: Type::Never,
			returns_received: false,
			fresh_values: HashSet::default(),
			cover: None,
			lambda: None,
		}
	}

	/// The task that runs the call written here, if `start` gives it to one.
	pub fn starting(&mut self, call: SourceSpan) -> Option<&mut Started> {
		self.started.as_deref_mut().filter(|task| task.span == call)
	}

	/// Nothing after a call of type `Never` runs, except in the caller of a task.
	pub fn stops_at(&mut self, result: Type, call: SourceSpan) {
		if result != Type::Never {
			return;
		}
		match self.starting(call) {
			Some(task) => task.is_endless = true,
			None => self.facts.never_reached(),
		}
	}

	/// How many bodies are around this one.
	pub fn depth(&self) -> usize {
		self.outer.as_ref().map_or(0, |outer| outer.depth() + 1)
	}

	/// A default sees none of the surrounding names. Its locals belong to this body,
	/// but their unused warnings were already checked at the field.
	pub fn expanding_default<T>(&mut self, check: impl FnOnce(&mut Self) -> T) -> T {
		let scopes = std::mem::replace(&mut self.scopes, vec![LexicalScope::default()]);
		let start = self.locals.len();
		let outermost = self.expanded_defaults == 0;
		self.expanded_defaults += 1;
		let result = check(self);
		if outermost {
			self.expanded_defaults = 0;
		}
		self.scopes = scopes;
		for local in &mut self.locals[start..] {
			local.is_read = true;
		}
		result
	}

	/// The outer names are behind the parameters, including for shadowing.
	pub fn enclose(&mut self) {
		self.scopes.rotate_right(1);
	}

	pub(crate) fn provide(&mut self, ty: Type, local: LocalId) {
		self.locals[local.0 as usize].is_provider = true;
		self.scopes
			.last_mut()
			.expect("a block")
			.providers
			.push((ty, local));
	}

	pub(crate) fn providers(&self) -> impl Iterator<Item = (Type, LocalId)> + '_ {
		self.scopes
			.iter()
			.rev()
			.flat_map(|s| s.providers.iter().rev().copied())
	}

	pub fn open_scope(&mut self) {
		self.scopes.push(LexicalScope::default());
	}

	pub fn close_scope(&mut self) {
		self.scopes.pop();
	}

	/// The writes of a `watch` block that ends with the innermost scope, or with the body when
	/// other code can hold its subscription.
	pub(crate) fn watch_writes(&mut self, writes: &[Write], is_held: bool) {
		let scope = match is_held {
			true => self.scopes.first_mut(),
			false => self.scopes.last_mut(),
		};
		Write::include_repeated(&mut scope.expect("a block").watched, writes);
	}

	pub(crate) fn watched(&self) -> impl Iterator<Item = &Write> {
		self.scopes.iter().flat_map(|scope| &scope.watched)
	}

	/// The scope of the values that every function of the program can read.
	pub(crate) fn is_top_level(&self) -> bool {
		self.return_rule == ReturnRule::TopLevel && self.scopes.len() == 1
	}

	/// Whether what this scope declares lasts as long as the program.
	pub(crate) fn lasts(&self) -> bool {
		let is_kept = [ReturnRule::TopLevel, ReturnRule::Initializer].contains(&self.return_rule);
		is_kept && self.scopes.len() == 1 + self.unrolled
	}

	/// Whether this is the body of a declaration that other code calls, and not a closure.
	pub(crate) fn is_declared_function(&self) -> bool {
		self.lambda.is_none()
			&& matches!(
				self.return_rule,
				ReturnRule::Written(_) | ReturnRule::NotWritten
			)
	}

	/// Declares a local in the innermost scope, or gives the local of the same name that this
	/// scope already has: unnamed locals never clash. An integer or a `Boolean` parameter holds
	/// any value of its type.
	pub fn declare(
		&mut self,
		name: impl Into<Cow<'tree, str>>,
		name_span: SourceSpan,
		kind: LocalKind,
		value_type: Option<Type>,
	) -> Result<LocalId, LocalId> {
		let name = name.into();
		if !name.is_empty()
			&& let Some(existing) = self.in_innermost_scope(&name)
		{
			return Err(existing);
		}
		// Looking up a module alias can import its owner before the
		// owner's declaration. Give that slot its source name here.
		if !name.is_empty()
			&& self.is_top_level()
			&& let Some(&(local, _)) = self.modules.iter().find(|&&(local, _)| {
				let slot = &self.locals[local.0 as usize];
				slot.name.is_empty() && slot.name_span == name_span
			}) {
			let slot = &mut self.locals[local.0 as usize];
			slot.name = name;
			slot.kind = kind;
			slot.value_type = value_type;
			slot.is_module_value = true;
			let scope = self.scopes.last_mut().expect("module scope");
			if !scope.locals.contains(&local) {
				scope.locals.push(local);
			}
			return Ok(local);
		}
		let local = LocalId(self.locals.len() as u32);
		self.locals.push(LocalState {
			name,
			name_span,
			kind,
			value_type,
			literal_float: None,
			literal_string: None,
			is_read: false,
			item_of: None,
			discriminant: None,
			capture_from: None,
			is_snapshot: false,
			holds_snapshot: false,
			is_given: false,
			is_followed: false,
			direct_function: kind == LocalKind::Parameter
				&& matches!(value_type, Some(Type::Function(_))),
			local_function: None,
			is_provider: false,
			is_reading: false,
			is_module_value: self.is_top_level(),
			in_component: self.declares_for_component(),
			is_instance: false,
			is_borrowed: false,
			from_field: None,
		});
		if let Some(scope) = self.scopes.last_mut() {
			scope.locals.push(local);
		}
		if kind == LocalKind::Parameter
			&& let Some(range) = value_type.and_then(Interval::tracked)
		{
			self.facts.declare(
				local,
				range,
				Side::within(range),
				matches!(value_type, Some(Type::Union(_))),
			);
		}
		Ok(local)
	}

	/// An immutable local that no name in the source can reach.
	pub fn temporary(&mut self, span: SourceSpan, value_type: Type) -> Option<LocalId> {
		let local = self
			.declare("", span, LocalKind::Let, Some(value_type))
			.ok()?;
		self.mark_read(local);
		Some(local)
	}

	/// The collection of a search, which reads it where it is.
	pub(crate) fn searched(&mut self, collection: &Value) -> Option<LocalId> {
		let local = self.temporary(collection.span(), collection.value_type())?;
		self.locals[local.0 as usize].is_reading = place_root(&collection.expression).is_some();
		Some(local)
	}

	/// Declares the parameters of a function that the compiler writes.
	pub(crate) fn receive(&mut self, parameters: &[Type], span: SourceSpan) -> Option<()> {
		for &parameter in parameters {
			let local = self.declare("", span, LocalKind::Parameter, Some(parameter));
			self.mark_read(local.ok()?);
		}
		Some(())
	}

	/// A local with the name of a function, which still designates the function itself.
	pub(crate) fn hidden(
		&mut self,
		name: &'tree str,
		span: SourceSpan,
		value_type: Type,
	) -> Option<LocalId> {
		let local = self.temporary(span, value_type)?;
		self.locals[local.0 as usize].name = name.into();
		self.scopes.last_mut()?.locals.pop();
		Some(local)
	}

	/// Goes on with the facts of one outcome of `condition`, and adds those of the other one to
	/// the ways that leave a construct.
	pub fn split(
		&mut self,
		condition: &Condition,
		goes_on_when: bool,
		leaving: &mut Option<Facts>,
	) {
		let (when_true, when_false) = self.facts.outcomes(condition);
		let (going_on, other) = if goes_on_when {
			(when_true, when_false)
		} else {
			(when_false, when_true)
		};
		self.facts = going_on;
		gather(leaving, other);
	}

	/// An operand skipped by short-circuit evaluation cannot change
	/// what an existing value holds. Its payload can first have been
	/// observed in the skipped part of the expression.
	pub fn rejoin_tests(&mut self, ways: Option<Facts>) {
		if let Some(mut ways) = ways {
			for field in &self.observations {
				field.include(&self.facts, &mut ways);
			}
			for &(module, _) in &self.modules {
				ways.include_module(module, &self.facts);
			}
			for (&(source, _), &payload) in &self.integer_payloads {
				ways.include_payload(source, payload);
			}
			for test in &self.map_tests {
				if let Some(guard) = test.guard {
					ways.include_payload(test.source, guard);
				}
			}
			for test in &self.literal_tests {
				ways.include_payload(test.source, test.position);
			}
			self.facts.join(ways);
		}
	}

	/// The code after a construct: the facts of the point reached joined with the other ways out.
	pub fn rejoin(&mut self, ways: Option<Facts>) {
		if let Some(ways) = ways {
			self.facts.join(ways);
		}
	}

	/// Only an invalid reference can give its name to a new declaration.
	pub fn retire_reference(&mut self, local: LocalId) {
		if let Some(scope) = self.scopes.last_mut() {
			scope.locals.retain(|&id| id != local);
		}
		self.mark_read(local);
		// A previously declared local function can still name the old binding.
	}

	pub fn in_innermost_scope(&self, name: &str) -> Option<LocalId> {
		self.find(&self.scopes.last()?.locals, name)
	}

	pub fn hide_outer(&mut self, names: impl Iterator<Item = &'tree str>) {
		if let Some(scope) = self.scopes.last_mut() {
			scope.declarations.extend(names);
		}
	}

	/// Whether the compiler runs this code.
	pub(crate) fn is_constant(&self) -> bool {
		self.return_rule == ReturnRule::Constant
			|| self.outer.as_ref().is_some_and(|outer| outer.is_constant())
	}

	/// The innermost local of this name, up to the nearest lexical declaration.
	pub fn lookup(&self, name: &str) -> Option<LocalId> {
		for scope in self.scopes.iter().rev() {
			if let Some(local) = self.find(&scope.locals, name)
				&& !self.hidden_parameters.contains(&(local.0 as usize))
			{
				return Some(local);
			}
			if scope.declarations.contains(&name) {
				break;
			}
		}
		None
	}

	fn find(&self, scope: &[LocalId], name: &str) -> Option<LocalId> {
		scope
			.iter()
			.rev()
			.copied()
			.find(|local| self.local(*local).is_some_and(|state| state.name == name))
	}

	pub fn local(&self, local: LocalId) -> Option<&LocalState<'tree>> {
		self.locals.get(local.0 as usize)
	}

	/// Whether the elements that name this local name its place.
	pub(crate) fn is_lasting(&self, local: LocalId) -> bool {
		self.local(local)
			.is_some_and(|state| state.in_component && state.item_of.is_none())
			&& !self.facts.references.contains(local)
	}

	/// Whether the tasks and the event handlers of a component take turns to change this place.
	pub(crate) fn is_shared_place(&self, local: LocalId) -> bool {
		let state = &self.locals[local.0 as usize];
		state.in_component && state.kind.is_mutable()
	}

	/// The code of a function that its uses build again.
	pub(crate) fn closure(&self, local: LocalId) -> Option<&Expression> {
		let is_direct = self.local(local).is_some_and(|state| state.direct_function);
		self.closures.get(&local).filter(|_| is_direct)
	}

	/// The function reads these places at each call. `true` for one that its observers follow.
	pub(crate) fn borrow_captures(
		&mut self,
		function: LocalId,
		captures: impl IntoIterator<Item = (LocalId, bool)>,
	) {
		let borrowed = self.borrowed_captures.entry(function).or_default();
		for (source, is_followed) in captures {
			*borrowed.entry(source).or_default() |= is_followed;
		}
	}

	/// The function reads this place, or what a function in this place reads at each call.
	pub(crate) fn borrow_nested(&mut self, function: LocalId, source: LocalId) {
		if self.locals[source.0 as usize].direct_function {
			let nested = self.borrowed_captures.get(&source).cloned();
			self.borrow_captures(function, nested.unwrap_or_default());
		}
		self.borrow_captures(function, [(source, false)]);
	}

	/// A function used as a value has an immutable environment, which can
	/// outlive the call.
	pub fn store_function(&mut self, local: LocalId) {
		self.locals[local.0 as usize].direct_function = false;
		self.store_captures(local);
	}

	/// A stored function also stores the parameters it calls, including
	/// through other local functions. These are rebuilt in its environment.
	pub fn store_capture(&mut self, local: LocalId) {
		let state = &mut self.locals[local.0 as usize];
		state.direct_function &= state.local_function.is_some();
		self.store_captures(local);
	}

	pub fn store_captures(&mut self, function: LocalId) {
		for captured in self
			.captured_functions
			.remove(&function)
			.unwrap_or_default()
		{
			self.store_capture(captured);
		}
	}

	pub(crate) fn is_parameter(&self, local: LocalId) -> bool {
		(local.0 as usize) < self.access.parameters
	}

	/// Whether this is a parameter of this body or of an enclosing one.
	pub(crate) fn is_given(&self, local: LocalId) -> bool {
		self.is_parameter(local) || self.local(local).is_some_and(|state| state.is_given)
	}

	pub(crate) fn is_module(&self, local: LocalId) -> bool {
		self.modules.iter().any(|&(id, _)| id == local)
	}

	/// Whether this is the top of a component, whose declarations last as long as its elements.
	pub(crate) fn declares_for_component(&self) -> bool {
		self.return_rule == ReturnRule::Component && self.scopes.len() == 1
	}

	/// Whether the value of this local ends with it. The others name a place of another owner: a
	/// module value, a capture, an item, a reference, or an argument that is not taken.
	pub(crate) fn owns(&self, local: LocalId) -> bool {
		let position = local.0 as usize;
		let state = &self.locals[position];
		let is_lent = position < self.access.parameters && !self.access.interface.takes(position);
		!is_lent
			&& state.capture_from.is_none()
			&& state.item_of.is_none()
			&& !state.is_borrowed
			&& !state.is_reading
			&& !self.is_module(local)
	}

	pub fn mark_read(&mut self, local: LocalId) {
		if let Some(state) = self.locals.get_mut(local.0 as usize) {
			state.is_read = true;
		}
	}

	/// The locals never read, that their name does not mark as unused on purpose.
	pub fn unused(&self) -> impl Iterator<Item = &LocalState<'tree>> {
		self.locals.iter().filter(|local| {
			!local.is_read
				&& local.capture_from.is_none()
				&& !local.is_module_value
				&& !local.name.starts_with('_')
		})
	}
}

/// Adds the facts of one more way out of a construct to the ways gathered so far.
pub fn gather(ways: &mut Option<Facts>, facts: Facts) {
	match ways {
		Some(ways) => ways.join(facts),
		None => *ways = Some(facts),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn span() -> SourceSpan {
		SourceSpan::new(0, 0)
	}

	fn declare<'tree>(body: &mut Body<'tree>, name: &'tree str) -> Result<LocalId, LocalId> {
		body.declare(name, span(), LocalKind::Let, Some(Type::Boolean))
	}

	#[test]
	fn an_inner_scope_shadows_and_closing_it_restores_the_outer_value() {
		let mut body = Body::new(ReturnRule::NotWritten);
		let outer = declare(&mut body, "value").unwrap();
		body.open_scope();
		let inner = declare(&mut body, "value").unwrap();
		assert_ne!(outer, inner);
		assert_eq!(body.lookup("value"), Some(inner));
		body.close_scope();
		assert_eq!(body.lookup("value"), Some(outer));
	}

	#[test]
	fn a_name_declared_twice_in_one_scope_gives_the_first_local() {
		let mut body = Body::new(ReturnRule::NotWritten);
		let first = declare(&mut body, "value").unwrap();
		assert_eq!(declare(&mut body, "value"), Err(first));
	}

	#[test]
	fn top_level_values_are_module_values_but_inner_ones_are_not() {
		let mut body = Body::new(ReturnRule::TopLevel);
		declare(&mut body, "module").unwrap();
		body.open_scope();
		declare(&mut body, "inner").unwrap();
		let unused: Vec<&str> = body.unused().map(|local| local.name.as_ref()).collect();
		assert_eq!(unused, ["inner"]);
	}
}
