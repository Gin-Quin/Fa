//! Patterns: the test of a pattern on a subject, which a branch of `when` and `is` both build,
//! and the values that the patterns cover. A `when` supplies these tests to an `if` chain.

use fa_parser::SourceSpan;
use fa_parser::nodes::{WhenBranch, WhenBranchPattern};

use crate::branches::ChainEnd;
use crate::check::Checker;
use crate::checked::{ComparisonOperator, ExpressionKind, LocalId, Type};
use crate::codes;
use crate::facts::Facts;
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
	/// Whether the last test of a pattern adds values to what earlier tests cover.
	adds_values: bool,
	/// The alternatives that the subject type excludes: each caller words its own diagnostic.
	impossible: Vec<SourceSpan>,
}

#[derive(Clone, Copy)]
enum Test {
	Present,
	Literal(usize),
	Bound(Bound),
}

impl Patterns {
	fn new(checker: &mut Checker, local: LocalId, subject_type: Type) -> Patterns {
		let value_type = checker.without_none(subject_type).unwrap_or(Type::None);
		Patterns {
			local,
			subject_type,
			value_type,
			none_remaining: subject_type.may_be_none(),
			remaining: match value_type {
				Type::Enumeration(id) => Some(IntegerSet::from_values(
					checker.types.enumeration(id).values(),
				)),
				_ => Interval::of_type(value_type).map(IntegerSet::new),
			},
			strings: Vec::new(),
			floats: Vec::new(),
			adds_values: false,
			impossible: Vec::new(),
		}
	}

