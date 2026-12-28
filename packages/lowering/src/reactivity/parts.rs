//! What each statement looks at and changes, as parts of the places that can have a source.

use std::cmp::max;

use fa_ir::{
	BinaryOperator, Builtin, Call, Callee, Constant, Function, FunctionId, Kind, LengthUse, Local,
	LocalId, Operand, Ownership, PathStep, Place, Program, SourceStep, Statement, Type,
	UnaryOperator, Value,
};

use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

/// A place or a part of it, from the local that has the source.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Part {
	pub root: LocalId,
	pub steps: Vec<SourceStep>,
	pub reach: Reach,
	/// Whether the steps lead to the part itself, and not to something that contains it.
	pub is_exact: bool,
}

/// Where a part is among the `state` fields of the types on its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Reach {
	/// Neither in one, nor around one.
	Beside,
	Around,
	Inside,
}

impl Part {
	pub fn of(root: LocalId) -> Self {
		Self {
			root,
			steps: Vec::new(),
			reach: Reach::Beside,
			is_exact: true,
		}
	}

	/// Something in this place.
	fn within(root: LocalId) -> Self {
		Self {
			is_exact: false,
			..Self::of(root)
		}
	}

	pub fn contains(&self, other: &Self) -> bool {
		self.root == other.root && other.steps.starts_with(&self.steps)
	}

	fn push(&mut self, step: SourceStep) {
		if self.is_exact {
			self.steps.push(step);
		}
	}

	/// The part of this one that a name of it leads to.
	pub fn join(&self, named: &Self) -> Self {
		let mut part = self.clone();
		if self.reach == Reach::Around {
			part.reach = named.reach;
		}
		if self.is_exact {
			part.steps.extend(named.steps.iter().cloned());
			part.is_exact = named.is_exact;
		}
		part
	}

	/// What leads to this part from another one that contains it, for a function that does not see
	/// the locals of this one.
	fn below(mut self, owner: &Self) -> Self {
		let is_below = owner.is_exact && owner.contains(&self);
		let steps = match is_below {
			true => self.steps.split_off(owner.steps.len()),
			false => Vec::new(),
		};
		let is_fixed = |step: &SourceStep| !matches!(step, SourceStep::Item(Operand::Place(_)));
		self.is_exact &= is_below && steps.iter().all(is_fixed);
		self.steps = steps.into_iter().take_while(is_fixed).collect();
		self
	}

	/// What contains both parts of one place.
	fn common(mut self, other: &Self) -> Self {
		let steps = self.steps.iter().zip(&other.steps);
		let count = steps.take_while(|(first, second)| first == second).count();
		self.is_exact &= other.is_exact && self.steps == other.steps;
		self.steps.truncate(count);
		self.reach = max(self.reach, other.reach);
		self
	}

	/// A part of this collection or of this value which is no place.
	pub fn with(&self, steps: impl IntoIterator<Item = SourceStep>) -> Self {
		let mut part = self.clone();
		for step in steps {
			if step == SourceStep::Length && part.reach == Reach::Around {
				part.reach = Reach::Beside;
			}
			part.push(step);
		}
		part
	}

	/// The items of this collection, or the one with this name when there is one.
	pub fn item(&self, item: Option<Operand>) -> Self {
		let mut part = self.with([SourceStep::Items]);
		match item {
			Some(item) => part.push(SourceStep::Item(item)),
			None => part.is_exact = false,
		}
		part
	}

	/// The same part for a reader that sees it in another type. The type can hide which fields are
	/// `state` fields, so all of them count.
	pub fn seen_as(mut self, given: &Type, seen: &Type) -> Self {
		if self.reach == Reach::Around && given != seen {
			self.reach = Reach::Inside;
		}
		self
	}
}

