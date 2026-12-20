//! A `when` supplies the tests of an `if` chain. The same walk checks each
//! pattern and takes the values it covers out of the subject type.

use fa_parser::SourceSpan;
use fa_parser::nodes::{WhenBranch, WhenBranchPattern};

use crate::branches::ChainEnd;
use crate::check::Checker;
use crate::checked::{ComparisonOperator, ExpressionKind, LocalId, Type};
use crate::codes;
use crate::integer_set::IntegerSet;
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::statements;
use crate::syntax::{self, Bound, LogicOperator, Pattern, later};
use crate::values::{ConditionOf, Value, Wants};

/// Warnings see the whole type. Only exhaustiveness restricts what remains
/// to the interval known on entry.
struct Patterns {
	local: LocalId,
	subject_type: Type,
	value_type: Type,
	none_remaining: bool,
	remaining: Option<IntegerSet>,
	strings: Vec<String>,
	floats: Vec<f64>,
}

#[derive(Clone, Copy)]
enum Test {
	Present,
	Literal(usize),
	Bound(Bound),
}

impl Patterns {
	/// `None` as a result means an impossible pattern. A nonliteral bound
	/// can match any remaining value but takes none away.
	fn cover(&mut self, interval: Option<Interval>) -> Option<bool> {
		let remaining = self.remaining.as_mut()?;
		let Some(interval) = interval else {
			return Some(!remaining.is_empty());
		};
		let range = Interval::of_type(self.value_type)?;
		if interval.minimum > interval.maximum || interval.is_disjoint(range) {
			return None;
		}
		Some(remaining.remove(interval))
	}

	fn literal(&mut self, value: &Value) -> Option<bool> {
		match (self.value_type, &value.expression.kind) {
			(Type::Integer(_), ExpressionKind::Integer(_))
			| (Type::Boolean, ExpressionKind::Boolean(_)) => self.cover(value.interval),
			(Type::String, ExpressionKind::String(text)) => {
				Some(insert(&mut self.strings, text.clone()))
			}
			(Type::Float, ExpressionKind::Float(bits)) => {
				Some(insert(&mut self.floats, f64::from_bits(*bits)))
			}
			_ => None,
		}
	}

	fn is_empty(&self) -> bool {
		!self.none_remaining
			&& (self.value_type == Type::None
				|| self.remaining.as_ref().is_some_and(IntegerSet::is_empty))
	}

	fn missing(&self, checker: &Checker, subject: &Value) -> Option<String> {
		if self.none_remaining {
			return Some(unhandled("none"));
		}
		if self.is_empty() {
			return None;
		}
		let Some(remaining) = &self.remaining else {
			return Some(format!(
				"A `{}` always needs an `else` branch",
				checker.type_name(self.subject_type)
			));
		};
		// An optional's interval describes its presence, not the value it holds.
		let known = if self.subject_type.may_be_none() {
			Interval::of_type(self.value_type)?
		} else {
			subject.side().interval
		};
		let bounds = Interval::bounds(checker.target);
		let Interval { minimum, maximum } = remaining.first_in(known)?;
		let missing = if self.value_type == Type::Boolean {
			(minimum != 0).to_string()
		} else if minimum == maximum {
			minimum.to_string()
		} else if maximum == bounds.maximum {
			format!("{minimum}..")
		} else if minimum == bounds.minimum {
			format!("..={maximum}")
		} else {
			format!("{minimum}..={maximum}")
		};
		Some(unhandled(&missing))
	}
}

fn unhandled(missing: &str) -> String {
	format!("`{missing}` is not handled: add a branch for it or an `else`")
}

fn insert<T: PartialEq>(values: &mut Vec<T>, value: T) -> bool {
	if values.contains(&value) {
		return false;
	}
	values.push(value);
	true
}

impl<'tree> Checker<'tree> {
	pub fn when_expression(
		&mut self,
		body: &mut Body<'tree>,
		subject: usize,
		branches: &[WhenBranch],
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		if self.parser_reported(span) {
			return None;
		}
		let subject = self.operand(body, subject, Wants::Value)?;
		if subject.value_type() == Type::Void {
			self.error(
				codes::VOID_VALUE,
				"The subject of a `when` must give a value",
				subject.span(),
			);
			return None;
		}
		if let ExpressionKind::Local(local) = subject.expression.kind {
			return self.when_chain(body, local, branches, span, wants);
		}
		body.open_scope();
		let result = self.nested(span, 1, |checker| {
			let local = body.temporary(subject.span(), subject.value_type())?;
			let (declaration, effects) = statements::initialize(body, local, subject, None);
			let mut block = checker
				.when_chain(body, local, branches, span, wants)?
				.into_block();
			block.prepend(declaration, effects);
			Some(block.into_value(span))
		});
		body.close_scope();
		result
	}

