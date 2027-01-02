//! Folding a temporary: `const $0 = f(a); const $1 = $0 + b;` becomes `const $1 = f(a) + b;`.
//!
//! The last declaration before a statement folds into it when its local is a temporary read
//! once and never assigned, the read runs every time the statement runs, and no call and no
//! check of the statement runs before the read. Declarations fold one at a time from the last
//! one backwards, each judged on the statement as the previous folds left it. So the calls and
//! the checks run in the order of the IR, whatever shape a merge gave the statement. A local
//! read moves only across folded temporaries, never across an assignment, and no statement of
//! level 0 changes a local of another function.

use std::mem;

use fa_ir::{LocalId, PathStep, Place};

use super::{MAXIMUM_EXPRESSION_DEPTH, Presenter};
use crate::tree::{Callee, Expression, Helper, Operator, Statement};

/// Fold one declaration into its reader. Only a constant can arrive here
/// from farther back than the previous statement.
pub fn into(
	declaration: &mut Statement,
	statement: &mut Statement,
	presenter: &mut Presenter,
) -> bool {
	let Statement::Declare {
		local,
		value: Some(value),
	} = declaration
	else {
		return false;
	};
	// A change must precede even the plain reads of the following statement.
	if !presenter.read_once(*local)
		|| matches!(value, Expression::Caught)
		|| value.contains(|part| part.changed_argument().is_some())
	{
		return false;
	}
	let Some(expression) = statement.expression_mut() else {
		return false;
	};
	let runs = value.contains(Expression::is_seen_call);
	let changes = |place: &Place, given| runs && !presenter.keeps(place, given);
	let Search::Found(read, offset) = search(expression, *local, 0, false, &changes) else {
		return false;
	};
	let depth = offset + presenter.depths[local.index()];
	if depth > MAXIMUM_EXPRESSION_DEPTH {
		return false;
	}
	// The copy needs the original field types to convert integers.
	if let Expression::Copy { target, .. } = read
		&& crate::translate::converts_fields(&presenter.locals[local.index()].value_type, target)
	{
		return false;
	}
	// A function can return an object that it shares, with hidden fields.
	if matches!(read, Expression::Copy { exact: true, .. }) && value.is_call() {
		return false;
	}
	// Copying a literal can drop or reorder effects. An optional read may still
	// share a record, so keep its name for the copy.
	if matches!(read, Expression::Copy { .. })
		&& !value.is_call()
		&& value.contains(|part| part.is_seen_call() || matches!(part, Expression::Optional { .. }))
	{
		return false;
	}
	*read = read.replaced_by(value.take());
	optional(expression, presenter);
	if let Statement::Declare { local, .. } = statement {
		let previous = &mut presenter.depths[local.index()];
		*previous = (*previous).max(depth);
	}
	true
}

/// Both `??` and `?.` read the tested place once instead of twice. The temporary
/// that held it can then fold in turn.
fn optional(expression: &mut Expression, presenter: &mut Presenter) {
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
		left,
		right,
	} = &**condition
	else {
		return;
	};
	let (given, other) = match operator {
		Operator::Equal => (else_value, then_value),
		Operator::NotEqual => (then_value, else_value),
		_ => return,
	};
	let tested = match (&**left, &**right) {
		(Expression::Place(place), Expression::Undefined)
		| (Expression::Undefined, Expression::Place(place)) => place,
		_ => return,
	};
	let result = if matches!(&**given, Expression::Place(place) if place == tested) {
		Expression::binary(Operator::Coalesce, given.take(), other.take())
	} else if matches!(**other, Expression::Undefined) {
		let mut base = &mut **given;
		while let Expression::Optional { base: inner, .. } = base {
			base = inner;
		}
		let Expression::Place(place) = base else {
			return;
		};
		if place.local != tested.local || !place.path.starts_with(&tested.path) {
			return;
		}
		let start = tested.path.len();
		// A view is a call around the place, which `?.` cannot guard.
		if (place.path[start..].iter()).any(|step| matches!(step, PathStep::View(_))) {
			return;
		}
		if place.path.len() > start {
			*base = Expression::Optional {
				base: Box::new(Expression::Place(tested.clone())),
				place: mem::replace(place, tested.local.into()),
				start,
			};
		}
		given.take()
	} else {
		return;
	};
	presenter.reads[tested.local.index()] -= 1;
	*expression = result;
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
/// A call must not move past the read of a place that it `changes`. An argument or a field is
/// only `given`: its parts are read later.
fn search<'tree>(
	expression: &'tree mut Expression,
	local: LocalId,
	offset: usize,
	given: bool,
	changes: &impl Fn(&Place, bool) -> bool,
) -> Search<'tree> {
	// Each call of the closure reads the place again.
	if matches!(expression, Expression::Lent(_)) {
		return Search::NotYet;
	}
	if expression.reads_local(local) {
		return Search::Found(expression, offset);
	}
	if let Expression::Not(read) = expression
		&& read.reads_local(local)
	{
		return Search::Found(expression, offset + 1);
	}
	let given = given && matches!(expression, Expression::Place(_));
	if expression
		.place()
		.is_some_and(|place| changes(place, given))
	{
		return Search::Blocked;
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
	// The printer needs the types of both places.
	let compares_places = matches!(
		expression,
		Expression::Call {
			callee: Callee::Helper {
				helper: Helper::TreeEqual,
				..
			},
			..
		}
	);
	let given = seen_call || matches!(expression, Expression::Object(..));
	for (index, operand) in expression.operands_mut().into_iter().enumerate() {
		match search(operand, local, offset + 1, given, changes) {
			Search::NotYet => {}
			Search::Found(..) if compares_places || short_circuit && index > 0 => {
				return Search::Blocked;
			}
			decided => return decided,
		}
	}
	if seen_call {
		return Search::Blocked;
	}
	Search::NotYet
}
