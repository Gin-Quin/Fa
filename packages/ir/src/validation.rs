use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

use fa_parallel::{BATCH, in_parallel};
use rustc_hash::FxHashSet as HashSet;

use crate::names::{identifier, is_name, is_private_field, is_reserved, is_tag};
use crate::walk::{Step, walk};
use crate::*;

mod flow;
mod modules;
mod ownership;
mod types;

use flow::Flow;
use ownership::Owners;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rule {
	UniqueFunctionNames,
	EntryExists,
	UniqueLocalNames,
	NoVoidLocal,
	ValidNames,
	ValidRange,
	ValidEnumeration,
	ValidLayout,
	ValidFields,
	ValidUnion,
	ValidTag,
	ValidRecord,
	ValidArray,
	ValidFunction,
	ValidPath,
	ReadOnlyParameterFields,
	Ownership,
	DeclaredInOrder,
	UsedInScope,
	AssignedBeforeRead,
	OperandTypes,
	ResultType,
	OverflowOnArithmeticOnly,
	BooleanCondition,
	KnownCallee,
	KnownModule,
	CallArguments,
	CallResult,
	UniqueLabels,
	LabelInScope,
	BoundedNesting,
	NothingAfterExit,
	ReturnValue,
	AlwaysReturns,
	ErrorTypes,
	ValidWait,
	ValidParallel,
}

impl Display for Rule {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		write!(output, "{self:?}")
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationError {
	pub rule: Rule,
	pub function: Option<FunctionId>,
	pub message: String,
}

/// Check every function in source order, including statements after an exit.
pub fn validate(program: &Program) -> Result<(), Vec<ValidationError>> {
	validate_after(program, None, false)
}

/// A compile-time entry returns a value to the compiler instead of a process status. So does
/// each test, when there are some.
pub fn validate_for_evaluation(program: &Program) -> Result<(), Vec<ValidationError>> {
	validate_after(program, None, true)
}

/// Checks the functions that this program does not share with an earlier valid one.
pub fn validate_after(
	program: &Program,
	previous: Option<&Program>,
	evaluating: bool,
) -> Result<(), Vec<ValidationError>> {
	let mut errors = Vec::new();
	if !program.layouts.valid() {
		errors.push(ValidationError {
			rule: Rule::ValidLayout,
			function: None,
			message: "every layout must have a finite construction".into(),
		});
		return Err(errors);
	}
	if program.functions.get(program.entry.index()).is_none() {
		errors.push(ValidationError {
			rule: Rule::EntryExists,
			function: None,
			message: format!("entry refers to missing function {}", program.entry.0),
		});
	}
	for test in &program.tests {
		if !program
			.functions
			.get(test.function.index())
			.is_some_and(|function| {
				function.parameter_count == 0 && (evaluating || function.result == Type::Void)
			}) {
			errors.push(ValidationError {
				rule: Rule::EntryExists,
				function: None,
				message: format!(
					"test {:?} needs a function taking no parameters and returning Void",
					test.name
				),
			});
		}
	}
	let mut valid = HashSet::default();
	if !program.functions.is_empty() {
		let first = FunctionId(0);
		let mut validator = Validator::new(program, evaluating, first, &mut errors, &mut valid);
		for layout in program.layouts.references() {
			validator.written_type(layout.unfold());
		}
		for ty in &program.modules {
			validator.written_type(ty);
		}
	}
	let mut names = HashSet::default();
	let mut changed = Vec::new();
	for (id, function) in (0..).map(FunctionId).zip(&program.functions) {
		if !names.insert(&function.name) {
			errors.push(ValidationError {
				rule: Rule::UniqueFunctionNames,
				function: Some(id),
				message: format!("duplicate function {:?}", function.name),
			});
		}
		let earlier = previous.and_then(|previous| previous.functions.get(id.index()));
		if !earlier.is_some_and(|earlier| Arc::ptr_eq(earlier, function)) {
			changed.push(id);
		}
	}
	let found = in_parallel(changed.chunks(BATCH), |functions| {
		let (mut errors, mut valid) = (Vec::new(), valid.clone());
		for &id in functions {
			Validator::new(program, evaluating, id, &mut errors, &mut valid).check();
		}
		errors
	});
	errors.extend(found.into_iter().flatten());
	errors.sort_by_key(|error| error.function);
	if errors.is_empty() && !program.modules.is_empty() {
		modules::check(program, &mut errors);
	}
	if errors.is_empty() {
		Ok(())
	} else {
		Err(errors)
	}
}

struct Validator<'program, 'errors> {
	evaluating: bool,
	program: &'program Program,
	function: &'program Function,
	identifier: FunctionId,
	errors: &'errors mut Vec<ValidationError>,
	/// The valid types met so far, by [`Type::address`]: many locals have the same one.
	valid: &'errors mut HashSet<usize>,
	declared: Vec<bool>,
	exposed: HashSet<ModuleId>,
	owners: Owners,
	/// The local of the last `local` statement met: the next one comes after it in the table.
	last_declared: Option<LocalId>,
	/// The number of blocks around the current statement, the body not counted.
	depth: usize,
	names: HashSet<&'program str>,
	labels: HashSet<Label>,
	flow: Flow,
}

impl<'program, 'errors> Validator<'program, 'errors> {
	fn new(
		program: &'program Program,
		evaluating: bool,
		identifier: FunctionId,
		errors: &'errors mut Vec<ValidationError>,
		valid: &'errors mut HashSet<usize>,
	) -> Self {
		let function = program.function(identifier);
		Self {
			program,
			evaluating,
			function,
			identifier,
			errors,
			valid,
			declared: vec![false; function.locals.len()],
			exposed: HashSet::default(),
			owners: Owners::default(),
			last_declared: None,
			depth: 0,
			names: HashSet::default(),
			labels: HashSet::default(),
			flow: Flow::default(),
		}
	}

