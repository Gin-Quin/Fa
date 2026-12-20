//! A local given its value on one path becomes one expression:
//!
//! - `let x = a; if (x) { x = b; }` becomes `const x = a && b`: `b` runs only when `a` is true.
//! - `let x = a; if (!x) { x = b; }` becomes `const x = a || b`: `b` runs only when `a` is false.
//! - `let x; if (c) { x = a; } else { x = b; }` becomes `const x = c ? a : b`: one side runs.
//!
//! Each side must be one expression that does not read `x`, which the new form has not yet
//! declared.

use std::mem;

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
				Expression::binary(operator, take(first), take(second)),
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
			let merged = Expression::Conditional {
				condition: Box::new(take(condition)),
				then_value: Box::new(take(then_value)),
				else_value: Box::new(take(else_value)),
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
		Expression::Local(read) if *read == local => Some(Operator::And),
		Expression::Not(operand) if matches!(**operand, Expression::Local(read) if read == local) => {
			Some(Operator::Or)
		}
		_ => None,
	}
}

/// The value of the only statement of the block, when it assigns `local` without reading it.
fn sole_assignment(block: &mut [Statement], local: LocalId) -> Option<&mut Expression> {
	match block {
		[
			Statement::Assign {
				local: target,
				value,
			},
		] if *target == local && !reads(value, local) => Some(value),
		_ => None,
	}
}

fn reads(expression: &Expression, local: LocalId) -> bool {
	let mut found = Vec::new();
	expression.reads(&mut found);
	found.contains(&local)
}

/// Moves an expression out of a statement that the caller throws away.
fn take(expression: &mut Expression) -> Expression {
	mem::replace(expression, Expression::Boolean(false))
}
