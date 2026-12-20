//! The presentation of section 4 of `design/javascript-output.md`: rewrites of the tree that
//! give the usual forms of JavaScript and keep the order in which calls and checks run.
//!
//! A block is presented from the inside out, one statement at a time: its inner blocks first,
//! then the statement joins the ones before it, where it can take in the temporaries they
//! declare and merge with the last of them.

mod branches;
mod fold;
mod templates;

use fa_ir::{LocalId, Type};

use crate::tree::{Expression, Function, Statement};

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

/// A temporary of type `None` can stand between unrelated optional types. Keep it
/// so a later copy still sees the type that the destination accepts, even in a field.
fn can_fold(value_type: &Type) -> bool {
	match value_type.present() {
		None => false,
		Some(Type::Record(fields)) => fields.iter().all(|field| can_fold(&field.value_type)),
		_ => true,
	}
}

/// The presentation of one function, with the reads and the assignments of each local. Every
/// rewrite keeps the counts exact or above the truth, so a count can only forbid a rewrite.
pub struct Presenter<'program> {
	/// Initializer depth of each pending declaration, updated on each fold or merge.
	depths: Vec<usize>,
	reads: Vec<usize>,
	assignments: Vec<usize>,
	locals: &'program [fa_ir::Local],
}

impl<'program> Presenter<'program> {
	fn of(function: &'program fa_ir::Function, body: &[Statement]) -> Self {
		let mut presenter = Presenter {
			depths: vec![0; function.locals.len()],
			reads: vec![0; function.locals.len()],
			assignments: vec![0; function.locals.len()],
			locals: &function.locals,
		};
		presenter.count(body);
		presenter
	}

	fn count(&mut self, statements: &[Statement]) {
		for statement in statements {
			if let Statement::Declare {
				local,
				value: Some(value),
			} = statement
			{
				self.depths[local.index()] = value.depth();
			}
			if let Statement::Assign { place, .. } = statement {
				self.assignments[place.local.index()] += 1;
			}
			let mut reads = Vec::new();
			if let Some(expression) = statement.expression() {
				expression.reads(&mut reads);
			}
			for local in reads {
				self.reads[local.index()] += 1;
			}
			for block in statement.blocks() {
				self.count(block);
			}
		}
	}

	fn temporary(&self, local: LocalId) -> bool {
		self.locals[local.index()].name.starts_with('%')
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
		for statement in statements {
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

	fn join(&mut self, presented: &mut Vec<Statement>, statement: Statement) {
		let mut statement = fold::fold(presented, statement, self);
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

	/// A temporary that nobody reads loses its name. Its value stays as a statement when it
	/// calls or checks something, so that the call still runs.
	fn drop_unused(&self, statement: Statement) -> Option<Statement> {
		match statement {
			Statement::Declare {
				local,
				value: Some(value),
			} if self.temporary(local)
				&& self.reads[local.index()] == 0
				&& self.assignments[local.index()] == 0 =>
			{
				value.has_effects().then_some(Statement::Expression(value))
			}
			other => Some(other),
		}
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
		*condition = std::mem::replace(test, Expression::Boolean(true)).negated();
		body.remove(0);
	}
}