	fn when_chain(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		branches: &[WhenBranch],
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let mut links = Vec::new();
		let mut end = ChainEnd::Exhaustive;
		for (position, branch) in branches.iter().enumerate() {
			if let Some(binding) = branch.binding {
				self.later(later("a binding with `as`", 1), self.span(binding));
				return None;
			}
			match branch.pattern {
				WhenBranchPattern::Expression(index) => links.push((index, index, branch.value)),
				WhenBranchPattern::Else if position + 1 == branches.len() => {
					end = ChainEnd::Else(branch.value)
				}
				WhenBranchPattern::Else => {
					self.error(
						codes::MISPLACED_ELSE,
						"The `else` branch must come last",
						self.span(branch.value),
					);
					return None;
				}
			}
		}
		let subject = self.local_value(body, local, span)?;
		let subject_type = subject.value_type();
		let value_type = self.without_none(subject_type).unwrap_or(Type::None);
		let mut patterns = Patterns {
			local,
			subject_type,
			value_type,
			none_remaining: subject_type.may_be_none(),
			remaining: Interval::of_type(value_type).map(IntegerSet::new),
			strings: Vec::new(),
			floats: Vec::new(),
		};
		let value = self.nested(span, links.len().saturating_sub(1), |checker| {
			checker.if_chain(body, &links, end, wants, |checker, body, index| {
				let test = checker.pattern_test(body, &mut patterns, index);
				checker.outcomes(body, test, ConditionOf::When)
			})
		});
		if value.is_none() && !branches.is_empty() {
			return None;
		}
		if let ChainEnd::Else(index) = end {
			if patterns.is_empty() {
				self.warning(
					codes::REDUNDANT_ELSE,
					"Earlier branches cover every value: remove the `else`",
					self.span(index),
				);
			}
		} else if let Some(message) = patterns.missing(self, &subject) {
			self.error(codes::INCOMPLETE_WHEN, message, span);
			return None;
		}
		value.map(|value| value.at(span))
	}

	fn pattern_test(
		&mut self,
		body: &mut Body<'tree>,
		patterns: &mut Patterns,
		index: usize,
	) -> Option<Value> {
		let alternatives = syntax::alternatives(self.tree, index);
		let span = self.span(index);
		let mut adds_values = false;
		// One comparison under a chain of n - 1 alternatives.
		let test = self.nested(span, alternatives.len(), |checker| {
			checker.logic_chain(
				body,
				LogicOperator::Or,
				&alternatives,
				span,
				|checker, body, index| {
					let (test, adds) = checker.pattern(body, patterns, index)?;
					adds_values |= adds;
					Some(test)
				},
			)
		})?;
		if !adds_values {
			self.warning(
				codes::COVERED_BRANCH,
				"Earlier branches already handle every pattern of this branch",
				span,
			);
		}
		Some(test.at(span))
	}

	fn pattern(
		&mut self,
		body: &mut Body<'tree>,
		patterns: &mut Patterns,
		index: usize,
	) -> Option<(Value, bool)> {
		let span = self.span(index);
		match syntax::pattern(self.tree, index) {
			Pattern::None if patterns.subject_type.may_be_none() => {
				let test = self.pattern_presence(body, patterns.local, false, span)?;
				Some((test, std::mem::take(&mut patterns.none_remaining)))
			}
			Pattern::Literal => {
				self.value_pattern(body, patterns, vec![Test::Literal(index)], span)
			}
			Pattern::Range(bounds) if matches!(patterns.value_type, Type::Integer(_)) => {
				let tests = bounds.into_iter().map(Test::Bound).collect();
				self.value_pattern(body, patterns, tests, span)
			}
			Pattern::None | Pattern::Range(_) => self.impossible_pattern(patterns, span),
			Pattern::Tuple => {
				self.error(
					codes::TUPLE_PATTERN,
					"A `when` has no tuple patterns: test the parts separately",
					span,
				);
				None
			}
			Pattern::Later(construct) => {
				self.later(construct, span);
				None
			}
		}
	}

