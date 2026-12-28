//! The presentation of section 4 of `design/javascript-output.md`: rewrites of the tree that
//! give the usual forms of JavaScript and keep the order in which calls and checks run.
//!
//! A block is presented from the inside out, one statement at a time: its inner blocks first,
//! then the statement joins the ones before it, where it can take in the temporaries they
//! declare and merge with the last of them.

mod branches;
mod fold;
mod templates;

use std::collections::VecDeque;

use fa_ir::{LocalId, Place, Type};

use crate::tree::{Callee, Expression, Function, Statement};

/// Keep both recursive tree walks and the resulting JavaScript well within stack limits.
const MAXIMUM_EXPRESSION_DEPTH: usize = 128;

pub fn present(function: &fa_ir::Function, tree: Function) -> Function {
	let mut presenter = Presenter::of(function, &tree.body);
	let body = presenter.block(tree.body);
	Function {
		id: tree.id,
		body: templates::rewrite(body),
	}
}

/// Keep a plain None leaf visible to a later copy, even inside a record.
fn can_fold(value_type: &Type) -> bool {
	!value_type.recursive_member()
		&& *value_type != Type::None
		&& value_type
			.records()
			.all(|record| record.slots(1).all(|(_, slot)| can_fold(slot)))
}

fn has_parts(value_type: &Type) -> bool {
	value_type.alternatives().iter().any(|alternative| {
		matches!(
			alternative,
			Type::Record(_)
				| Type::Array(..)
				| Type::Set(_)
				| Type::Map(_)
				| Type::Tagged(_)
				| Type::Recursive(_)
		)
	})
}

/// The presentation of one function, with the reads and the assignments of each local. Every
/// rewrite keeps the counts exact or above the truth, so a count can only forbid a rewrite.
pub struct Presenter<'program> {
	/// Initializer depth of each pending declaration, updated on each fold or merge.
	depths: Vec<usize>,
	reads: Vec<usize>,
	/// Position from the end of the block. The fold verifies the read is in that block.
	reader: Vec<usize>,
	assignments: Vec<usize>,
	/// Whether a call can give the local another value, also through a reference to it, or the
	/// local names another place.
	replaced: Vec<bool>,
	locals: &'program [fa_ir::Local],
}

impl<'program> Presenter<'program> {
	fn of(function: &'program fa_ir::Function, body: &[Statement]) -> Self {
		let mut presenter = Presenter {
			depths: vec![0; function.locals.len()],
			reads: vec![0; function.locals.len()],
			reader: vec![0; function.locals.len()],
			assignments: vec![0; function.locals.len()],
			replaced: vec![false; function.locals.len()],
			locals: &function.locals,
		};
		// The name of an import stands for the shared slot. Its value is a snapshot.
		for (local, _) in function.mutable_modules() {
			presenter.assignments[local.index()] += 1;
			presenter.replaced[local.index()] = true;
		}
		presenter.count(body);
		presenter
	}

	fn count(&mut self, statements: &[Statement]) {
		for (position, statement) in statements.iter().rev().enumerate() {
			if let Statement::Declare {
				local,
				value: Some(value),
			} = statement
			{
				self.depths[local.index()] = value.depth();
			}
			let mut reads = Vec::new();
			// A borrow retains its owner. Neither binding can be folded
			// into a later read, even when it has a generated name.
			match statement {
				Statement::Resolve {
					local,
					owner,
					selection,
					..
				} => {
					self.assignments[local.index()] += 1;
					self.assignments[owner.local.index()] += 1;
					self.replaced[local.index()] = true;
					self.replaced[owner.local.index()] = true;
					selection.reads(&mut reads);
					crate::tree::read_indices(owner, &mut reads);
				}
				Statement::Borrow {
					local,
					place,
					guard,
					..
				} => {
					if let Some(guard) = guard {
						guard.reads(&mut reads);
					}
					self.assignments[local.index()] += 1;
					self.assignments[place.local.index()] += 1;
					self.replaced[local.index()] = true;
					self.replaced[place.local.index()] = true;
					crate::tree::read_indices(place, &mut reads);
				}
				Statement::DeferChild { place, .. } | Statement::Finalize { place, .. } => {
					reads.push(place.local);
					crate::tree::read_indices(place, &mut reads);
				}
				Statement::Defer { local, .. }
				| Statement::Drop { local, .. }
				| Statement::Live { local, .. } => {
					self.assignments[local.index()] += 1;
				}
				_ => {}
			}
			if let Statement::Assign { place, .. } = statement {
				self.assignments[place.local.index()] += 1;
				crate::tree::read_indices(place, &mut reads);
			}
			if let Some(expression) = statement.expression() {
				expression.reads(&mut reads);
				self.find_loans(expression);
			}
			for local in reads {
				self.reads[local.index()] += 1;
				self.reader[local.index()] = position;
			}
			for block in statement.blocks() {
				self.count(block);
			}
		}
	}