pub(super) enum Access {
	Read(Part),
	/// The statement itself changes the part.
	Store(Part),
	/// Something else names the part from now on, or during a call.
	Lend(Part, Receiver),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Receiver {
	/// An alias in the same function.
	Alias(LocalId),
	Parameter(Callee, usize),
}

/// What the code writes in a local.
#[derive(Clone, Copy)]
enum Definition<'a> {
	None,
	One(&'a Value),
	Several,
}

/// How the function of a call, a closure or a task takes its arguments.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Taking {
	/// A number is read before the call.
	Call,
	/// A task has its own copy of a scalar.
	Start,
	/// A task without a handle has its own copy of everything.
	Detached,
	/// Only `borrow` lends a place.
	Closure,
}

pub(super) enum Argument {
	Value,
	Part(Part),
	/// The function receives a collection of parts.
	Gathered(Vec<Part>),
}

/// Whether a local or a parameter names a place, which something else holds.
pub(super) fn is_name(ownership: Ownership, value_type: &Type) -> bool {
	ownership != Ownership::Owned || is_selection(value_type)
}

/// A selection leads to a part of its owner, or to nothing.
pub(super) fn is_selection(value_type: &Type) -> bool {
	matches!(value_type, Type::Selection(_))
}

/// The type of the part that a name of this type leads to.
fn designated(value_type: &Type) -> &Type {
	match value_type {
		Type::Selection(selection) => &selection.item,
		_ => value_type,
	}
}

/// The code of a function, with what its names stand for.
pub(super) struct Code<'a> {
	program: &'a Program,
	pub function: &'a Function,
	/// Whether an observer can run the function: what it reads counts only then.
	pub is_observed: bool,
	/// The part that an alias names. One that moves, or whose index can change, has a source of its
	/// own instead.
	names: Vec<Option<Part>>,
	/// The collections whose length tests an index, by the local that holds this length.
	bounds: HashMap<LocalId, &'a Place>,
	/// The lengths that test an index.
	tests: HashSet<LocalId>,
	/// Those that the code also counts with.
	counts: HashSet<LocalId>,
	definitions: Vec<Definition<'a>>,
	/// How many times the code names what a built-in that changes a collection gives back.
	results: HashMap<LocalId, usize>,
	/// The locals that something else can write.
	shared: HashSet<LocalId>,
	/// Whether a value of the local can hold a `state` field.
	holds_state: Vec<bool>,
	/// The selections that a function returns, each with the part of its owner that it leads to.
	returned: HashMap<LocalId, Part>,
}

/// What the functions that return a selection select, as a part of its owner.
pub(super) type Selections = HashMap<FunctionId, Part>;

pub(super) fn selections(program: &Program) -> Selections {
	let functions = (0..).map(FunctionId).zip(&program.functions);
	let selecting = functions.filter(|(_, function)| is_selection(&function.result));
	let selected = selecting.filter_map(|(id, function)| {
		let code = Code::new(program, function, &HashMap::default());
		Some((id, code.selects()?))
	});
	selected.collect()
}

impl<'a> Code<'a> {
	pub fn new(program: &'a Program, function: &'a Function, selections: &Selections) -> Self {
		let holds_state = |local: &Local| designated(&local.value_type).holds_state();
		let mut code = Self {
			program,
			function,
			is_observed: true,
			holds_state: function.locals.iter().map(holds_state).collect(),
			returned: HashMap::default(),
			shared: HashSet::default(),
			names: vec![None; function.locals.len()],
			bounds: HashMap::default(),
			tests: HashSet::default(),
			counts: HashSet::default(),
			definitions: vec![Definition::None; function.locals.len()],
			results: HashMap::default(),
		};
		let mut moved = HashSet::default();
		for statement in function.body.all_statements() {
			code.note_name(statement, selections, &mut moved);
		}
		let parameters = (0..).map(LocalId).zip(function.parameters());
		let shared = parameters.filter(|(_, parameter)| {
			parameter.ownership != Ownership::Owned && !parameter.value_type.is_immediate()
				|| parameter.ownership == Ownership::Mutable
		});
		code.shared.extend(shared.map(|(local, _)| local));
		for statement in function.body.all_statements() {
			code.note(statement, &moved);
		}
		code.count_results();
		code
	}

