//! Folding a temporary: `const $0 = f(a); const $1 = $0 + b;` becomes `const $1 = f(a) + b;`.
//!
//! The last declaration before a statement folds into it when its local is a temporary read
//! once and never assigned, the read runs every time the statement runs, and no call and no
//! check of the statement runs before the read. Declarations fold one at a time from the last
//! one backwards, each judged on the statement as the previous folds left it. So the calls and
//! the checks run in the order of the IR, whatever shape a merge gave the statement. A local
//! read moves only across folded temporaries, never across an assignment, and no statement of
//! level 0 changes a local of another function.

use fa_ir::LocalId;

use super::{MAXIMUM_EXPRESSION_DEPTH, Presenter};
use crate::tree::{Expression, Operator, Statement};

pub fn fold(
	presented: &mut Vec<Statement>,
	mut statement: Statement,
	presenter: &mut Presenter,
) -> Statement {
	// A loop reads its condition at every round, so nothing folds into it.
	if matches!(statement, Statement::While { .. }) {
		return statement;
	}
	while let Some(Statement::Declare {
		local,
		value: Some(value),
	}) = presented.last_mut()
		&& presenter.read_once(*local)
		&& let Some(expression) = statement.expression_mut()
		&& let Search::Found(read, offset) = search(expression, *local, 0)
	{
		let depth = offset + presenter.depths[local.index()];
		if depth > MAXIMUM_EXPRESSION_DEPTH {
			break;
		}
		// Copying a literal can drop or reorder its fields. Keep their calls and checks in place.
		if matches!(read, Expression::Copy { .. })
			&& !matches!(value, Expression::Call { .. })
			&& value.has_effects()
		{
			break;
		}
		*read = read.replaced_by(std::mem::replace(value, Expression::Undefined));
		presented.pop();
		if let Statement::Declare { local, .. } = &statement {
			let previous = &mut presenter.depths[local.index()];
			*previous = (*previous).max(depth);
		}
		if let Some(expression) = statement.expression_mut() {
			coalesce(expression, presenter);
		}
	}
	statement
}

/// `p === undefined ? other : p` and `p !== undefined ? p : other` become `p ?? other`, once
/// the test of the conditional that a merge made has folded in. Both forms read `p` first, then
/// run `other` only when `p` is `undefined`, which a value of Fa is rather than `null`. Reading
/// a place has no effect, so reading `p` once instead of twice changes nothing but the count,
/// which may let the temporary that holds `p` fold in turn.
fn coalesce(expression: &mut Expression, presenter: &mut Presenter) {
	let Expression::Conditional {
		condition,
		then_value,
		else_value,
	} = expression
	else {
		return;
	};
	let Expression::Binary {
		operator,
		left: tested,
		right: none,
	} = &**condition
	else {
		return;
	};
	let (given, other) = match operator {
		Operator::Equal => (else_value, then_value),
		Operator::NotEqual => (then_value, else_value),
		_ => return,
	};
	let (Expression::Place(tested), Expression::Place(place), Expression::Undefined) =
		(&**tested, &**given, &**none)
	else {
		return;
	};
	if tested != place {
		return;
	}
	presenter.reads[place.local.index()] -= 1;
	let given = std::mem::replace(&mut **given, Expression::Undefined);
	let other = std::mem::replace(&mut **other, Expression::Undefined);
	*expression = Expression::binary(Operator::Coalesce, given, other);
}

/// The read and its distance from the root, or why the search has not reached it.
enum Search<'tree> {
	Found(&'tree mut Expression, usize),
	Blocked,
	NotYet,
}

/// Follows the order of JavaScript: operands from left to right, arguments before their call.
/// The operands that run on some paths only come after those that always run.
/// A read under a `!` is found with its `!`, which the value it receives may absorb.
fn search(expression: &mut Expression, local: LocalId, offset: usize) -> Search<'_> {
	if expression.reads_local(local) {
		return Search::Found(expression, offset);
	}
	if let Expression::Not(read) = expression
		&& read.reads_local(local)
	{
		return Search::Found(expression, offset + 1);
	}
	let seen_call = expression.is_seen_call();
	let short_circuit = matches!(
		expression,
		Expression::Conditional { .. }
			| Expression::Binary {
				operator: Operator::And | Operator::Or | Operator::Coalesce,
				..
			}
	);
	for (index, operand) in expression.operands_mut().into_iter().enumerate() {
		match search(operand, local, offset + 1) {
			Search::NotYet => {}
			Search::Found(..) if short_circuit && index > 0 => return Search::Blocked,
			decided => return decided,
		}
	}
	if seen_call {
		return Search::Blocked;
	}
	Search::NotYet
}
