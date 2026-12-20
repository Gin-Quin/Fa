//! A local given its value on one path becomes one expression:
//!
//! - `let x = a; if (x) { x = b; }` becomes `const x = a && b`: `b` runs only when `a` is true.
//! - `let x = a; if (!x) { x = b; }` becomes `const x = a || b`: `b` runs only when `a` is false.
//! - `let x; if (c) { x = a; } else { x = b; }` becomes `const x = c ? a : b`: one side runs.
//!
//! Each side must be one expression that does not read `x`, which the new form has not yet
//! declared.

use fa_ir::LocalId;

use super::{MAXIMUM_EXPRESSION_DEPTH, Presenter};
use crate::tree::{Expression, Operator, Statement};

/// The declaration that replaces `previous` and `statement`, when they have one of the shapes.
pub fn merge(
	previous: &mut Statement,
	statement: &mut Statement,
	presenter: &mut Presenter,
) -> Option<Statement> {
	let Statement::If {
		condition,
		then_block,
		else_block,
	} = statement
	else {
		return None;
	};
	let (local, merged) = match previous {
		Statement::Declare {
			local,
			value: Some(first),
		} if else_block.is_empty() => {
			let operator = logical_operator(condition, *local)?;
			let second = sole_assignment(then_block, *local)?;
			let depth = presenter.depths[local.index()].max(second.depth());
			if depth >= MAXIMUM_EXPRESSION_DEPTH {
				return None;
			}
			presenter.depths[local.index()] = depth + 1;
			presenter.reads[local.index()] -= 1;
			presenter.assignments[local.index()] -= 1;
			(
				*local,
				Expression::binary(operator, first.take(), second.take()),
			)
		}
		Statement::Declare { local, value: None } if !reads(condition, *local) => {
			let then_value = sole_assignment(then_block, *local)?;
			let else_value = sole_assignment(else_block, *local)?;
			let depth = condition
				.depth()
				.max(then_value.depth())
				.max(else_value.depth());
			if depth >= MAXIMUM_EXPRESSION_DEPTH {
				return None;
			}
			presenter.depths[local.index()] = depth + 1;
			presenter.assignments[local.index()] -= 2;
			let merged = match (then_value.take(), else_value.take()) {
				(Expression::Boolean(true), Expression::Boolean(false)) => condition.take(),
				(Expression::Boolean(false), Expression::Boolean(true)) => {
					condition.take().negated()
				}
				(then_value, else_value) => {
					Expression::conditional(condition.take(), then_value, else_value)
				}
			};
			(*local, merged)
		}
		_ => return None,
	};
	Some(Statement::Declare {
		local,
		value: Some(merged),
	})
}

/// `&&` when the test reads the local, `||` when it reads its negation.
fn logical_operator(condition: &Expression, local: LocalId) -> Option<Operator> {
	match condition {
		_ if condition.reads_local(local) => Some(Operator::And),
		Expression::Not(operand) if operand.reads_local(local) => Some(Operator::Or),
		_ => None,
	}
}

/// The value of the only statement of the block, when it assigns `local` without reading it.
fn sole_assignment(block: &mut [Statement], local: LocalId) -> Option<&mut Expression> {
	match block {
		[Statement::Assign { place, value }]
			if place.local == local && place.path.is_empty() && !reads(value, local) =>
		{
			Some(value)
		}
		_ => None,
	}
}

fn reads(expression: &Expression, local: LocalId) -> bool {
	let mut found = Vec::new();
	expression.reads(&mut found);
	found.contains(&local)
}
