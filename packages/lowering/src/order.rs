//! A local operand is read when its instruction runs. Preserve its earlier value if
//! evaluating another operand can assign it before then.

use super::Builder;
use fa_checker::checked::{Block, Callee, Expression, ExpressionKind, LocalId, Statement, Visit};

/// Tells whether a write of this local matters, or of a module value that the body does not name.
type Written<'a> = &'a dyn Fn(Option<LocalId>) -> bool;

impl Builder<'_> {
	pub(super) fn writes(&self, expression: &Expression, local: Written) -> bool {
		expression.any(&mut |visit| self.writes_here(visit, local))
	}

	pub(super) fn block_writes(&self, block: &Block, local: Written) -> bool {
		block.any(&mut |visit| self.writes_here(visit, local))
	}

	fn writes_here(&self, visit: Visit, local: Written) -> bool {
		match visit {
			Visit::Expression(Expression {
				kind:
					ExpressionKind::Call {
						callee: Callee::Function(id),
						arguments,
					},
				..
			}) => {
				let f = &self.context.functions[id.0 as usize];
				arguments.iter().zip(f.inputs()).any(|(arg, parameter)| {
					parameter.writes_through && depends_on(arg, &|id| local(Some(id)))
						|| matches!(arg.value_type, fa_checker::checked::Type::Function(_))
				}) || f.body.modules.iter().any(|&(slot, init)| {
					let mut named = self.modules.iter();
					f.body.locals[slot.0 as usize].writes_through
						&& local(named.find(|(_, other)| init == *other).map(|&(id, _)| id))
				})
			}
			Visit::Expression(Expression {
				kind: ExpressionKind::IndirectCall { .. },
				..
			}) => true,
			// Another task can change any module value, and the places of the component.
			Visit::Expression(Expression {
				kind: ExpressionKind::Await(_) | ExpressionKind::Join { .. },
				..
			}) => {
				let places = (0..).map(LocalId).zip(self.source);
				let mut places = places.filter(|(_, place)| place.is_live);
				local(None)
					|| self.modules.iter().any(|&(id, _)| local(Some(id)))
					|| places.any(|(id, _)| local(Some(id)))
			}
			_ => writes_here(visit, local),
		}
	}
}

fn writes_here(visit: Visit, local: Written) -> bool {
	match visit {
		Visit::Statement(
			Statement::Assign { local: target, .. } | Statement::Reuse { local: target, .. },
		) => local(Some(*target)),
		Visit::Expression(Expression {
			kind: ExpressionKind::Call {
				callee: Callee::Builtin(builtin),
				arguments,
			},
			..
		}) if builtin.changes_array() => depends_on(&arguments[0], &|id| local(Some(id))),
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
			depends_on(array, written) || depends_on(&index.operand, written)
		}
		ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => block
			.result
			.as_ref()
			.is_some_and(|result| depends_on(result, written)),
		_ => false,
	}
}
