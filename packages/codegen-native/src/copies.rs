//! The copies that a function can do without: `design/native-code.md`, section 5.
//!
//! The IR copies an ordinary value for each new owner. Often the previous one ends without another
//! read: its last read gives the value itself. And a local that takes a part of a value that
//! nothing changes only names this part.

use std::iter::{repeat, successors};
use std::mem::replace;

use fa_ir::{
	BinaryOperator, Builtin, Callee, Function, Label, LocalId, Operand, Ownership, PathStep, Place,
	Program, Statement, Type, Value,
};

use crate::layout::Layout;

/// What the generator asks about the locals of a function.
pub struct Copies {
	locals: Vec<Local>,
	/// The locals that each statement reads for the last time, from the last statement to the first.
	last_reads: Vec<Vec<LocalId>>,
}

/// What the statements of a function do with one of its locals.
struct Local {
	/// They alone give the local a value and take it back.
	is_followed: bool,
	/// The value stays the same as long as the local exists.
	is_fixed: bool,
	/// Nothing reads the value after the last statement that names the local.
	is_movable: bool,
	/// Another value can keep a copy of this one, which is a function.
	is_copied: bool,
	/// The local only names a place, whose value stays the same as long as the local exists.
	is_name: bool,
	/// The local that holds the place that this one designates.
	owner: Option<LocalId>,
}

impl Local {
	fn change(&mut self) {
		self.is_fixed = false;
	}

	/// A closure, a task or an observer can read the value after the last statement that names it.
	fn outlast(&mut self) {
		self.is_movable = false;
	}

	fn copy(&mut self) {
		self.is_copied = true;
	}

	fn expose(&mut self) {
		self.change();
		self.outlast();
	}
}

impl Copies {
	/// `statements` are those of the function that the generator writes.
	pub fn of(program: &Program, function: &Function, statements: &[Statement]) -> Self {
		let locals = function.locals.iter().enumerate().map(|(index, local)| {
			let is_owned = local.ownership == Ownership::Owned;
			// Another task can change what a parameter designates while the function waits.
			let is_lent = index < function.parameter_count && function.is_async;
			Local {
				is_followed: is_owned,
				is_fixed: is_owned || local.ownership == Ownership::Borrowed && !is_lent,
				is_movable: is_owned && !local.is_static && Layout::of(&local.value_type).managed,
				is_copied: false,
				is_name: false,
				owner: None,
			}
		});
		let mut copies = Self {
			locals: locals.collect(),
			last_reads: Vec::new(),
		};
		for statement in function.body.all_statements() {
			copies.follow(function, statement);
			copies.follow_inputs(program, function, statement);
		}
		for statement in function.body.all_statements() {
			copies.name(function, statement);
		}
		let nothing = vec![false; function.locals.len()];
		let mut reads = Reads {
			copies: &mut copies,
			kept: nothing.clone(),
			loops: Vec::new(),
		};
		reads.walk(statements, nothing);
		copies
	}

	pub fn is_followed(&self, local: LocalId) -> bool {
		self.locals[local.index()].is_followed
	}

	/// Whether the declaration of a local names the place of its value.
	pub fn is_name(&self, local: LocalId) -> bool {
		self.locals[local.index()].is_name
	}

	/// Whether nothing changes the value of a local.
	pub fn is_fixed(&self, local: LocalId) -> bool {
		self.locals[local.index()].is_fixed
	}

	/// Whether calls only borrow the value of a local.
	pub fn is_lent(&self, local: LocalId) -> bool {
		let local = &self.locals[local.index()];
		local.is_fixed && local.is_movable && !local.is_copied
	}

	/// The locals that the next statement reads for the last time. The generator writes the
	/// statements in the order of the text.
	pub fn next_last_reads(&mut self) -> Vec<LocalId> {
		self.last_reads.pop().expect("each statement once")
	}

	/// A local with those that hold the place that it designates.
	fn owners(&self, local: LocalId) -> impl Iterator<Item = LocalId> {
		successors(Some(local), |local| self.locals[local.index()].owner)
	}

	/// Remembers what happens to a place, for each local that names it.
	fn mark(&mut self, place: &Place, event: fn(&mut Local)) {
		let mut next = Some(place.local);
		while let Some(local) = next {
			let local = &mut self.locals[local.index()];
			event(local);
			next = local.owner;
		}
	}