	fn count_results(&mut self) {
		if self.results.is_empty() {
			return;
		}
		let mut body = self.function.body.clone();
		body.each_local(&mut |local| {
			if let Some(count) = self.results.get_mut(local) {
				*count += 1;
			}
		});
	}

	/// Notes a name that moves, and a selection that a function returns.
	fn note_name(
		&mut self,
		statement: &Statement,
		selections: &Selections,
		moved: &mut HashSet<LocalId>,
	) {
		let function = self.function;
		let selects = |local: LocalId| is_selection(&function.local(local).value_type);
		match statement {
			Statement::Expose { local, .. } if selects(*local) => _ = moved.insert(*local),
			Statement::Reborrow { local, .. }
			| Statement::Resolve {
				local,
				rebind: true,
				..
			}
			| Statement::ClearReference(local) => _ = moved.insert(*local),
			Statement::Assign { place, value } if selects(place.local) => {
				let local = place.local;
				let is_known = matches!(value, Value::Select(_));
				if is_known {
					moved.insert(local);
				}
				// Nothing says which of the values leads to the place.
				if !is_known || self.returned.contains_key(&local) {
					self.returned.insert(local, Part::within(local));
				}
			}
			Statement::Declare {
				local,
				value: Some(value),
			} if selects(*local) => {
				let selected = match value {
					Value::Select(_) | Value::Module(_) => return,
					Value::Call(Call {
						callee: Callee::Function(callee),
						..
					}) => selections.get(callee),
					_ => None,
				};
				let selected = selected.cloned();
				self.returned
					.insert(*local, selected.unwrap_or_else(|| Part::within(*local)));
			}
			_ => {}
		}
	}

	fn note(&mut self, statement: &'a Statement, moved: &HashSet<LocalId>) {
		self.note_shared(statement);
		self.results
			.extend(result(statement).map(|local| (local, 0)));
		if let Some((local, part)) = self.alias(statement) {
			let is_fixed = |step: &SourceStep| !matches!(step, SourceStep::Item(item) if !matches!(item, Operand::Constant(_)));
			let is_moved = moved.contains(&local) || moved.contains(&part.root);
			// What a caller selects is also a part of the owner that it gives.
			let has_owner = self.selected(statement).is_some();
			if !is_moved && !has_owner && part.steps.iter().all(is_fixed) {
				self.names[local.index()] = Some(part);
			}
		}
		let (target, value) = match statement {
			Statement::Declare {
				local,
				value: Some(value),
			} => (*local, value),
			Statement::Assign { place, value } => (place.local, value),
			_ => return,
		};
		let definition = &mut self.definitions[target.index()];
		*definition = match definition {
			Definition::None => Definition::One(value),
			_ => Definition::Several,
		};
		match value {
			Value::Unary {
				operator: UnaryOperator::Length(LengthUse::Bound),
				operand: Operand::Place(place),
				..
			} if place.value_type(self.function) != Some(&Type::String) => {
				self.bounds.insert(target, place);
			}
			Value::Binary {
				operator,
				left,
				right,
				..
			} => {
				let used = match compares(*operator) {
					true => &mut self.tests,
					false => &mut self.counts,
				};
				let named = [left, right].into_iter().filter_map(Operand::place);
				used.extend(named.map(|place| place.local));
			}
			_ => {}
		}
	}

	fn note_shared(&mut self, statement: &Statement) {
		let lent = statement.inputs().iter().filter_map(|input| match input {
			Operand::Borrow(place) => Some(place.local),
			_ => None,
		});
		self.shared.extend(lent);
		match statement {
			Statement::Borrow { local, place, .. } => self.shared.extend([*local, place.local]),
			Statement::Reborrow { place, .. } => self.shared.extend([place.local]),
			Statement::Resolve { local, owner, .. } => self.shared.extend([*local, owner.local]),
			Statement::Expose { local, .. }
			| Statement::Declare {
				local,
				value: Some(Value::Module(_)),
			} => self.shared.extend([*local]),
			_ => {}
		}
	}

