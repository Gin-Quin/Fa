//! The clauses of a signature (design/checker.md, section 6.7). A precondition is a condition
//! over the parameters: the signature reads it once, the body starts with it, and each call
//! proves it with the values of its arguments.

use fa_parser::{SourceSpan, TypedSyntaxTree};

use crate::check::Checker;
use crate::codes;
use crate::expressions::ConditionOf;
use crate::facts::{Condition, Facts, Side};
use crate::scopes::Body;
use crate::syntax;

pub struct Clause {
	condition: Condition,
	span: SourceSpan,
}

impl<'tree> Checker<'tree> {
	/// Reads the `where` clauses of a signature in the body that holds its parameters, each like
	/// an `assert`: the next clause, then the body of the function, start with it true.
	pub fn preconditions(
		&mut self,
		body: &mut Body<'tree>,
		clauses: Vec<(SourceSpan, usize)>,
	) -> Option<Vec<Clause>> {
		let mut preconditions = Vec::new();
		for (span, index) in clauses {
			if let Some(refused) = syntax::refused_in_clause(self.tree, body, index) {
				self.error(
					codes::INVALID_CLAUSE,
					"A clause is a condition that is never run: it accepts integer and Boolean parameters, literals, comparisons, `not`, `and`, `or` and one constant offset per term, like `i + 1`",
					refused,
				);
				return None;
			}
			body.in_clause = true;
			let (value, when_true, _) = self.condition(body, index, ConditionOf::Where);
			body.in_clause = false;
			body.facts = when_true;
			preconditions.push(Clause {
				condition: value?.condition(),
				span,
			});
		}
		Some(preconditions)
	}
}

impl Clause {
	/// Why a call does not prove the clause, with the sides of its arguments in place of the
	/// parameters, or `None` when the facts never reach its false outcome.
	pub fn failure(
		&self,
		tree: &TypedSyntaxTree,
		name: &str,
		facts: &Facts,
		arguments: &[Side],
	) -> Option<String> {
		let (when_true, when_false) = facts.outcomes(&self.condition.substitute(arguments));
		if !when_false.is_reached() {
			return None;
		}
		let text = tree
			.source
			.get(self.span.start..self.span.end)
			.unwrap_or("where …");
		let clause = text.lines().map(str::trim).collect::<Vec<_>>().join(" ");
		Some(if when_true.is_reached() {
			format!(
				"This call does not prove `{clause}`, which `{name}` asks for: test it first, `assert` it, or declare the same `where`"
			)
		} else {
			format!("This call breaks `{clause}`, which `{name}` asks for: it is always false here")
		})
	}
}
