//! A local operand is read when its instruction runs. Preserve its earlier value if
//! evaluating another operand can assign it before then.

use fa_checker::checked::{Block, Callee, Expression, ExpressionKind, LocalId, Statement, Visit};

pub(super) fn writes(expression: &Expression, local: &dyn Fn(LocalId) -> bool) -> bool {
	expression.any(&mut |visit| writes_here(visit, local))
}

pub(super) fn block_writes(block: &Block, local: &dyn Fn(LocalId) -> bool) -> bool {
	block.any(&mut |visit| writes_here(visit, local))
}

fn writes_here(visit: Visit, local: &dyn Fn(LocalId) -> bool) -> bool {
	match visit {
		Visit::Statement(
			Statement::Assign { local: target, .. } | Statement::Reuse { local: target, .. },
		) => local(*target),
		Visit::Expression(Expression {
			kind: ExpressionKind::Call {
				callee: Callee::Builtin(builtin),
				arguments,
			},
			..
		}) if builtin.changes_array() => depends_on(&arguments[0], &local),
		_ => false,
	}
}

/// A place depends on its root local and on any local it uses as an index.
pub(super) fn depends_on(expression: &Expression, written: &impl Fn(LocalId) -> bool) -> bool {
	match &expression.kind {
		ExpressionKind::Local(local) => written(*local),
		ExpressionKind::Field { object, .. } | ExpressionKind::SharedField { object, .. } => {
			depends_on(object, written)
		}
		ExpressionKind::Index { array, index, .. } => {
			depends_on(array, written) || depends_on(index, written)
		}
		ExpressionKind::Do(block) => block
			.result
			.as_ref()
			.is_some_and(|result| depends_on(result, written)),
		_ => false,
	}
}