	fn follow(&mut self, function: &Function, statement: &Statement) {
		match statement {
			Statement::Expose { local, .. } => {
				self.locals[local.index()].is_followed = false;
				self.mark(&(*local).into(), Local::expose);
			}
			Statement::Defer { local, .. } | Statement::Drop { local, .. } => {
				self.mark(&(*local).into(), Local::expose);
			}
			Statement::Finalize { place, .. } | Statement::DeferChild { place, .. } => {
				self.mark(place, Local::expose);
			}
			Statement::Read(path) | Statement::Change(path) => {
				self.mark(&path.source, Local::expose);
			}
			Statement::Assign { place, .. } => self.mark(place, Local::change),
			Statement::Borrow { local, place, .. } => self.designate(*local, place),
			// Such a reference can designate several places, one after the other.
			Statement::Resolve {
				local,
				owner: place,
				..
			}
			| Statement::Reborrow { local, place, .. } => {
				self.mark(place, Local::expose);
				self.designate(*local, place);
				self.locals[local.index()].change();
			}
			Statement::ClearReference(local) => self.locals[local.index()].change(),
			_ => {}
		}
		match (value(statement), statement.declared()) {
			(Some(Value::Use(Operand::Place(place))), Some(local))
				if function.local(local).ownership == Ownership::View =>
			{
				self.designate(local, place);
			}
			(Some(Value::Source(Some(path))), _) => self.mark(&path.source, Local::expose),
			(Some(Value::SourceAmong(places)), _) => {
				(places.iter()).for_each(|place| self.mark(place, Local::expose));
			}
			_ => {}
		}
	}

	/// A reference keeps its first owner: nothing moves out of the places that it selects later.
	fn designate(&mut self, reference: LocalId, place: &Place) {
		(self.locals[reference.index()].owner).get_or_insert(place.local);
	}

	/// Follows the values that a statement gives to a call, to a closure or to a task.
	fn follow_inputs(&mut self, program: &Program, function: &Function, statement: &Statement) {
		let (callee, is_later) = match value(statement) {
			Some(Value::Closure(code, _)) => (Some(Callee::Function(*code)), true),
			_ => (statement.callee(), statement.start().is_some()),
		};
		let parameters: Vec<_> = match callee {
			None | Some(Callee::Builtin(Builtin::ConsoleLog | Builtin::ConsoleError)) => Vec::new(),
			Some(Callee::Function(callee)) => (program.function(callee).parameters().iter())
				.map(|parameter| (parameter.ownership, parameter.is_followed))
				.collect(),
			Some(Callee::Indirect(local)) => (function.signature(local).parameters.iter())
				.map(|parameter| (parameter.ownership, parameter.is_followed))
				.collect(),
			Some(Callee::Builtin(_)) => {
				let changes = (statement.call()).is_some_and(|call| call.array_change().is_some());
				let changed = if changes { 1 } else { statement.inputs().len() };
				vec![(Ownership::Mutable, !changes); changed]
			}
		};
		// What happens to the new local tells whether something keeps its value.
		let is_local =
			statement.declared().is_some() && matches!(value(statement), Some(Value::Use(_)));
		let others = repeat((Ownership::Owned, false));
		let parameters = parameters.into_iter().chain(others);
		for (input, (ownership, is_followed)) in statement.inputs().iter().zip(parameters) {
			let is_changed = ownership == Ownership::Mutable;
			let is_lent = matches!(input, Operand::Borrow(_));
			let is_taken = matches!(input, Operand::Move(_) | Operand::Forward(_));
			for place in places(input) {
				if !is_local
					&& is_function(function, place)
					&& (is_later || callee.is_none_or(|callee| keeps(program, function, callee)))
				{
					self.mark(place, Local::copy);
				}
				if is_changed || is_taken {
					self.mark(place, Local::change);
				}
				if is_followed || is_later && is_lent {
					self.mark(place, Local::outlast);
				}
				// It can give a value back to the place whenever it runs.
				if is_changed && is_later && is_lent {
					self.mark(place, |local| local.is_followed = false);
				}
			}
		}
	}

	/// Finds whether a declaration can name a place instead of a copy of its value.
	fn name(&mut self, function: &Function, statement: &Statement) {
		if let Statement::Borrow { local, place, .. } = statement {
			self.locals[local.index()].is_fixed &= self.keeps_value(place);
			return;
		}
		let (Some(local), Some(Value::Use(Operand::Place(place)))) =
			(statement.declared(), value(statement))
		else {
			return;
		};
		// The last read of a whole local gives its value.
		let is_whole = place.path.is_empty() && self.locals[place.local.index()].is_movable;
		let named = &self.locals[local.index()];
		if named.is_fixed
			&& named.is_movable
			&& self.keeps_value(place)
			&& !is_whole
			&& place.value_type(function) == Some(&function.local(local).value_type)
		{
			self.designate(local, place);
			let named = &mut self.locals[local.index()];
			(named.is_name, named.is_movable) = (true, false);
		}
	}