	fn check(&mut self) {
		if !is_name(&self.function.name) {
			let message = format!("invalid function name {:?}", self.function.name);
			self.report(Rule::ValidNames, message);
		}
		loop {
			let before = self.errors.len();
			self.validate();
			if self.errors.len() != before || !self.flow.restart() {
				break;
			}
			self.declared.fill(false);
			self.names.clear();
			self.exposed.clear();
			self.labels.clear();
			self.last_declared = None;
			self.owners = Owners::default();
		}
	}

	fn report(&mut self, rule: Rule, message: impl Into<String>) {
		self.errors.push(ValidationError {
			rule,
			function: Some(self.identifier),
			message: message.into(),
		});
	}

	fn validate(&mut self) {
		self.signature();
		if self.function.outside.is_some() {
			return;
		}
		let mut steps = walk(&self.function.body).peekable();
		while let Some(step) = steps.next() {
			match step {
				Step::Statement(statement) => self.statement(statement, steps.peek()),
				Step::Else(_) => self.flow.start_else(),
				Step::Handler(error) => {
					self.flow.start_else();
					self.declare(error, Ownership::Owned);
					self.flow.assign(error);
				}
				Step::End => {
					self.depth -= 1;
					self.flow.end();
				}
			}
		}
		for (index, local) in self
			.function
			.locals
			.iter()
			.enumerate()
			.skip(self.function.parameter_count)
		{
			if !self.declared[index] {
				self.local_type(local);
				self.report(
					Rule::DeclaredInOrder,
					format!("missing declaration of {:?}", local.name),
				);
			}
		}
		self.check_lent();
		if self.function.result != Type::Void && self.flow.is_reachable() {
			let message = match self.function.result {
				Type::Never => "function of type Never can complete",
				_ => "function can end without returning a value",
			};
			self.report(Rule::AlwaysReturns, message);
		}
	}