	/// The alias that the statement binds, with what it names.
	pub fn alias(&self, statement: &Statement) -> Option<(LocalId, Part)> {
		let mut returned = None;
		let (local, place) = match statement {
			Statement::Borrow { local, place, .. } | Statement::Reborrow { local, place, .. } => {
				(*local, place)
			}
			Statement::Resolve {
				local,
				owner,
				selection,
				..
			} => {
				let selection = selection.place()?;
				let selected = self.returned.get(&selection.local);
				returned = selected.map(|selected| self.part(owner).join(selected));
				(*local, selection)
			}
			Statement::Declare {
				local,
				value: Some(Value::Select(Some(selected))),
			} => (*local, &selected.place),
			Statement::Assign {
				place,
				value: Value::Select(Some(selected)),
			} => (place.local, &selected.place),
			Statement::Declare {
				local,
				value: Some(Value::Use(Operand::Place(place))),
			} if self.function.local(*local).ownership == Ownership::View => (*local, place),
			_ => return None,
		};
		let mut part = returned.unwrap_or_else(|| self.part(place));
		if let Some(given) = place.value_type(self.function) {
			let seen = &self.function.local(local).value_type;
			part = part.seen_as(designated(given), designated(seen));
		}
		Some((local, part))
	}

	/// The selection that a function has returned, when the statement says what its owner is.
	pub fn returned(&self, statement: &Statement) -> Option<LocalId> {
		let Statement::Resolve { selection, .. } = statement else {
			return None;
		};
		let selection = selection.place()?.local;
		self.returned.contains_key(&selection).then_some(selection)
	}

	/// The part of its owner that the function selects, for a caller, which has other locals. None
	/// when something else gives the selection.
	fn selects(&self) -> Option<Part> {
		let mut found: Option<Part> = None;
		for statement in self.function.body.all_statements() {
			let selected = match statement {
				Statement::Declare {
					value: Some(Value::Select(selected)),
					..
				}
				| Statement::Assign {
					value: Value::Select(selected),
					..
				} => selected,
				Statement::Return(Some(operand)) => {
					let local = operand.place()?.local;
					let is_given = local.index() < self.function.parameter_count;
					if is_given || self.returned.contains_key(&local) {
						return None;
					}
					continue;
				}
				_ => continue,
			};
			if let Some(selected) = selected {
				let part = self
					.part(&selected.place)
					.below(&self.part(&selected.owner));
				found = Some(match found {
					Some(other) => other.common(&part),
					None => part,
				});
			}
		}
		found
	}

	/// What the statement names through a selection that a caller gives, as a part of its owner.
	pub fn selected(&self, statement: &Statement) -> Option<Part> {
		let Statement::Resolve {
			owner, selection, ..
		} = statement
		else {
			return None;
		};
		let selection = selection.place()?.local;
		(selection.index() < self.function.parameter_count).then(|| Part {
			is_exact: false,
			..self.part(owner)
		})
	}

	pub fn part(&self, place: &Place) -> Part {
		let named = self.names[place.local.index()].clone();
		let mut part = named.unwrap_or_else(|| Part::of(place.local));
		let mut is_entry = false;
		let mut position = 0;
		let selected = place.resolve(self.function, |record, step| {
			position += 1;
			let was_entry = std::mem::take(&mut is_entry);
			let field = match step {
				PathStep::Position(index) => {
					let index = index - record.offset;
					match record.kind() {
						Kind::Tagged(_) => return,
						// The key of an entry never changes.
						_ if was_entry && index == 0 => return part.push(SourceStep::Present),
						_ => record.fields.get(index),
					}
				}
				PathStep::Shared { name, .. } => {
					record.fields.iter().find(|field| field.name == *name)
				}
				PathStep::AsArray | PathStep::AsSet | PathStep::AsMap => return,
				PathStep::Index(index) | PathStep::Byte(index) => {
					let mut item = place.clone();
					item.path.truncate(position);
					part = part.item(name(record.value_type, item, index));
					is_entry = matches!(record.value_type, Type::Map(_));
					return;
				}
				PathStep::View(_) => {
					if *record.value_type != Type::String {
						part.push(SourceStep::Items);
					}
					part.is_exact = false;
					return;
				}
			};
			let field = field.expect("a field of the record");
			part.push(SourceStep::Field(field.name.clone()));
			if field.is_state {
				part.reach = Reach::Inside;
			}
		});
		if part.reach != Reach::Inside {
			let holds_state = self.holds_state[place.local.index()]
				&& (place.path.is_empty() || selected.is_some_and(Type::holds_state));
			part.reach = match holds_state {
				true => Reach::Around,
				false => Reach::Beside,
			};
		}
		part
	}

