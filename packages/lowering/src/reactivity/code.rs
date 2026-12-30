//! What the names of a function stand for, as parts of the places that can have a source.

mod accesses;

use fa_ir::{
	BinaryOperator, Block, Call, Callee, Constant, Function, FunctionId, Kind, LengthUse, Local,
	LocalId, Operand, Ownership, PathStep, Place, Program, SourceStep, Statement, Type,
	UnaryOperator, Value,
};
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

pub(super) use accesses::{Access, Receiver};

use super::parts::{Part, Reach};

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
	/// The lengths that test an index counted from the end, by the local with the opposite number.
	lowest: HashMap<LocalId, LocalId>,
	/// The locals that the code gives to something else than a comparison or a calculation.
	given: HashSet<LocalId>,
	/// The data of the errors that no handler looks at.
	ignored: HashSet<LocalId>,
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
			lowest: HashMap::default(),
			given: HashSet::default(),
			ignored: HashSet::default(),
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
				|| parameter.is_followed
		});
		code.shared.extend(shared.map(|(local, _)| local));
		for statement in function.body.all_statements() {
			code.note(statement, &moved);
		}
		code.count_results();
		if !code.bounds.is_empty() {
			code.note_ignored(&function.body, false);
		}
		code
	}

	fn note_ignored(&mut self, block: &Block, is_ignored: bool) {
		for statement in &block.statements {
			match statement {
				Statement::If {
					then_block,
					else_block,
					..
				} => {
					self.note_ignored(then_block, is_ignored);
					self.note_ignored(else_block, is_ignored);
				}
				Statement::Loop { body, .. } => self.note_ignored(body, is_ignored),
				Statement::Catch {
					body,
					error,
					handler,
				} => {
					let mut is_named = false;
					let mut code = handler.clone();
					code.each_local(&mut |local| is_named |= local == error);
					self.note_ignored(body, !is_named);
					self.note_ignored(handler, is_ignored);
				}
				Statement::Throw(error) if is_ignored => {
					let error = error.place().and_then(|place| self.definition(place.local));
					if let Some(Value::Tag(_, Some(data))) = error {
						self.ignored.extend(data.place().map(|place| place.local));
					}
				}
				_ => {}
			}
		}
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
			Value::Unary {
				operator: UnaryOperator::Negate,
				operand: Operand::Place(length),
				..
			} if self.bounds.contains_key(&length.local) => {
				self.lowest.insert(target, length.local);
			}
			Value::Record(_) => {}
			_ => {
				let given = value.inputs().iter().filter_map(Operand::place);
				self.given.extend(given.map(|place| place.local));
			}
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
				returned = selected.map(|selected| self.owner(owner, selection).join(selected));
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

	/// The owner of a selection, as the function that selected a part of it sees it.
	fn owner(&self, owner: &Place, selection: &Place) -> Part {
		let part = self.part(owner);
		match (
			owner.value_type(self.function),
			selection.value_type(self.function),
		) {
			(Some(given), Some(Type::Selection(seen))) => part.seen_as(given, &seen.owner),
			_ => part,
		}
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
				// Nothing follows what a cell holds.
				PathStep::AsArray | PathStep::AsSet | PathStep::AsMap | PathStep::Contents => {
					return;
				}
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
			if field.is_state || self.is_shared_state(place, position - 1) {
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

	/// Whether this step reads a field common to several objects, and one of them declares it with
	/// `state`.
	fn is_shared_state(&self, place: &Place, position: usize) -> bool {
		let PathStep::Shared { tags, name } = &place.path[position] else {
			return false;
		};
		let mut owner = place.clone();
		owner.path.truncate(position);
		let owner = owner.value_type(self.function).map(Type::unfold);
		let field = |tag: &String| owner?.tagged_field(tag, name);
		let mut fields = tags.iter().filter_map(field);
		fields.any(|(record, index)| record.fields[index].is_state)
	}

	/// Whether the code names the local after its declaration.
	fn is_used(&self, result: LocalId) -> bool {
		self.results.get(&result).is_some_and(|count| *count > 1)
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

	pub fn is_foreign(&self, function: FunctionId) -> bool {
		self.program.function(function).foreign().is_some()
	}

	/// The places that the call of a C function changes. No code of the program tells it.
	pub fn changed_by_c(&self, call: &Call) -> impl Iterator<Item = Part> {
		let is_foreign = match call.callee {
			Callee::Function(function) => self.is_foreign(function),
			_ => false,
		};
		let lent = call.arguments.iter().filter_map(|argument| match argument {
			Operand::Borrow(place) => Some(self.part(place)),
			_ => None,
		});
		lent.filter(move |_| is_foreign)
	}

	/// A parameter of a function or of a function value.
	pub fn parameter(&self, callee: Callee, position: usize) -> (Ownership, &Type) {
		let parameter = callee.parameter(self.program, self.function, position);
		parameter.expect("the function of a program")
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
				let (_, seen) = seen.array().expect("a gathered list");
				let parts = items.iter().map(|item| {
					let given = item.place.value_type(self.function).expect("a valid place");
					let given = match item.spread {
						true => given.sequence().expect("a spread collection").1,
						false => given,
					};
					self.part(&item.place).seen_as(given, seen)
				});
				return Argument::Gathered(parts.collect());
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