	fn signature(&mut self) {
		let function = self.function;
		if self.identifier == self.program.entry {
			let (valid, expected) = if self.evaluating {
				let only_tests = !self.program.tests.is_empty();
				(function.result.has_values() || only_tests, "a value")
			} else {
				(
					matches!(
						function.result,
						Type::Void | Type::Integer(Range::INT53 | Range::NATIVE_INTEGER)
					),
					"Void or Integer",
				)
			};
			if !valid || function.parameter_count != 0 {
				self.report(
					Rule::EntryExists,
					format!("entry must take no parameters and return {expected}"),
				);
			}
		}
		if function.parameter_count > function.locals.len() {
			self.report(Rule::DeclaredInOrder, "more parameters than locals");
		}
		for index in 0..function.parameter_count.min(function.locals.len()) {
			let parameter = LocalId(index as u32);
			if function.local(parameter).ownership == Ownership::View {
				self.report(Rule::Ownership, "only a local can be a projected view");
			}
			self.declare(parameter, function.local(parameter).ownership);
			self.flow.assign(parameter);
		}
		self.written_type(&function.result);
		if let Some(errors) = &function.errors {
			if !errors.has_values() {
				self.report(
					Rule::ErrorTypes,
					format!("a function cannot throw {errors}"),
				);
			}
			self.written_type(errors);
		}
	}

	fn local_type(&mut self, local: &'program Local) {
		if !is_name(&local.name) {
			self.report(
				Rule::ValidNames,
				format!("invalid local name {:?}", local.name),
			);
		}
		if !self.names.insert(&local.name) {
			self.report(
				Rule::UniqueLocalNames,
				format!("duplicate local {:?}", local.name),
			);
		}
		if !local.value_type.has_values() {
			self.report(
				Rule::NoVoidLocal,
				format!("local {:?} has type {}", local.name, local.value_type),
			);
		}
		self.written_type(&local.value_type);
	}

	/// A place has its source beside it, so that no copy or comparison of a value meets one.
	fn part(&mut self, rule: Rule, value_type: &Type) {
		if value_type.alternative(Kind::Source).is_some() {
			self.report(rule, "a source is never a part of a value");
		}
		self.written_type(value_type);
	}

	/// Check every type, including those nested inside a record. A type with an error is read again
	/// at each place that has it.
	fn written_type(&mut self, value_type: &Type) {
		let address = value_type.address();
		if address.is_some_and(|address| self.valid.contains(&address)) {
			return;
		}
		let known = self.errors.len();
		self.read_type(value_type);
		if self.errors.len() == known {
			self.valid.extend(address);
		}
	}