	/// Whether the code names the local after its declaration.
	fn is_used(&self, result: LocalId) -> bool {
		self.results.get(&result).is_some_and(|count| *count > 1)
	}

	pub fn accesses(&self, statement: &Statement) -> Vec<Access> {
		let mut found = Accesses {
			code: self,
			found: Vec::new(),
		};
		found.statement(statement);
		found.found
	}

	/// The only value that the code writes in the local.
	fn definition(&self, local: LocalId) -> Option<&'a Value> {
		match self.definitions[local.index()] {
			Definition::One(value) => Some(value),
			_ => None,
		}
	}

	/// The function of the only closure that the local receives.
	pub fn closure(&self, local: LocalId) -> Option<FunctionId> {
		match self.definition(local)? {
			Value::Closure(function, _) => Some(*function),
			_ => None,
		}
	}

	/// The value that the operand always has, when the code says it.
	pub fn constant(&self, operand: &Operand) -> Option<Constant> {
		let place = match operand {
			Operand::Constant(constant) => return Some(constant.clone()),
			_ => operand.place()?,
		};
		if let [.., PathStep::Index(index), PathStep::Position(0)] = &place.path[..] {
			return self.constant(self.searched(index)?);
		}
		if self.shared.contains(&place.local) {
			return None;
		}
		match (&place.path[..], self.definition(place.local)?) {
			([], Value::Use(operand)) => self.constant(operand),
			([PathStep::Position(index)], record @ Value::Record(_)) => {
				self.constant(record.inputs().get(*index)?)
			}
			_ => None,
		}
	}

	/// The key whose search in a table gave this index.
	fn searched(&self, index: &Operand) -> Option<&'a Operand> {
		let place = index.place().filter(|place| place.path.is_empty())?;
		match self.definition(place.local)? {
			Value::Use(index) => self.searched(index),
			Value::Binary {
				operator: BinaryOperator::KeyIndex,
				right,
				..
			} => Some(right),
			_ => None,
		}
	}

	/// A parameter of a function or of a function value.
	pub fn parameter(&self, callee: Callee, position: usize) -> (Ownership, &Type) {
		match callee {
			Callee::Function(id) => {
				let parameter = &self.program.function(id).parameters()[position];
				(parameter.ownership, &parameter.value_type)
			}
			Callee::Indirect(local) => {
				let parameter = &self.function.signature(local).parameters[position];
				(parameter.ownership, &parameter.value_type)
			}
			Callee::Builtin(_) => unreachable!("the function of a program"),
		}
	}

	/// What a parameter of this type receives.
	pub fn argument(&self, operand: &Operand, taking: Taking, seen: &Type) -> Argument {
		let is_lent = |place: &Place| {
			let ty = place.value_type(self.function).expect("a valid place");
			match taking {
				Taking::Call => !ty.is_immediate(),
				Taking::Start => !ty.is_scalar(),
				Taking::Detached | Taking::Closure => false,
			}
		};
		let place = match operand {
			Operand::Gather(items) => {
				let places = items.iter().map(|item| self.part(&item.place));
				return Argument::Gathered(places.collect());
			}
			Operand::Borrow(place) | Operand::Forward(place) if taking != Taking::Detached => place,
			Operand::Place(place) if is_lent(place) => place,
			_ => return Argument::Value,
		};
		let given = place.value_type(self.function).expect("a valid place");
		let part = self.part(place);
		Argument::Part(part.seen_as(designated(given), designated(seen)))
	}
}

