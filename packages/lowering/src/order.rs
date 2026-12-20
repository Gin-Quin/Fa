//! A local operand is read when its instruction runs. Preserve its earlier value if
//! evaluating another operand can assign it before then.

use fa_checker::checked::{Block, Expression, ExpressionKind, LocalId, Statement, TemplatePart};

pub(super) fn writes(expression: &Expression, local: LocalId) -> bool {
	use ExpressionKind::*;
	let changes = |value: &Expression| writes(value, local);
	match &expression.kind {
		Integer(_) | Float(_) | Boolean(_) | String(_) | None | Local(_) | Is { .. } => false,
		Negate { operand, .. } | Not(operand) | ToFloat(operand) | ToInteger(operand) => {
			changes(operand)
		}
		Tag(_, data) => data.as_deref().is_some_and(changes),
		Field { object, .. } => changes(object),
		Object(parts) => parts.iter().any(|part| changes(part.evaluated())),
		Arithmetic { left, right, .. }
		| Concatenate { left, right }
		| And { left, right }
		| Or { left, right }
		| Fallback { left, right } => changes(left) || changes(right),
		Comparison { first, rest } => {
			changes(first) || rest.iter().any(|(_, value)| changes(value))
		}
		Call { arguments, .. } => arguments.iter().any(changes),
		Template(parts) => parts
			.iter()
			.any(|part| matches!(part, TemplatePart::Expression(value) if changes(value))),
		If {
			condition,
			then_block,
			else_block,
		} => {
			changes(condition)
				|| block_writes(then_block, local)
				|| else_block
					.as_ref()
					.is_some_and(|block| block_writes(block, local))
		}
		Do(block) | Loop { body: block } => block_writes(block, local),
	}
}

/// The local whose place an expression reads: a local, or a field below one.
pub(super) fn root(expression: &Expression) -> Option<LocalId> {
	match &expression.kind {
		ExpressionKind::Local(local) => Some(*local),
		ExpressionKind::Field { object, .. } => root(object),
		_ => None,
	}
}

pub(super) fn block_writes(block: &Block, local: LocalId) -> bool {
	use Statement::*;
	block.statements.iter().any(|statement| match statement {
		Assign {
			local: target,
			value,
			..
		} => *target == local || writes(value, local),
		Declare { value, .. }
		| Expression(value)
		| Return(Some(value))
		| Break(Some(value))
		| Assert {
			condition: value, ..
		} => writes(value, local),
		For { range, body, .. } => {
			writes(&range.start, local)
				|| range.end.as_ref().is_some_and(|end| writes(end, local))
				|| block_writes(body, local)
		}
		While { condition, body } => writes(condition, local) || block_writes(body, local),
		Break(None) | Continue | Return(None) => false,
	}) || block
		.result
		.as_ref()
		.is_some_and(|value| writes(value, local))
}