	fn read_type(&mut self, value_type: &Type) {
		if let Type::Recursive(edge) = value_type {
			if self.program.layouts.position(edge.key()).is_none() {
				self.report(Rule::ValidLayout, format!("unknown layout {}", edge.key()));
			}
			return;
		}
		if let Type::Union(types) = value_type {
			let is_lone = |member: &Type| matches!(member, Type::Cell(_) | Type::Pointer);
			if types.len() < 2
				|| types.iter().any(|member| member.kind().is_none())
				|| !types
					.iter()
					.map(Type::kind)
					.is_sorted_by(|left, right| left < right)
				|| types.iter().any(is_lone) && !matches!(&types[..], [_, Type::None])
			{
				self.report(Rule::ValidUnion, format!("invalid union {value_type}"));
			}
			for member in types.iter() {
				self.written_type(member);
			}
		}
		if let Type::Tagged(member) = value_type {
			if !is_tag(&member.tag) || member.data().is_some_and(|data| !data.has_values()) {
				self.report(Rule::ValidTag, format!("invalid tagged type {value_type}"));
			}
			if let Some(data) = member.data() {
				self.part(Rule::ValidTag, data);
			}
		}
		if let Type::Selection(selection) = value_type {
			self.written_type(&selection.owner);
			self.written_type(&selection.item);
			if !selection.item.has_values() || !selection.owner.has_values() {
				self.report(
					Rule::Ownership,
					"a selection needs storage for its owner and item",
				);
			}
		}
		if let Type::Function(signature) = value_type {
			if signature
				.parameters
				.iter()
				.any(|p| p.ownership == Ownership::View)
			{
				self.report(Rule::Ownership, "only a local can be a projected view");
			}
			for input in signature
				.parameters
				.iter()
				.map(|parameter| &parameter.value_type)
				.chain(&signature.errors)
			{
				if !input.has_values() {
					self.report(
						Rule::ValidFunction,
						format!("invalid parameter or error type {input}"),
					);
				}
				self.written_type(input);
			}
			self.written_type(&signature.result);
		}
		if let Type::Task(task) = value_type {
			if (task.errors.as_ref()).is_some_and(|errors| !errors.has_values()) {
				self.report(
					Rule::ErrorTypes,
					format!("invalid error type of {value_type}"),
				);
			}
			self.written_type(&task.result);
			task.errors.iter().for_each(|ty| self.written_type(ty));
		}
		if let Type::Map(item) = value_type
			&& !matches!(item.as_ref(), Type::Record(fields) if fields.len() == 2 && is_tuple(field_names(fields)))
		{
			self.report(Rule::ValidArray, format!("invalid map entry type {item}"));
		}
		if let Some(key) = value_type.key()
			&& !key.can_be_key()
		{
			self.report(Rule::ValidArray, format!("table key {key} has no equality"));
		}
		if let Some(item) = value_type.sequence_item() {
			if !item.has_values() {
				self.report(Rule::ValidArray, format!("invalid array item type {item}"));
			}
			if matches!(value_type, Type::Array(_, ArrayStorage::Columnar))
				&& !matches!(item.unfold(), Type::Record(_))
			{
				self.report(
					Rule::ValidArray,
					format!("{item} has no fields to store apart"),
				);
			}
			self.part(Rule::ValidArray, item);
		}
		if let Type::Cell(cell) = value_type {
			let contents = &cell.contents.value_type;
			if !contents.has_values() {
				self.report(Rule::ValidRecord, format!("invalid cell {value_type}"));
			}
			self.part(Rule::ValidRecord, contents);
		}
		if let Type::Record(fields) = value_type {
			// A tuple names its fields by their positions, an object by distinct identifiers.
			let tuple = is_tuple(field_names(fields));
			if tuple && fields.len() < 2 {
				self.report(
					Rule::ValidRecord,
					format!("{value_type} is a tuple of one item"),
				);
			}
			let mut names = HashSet::default();
			for field in fields.iter() {
				let name = &field.name;
				let is_valid = is_private_field(name) || identifier(name) && !is_reserved(name);
				if !tuple && (!is_valid || !names.insert(name)) {
					self.report(
						Rule::ValidRecord,
						format!("invalid or duplicate field {name:?}"),
					);
				}
				if !field.value_type.has_values() {
					self.report(
						Rule::ValidRecord,
						format!("field {name:?} has type {}", field.value_type),
					);
				}
				self.part(Rule::ValidRecord, &field.value_type);
			}
		}
		if let Type::Fields(paths) = value_type
			&& !valid_flags(paths)
		{
			self.report(
				Rule::ValidFields,
				format!("invalid flag paths in {value_type}"),
			);
		}
		if let Type::Enumeration(members) = value_type {
			let mut names = HashSet::default();
			let mut values = HashSet::default();
			if members.is_empty()
				|| members.iter().any(|member| {
					!identifier(&member.name)
						|| is_reserved(&member.name)
						|| !names.insert(&member.name)
						|| member.value < 0
						|| !Range::INT64.contains(member.value)
						|| !values.insert(member.value)
				}) {
				self.report(
					Rule::ValidEnumeration,
					format!("invalid enumeration {value_type}"),
				);
			}
		}
		let Type::Integer(range) = value_type else {
			return;
		};
		if range.minimum > range.maximum {
			self.report(
				Rule::ValidRange,
				format!("minimum exceeds maximum in {value_type}"),
			);
		}
		let valid = if range.wide {
			// The hull of disjoint signed and unsigned alternatives can
			// cross zero and still reach the top of UInt128.
			range.minimum >= Range::INT128.minimum && range.maximum <= Range::UINT128.maximum
		} else {
			Range::INT64.includes(*range)
		};
		if !valid {
			self.report(
				Rule::ValidRange,
				format!("{value_type} exceeds the range of its storage"),
			);
		}
	}