/// The local that receives the result of a built-in that changes a collection.
fn result(statement: &Statement) -> Option<LocalId> {
	let Statement::Declare {
		local,
		value: Some(Value::Call(call)),
	} = statement
	else {
		return None;
	};
	let Callee::Builtin(method) = call.callee else {
		return None;
	};
	method.changes_first_argument().then_some(*local)
}

/// How the source of a table or of an array names the item at an index. A key of another type has
/// no name.
fn name(collection: &Type, mut item: Place, index: &Operand) -> Option<Operand> {
	let Some(key) = collection.key() else {
		return Some(index.clone());
	};
	if matches!(collection, Type::Map(_)) {
		item.push_field(0);
	}
	names_item(key).then_some(Operand::Place(item))
}

fn names_item(key: &Type) -> bool {
	matches!(key, Type::Integer(_) | Type::String)
}

fn compares(operator: BinaryOperator) -> bool {
	use BinaryOperator::*;
	matches!(
		operator,
		Equal | NotEqual | Less | LessOrEqual | Greater | GreaterOrEqual
	)
}

struct Accesses<'c, 'a> {
	code: &'c Code<'a>,
	found: Vec<Access>,
}

impl Accesses<'_, '_> {
	fn look(&mut self, part: Part) {
		if self.code.is_observed {
			self.found.push(Access::Read(part));
		}
	}

	fn store(&mut self, part: Part) {
		self.found.push(Access::Store(part));
	}

	/// The indices that lead to a place.
	fn way(&mut self, place: &Place) {
		place.indices().for_each(|index| self.read(index));
	}

	fn read(&mut self, operand: &Operand) {
		if self.code.is_observed
			&& let Some(place) = operand.place()
		{
			self.way(place);
			self.look(self.code.part(place));
		}
	}

	fn read_all(&mut self, operands: &[Operand]) {
		operands.iter().for_each(|operand| self.read(operand));
	}

	/// Looks at which kind of value the operand holds, not at what is in it.
	fn test(&mut self, operand: &Operand) {
		let Some(place) = operand.place() else { return };
		self.way(place);
		let part = self.code.part(place);
		let ty = place.value_type(self.code.function);
		self.look(match ty.is_some_and(Type::is_scalar) {
			true => part,
			false => part.with([SourceStep::Present]),
		});
	}

	fn statement(&mut self, statement: &Statement) {
		if let Some((local, part)) = self.code.alias(statement) {
			let returned = self.code.returned(statement);
			let returned = returned.map(|selection| (part.clone(), Receiver::Alias(selection)));
			self.found
				.extend(returned.map(|(part, receiver)| Access::Lend(part, receiver)));
			if self.code.names[local.index()].is_none() {
				let owner = self.code.selected(statement);
				let named = [Some(part), owner].into_iter().flatten();
				let lent = named.map(|part| Access::Lend(part, Receiver::Alias(local)));
				self.found.extend(lent);
			}
			let (place, guard) = match statement {
				Statement::Borrow { place, guard, .. }
				| Statement::Reborrow { place, guard, .. } => (place, guard),
				Statement::Declare {
					value: Some(Value::Select(Some(selected))),
					..
				}
				| Statement::Assign {
					value: Value::Select(Some(selected)),
					..
				} => (&selected.place, &selected.guard),
				_ => return,
			};
			self.way(place);
			return self.read_all(guard.as_slice());
		}
		match statement {
			Statement::Declare {
				local,
				value: Some(value),
			} => self.value(value, Some(*local)),
			Statement::Assign {
				value: Value::Select(_),
				..
			} => {}
			Statement::Assign { place, value } => {
				self.value(value, None);
				self.way(place);
				self.store(self.code.part(place));
			}
			Statement::Call(call) => self.call(call, None),
			Statement::Start(start) => {
				let callee = Callee::Function(start.function);
				self.arguments(callee, &start.arguments, Taking::Detached);
			}
			Statement::If { condition, .. } => self.read(condition),
			Statement::Return(Some(operand)) | Statement::Throw(operand) => self.read(operand),
			Statement::AssertionFailed(assertion) => self.read_all(&assertion.operands),
			_ => {}
		}
	}