	/// Whether a place keeps its value as long as its local exists. A part of a text or of an array
	/// has no place of its own, and any handle on a cell can change its contents.
	fn keeps_value(&self, place: &Place) -> bool {
		let mut steps = place.path.iter();
		self.locals[place.local.index()].is_fixed
			&& !steps.any(|step| matches!(step, PathStep::View(_) | PathStep::Contents))
	}

	/// The locals that a statement reads, without its blocks. A reference reads what it designates.
	fn read(&self, statement: &Statement) -> Vec<LocalId> {
		let mut operands: Vec<_> = statement.inputs().iter().collect();
		let mut read = Vec::new();
		let mut named = Vec::new();
		match statement {
			// The previous value of a local ends unread.
			Statement::Assign { place, .. } if !self.is_replaced(place) => named.push(place),
			Statement::Borrow { place, guard, .. } | Statement::Reborrow { place, guard, .. } => {
				named.push(place);
				operands.extend(guard);
			}
			Statement::Resolve {
				owner, selection, ..
			} => {
				named.push(owner);
				operands.push(selection);
			}
			Statement::Finalize { place, .. } | Statement::DeferChild { place, .. } => {
				named.push(place);
			}
			Statement::Read(path) | Statement::Change(path) => {
				named.push(&path.source);
				operands.extend(path.operands());
			}
			Statement::If { condition, .. } => operands.push(condition),
			Statement::Loop {
				parallel: Some(parallel),
				..
			} => read.extend(parallel.inputs()),
			Statement::AssertionFailed(assertion) => operands.extend(&assertion.operands),
			Statement::Expose { local, .. }
			| Statement::Defer { local, .. }
			| Statement::Drop { local, .. }
			| Statement::ClearReference(local) => read.push(*local),
			_ => {}
		}
		if let Some(Callee::Indirect(local)) = statement.callee() {
			read.push(local);
		}
		match value(statement) {
			Some(Value::Select(Some(selected))) => {
				named.extend([&selected.owner, &selected.place]);
				operands.extend(&selected.guard);
			}
			Some(Value::Is(operand, _) | Value::Unary { operand, .. }) => operands.push(operand),
			Some(Value::Binary { left, right, .. }) => operands.extend([left, right]),
			Some(Value::Slice(sides)) => operands.extend(&sides[..]),
			Some(Value::Transform(_, sides)) => operands.extend(sides),
			Some(Value::Source(Some(path))) => {
				named.push(&path.source);
				operands.extend(path.operands());
			}
			Some(Value::SourceAmong(places)) => named.extend(places),
			_ => {}
		}
		while !operands.is_empty() || !named.is_empty() {
			named.extend(operands.drain(..).flat_map(places));
			for place in named.drain(..) {
				read.push(place.local);
				operands.extend(place.indices());
			}
		}
		read.into_iter()
			.flat_map(|local| self.owners(local))
			.collect()
	}

	/// Whether an assignment to a place replaces the whole value of a local.
	fn is_replaced(&self, place: &Place) -> bool {
		place.path.is_empty() && self.locals[place.local.index()].owner.is_none()
	}
}

/// Finds the last reads of the locals.
struct Reads<'a> {
	copies: &'a mut Copies,
	/// What the handlers around a statement read: they can run after any other one.
	kept: Vec<bool>,
	/// The loops around a statement, with what follows a `break` and what follows a `continue`.
	loops: Vec<(Label, [Vec<bool>; 2])>,
}