	fn impossible_pattern(
		&mut self,
		patterns: &Patterns,
		span: SourceSpan,
	) -> Option<(Value, bool)> {
		let message = format!(
			"This pattern cannot match {}",
			self.describe(patterns.subject_type)
		);
		self.error(codes::IMPOSSIBLE_PATTERN, message, span);
		None
	}

	fn pattern_presence(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		present: bool,
		span: SourceSpan,
	) -> Option<Value> {
		let subject = self.local_value(body, local, span)?;
		self.none_test(subject, present, span)
	}

	/// Presence, when needed, is the first operand of the same `and` as the bounds.
	fn value_pattern(
		&mut self,
		body: &mut Body<'tree>,
		patterns: &mut Patterns,
		mut tests: Vec<Test>,
		span: SourceSpan,
	) -> Option<(Value, bool)> {
		if patterns.none_remaining {
			tests.insert(0, Test::Present);
		}
		let mut range = Some(Interval::bounds(self.target));
		let mut literal_coverage = None;
		let mut test = self.nested(span, tests.len().saturating_sub(1), |checker| {
			checker.logic_chain(
				body,
				LogicOperator::And,
				&tests,
				span,
				|checker, body, test| match test {
					Test::Present => checker.pattern_presence(body, patterns.local, true, span),
					Test::Literal(index) => {
						let (test, adds) = checker.literal_test(body, patterns, index)?;
						literal_coverage = Some(adds);
						Some(test)
					}
					Test::Bound(bound) => checker.range_test(body, patterns, bound, &mut range),
				},
			)
		})?;
		// A computed bound can stop (for instance on overflow), even when
		// another alternative makes the final branch exhaustive.
		test.effects.has_effect |= range.is_none();
		let Some(adds) = literal_coverage.or_else(|| patterns.cover(range)) else {
			return self.impossible_pattern(patterns, span);
		};
		Some((test, adds))
	}

	fn literal_test(
		&mut self,
		body: &mut Body<'tree>,
		patterns: &mut Patterns,
		index: usize,
	) -> Option<(Value, bool)> {
		let span = self.span(index);
		let subject = self.pattern_value(body, patterns, span)?;
		let literal = self.operand(body, index, Wants::Operand)?;
		let literal = self.adapted(literal, patterns.value_type)?;
		let Some(adds) = patterns.literal(&literal) else {
			return self.impossible_pattern(patterns, span);
		};
		let test = self.compared(vec![subject, literal], &[ComparisonOperator::Equal], span)?;
		Some((test, adds))
	}

	/// The right side of the presence test reads the inner type even when
	/// earlier patterns leave only `none` and this side is unreachable.
	fn pattern_value(
		&mut self,
		body: &mut Body<'tree>,
		patterns: &Patterns,
		span: SourceSpan,
	) -> Option<Value> {
		let mut subject = self.local_value(body, patterns.local, span)?;
		if !body.facts.is_reached() && subject.value_type() == Type::None {
			subject.expression.value_type = patterns.value_type;
		}
		Some(subject)
	}

	/// Only literal bounds contribute to coverage. Every bound contributes
	/// its ordinary comparison and the facts that follow from it.
	fn range_test(
		&mut self,
		body: &mut Body<'tree>,
		patterns: &Patterns,
		bound: Bound,
		range: &mut Option<Interval>,
	) -> Option<Value> {
		match bound {
			Bound::Start(index) => {
				let span = self.span(index);
				let lower = self.operand(body, index, Wants::Operand)?;
				let subject = self.pattern_value(body, patterns, span)?;
				*range = range
					.zip(integer_literal(&lower))
					.map(|(range, minimum)| Interval { minimum, ..range });
				self.compared(
					vec![lower, subject],
					&[ComparisonOperator::LessOrEqual],
					span,
				)
			}
			Bound::End(index, inclusive) => {
				let span = self.span(index);
				let subject = self.pattern_value(body, patterns, span)?;
				let upper = self.operand(body, index, Wants::Operand)?;
				*range = range
					.zip(integer_literal(&upper))
					.map(|(range, end)| Interval {
						maximum: end - i128::from(!inclusive),
						..range
					});
				let operator = if inclusive {
					ComparisonOperator::LessOrEqual
				} else {
					ComparisonOperator::Less
				};
				self.compared(vec![subject, upper], &[operator], span)
			}
		}
	}
}

fn integer_literal(value: &Value) -> Option<i128> {
	match value.expression.kind {
		ExpressionKind::Integer(number) => Some(number),
		_ => None,
	}
}