	fn value(&mut self, value: &Value, target: Option<LocalId>) {
		match value {
			Value::Use(operand) => self.read(operand),
			Value::Is(operand, _) => self.test(operand),
			Value::Closure(function, captures) => {
				self.arguments(Callee::Function(*function), captures, Taking::Closure);
			}
			Value::Slice(operands) => self.read_all(&operands[..]),
			Value::Transform(_, operands) => self.read_all(operands),
			Value::Unary {
				operator: UnaryOperator::Length(purpose),
				operand,
				..
			} => self.length(*purpose, operand, target),
			Value::Unary { operand, .. } => self.read(operand),
			Value::Binary {
				operator,
				left,
				right,
				..
			} => self.binary(*operator, left, right),
			Value::Call(call) => self.call(call, target),
			Value::Start(start) => {
				let callee = Callee::Function(start.function);
				self.arguments(callee, &start.arguments, Taking::Start);
			}
			Value::Record(_) | Value::Array(_) | Value::Tag(..) => self.read_all(value.inputs()),
			Value::Select(_)
			| Value::Arguments
			| Value::Module(_)
			| Value::Observer
			| Value::Source(_)
			| Value::SourceAmong(_) => {}
		}
	}

	fn length(&mut self, purpose: LengthUse, operand: &Operand, target: Option<LocalId>) {
		let Some(place) = operand.place() else { return };
		let is_text = place.value_type(self.code.function) == Some(&Type::String);
		if is_text || purpose == LengthUse::Walk {
			return self.read(operand);
		}
		self.way(place);
		// The test of the index reads the item instead.
		let is_tested = target.is_some_and(|local| {
			self.code.tests.contains(&local) && !self.code.counts.contains(&local)
		});
		if purpose == LengthUse::Value || !is_tested {
			self.look(self.code.part(place).with([SourceStep::Length]));
		}
	}

	fn binary(&mut self, operator: BinaryOperator, left: &Operand, right: &Operand) {
		if operator == BinaryOperator::KeyIndex {
			let table = left.place().expect("the place of a table");
			self.way(table);
			let item = self.code.keyed(table, right);
			self.look(item.with([SourceStep::Present]));
			return self.read(right);
		}
		let is_none = |operand: &Operand| match operand {
			Operand::Constant(constant) => constant.value_type() == Type::None,
			_ => false,
		};
		if is_none(left) || is_none(right) {
			self.test(left);
			return self.test(right);
		}
		if compares(operator) {
			for (bound, index) in [(left, right), (right, left)] {
				let bound = bound.place().filter(|place| place.path.is_empty());
				if let Some(place) = bound.and_then(|place| self.code.bounds.get(&place.local)) {
					let item = self.code.part(place).item(Some(index.clone()));
					self.look(item.with([SourceStep::Present]));
				}
			}
		}
		self.read(left);
		self.read(right);
	}

	fn call(&mut self, call: &Call, target: Option<LocalId>) {
		match call.callee {
			Callee::Builtin(method) if method.observes() => {}
			Callee::Builtin(method) if method.changes_first_argument() => {
				self.collection(method, call, target);
			}
			Callee::Builtin(_) => self.read_all(&call.arguments),
			callee => {
				if let Callee::Indirect(local) = callee {
					self.read(&Operand::Place(local.into()));
				}
				self.arguments(callee, &call.arguments, Taking::Call);
			}
		}
	}

	fn arguments(&mut self, callee: Callee, arguments: &[Operand], taking: Taking) {
		for (position, operand) in arguments.iter().enumerate() {
			let (_, seen) = self.code.parameter(callee, position);
			let receiver = Receiver::Parameter(callee, position);
			let parts = match self.code.argument(operand, taking, seen) {
				Argument::Value => {
					self.read(operand);
					continue;
				}
				Argument::Part(part) => {
					self.way(operand.place().expect("a lent place"));
					vec![part]
				}
				Argument::Gathered(parts) => parts,
			};
			let lent = parts.into_iter().map(|part| Access::Lend(part, receiver));
			self.found.extend(lent);
		}
	}

