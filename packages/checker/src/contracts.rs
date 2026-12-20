//! The clauses of a signature (design/checker.md, section 6.7). A clause is a condition over
//! the parameters, and `result` in an `ensures`: the signature reads it once. A precondition
//! starts the body and each call proves it with the values of its arguments. A guarantee is
//! proved where the body returns, with the returned value as `result`, and each call learns it
//! about the value of the call.

use fa_parser::{SourceSpan, TypedSyntaxTree};

use crate::check::Checker;
use crate::checked::LocalId;
use crate::codes;
use crate::expressions::ConditionOf;
use crate::facts::{Condition, Facts, Proof, Side};
use crate::scopes::{Body, OffsetRule};
use crate::syntax;

pub struct Clause {
	condition: Condition,
	span: SourceSpan,
}

/// A clause that the facts do not prove: its text on one line, and whether it is always false.
pub struct Failure {
	clause: String,
	is_false: bool,
}

impl<'tree> Checker<'tree> {
	/// Clauses and predicates admit the same expressions, including direct predicate calls.
	pub fn validate_condition(&mut self, body: &Body, index: usize) -> Option<()> {
		let refused = syntax::refused_in_contract(self.tree, body, index, |name| {
			let function = self.function_named(name)?;
			let entry = &self.functions[function.0 as usize];
			(entry.is_predicate && body.lookup(name).is_none()).then(|| entry.parameters())
		});
		if let Some(span) = refused {
			self.error(
				codes::INVALID_CLAUSE,
				"A clause or predicate accepts integers, Booleans, comparisons, predicate calls, `not`, `and`, `or` and one constant offset per term. Test an optional against `none` or pass it to an optional predicate parameter",
				span,
			);
			return None;
		}
		Some(())
	}

	/// Reads the clauses of one kind in a body that holds the parameters, each like an `assert`:
	/// the next clause, then the code that follows, start with it true.
	pub fn clauses(
		&mut self,
		body: &mut Body<'tree>,
		clauses: Vec<(SourceSpan, usize)>,
		kind: ConditionOf,
	) -> Option<Vec<Clause>> {
		let mut read = Vec::new();
		for (span, index) in clauses {
			self.validate_condition(body, index)?;
			body.offsets = OffsetRule::Exact;
			let (value, when_true, _) = self.condition(body, index, kind);
			body.offsets = OffsetRule::Checked;
			body.facts = when_true;
			read.push(Clause {
				condition: value?.condition(),
				span,
			});
		}
		Some(read)
	}

	/// Proves the guarantees of the function being checked where its body returns: the
	/// parameters stand for themselves, and `returned` for `result`.
	pub fn prove_guarantees(
		&mut self,
		body: &Body<'tree>,
		returned: Option<Side>,
		span: SourceSpan,
	) {
		let Some((name, parameters, guarantees)) = self.guarantees() else {
			return;
		};
		let sides: Vec<Side> = (0..parameters)
			.filter_map(|local| body.facts.read(LocalId(local as u32)))
			.chain(returned)
			.collect();
		let failures = guarantees
			.iter()
			.filter_map(|clause| clause.failure(self.tree, &body.facts, &sides))
			.collect();
		self.report(failures, name, ConditionOf::Ensures, span);
	}

	/// Reports the clauses of `name` that a call (`Where`) or a return (`Ensures`) does not
	/// prove.
	pub fn report(
		&mut self,
		failures: Vec<Failure>,
		name: &str,
		kind: ConditionOf,
		span: SourceSpan,
	) {
		let (code, place, role, advice) = match kind {
			ConditionOf::Ensures => (
				codes::UNPROVED_GUARANTEE,
				"return",
				"guarantees",
				"test it first or `assert` it",
			),
			_ => (
				codes::UNPROVED_PRECONDITION,
				"call",
				"asks for",
				"test it first, `assert` it, or declare the same `where`",
			),
		};
		for Failure { clause, is_false } in failures {
			let message = if is_false {
				format!(
					"This {place} breaks `{clause}`, which `{name}` {role}: it is always false here"
				)
			} else {
				format!("This {place} does not prove `{clause}`, which `{name}` {role}: {advice}")
			};
			self.error(code, message, span);
		}
	}
}

impl Clause {
	/// Why the facts do not prove the clause, with `arguments` in place of the values of the
	/// signature, or `None` when they never reach its false outcome.
	pub fn failure(
		&self,
		tree: &TypedSyntaxTree,
		facts: &Facts,
		arguments: &[Side],
	) -> Option<Failure> {
		if !facts.is_reached() {
			return None;
		}
		let proof = facts.prove_condition(&self.condition.substitute(arguments));
		if proof == Proof::Always {
			return None;
		}
		let text = tree
			.source
			.get(self.span.start..self.span.end)
			.unwrap_or("…");
		Some(Failure {
			clause: text.lines().map(str::trim).collect::<Vec<_>>().join(" "),
			is_false: proof == Proof::Never,
		})
	}

	/// The facts after the clause is learned, with `arguments` in place of the values of the
	/// signature.
	pub fn learned(&self, facts: &Facts, arguments: &[Side]) -> Facts {
		facts.outcomes(&self.condition.substitute(arguments)).0
	}
}