	fn statement(&mut self, statement: &Statement, next: Option<&Step<'_>>) {
		if !self.flow.is_reachable() {
			self.report(
				Rule::NothingAfterExit,
				"statement follows an unconditional exit",
			);
		}
		match statement {
			Statement::Expose { local, module } => {
				if !self.is_entry_scope() || !self.exposed.insert(*module) {
					self.report(
						Rule::ValidFunction,
						"expose a module binding once at the top of an entry",
					);
				}
				let actual = self.operand(&Operand::Place((*local).into()));
				self.expose_owner(*local);
				if let Some(expected) = self.module_type(*module)
					&& actual.is_some_and(|ty| ty != expected)
				{
					self.report(
						Rule::ResultType,
						"an exposed local has another type than its module value",
					);
				}
			}
			Statement::Borrow {
				local,
				place,
				guard,
			} => self.borrow(*local, place, guard.as_ref()),
			Statement::Reborrow {
				local,
				place,
				guard,
			} => self.reborrow(*local, place, guard.as_ref()),
			Statement::Resolve {
				local,
				owner,
				selection,
				rebind,
			} => self.resolve_selection(*local, owner, selection, *rebind),
			Statement::ClearReference(local) => self.clear_reference(*local),
			Statement::Defer { local, destructor } => self.defer(*local, *destructor),
			Statement::DeferDrain => {
				if !self.is_entry_scope() {
					self.report(
						Rule::ValidWait,
						"only the outer block of an entry runs what is left to run",
					);
				}
			}
			Statement::DeferChild { place, destructor } => self.defer_child(place, *destructor),
			Statement::Finalize { place, destructor } => self.finalize(place, *destructor, next),
			Statement::Drop {
				local,
				destructor,
				conditional,
			} => self.drop_local(*local, *destructor, *conditional),
			Statement::Declare { local, value } => {
				let mode = if self
					.function
					.locals
					.get(local.index())
					.is_some_and(|l| l.ownership == Ownership::View)
				{
					if let Some(Value::Use(Operand::Place(source))) = value {
						let owner = self.owners.resolve(source).into_owned();
						let owner = self
							.owners
							.views
							.get(&owner.local)
							.cloned()
							.unwrap_or(owner);
						self.owners.views.insert(*local, owner);
					} else {
						self.report(Rule::Ownership, "a read-only view needs a place");
					}
					Ownership::View
				} else if let Some(Value::Module(id)) = value
					&& let Some(binding) = self.function.locals.get(local.index())
					&& binding.ownership == Ownership::Mutable
				{
					if self.depth != 0
						|| self
							.module_type(*id)
							.is_some_and(|ty| ty != binding.value_type)
					{
						self.report(
							Rule::Ownership,
							"a mutable module binding needs the exact type and outer scope",
						);
					}
					Ownership::Mutable
				} else {
					if let Some(Value::Module(_)) = value {
						self.owners.copies.insert(*local);
					}
					Ownership::Owned
				};
				let declared = self.function.locals.get(local.index());
				if declared.is_some_and(|declared| declared.is_static)
					&& !matches!(value, Some(Value::Closure(_, captures)) if captures.is_empty())
				{
					self.report(
						Rule::Ownership,
						"a static local needs a function without captures",
					);
				}
				let target = self.declare(*local, mode);
				if let Some(value) = value {
					self.value(value, target);
					self.flow.assign(*local);
				}
			}
			Statement::Assign { place, value } => {
				let was_available = self.available(place);
				let target = self.place(place, true);
				self.value(value, target);
				if place.path.is_empty() && !self.owners.is_reference(place.local) {
					self.flow.assign(place.local);
				} else if was_available && !self.available(place) {
					self.report(Rule::Ownership, "the assignment moves its own destination");
				} else {
					self.flow.assign_field(&self.owners.resolve(place));
				}
			}
			Statement::Call(call) => {
				if self.call(call, false) == Some(Type::Never) {
					self.flow.mark_unreachable();
				}
			}
			Statement::Start(start) => {
				if let Some(Type::Task(task)) = self.start(start)
					&& !start.is_action
					&& (task.result.has_values() || task.errors.is_some())
				{
					self.report(
						Rule::CallResult,
						"nothing receives the outcome of a task without a handle",
					);
				}
			}
			Statement::Read(path) | Statement::Change(path) => {
				self.source(path);
			}
			Statement::If { condition, .. } => {
				if self
					.operand(condition)
					.is_some_and(|given| given != Type::Boolean)
				{
					self.report(Rule::BooleanCondition, "if requires a Boolean");
				}
				self.nest();
				self.flow.start_branch(None);
			}
			Statement::Catch { error, .. } => {
				self.nest();
				self.flow.start_branch(Some(*error));
			}
			Statement::Throw(operand) => {
				if let Some(given) = self.stored(operand) {
					self.failure(&given, Some(operand));
				}
				self.flow.mark_unreachable();
			}
			Statement::Loop {
				label,
				parallel,
				body,
			} => {
				if let Some(parallel) = parallel {
					self.parallel(parallel, *label, body);
				}
				if !self.labels.insert(*label) {
					self.report(
						Rule::UniqueLabels,
						format!("duplicate loop label @{}", label.0),
					);
				}
				self.nest();
				self.flow.start_loop(*label);
			}
			Statement::Break(label) => {
				let enclosed = self.flow.break_loop(*label);
				self.label_in_scope(enclosed, *label);
			}
			Statement::Continue(label) => {
				let enclosed = self.flow.continue_loop(*label);
				self.label_in_scope(enclosed, *label);
			}
			Statement::Return(value) => {
				self.return_value(value.as_ref());
				self.flow.mark_unreachable();
			}
			Statement::AssertionFailed(assertion) => {
				if !matches!(assertion.operands.len(), 1 | 2) {
					self.report(
						Rule::OperandTypes,
						"an assertion reports one value or a pair of operands",
					);
				}
				for value in &assertion.operands {
					self.operand(value);
				}
				self.flow.mark_unreachable();
			}
			Statement::Stop { .. } => self.flow.mark_unreachable(),
		}
	}

