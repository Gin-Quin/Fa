//! The places that a statement uses, and those that a pending task or an observer forbids.

use std::collections::BTreeSet;

use fa_ir::{
	ArrayStorage, Builtin, Callee, FunctionId, LocalId, Operand, Ownership, Place, Statement, Type,
	Value,
};

use super::super::flow::Point;
use super::super::{places, value};
use super::code::{Closure, Root, Spot};
use super::walk::{State, Walk};
use super::{Access, Loan, Problem, Refusal};

/// What a statement does with a place.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Act {
	Read,
	Change,
	/// A call that waits changes its own copy, which the place takes back at the end.
	ChangeCopy,
	/// The local names another slice.
	Rename,
	Move,
}

/// A place, what the statement does with it, and the input that names it.
type Use = (Spot, Act, Option<usize>);

/// The parts of a place that a call can change.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Changes {
	None,
	All,
	/// The value of a new key, or of one that the table has: the others stay in their place.
	Item,
	/// A new item, when the others stay in their place.
	Added,
	/// Those of the parameter that receives it.
	Of(FunctionId, usize),
}

impl<'ir> Walk<'_, 'ir> {
	pub fn changed(&self, place: &Place, changes: Changes) -> impl Iterator<Item = (Spot, Act)> {
		let lent = self.code.spot(place);
		let parts = match changes {
			Changes::None => Vec::new(),
			Changes::All => vec![(lent, Act::Change)],
			Changes::Item => vec![(lent.content(), Act::Change)],
			Changes::Added => vec![(lent.added(), Act::Change)],
			Changes::Of(function, position) => {
				let summary = &self.summaries[function.index()];
				let changes = self.lent_parts(place, (function, position), &summary.changes);
				(changes.map(|(given, own)| (given, summary.act(own)))).collect()
			}
		};
		parts.into_iter()
	}

	/// The parts of a place that a function names as these parts of its parameter, with each one.
	pub fn lent_parts<'a>(
		&self,
		place: &Place,
		(function, position): (FunctionId, usize),
		parts: &'a BTreeSet<Spot>,
	) -> impl Iterator<Item = (Spot, &'a Spot)> {
		let expected = &self.code.program.function(function).locals[position].value_type;
		let given = self.code.given(place, expected);
		let parameter = Root::Local(LocalId(position as u32));
		let parts = parts.iter().filter(move |part| part.root == parameter);
		parts.map(move |part| (self.part(function, given.clone(), part), part))
	}

	/// The uses that a pending task or an observer forbids.
	pub fn conflicts(&mut self, here: Point, statement: &Statement, state: &State) {
		if state.is_empty() {
			return;
		}
		let mut accesses = self.accesses(statement);
		if accesses.is_empty() {
			return;
		}
		// Who has a derived value with its observer can compute it again.
		let computed = accesses
			.iter()
			.filter(|(spot, ..)| !self.code.is_computed(spot));
		let sources = computed.flat_map(|(spot, ..)| self.sources(spot.root, state));
		let read = sources.flat_map(|source| match source {
			Loan::Place { spot, .. } => vec![spot],
			Loan::Sources(value) => {
				let parameters = self.code.sources.get(&value).into_iter().flatten();
				let places = parameters.map(|&parameter| Spot::whole(Root::Local(parameter)));
				places.collect()
			}
			Loan::Held(_) => Vec::new(),
		});
		let read: Vec<_> = read.map(|spot| (spot, Act::Read, None)).collect();
		accesses.extend(read);
		let is_refused = |access, act| match access {
			Access::Read => act != Act::Read,
			Access::Change => true,
			// Nothing runs an observer of this function after its result.
			Access::Follow => match act {
				Act::Read | Act::Change => false,
				Act::ChangeCopy | Act::Rename => true,
				Act::Move => !matches!(statement, Statement::Return(_)),
			},
			Access::Rewrite => false,
		};
		// Most statements do nothing that an observer refuses, whatever the number of observers.
		let refused = Access::ALL.map(|access| {
			let refused = accesses
				.iter()
				.filter(|(_, act, _)| is_refused(access, *act));
			refused.collect::<Vec<_>>()
		});
		if refused.iter().all(Vec::is_empty) {
			return;
		}
		for (loan, &began) in state.values().flat_map(|loans| loans.iter()) {
			let Some(access) = loan.access() else {
				continue;
			};
			let mut uses = refused[access as usize].iter();
			let conflict = uses.find(|(used, ..)| self.uses(loan, used));
			if let Some((used, act, input)) = conflict {
				self.refusals.push(Refusal {
					problem: match (access, act) {
						(Access::Follow, Act::ChangeCopy) => Problem::Copied,
						(Access::Follow, Act::Rename) => Problem::Renamed,
						_ => Problem::Used,
					},
					point: here,
					input: *input,
					spot: Some(match loan {
						Loan::Place { spot, .. } => spot.clone(),
						_ => used.clone(),
					}),
					access,
					began,
				});
			}
		}
	}

	/// Whether the task or the observer can use a part of the place.
	pub fn uses(&self, loan: &Loan, place: &Spot) -> bool {
		match loan {
			Loan::Place { spot, .. } => spot.overlaps(place),
			Loan::Sources(value) => matches!(place.root, Root::Local(local)
				if (self.code.sources.get(value)).is_some_and(|sources| sources.contains(&local))),
			Loan::Held(_) => false,
		}
	}

	/// The loans of a task that uses the derived value: it reads what this value reads.
	pub fn sources(&self, value: Root, state: &State) -> Vec<Loan> {
		if !self.code.is_derived(value) {
			return Vec::new();
		}
		if let Root::Module(module) = value {
			let reads = self.module_reads(module).skip(1);
			let reads = reads.map(|module| Spot::whole(Root::Module(module)));
			return reads.map(|spot| Loan::given(spot, Access::Read)).collect();
		}
		let held = state.get(&Some(value)).into_iter();
		let sources = held.flat_map(|loans| loans.keys()).map(|loan| match loan {
			Loan::Place { spot, .. } => Loan::given(spot.clone(), Access::Read),
			Loan::Held(parameter) | Loan::Sources(parameter) => Loan::Sources(*parameter),
		});
		sources.collect()
	}

	/// The places that the statement uses, what it does with them, and the input that names each
	/// one. A new name for a place does not use it.
	pub fn accesses(&self, statement: &Statement) -> Vec<Use> {
		let code = self.code;
		let mut found = Vec::new();
		if let Statement::Reborrow { local, .. }
		| Statement::Resolve {
			local,
			rebind: true,
			..
		}
		| Statement::ClearReference(local) = statement
			&& code.is_slice(&(*local).into())
		{
			found.push((Spot::whole(Root::Local(*local)), Act::Rename, None));
		}
		let mut add = |place: &Place, act, input| {
			found.push((code.spot(place), act, input));
			for index in place.indices().filter_map(Operand::place) {
				found.push((code.spot(index), Act::Read, input));
			}
		};
		match statement {
			Statement::Defer { .. } | Statement::Drop { .. } | Statement::Finalize { .. } => {
				return found;
			}
			Statement::Declare { local, .. }
				if code.function.local(*local).ownership == Ownership::View =>
			{
				return found;
			}
			Statement::Assign { place, .. } => add(place, Act::Change, None),
			_ => {}
		}
		for place in places::reads(statement)
			.into_iter()
			.filter_map(Operand::place)
		{
			add(place, Act::Read, None);
		}
		let is_closure = matches!(value(statement), Some(Value::Closure(..)));
		let callee = statement.callee();
		let waits = self.waits(statement);
		let mut changed = Vec::new();
		for (position, input) in statement.inputs().iter().enumerate() {
			match input {
				Operand::Borrow(_) if is_closure => {}
				Operand::Move(place) => add(place, Act::Move, Some(position)),
				_ => {
					let changes = match callee {
						Some(callee) if code.mode(statement, position) == Ownership::Mutable => {
							self.argument_changes(callee, position, input)
						}
						_ => Changes::None,
					};
					let places = match input {
						Operand::Copy(place) => vec![place],
						_ => code.lent(input),
					};
					let in_copy = waits
						&& (code.is_converted(statement, position)
							|| callee.is_some_and(|callee| self.changes_copy(callee, position)));
					for place in places {
						add(place, Act::Read, Some(position));
						changed.extend(self.changed(place, changes).map(|(spot, act)| {
							let act = if in_copy { Act::ChangeCopy } else { act };
							(spot, act, Some(position))
						}));
					}
				}
			}
		}
		found.extend(changed);
		if let Some(callee) = callee {
			let arguments: Vec<_> = statement.inputs().iter().collect();
			for (position, argument) in arguments.iter().enumerate() {
				self.captured(argument.place(), Some(position), &mut found);
			}
			if let Callee::Indirect(local) = callee {
				self.captured(Some(&local.into()), None, &mut found);
			}
			let changes = self.callee_changes(callee, &arguments).into_iter();
			found.extend(changes.map(|(spot, act)| (spot, act, None)));
		}
		found
	}

	/// The functions that the statement puts in an element, or gives to the code that does. They are
	/// the event handlers of a component: they run later, at any wait.
	pub fn handlers(&self, statement: &'ir Statement) -> Vec<Closure<'ir>> {
		if let Statement::Assign {
			value: Value::Closure(id, captures),
			..
		} = statement
		{
			return vec![(*id, captures)];
		}
		let is_name = matches!(statement, Statement::Declare { local, .. }
			if self.code.closure(&(*local).into()).is_some());
		if is_name || statement.callee().is_some() {
			return Vec::new();
		}
		let places = statement.inputs().iter().filter_map(Operand::place);
		let closures = places.filter_map(|place| self.code.closure(place));
		closures.map(|(_, closure)| closure).collect()
	}

	/// The places of this function that a handler changes.
	pub fn handled(&self, handler: Closure) -> Vec<Spot> {
		let mut found = Vec::new();
		self.captured_by(handler, None, &mut found);
		let changed = found.into_iter().filter_map(|(spot, act, _)| {
			let is_own = self.code.module(spot.root).is_none();
			(is_own && act != Act::Read).then_some(spot)
		});
		changed.collect()
	}

	/// Whether other code can run before the end of what the statement calls or starts.
	fn waits(&self, statement: &Statement) -> bool {
		let Some(call) = statement.call().filter(|call| !call.blocks) else {
			return statement.start().is_some();
		};
		match call.callee {
			Callee::Function(id) => self.code.program.function(id).is_async,
			Callee::Indirect(local) => self.code.function.signature(local).is_async,
			Callee::Builtin(_) => false,
		}
	}

	/// Whether the array never moves its items when it receives another one.
	fn keeps_items(&self, array: &Operand) -> bool {
		let ty = array
			.place()
			.and_then(|place| place.value_type(self.code.function));
		let mut alternatives = ty.into_iter().flat_map(Type::alternatives);
		alternatives.any(|ty| {
			matches!(
				ty,
				Type::Array(
					_,
					ArrayStorage::Growing | ArrayStorage::Inline(_) | ArrayStorage::Pool
				)
			)
		})
	}

	/// What the callee does to the place of an argument that it can change.
	fn argument_changes(&self, callee: Callee, position: usize, input: &Operand) -> Changes {
		match callee {
			Callee::Function(id) => Changes::Of(id, position),
			Callee::Indirect(local) => match self.code.closure(&local.into()) {
				Some((_, (id, captures))) => Changes::Of(id, captures.len() + position),
				None => Changes::All,
			},
			Callee::Builtin(Builtin::TablePut) => Changes::Item,
			Callee::Builtin(Builtin::ArrayPush | Builtin::PoolAdd) if self.keeps_items(input) => {
				Changes::Added
			}
			Callee::Builtin(_) => Changes::All,
		}
	}

	/// The places that a function given to a call captured.
	pub fn captured(&self, function: Option<&Place>, input: Option<usize>, found: &mut Vec<Use>) {
		if let Some((_, closure)) = function.and_then(|place| self.code.closure(place)) {
			self.captured_by(closure, input, found);
		}
	}

	fn captured_by(&self, (id, captures): Closure, input: Option<usize>, found: &mut Vec<Use>) {
		for (position, capture) in captures.iter().enumerate() {
			if let Operand::Borrow(place) = capture {
				found.push((self.code.spot(place), Act::Read, input));
				let changed = self.changed(place, Changes::Of(id, position));
				found.extend(changed.map(|(spot, act)| (spot, act, input)));
				self.captured(Some(place), input, found);
			}
		}
	}

	/// The values of the modules that a call changes, itself or through a function given to it.
	pub fn callee_changes(&self, callee: Callee, arguments: &[&Operand]) -> Vec<(Spot, Act)> {
		let mut functions = Vec::new();
		let mut pending = Vec::new();
		match callee {
			Callee::Function(id) => functions.push(id),
			Callee::Indirect(local) => pending.push(local.into()),
			Callee::Builtin(_) => return Vec::new(),
		}
		pending.extend(
			arguments
				.iter()
				.filter_map(|argument| argument.place().cloned()),
		);
		while let Some(place) = pending.pop() {
			if let Some((_, (id, captures))) = self.code.closure(&place) {
				functions.push(id);
				pending.extend(captures.iter().filter_map(Operand::place).cloned());
			}
		}
		let changes = functions.iter().flat_map(|id| {
			let summary = &self.summaries[id.index()];
			(summary.changes.iter()).map(|spot| (spot.clone(), summary.act(spot)))
		});
		let changes = changes.filter(|(spot, _)| matches!(spot.root, Root::Module(_)));
		let changes = changes.map(|(mut spot, act)| {
			spot.root = self.code.root(spot.root);
			(spot, act)
		});
		changes.collect()
	}
}
