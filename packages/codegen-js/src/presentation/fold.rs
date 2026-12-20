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

use super::Presenter;
use crate::tree::{Expression, Statement};

pub fn fold(
	presented: &mut Vec<Statement>,
	mut statement: Statement,
	presenter: &Presenter,
) -> Statement {
	while let Some(Statement::Declare {
		local,
		value: Some(_),
	}) = presented.last()
	{
		let local = *local;
		if !presenter.read_once(local) || !read_first(&statement, local) {
			break;
		}
		if let Some(Statement::Declare { value, .. }) = presented.pop() {
			substitute(&mut statement, local, value);
		}
	}
	statement
}

/// Where the search for a read stands after a part of the statement.
enum Search {
	Found,
	/// A call or a check runs first, or the read runs only on some paths.
	Blocked,
	NotYet,
}

/// Whether the statement reads `local` each time it runs, before any call or check. A loop
/// reads its condition at every round, so nothing folds into it.
fn read_first(statement: &Statement, local: LocalId) -> bool {
	if matches!(statement, Statement::While { .. }) {
		return false;
	}
	for expression in statement.expressions() {
		match search(expression, local) {
			Search::Found => return true,
			Search::Blocked => return false,
			Search::NotYet => {}
		}
	}
	false
}

/// Follows the order of JavaScript: operands from left to right, arguments before their call.
/// The operands that run on some paths only come after those that always run.
fn search(expression: &Expression, local: LocalId) -> Search {
	if matches!(expression, Expression::Local(read) if *read == local) {
		return Search::Found;
	}
	let always = expression.unconditional_operands().len();
	for (index, operand) in expression.operands().into_iter().enumerate() {
		if index >= always {
			let mut reads = Vec::new();
			operand.reads(&mut reads);
			if operand.has_effects() || reads.contains(&local) {
				return Search::Blocked;
			}
			continue;
		}
		match search(operand, local) {
			Search::NotYet => {}
			decided => return decided,
		}
	}
	if expression.is_seen_call() {
		return Search::Blocked;
	}
	Search::NotYet
}

fn substitute(statement: &mut Statement, local: LocalId, mut value: Option<Expression>) {
	for expression in statement.expressions_mut() {
		expression.substitute(local, &mut value);
	}
}
