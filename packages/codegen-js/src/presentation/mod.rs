//! The presentation of section 4 of `design/javascript-output.md`: rewrites of the tree that
//! give the usual forms of JavaScript and keep the order in which calls and checks run.
//!
//! A block is presented from the inside out, one statement at a time: its inner blocks first,
//! then the statement joins the ones before it, where it can take in the temporaries they
//! declare and merge with the last of them.

mod branches;
mod fold;
mod templates;

use fa_ir::LocalId;

use crate::tree::{Expression, Function, Statement};

pub fn present(function: &fa_ir::Function, tree: Function) -> Function {
	let mut presenter = Presenter::of(function, &tree.body);
	let body = presenter.block(tree.body);
	Function {
		id: tree.id,
		body: templates::rewrite(body),
	}
}

/// The presentation of one function, with the reads and the assignments of each local. Every
/// rewrite keeps the counts exact or above the truth, so a count can only forbid a rewrite.
pub struct Presenter {
	reads: Vec<usize>,
	assignments: Vec<usize>,
	/// Whether the lowering made the local: only a temporary disappears into its use.
	temporary: Vec<bool>,
}

impl Presenter {
	fn of(function: &fa_ir::Function, body: &[Statement]) -> Presenter {
		let mut presenter = Presenter {
			reads: vec![0; function.locals.len()],
			assignments: vec![0; function.locals.len()],
			temporary: function
				.locals
				.iter()
				.map(|local| local.name.starts_with('%'))
				.collect(),
		};
		presenter.count(body);
		presenter
	}

	fn count(&mut self, statements: &[Statement]) {
		for statement in statements {
			if let Statement::Assign { local, .. } = statement {
				self.assignments[local.index()] += 1;
			}
			let mut reads = Vec::new();
			for expression in statement.expressions() {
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

	/// Whether the local is a temporary that holds one value read in one place.
	fn read_once(&self, local: LocalId) -> bool {
		let index = local.index();
		self.temporary[index] && self.reads[index] == 1 && self.assignments[index] == 0
	}

	fn block(&mut self, statements: Vec<Statement>) -> Vec<Statement> {
		let mut presented = Vec::new();
		for statement in statements {
			let statement = self.inner_blocks(statement);
			self.join(&mut presented, statement);
		}
		presented
	}

	fn inner_blocks(&mut self, statement: Statement) -> Statement {
		match statement {
			Statement::If {
				condition,
				then_block,
				else_block,
			} => Statement::If {
				condition,
				then_block: self.block(then_block),
				else_block: self.block(else_block),
			},
			Statement::While {
				label,
				condition,
				body,
			} => while_condition(Statement::While {
				label,
				condition,
				body: self.block(body),
			}),
			other => other,
		}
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
			} if self.temporary[local.index()]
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
fn while_condition(statement: Statement) -> Statement {
	let Statement::While {
		label,
		condition: Expression::Boolean(true),
		body,
	} = statement
	else {
		return statement;
	};
	let mut statements = body.into_iter();
	match statements.next() {
		Some(Statement::If {
			condition,
			then_block,
			else_block,
		}) if else_block.is_empty()
			&& matches!(then_block.as_slice(), [Statement::Break(target)] if *target == label) =>
		{
			Statement::While {
				label,
				condition: condition.negated(),
				body: statements.collect(),
			}
		}
		first => Statement::While {
			label,
			condition: Expression::Boolean(true),
			body: first.into_iter().chain(statements).collect(),
		},
	}
}