	/// Whether the statement is in the outer block of the entry or of a test.
	fn is_entry_scope(&self) -> bool {
		let mut tests = self.program.tests.iter();
		self.depth == 0
			&& (self.program.entry == self.identifier
				|| tests.any(|test| test.function == self.identifier))
	}

	/// Enter the blocks of an `if` or a `loop`: the `else` block is at the depth of the `then` block.
	fn nest(&mut self) {
		self.depth += 1;
		if self.depth == MAXIMUM_NESTING + 1 {
			self.report(
				Rule::BoundedNesting,
				format!("blocks are nested deeper than {MAXIMUM_NESTING}"),
			);
		}
	}

	fn label_in_scope(&mut self, enclosed: bool, label: Label) {
		if !enclosed {
			self.report(
				Rule::LabelInScope,
				format!("no enclosing loop @{}", label.0),
			);
		}
	}

	fn declare(&mut self, identifier: LocalId, ownership: Ownership) -> Option<Type> {
		let local = self.local(identifier)?;
		if !std::mem::replace(&mut self.declared[identifier.index()], true) {
			if local.ownership != ownership {
				self.report(
					Rule::Ownership,
					format!("invalid ownership of {:?}", local.name),
				);
			}
			if self.last_declared.is_some_and(|last| identifier < last) {
				self.report(
					Rule::DeclaredInOrder,
					format!("{:?} is declared before a local it follows", local.name),
				);
			}
			self.last_declared = Some(identifier);
			self.local_type(local);
			self.flow.declare(identifier);
		} else {
			self.report(
				Rule::DeclaredInOrder,
				format!("redeclaration of {:?}", local.name),
			);
			if !self.flow.in_scope(identifier) {
				self.flow.declare(identifier);
			}
		}
		Some(local.value_type.clone())
	}

	/// The local of the function, or `None` after reporting an identifier outside the table.
	fn local(&mut self, identifier: LocalId) -> Option<&'program Local> {
		let local = self.function.locals.get(identifier.index());
		if local.is_none() {
			self.report(Rule::UsedInScope, format!("missing local {}", identifier.0));
		}
		local
	}

	/// Whether the local is in scope, after reporting when it is not.
	fn in_scope(&mut self, identifier: LocalId, local: &Local) -> bool {
		let in_scope = self.flow.in_scope(identifier);
		if !in_scope {
			self.report(
				Rule::UsedInScope,
				format!("{:?} is out of scope", local.name),
			);
		}
		in_scope
	}

	/// An assignment uses the destination after evaluating its right side.
	/// Every index of the destination must still be readable at that point.
	fn available(&self, place: &Place) -> bool {
		self.flow.assigned(place.local)
			&& place.indices().all(
				|index| !matches!(index, Operand::Place(key) if !self.flow.assigned(key.local)),
			)
	}