	/// A call can replace the value that it borrows, and any code the value of a module.
	fn find_loans(&mut self, expression: &Expression) {
		let loaned = match expression {
			Expression::Loan { place, .. } | Expression::Forward(place) => Some(place.local),
			Expression::Call {
				callee: Callee::Expose(_, local),
				..
			} => Some(*local),
			_ => None,
		};
		if let Some(local) = loaned {
			self.replaced[local.index()] = true;
		}
		for operand in expression.operands() {
			self.find_loans(operand);
		}
	}

	fn temporary(&self, local: LocalId) -> bool {
		self.locals[local.index()].name.starts_with('%')
	}

	/// Whether no call can change what a read of this place gives: a variable that keeps its
	/// value, when the parts of this value are private or read later.
	fn keeps(&self, place: &Place, given: bool) -> bool {
		let index = place.local.index();
		place.path.is_empty()
			&& !self.replaced[index]
			&& (given || self.temporary(place.local) || !has_parts(&self.locals[index].value_type))
	}

	/// Whether the local is a temporary that holds one value read in one place.
	fn read_once(&self, local: LocalId) -> bool {
		let index = local.index();
		self.temporary(local)
			&& self.reads[index] == 1
			&& self.assignments[index] == 0
			&& can_fold(&self.locals[index].value_type)
	}

	fn block(&mut self, statements: Vec<Statement>) -> Vec<Statement> {
		let mut presented = Vec::new();
		let mut statements = VecDeque::from(statements);
		while let Some(mut statement) = statements.pop_front() {
			// A constant reads nothing and has no effects. Fold it straight into its reader.
			if let Statement::Declare {
				local,
				value: Some(value),
			} = &statement
				&& value.is_constant()
				&& let Some(reader) = statements.iter_mut().rev().nth(self.reader[local.index()])
				&& fold::into(&mut statement, reader, self)
			{
				continue;
			}
			let statement = self.inner_blocks(statement);
			self.join(&mut presented, statement);
		}
		presented
	}

	fn inner_blocks(&mut self, mut statement: Statement) -> Statement {
		for body in statement.blocks_mut() {
			*body = self.block(std::mem::take(body));
		}
		while_condition(&mut statement);
		statement
	}

	fn join(&mut self, presented: &mut Vec<Statement>, mut statement: Statement) {
		if statement.is_observed() {
			return self.join_observed(presented, statement);
		}
		// A loop reads its condition at every round.
		while !matches!(statement, Statement::While { .. })
			&& let Some(previous) = presented.last_mut()
			&& fold::into(previous, &mut statement, self)
		{
			presented.pop();
		}
		let merged = presented
			.last_mut()
			.and_then(|previous| branches::merge(previous, &mut statement, self));
		match merged {
			Some(merged) => {
				presented.pop();
				self.join(presented, merged);
			}
			None => presented.extend(self.drop_unused(statement)),
		}
	}

	/// A read or a change of an observed place runs no code of the program, so it goes before the
	/// temporaries that it does not need. They still fold into the statement after it.
	fn join_observed(&mut self, presented: &mut Vec<Statement>, mut statement: Statement) {
		let mut later = Vec::new();
		while let Some(mut previous) = presented.pop() {
			if fold::into(&mut previous, &mut statement, self) {
				continue;
			}
			if !self.can_follow(&previous, &statement) {
				presented.push(previous);
				break;
			}
			later.push(previous);
		}
		presented.push(statement);
		presented.extend(later.into_iter().rev());
	}

	/// Whether the declaration can go after the read or the change of an observed place.
	fn can_follow(&self, declaration: &Statement, observed: &Statement) -> bool {
		let Statement::Declare {
			local,
			value: Some(value),
		} = declaration
		else {
			return false;
		};
		let mut needed = Vec::new();
		if let Some(call) = observed.expression() {
			call.reads(&mut needed);
		}
		self.read_once(*local) && !needed.contains(local) && !value.contains(Expression::runs_code)
	}

	/// Drop unread constants. A temporary with effects loses only its name.
	fn drop_unused(&self, mut statement: Statement) -> Option<Statement> {
		if let Statement::Declare {
			local,
			value: Some(value),
		} = &mut statement
			&& self.reads[local.index()] == 0
			&& self.assignments[local.index()] == 0
		{
			if !value.contains(Expression::is_seen_call) {
				return None;
			}
			if self.temporary(*local) {
				return Some(Statement::Expression(value.take()));
			}
		}
		Some(statement)
	}
}

/// `while (true) { if (c) { break; } … }` becomes `while (!c) { … }`. Both forms test `c` at
/// the start of each round, and a `continue` starts a round in both.
fn while_condition(statement: &mut Statement) {
	if let Statement::While {
		label,
		condition,
		body,
	} = statement
		&& matches!(condition, Expression::Boolean(true))
		&& let Some(Statement::If {
			condition: test,
			then_block,
			else_block,
		}) = body.first_mut()
		&& (matches!(test, Expression::Not(_)) || test.depth() < MAXIMUM_EXPRESSION_DEPTH)
		&& else_block.is_empty()
		&& matches!(then_block.as_slice(), [Statement::Break(target)] if target == label)
	{
		*condition = test.take().negated();
		body.remove(0);
	}
}