impl Reads<'_> {
	/// From what the program reads after some statements, tells what it reads before them.
	fn walk(&mut self, statements: &[Statement], after: Vec<bool>) -> Vec<bool> {
		(statements.iter().rev()).fold(after, |after, statement| self.step(statement, after))
	}

	fn step(&mut self, statement: &Statement, mut later: Vec<bool>) -> Vec<bool> {
		match statement {
			Statement::If {
				then_block,
				else_block,
				..
			} => {
				let otherwise = self.walk(&else_block.statements, later.clone());
				later = self.walk(&then_block.statements, later);
				add(&mut later, &otherwise);
			}
			Statement::Loop {
				label,
				parallel,
				body,
			} => {
				let after = later.clone();
				// The next round reads again what this one reads outside of the loop.
				for statement in body.all_statements() {
					for local in self.copies.read(statement) {
						later[local.index()] = true;
					}
				}
				for local in body.all_statements().filter_map(Statement::declared) {
					later[local.index()] = false;
				}
				let mut kept = self.kept.clone();
				if parallel.is_some() {
					add(&mut kept, &later);
				}
				let kept = replace(&mut self.kept, kept);
				self.loops.push((*label, [after, later.clone()]));
				self.walk(&body.statements, later.clone());
				self.loops.pop();
				self.kept = kept;
			}
			Statement::Catch { body, handler, .. } => {
				let handled = self.walk(&handler.statements, later.clone());
				let mut kept = self.kept.clone();
				add(&mut kept, &handled);
				add(&mut later, &handled);
				let kept = replace(&mut self.kept, kept);
				later = self.walk(&body.statements, later);
				self.kept = kept;
			}
			Statement::Break(label) => later = self.after_jump(*label, 0),
			Statement::Continue(label) => later = self.after_jump(*label, 1),
			Statement::Return(_)
			| Statement::Throw(_)
			| Statement::Stop { .. }
			| Statement::AssertionFailed(_) => later.clone_from(&self.kept),
			Statement::Assign { place, .. } if self.copies.is_replaced(place) => {
				later[place.local.index()] = self.kept[place.local.index()];
			}
			_ => {}
		}
		if let (Some(local), Some(Value::Use(operand))) = (statement.declared(), value(statement))
			&& self.copies.locals[local.index()].is_copied
		{
			for place in places(operand) {
				self.copies.mark(place, Local::copy);
			}
		}
		let read = self.copies.read(statement);
		let mut last = Vec::new();
		let grown = match value(statement) {
			Some(Value::Binary {
				operator: BinaryOperator::Concatenate,
				left,
				..
			}) => Some(left),
			_ => None,
		};
		for input in statement.inputs().iter().chain(grown) {
			if let Operand::Place(Place { local, path }) = input
				&& path.is_empty()
				&& self.copies.locals[local.index()].is_movable
				&& !later[local.index()]
				&& read.iter().filter(|&other| other == local).count() == 1
			{
				last.push(*local);
			}
		}
		self.copies.last_reads.push(last);
		for local in read {
			later[local.index()] = true;
		}
		later
	}

	fn after_jump(&self, label: Label, target: usize) -> Vec<bool> {
		let mut around = self.loops.iter().rev();
		let (_, targets) = around
			.find(|(other, _)| *other == label)
			.expect("validated label");
		let mut later = targets[target].clone();
		add(&mut later, &self.kept);
		later
	}
}

/// Adds what another path reads.
fn add(later: &mut [bool], other: &[bool]) {
	for (later, other) in later.iter_mut().zip(other) {
		*later |= other;
	}
}

/// Whether the callee can keep a function that it borrows: in what it gives, or in another value that
/// it receives.
fn keeps(program: &Program, caller: &Function, callee: Callee) -> bool {
	let (count, errors) = match callee {
		Callee::Function(id) => {
			let called = program.function(id);
			(called.parameter_count, &called.errors)
		}
		Callee::Indirect(local) => {
			let signature = caller.signature(local);
			(signature.parameters.len(), &signature.errors)
		}
		Callee::Builtin(_) => return true,
	};
	(0..count)
		.filter_map(|position| callee.parameter(program, caller, position))
		.filter(|(ownership, value_type)| {
			*ownership == Ownership::Mutable || !matches!(value_type, Type::Function(_))
		})
		.map(|(_, value_type)| value_type)
		.chain([callee.result(program, caller)])
		.chain(errors)
		.any(Type::holds_function)
}

fn is_function(owner: &Function, place: &Place) -> bool {
	place.value_type(owner).is_some_and(|value_type| {
		(value_type.alternatives().iter()).any(|part| matches!(part, Type::Function(_)))
	})
}

fn places(operand: &Operand) -> Vec<&Place> {
	match operand {
		Operand::Gather(parts) => parts.iter().map(|part| &part.place).collect(),
		_ => operand.place().into_iter().collect(),
	}
}

fn value(statement: &Statement) -> Option<&Value> {
	match statement {
		Statement::Declare { value, .. } => value.as_ref(),
		Statement::Assign { value, .. } => Some(value),
		_ => None,
	}
}
