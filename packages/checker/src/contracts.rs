//! The clauses of a signature (design/checker.md, section 6.7). A clause is a condition over
//! the parameters, and `result` in an `ensures`: the signature reads it once. A precondition
//! starts the body and each call proves it with the values of its arguments. A guarantee is
//! proved where the body returns, with the returned value as `result`, and each call learns it
//! about the value of the call.

use fa_parser::{SourceSpan, TypedSyntaxTree};

use crate::access::Access;
use crate::check::Checker;
use crate::checked::{ExpressionKind, Integer, LocalId, Type};
use crate::codes;
use crate::facts::{Condition, Facts, Proof, Side};
use crate::scopes::{Body, OffsetRule};
use crate::syntax;
use crate::values::{ConditionOf, Value};

mod fields;
mod moments;
pub(crate) use fields::FieldInput;
pub(crate) use moments::Moments;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contract {
	pub(crate) access: Box<Access>,
	pub(crate) fields: Vec<FieldInput>,
	pub preconditions: Vec<Clause>,
	pub guarantees: Vec<Clause>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clause {
	condition: Condition,
	span: SourceSpan,
}

impl Clause {
	pub(crate) fn condition(&self) -> &Condition {
		&self.condition
	}
}

/// A clause that the facts do not prove: its text on one line, and whether it is always false.
pub struct Failure {
	clause: String,
	is_false: bool,
	missing: Option<String>,
}

impl<'tree> Checker<'tree> {
	/// Clauses and predicates admit the same expressions, including direct predicate calls.
	pub fn validate_condition(&mut self, body: &Body, index: usize) -> Option<()> {
		let constants = self.constants_in(body, index);
		let refused = syntax::refused_in_contract(
			self.tree,
			body,
			index,
			|base, field| self.integer_constant(body, base, field),
			|index| constants.contains(&index),
			|path| self.contract_field(body, path),
			|index| {
				// Syntax accepts the predicate before its parameter types are
				// known. The call checks them after substituting its arguments.
				if self.generic_predicate(body, index) {
					return Some(&[][..]);
				}
				let function = self.referenced_function(body, index)?;
				let entry = &self.functions[function.0 as usize];
				entry.is_predicate.then(|| entry.parameters())
			},
		);
		if let Some(span) = refused {
			self.error(
				codes::INVALID_CLAUSE,
				"A clause or predicate accepts integers, collection lengths, Booleans, comparisons, predicate calls, `not`, `and`, `or` and one constant offset per term. Read only public fields of object parameters. Test an optional against `none` or pass it to an optional predicate parameter",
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
			if body.access.observations.ensures {
				self.check_markers(body, index)?;
			}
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
		let visible = match body.lambda.as_deref() {
			Some((count, contract)) => Some(("lambda", *count, contract)),
			None => self.guarantees(),
		};
		let Some((name, parameters, contract)) = visible else {
			return;
		};
		let sides: Vec<Side> = (0..parameters)
			.filter_map(|local| body.entry_side(LocalId(local as u32)))
			.chain(contract.fields.iter().map(|field| field.at_return(body)))
			.chain(returned)
			.collect();
		let failures = contract
			.guarantees
			.iter()
			.filter_map(|clause| clause.failure(self.tree, &body.facts, &sides, |_| None))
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
		for Failure {
			clause,
			is_false,
			missing,
		} in failures
		{
			let message = if is_false {
				format!(
					"This {place} breaks `{clause}`, which `{name}` {role}: it is always false here"
				)
			} else if let Some(bound) = missing {
				format!(
					"This call does not prove `{clause}`, which `{name}` asks for. Check `{bound}` before this call"
				)
			} else {
				format!("This {place} does not prove `{clause}`, which `{name}` {role}: {advice}")
			};
			self.error(code, message, span);
		}
	}
}

impl Clause {
	pub(crate) fn mentions(&self, parameter: usize) -> bool {
		let mut pending = vec![&self.condition];
		while let Some(condition) = pending.pop() {
			match condition {
				Condition::Bound(bound) => {
					if [bound.left, bound.right].iter().any(|side| {
						side.origin
							.is_some_and(|origin| origin.parameter().0 == parameter)
					}) {
						return true;
					}
				}
				Condition::Not(inner) => pending.push(inner),
				Condition::And(left, right)
				| Condition::Or(left, right)
				| Condition::Covers(left, right) => {
					pending.push(left);
					pending.push(right);
				}
			}
		}
		false
	}

	pub(crate) fn substitute(&self, arguments: &[Side]) -> Self {
		Self {
			condition: self.condition.substitute(arguments),
			span: self.span,
		}
	}

	/// Why the facts do not prove the clause, with `arguments` in place of the values of the
	/// signature, or `None` when they never reach its false outcome.
	pub fn failure<'a>(
		&self,
		tree: &TypedSyntaxTree,
		facts: &Facts,
		arguments: &[Side],
		input: impl Fn(usize) -> Option<(&'a Value, Type)>,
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
			missing: if proof == Proof::Unknown && matches!(self.condition, Condition::And(..)) {
				missing_bound(&self.condition, facts, arguments, &|i| {
					let (value, parameter) = input(i)?;
					let ExpressionKind::Local(_) = value.expression.kind else {
						return None;
					};
					let span = value.span();
					let name = tree.source.get(span.start..span.end)?;
					// A temporary for a default can have the span of the whole call.
					if !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
						return None;
					}
					match parameter {
						Type::Array(_) | Type::String => Some(format!("{name}.length")),
						Type::Table(_) => Some(format!("{name}.size")),
						Type::Integer(_) => Some(name.to_string()),
						_ => None,
					}
				})
			} else {
				None
			},
		})
	}

	/// The facts after the clause is learned, with `arguments` in place of the values of the
	/// signature.
	pub fn learned(&self, facts: &Facts, arguments: &[Side]) -> Facts {
		facts.outcomes(&self.condition.substitute(arguments)).0
	}
}

/// A conjunct is necessary on its own. Never suggest one arm of a disjunction
/// or expose the internal integer encoding of an optional or a Boolean.
fn missing_bound(
	condition: &Condition,
	facts: &Facts,
	arguments: &[Side],
	name: &impl Fn(usize) -> Option<String>,
) -> Option<String> {
	let bound = match condition {
		Condition::And(left, right) => {
			return missing_bound(left, facts, arguments, name)
				.or_else(|| missing_bound(right, facts, arguments, name));
		}
		Condition::Bound(bound) => bound,
		_ => return None,
	};
	if facts.prove_condition(&condition.substitute(arguments)) != Proof::Unknown {
		return None;
	}
	let term = |side: Side| {
		let Some(origin) = side.origin else {
			return (side.interval.minimum == side.interval.maximum)
				.then(|| side.interval.minimum.to_string());
		};
		let (index, offset) = origin.parameter();
		let mut text = name(index)?;
		if offset > Integer::ZERO {
			text.push_str(&format!(" + {offset}"));
		} else if offset < Integer::ZERO {
			text.push_str(&format!(" - {}", -offset));
		}
		Some(text)
	};
	let op = if bound.maximum == -Integer::ONE {
		"<"
	} else if bound.maximum == Integer::ZERO {
		"<="
	} else {
		return None;
	};
	Some(format!("{} {op} {}", term(bound.left)?, term(bound.right)?))
}