	fn exclude(&mut self, span: SourceSpan) -> Option<(Value, bool)> {
		self.impossible.push(span);
		None
	}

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
		match &value.expression.kind {
			ExpressionKind::Integer(_) | ExpressionKind::Boolean(_) => self.cover(value.interval),
			ExpressionKind::String(text) => Some(insert(&mut self.strings, text.clone())),
			ExpressionKind::Float(bits) => Some(insert(&mut self.floats, f64::from_bits(*bits))),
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
		// A union's interval describes the position of its alternative.
		let known = if self.subject_type.may_be_none() {
			Interval::of_type(self.value_type)?
		} else {
			subject.side().interval
		};
		let bounds = Interval::bounds(checker.target);
		let Interval { minimum, maximum } = remaining.first_in(known)?;
		let missing = if let Type::Enumeration(id) = self.value_type {
			let enumeration = checker.types.enumeration(id);
			let member = enumeration
				.members
				.iter()
				.find(|member| member.value == minimum)?;
			format!("{}.{}", enumeration.name, member.name)
		} else if self.value_type == Type::Boolean {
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
		let subject = self.subject_value(body, subject, "a `when`")?;
		self.held(body, subject, span, |checker, body, local| {
			checker.when_chain(body, local, branches, span, wants)
		})
	}

	/// `value is pattern`, and its negation `value is not pattern`. A pattern that the type of
	/// the value excludes, or that covers the type, decides the test: never true is an error,
	/// always true a warning, and its value is then `true` once the value is evaluated.
	pub fn is_expression(
		&mut self,
		body: &mut Body<'tree>,
		value: usize,
		pattern: usize,
		negated: bool,
		span: SourceSpan,
	) -> Option<Value> {
		let value_span = self.span(value);
		let subject = self.subject_value(body, value, "`is`")?;
		self.held(body, subject, span, |checker, body, local| {
			let subject = checker.local_value(body, local, span)?;
			let mut patterns = Patterns::new(checker, local, subject.value_type());
			let test = checker.pattern_test(body, &mut patterns, pattern);
			let alternatives = syntax::alternatives(checker.tree, pattern).len();
			let matches = match patterns.impossible.len() {
				count if count == alternatives => false,
				0 if test.is_some() && patterns.is_empty() => true,
				0 => {
					let test = test?.at(span);
					return Some(if negated { Self::negation(test) } else { test });
				}
				_ => {
					for span in patterns.impossible {
						checker.impossible_pattern(
							patterns.subject_type,
							codes::NEVER_MATCHES,
							span,
						);
					}
					return None;
				}
			};
			let subject = checker.subject(value_span);
			checker.decided_test(subject, patterns.subject_type, matches, negated, span)
		})
	}

	/// A test that the type of its subject decides. The value has no interval, so that an `if`
	/// on it reports this diagnostic alone.
	fn decided_test(
		&mut self,
		subject: String,
		subject_type: Type,
		matches: bool,
		negated: bool,
		span: SourceSpan,
	) -> Option<Value> {
		let message = format!(
			"{subject} is {}, which {} matches this pattern",
			self.describe(subject_type),
			if matches { "always" } else { "never" },
		);
		if matches == negated {
			let message = format!("{message}, so this test is never true");
			self.error(codes::NEVER_MATCHES, message, span);
			return None;
		}
		let message = format!("{message}, so this test is always true: remove it");
		self.warning(codes::ALWAYS_MATCHES, message, span);
		Some(Value::new(
			ExpressionKind::Boolean(true),
			Type::Boolean,
			span,
		))
	}

	/// The subject of a `when` or of `is`, which must give a value.
	fn subject_value(
		&mut self,
		body: &mut Body<'tree>,
		subject: usize,
		construct: &str,
	) -> Option<Value> {
		let subject = self.operand(body, subject, Wants::Value)?;
		if subject.value_type() == Type::Void {
			let message = format!("The subject of {construct} must give a value");
			self.error(codes::VOID_VALUE, message, subject.span());
			return None;
		}
		Some(subject)
	}

	/// Checks `test` on a value evaluated once: a local is read under its own name, so the facts
	/// of the test are about that local, and any other value is held in an unnamed local first.
	pub fn held(
		&mut self,
		body: &mut Body<'tree>,
		subject: Value,
		span: SourceSpan,
		test: impl FnOnce(&mut Self, &mut Body<'tree>, LocalId) -> Option<Value>,
	) -> Option<Value> {
		if let ExpressionKind::Local(local) = subject.expression.kind {
			return test(self, body, local);
		}
		body.open_scope();
		let result = self.nested(span, 1, |checker| {
			let local = body.temporary(subject.span(), subject.value_type())?;
			let (declaration, effects) =
				statements::initialize(checker, body, local, subject, None);
			let mut block = test(checker, body, local)?.into_block();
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
		let mut patterns = Patterns::new(self, local, subject.value_type());
		let value = self.nested(span, links.len().saturating_sub(1), |checker| {
			checker.if_chain(body, &links, end, wants, |checker, body, index| {
				let test = checker.pattern_test(body, &mut patterns, index);
				checker.branch_outcomes(body, &mut patterns, test)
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

	/// The outcomes of the test of a branch, whose pattern must add values to what earlier
	/// branches cover. It runs after the test, off the path of the recursion through the
	/// patterns, so that deep code keeps small frames.
	fn branch_outcomes(
		&mut self,
		body: &Body,
		patterns: &mut Patterns,
		test: Option<Value>,
	) -> (Option<Value>, Facts, Facts) {
		for span in std::mem::take(&mut patterns.impossible) {
			self.impossible_pattern(patterns.subject_type, codes::IMPOSSIBLE_PATTERN, span);
		}
		if let Some(test) = &test
			&& !patterns.adds_values
		{
			self.warning(
				codes::COVERED_BRANCH,
				"Earlier branches already handle every pattern of this branch",
				test.span(),
			);
		}
		self.outcomes(body, test, ConditionOf::When)
	}

	/// The one test of a pattern on the subject: its alternatives joined with `or`. It says in
	/// `patterns` whether they add values to what earlier tests cover, and leaves there the
	/// alternatives that the subject type excludes, without a diagnostic.
	fn pattern_test(
		&mut self,
		body: &mut Body<'tree>,
		patterns: &mut Patterns,
		index: usize,
	) -> Option<Value> {
		let alternatives = syntax::alternatives(self.tree, index);
		let span = self.span(index);
		patterns.adds_values = false;
		// One comparison under a chain of n - 1 alternatives.
		let test = self.nested(span, alternatives.len(), |checker| {
			checker.logic_chain(
				body,
				LogicOperator::Or,
				&alternatives,
				span,
				|checker, body, index| {
					let (test, adds) = checker.pattern(body, patterns, index)?;
					patterns.adds_values |= adds;
					Some(test)
				},
			)
		})?;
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
			Pattern::ImplicitMember(name) => {
				let message = format!(
					"Qualify a member pattern: write `{}.{}`",
					self.type_name(patterns.value_type),
					self.text(name)
				);
				self.error(codes::INVALID_MEMBER, message, span);
				None
			}
			Pattern::Member(first) if self.type_qualifier(body, first).is_none() => {
				self.later(later("a type or member pattern", 1), span);
				None
			}
			Pattern::Literal | Pattern::Member(_) => {
				self.value_pattern(body, patterns, vec![Test::Literal(index)], span)
			}
			Pattern::Range(bounds) if matches!(patterns.value_type, Type::Integer(_)) => {
				let tests = bounds.into_iter().map(Test::Bound).collect();
				self.value_pattern(body, patterns, tests, span)
			}
			Pattern::None | Pattern::Range(_) => patterns.exclude(span),
			Pattern::Tuple => {
				self.error(
					codes::TUPLE_PATTERN,
					"A pattern is never a tuple: test the parts separately",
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

	fn impossible_pattern(&mut self, subject_type: Type, code: &'static str, span: SourceSpan) {
		let message = format!("This pattern cannot match {}", self.describe(subject_type));
		self.error(code, message, span);
	}

	/// `subject is none`, or `subject is not none` when `present`: a comparison with `none` on
	/// an optional, and a constant on a value that is never `none`, or always.
	pub fn pattern_presence(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		present: bool,
		span: SourceSpan,
	) -> Option<Value> {
		let subject = self.local_value(body, local, span)?;
		if !subject.value_type().is_optional() {
			let is_none = subject.value_type() == Type::None;
			return Some(Value::boolean(is_none != present, span));
		}
		let operator = if present {
			ComparisonOperator::NotEqual
		} else {
			ComparisonOperator::Equal
		};
		let none = Value::new(ExpressionKind::None, Type::None, span);
		self.compared(vec![subject, none], &[operator], span)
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
					Test::Bound(Bound::Start(index)) => {
						checker.lower_bound(body, patterns, index, &mut range)
					}
					Test::Bound(Bound::End(index, inclusive)) => {
						checker.upper_bound(body, patterns, index, inclusive, &mut range)
					}
				},
			)
		})?;
		// A computed bound can stop (for instance on overflow), even when
		// another alternative makes the final branch exhaustive.
		test.effects.has_effect |= range.is_none();
		let Some(adds) = literal_coverage.or_else(|| patterns.cover(range)) else {
			return patterns.exclude(span);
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
		if !self.comparable(patterns.value_type, literal.value_type()) {
			return patterns.exclude(span);
		}
		let Some(adds) = patterns.literal(&literal) else {
			return patterns.exclude(span);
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
	fn lower_bound(
		&mut self,
		body: &mut Body<'tree>,
		patterns: &Patterns,
		index: usize,
		range: &mut Option<Interval>,
	) -> Option<Value> {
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

	fn upper_bound(
		&mut self,
		body: &mut Body<'tree>,
		patterns: &Patterns,
		index: usize,
		inclusive: bool,
		range: &mut Option<Interval>,
	) -> Option<Value> {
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

fn integer_literal(value: &Value) -> Option<i128> {
	match value.expression.kind {
		ExpressionKind::Integer(number) => Some(number),
		_ => None,
	}
}