	/// Assigning a field reads the containing record.
	fn place(&mut self, place: &Place, writing: bool) -> Option<Type> {
		self.check_place(place, writing, writing)
	}

	fn check_place(&mut self, place: &Place, writing: bool, allow_missing: bool) -> Option<Type> {
		let local = self.local(place.local)?;
		let field = !place.path.is_empty() || self.owners.is_reference(place.local);
		if self.in_scope(place.local, local)
			&& (!writing || field)
			&& (!self.flow.assigned(place.local)
				|| self
					.flow
					.missing(&self.owners.resolve(place), allow_missing))
		{
			self.report(
				Rule::AssignedBeforeRead,
				format!("{:?} may be unassigned", local.name),
			);
		}
		if writing && !field && self.owners.views.contains_key(&place.local) {
			self.report(Rule::Ownership, "a read-only view cannot be assigned");
		}
		if writing && local.is_static {
			self.report(Rule::Ownership, "a static function cannot be replaced");
		}
		if writing && field {
			if self.owners.is_part(place) {
				self.report(Rule::Ownership, "a view cannot be replaced");
			}
			self.write_through(place);
		}
		for index in place.indices() {
			if !matches!(index, Operand::Constant(_))
				&& !matches!(index, Operand::Place(place) if place.path.is_empty())
			{
				self.report(Rule::ValidPath, "index must be a local or constant");
			} else {
				self.index(index, Rule::OperandTypes);
			}
		}
		// A guarded read may be optional while its destination must store T.
		let resolved = self.owners.resolve(place);
		let value_type = if writing && local.value_type.has_none() && place.path.is_empty() {
			// An unknown owner has already been reported at the borrow.
			self.owners
				.selected
				.get(&place.local)
				.or_else(|| resolved.value_type(self.function))
				.or_else(|| place.value_type(self.function))
		} else {
			place.value_type(self.function)
		}
		.cloned();
		if writing && resolved.data_type(self.function).is_some() {
			self.report(Rule::ValidPath, "cannot assign member data directly");
		}
		if value_type.is_none() {
			self.report(
				Rule::ValidPath,
				format!("invalid field path {:?} in {:?}", place.path, local.name),
			);
		}
		value_type
	}

	fn write_through(&mut self, place: &Place) {
		let resolved = self.owners.resolve(place);
		let place = &*resolved;
		let mut path = place.path.iter();
		let mut readonly = false;
		let mut is_shared = false;
		place.resolve(self.function, |record, step| {
			path.next();
			is_shared |= matches!(record.value_type, Type::Cell(_));
			if !matches!(step, PathStep::Index(_)) {
				return;
			}
			readonly |= match record.value_type {
				Type::Set(_) => true,
				Type::Map(_) => !matches!(path.as_slice().first(), Some(PathStep::Position(1))),
				_ => false,
			};
		});
		if readonly {
			self.report(Rule::ValidPath, "cannot change a key in place");
		}
		if self.owners.views.contains_key(&place.local) {
			self.report(Rule::Ownership, "cannot change a read-only view");
		}
		if place.local.index() < self.function.parameter_count
			&& let Some(local) = self.function.locals.get(place.local.index())
			&& local.ownership == Ownership::Borrowed
			&& !is_shared
		{
			self.report(
				Rule::ReadOnlyParameterFields,
				format!("cannot write through parameter {:?}", local.name),
			);
		}
	}
}

/// Every group occupies one uninterrupted run of bits. A name cannot be both
/// a leaf and a group, and a leaf cannot receive two bits.
fn valid_flags(paths: &[String]) -> bool {
	if paths.len() > 128 {
		return false;
	}
	let mut leaves = HashSet::default();
	let mut groups = HashSet::default();
	let mut previous = "";
	for path in paths {
		if !path
			.split('.')
			.all(|part| identifier(part) && !is_reserved(part))
			|| groups.contains(path.as_str())
			|| !leaves.insert(path.as_str())
		{
			return false;
		}
		for (dot, _) in path.match_indices('.') {
			let group = &path[..dot];
			if leaves.contains(group)
				|| (!groups.insert(group) && !previous.starts_with(&path[..=dot]))
			{
				return false;
			}
		}
		previous = path;
	}
	true
}