	/// A built-in that changes a collection. It reads what it gives back, when the code uses it, and
	/// the items that it puts in another order.
	fn collection(&mut self, method: Builtin, call: &Call, target: Option<LocalId>) {
		let change = call.array_change().expect("a validated change");
		let collection = self.code.part(change.place);
		self.way(change.place);
		self.read_all(&call.arguments[1..]);
		let is_used = target.is_some_and(|local| self.code.is_used(local));
		let items = collection.with([SourceStep::Items]);
		let length = collection.with([SourceStep::Length]);
		match method {
			Builtin::ArraySort | Builtin::ArrayReverse => {
				self.look(items.clone());
				self.store(items);
			}
			Builtin::ArraySwap => {
				for index in change.indices {
					let item = collection.item(Some(index.clone()));
					self.look(item.clone());
					self.store(item);
				}
			}
			Builtin::TablePut => {
				let entry = change.value.expect("the entry to put");
				let item = self.code.entry(change.place, entry);
				if is_used {
					self.look(item.with([SourceStep::Present]));
				}
				self.store(item);
				self.store(length);
			}
			Builtin::TableTake => {
				let item = self.code.taken(change.place, &change.indices[0]);
				if is_used {
					self.look(item.clone());
				}
				self.store(item);
				self.store(length);
			}
			_ => {
				if is_used {
					self.look(items.clone());
				}
				self.store(items);
				self.store(length);
			}
		}
	}
}

impl Code<'_> {
	/// The item of a table with this key.
	fn keyed(&self, table: &Place, key: &Operand) -> Part {
		let is_named = match key {
			Operand::Constant(constant) => names_item(&constant.value_type()),
			_ => (key.place())
				.and_then(|place| place.value_type(self.function))
				.is_some_and(names_item),
		};
		self.part(table).item(is_named.then(|| key.clone()))
	}

	/// The item of a table that this entry goes to.
	pub fn entry(&self, table: &Place, entry: &Operand) -> Part {
		self.keyed(table, &self.key(table, entry))
	}

	/// The item of a table at this index.
	pub fn taken(&self, table: &Place, index: &Operand) -> Part {
		let (record, _) = (table.value_type(self.function))
			.and_then(Type::sequence)
			.expect("the place of a table");
		let mut item = table.clone();
		item.path.push(PathStep::Index(index.clone()));
		self.part(table).item(name(record.value_type, item, index))
	}

	/// The value of the item of a map at this index, and the one of the entry that replaces it. The
	/// items of a set have none.
	pub fn values(
		&self,
		table: &Place,
		index: &Operand,
		entry: &Operand,
	) -> Option<(Place, Place)> {
		let (record, _) = table.value_type(self.function).and_then(Type::sequence)?;
		let mut new = entry.place()?.clone();
		let mut old = table.clone();
		old.path.push(PathStep::Index(index.clone()));
		old.push_field(1);
		new.push_field(1);
		matches!(record.value_type, Type::Map(_)).then_some((old, new))
	}

	/// The key of an entry: the whole item of a set, the first part of the one of a map.
	pub fn key(&self, table: &Place, entry: &Operand) -> Operand {
		let is_map = (table.value_type(self.function))
			.and_then(Type::sequence)
			.is_some_and(|(record, _)| matches!(record.value_type, Type::Map(_)));
		match entry.place() {
			Some(place) => {
				let mut key = place.clone();
				if is_map {
					key.push_field(0);
				}
				Operand::Place(key)
			}
			None => entry.clone(),
		}
	}

	/// Whether the steps lead to the same part until the function writes one of their locals.
	pub fn is_lasting(&self, part: &Part) -> bool {
		part.steps.iter().all(|step| match step {
			SourceStep::Item(Operand::Place(item)) => {
				item.path.is_empty() && !self.shared.contains(&item.local)
			}
			_ => true,
		})
	}
}
