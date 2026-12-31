//! Patterns: the test of a pattern on a subject, which a branch of `when` and `is` both build,
//! and the values that the patterns cover. A `when` supplies these tests to an `if` chain.

use fa_parser::SourceSpan;
use fa_parser::nodes::{WhenBranch, WhenBranchPattern};

use crate::branches::{BranchTest, ChainEnd};
use crate::check::Checker;
use crate::checked::{
	ComparisonOperator, ExpressionKind, Integer, IntegerType, Kind, LocalId, Statement, TaggedId,
	Type,
};
use crate::codes;
use crate::generics::MemberInput;
use crate::integer_set::IntegerSet;
use crate::intervals::Interval;
use crate::modules::Reference;
use crate::scopes::Body;
use crate::statements;
use crate::syntax::{self, Bound, LogicOperator, Pattern};
use crate::values::{ConditionOf, Effects, Value, Wants};

/// Warnings see the whole type. Only exhaustiveness restricts what remains
/// to the interval known on entry.
struct Patterns {
	local: LocalId,
	subject_type: Type,
	alternatives: Vec<Alternative>,
	/// Whether the last test of a pattern adds values to what earlier tests cover.
	adds_values: bool,
	/// The member named by a single qualified pattern, for an optional binding.
	member: Option<TaggedId>,
	/// Each pattern contributes its matched type and any known numeric bounds.
	matched: Vec<(Type, Option<Interval>)>,
	/// The alternatives that the subject type excludes: each caller words its own diagnostic.
	impossible: Vec<SourceSpan>,
}

struct Alternative {
	value_type: Type,
	remaining: Remaining,
}

enum Remaining {
	All,
	Integers(IntegerSet),
	BigIntegers(Vec<num_bigint::BigInt>),
	Strings(Vec<String>),
	Flags { values: Vec<u128>, width: u32 },
	Floats(Vec<f64>),
	Empty,
}

impl Alternative {
	fn new(checker: &Checker, value_type: Type) -> Self {
		let remaining = match value_type {
			Type::Integer(_) | Type::Boolean | Type::BooleanLiteral(_) => {
				Remaining::Integers(IntegerSet::new(Interval::of_type(value_type).unwrap()))
			}
			Type::Enumeration(id) => Remaining::Integers(IntegerSet::from_values(
				checker
					.types
					.enumeration_members(id)
					.map(|member| member.value),
			)),
			Type::Fields(id) => Remaining::Flags {
				values: Vec::new(),
				width: checker.types.flags(id).len() as u32,
			},
			Type::BigInt => Remaining::BigIntegers(Vec::new()),
			Type::String => Remaining::Strings(Vec::new()),
			Type::FloatLiteral(_) => Remaining::All,
			number if number.is_float() || number == Type::Percentage => {
				Remaining::Floats(Vec::new())
			}
			_ => Remaining::All,
		};
		Self {
			value_type,
			remaining,
		}
	}

	fn is_empty(&self) -> bool {
		match &self.remaining {
			Remaining::Empty => true,
			Remaining::Integers(values) => values.is_empty(),
			Remaining::Flags { values, width } => 1usize.checked_shl(*width) == Some(values.len()),
			_ => false,
		}
	}

	/// A computed bound may match, but takes no values away.
	fn cover(&mut self, interval: Option<Interval>) -> Option<bool> {
		let Some(interval) = interval else {
			return Some(!self.is_empty());
		};
		if interval.minimum > interval.maximum
			|| interval.is_disjoint(Interval::of_type(self.value_type)?)
		{
			return None;
		}
		let Remaining::Integers(remaining) = &mut self.remaining else {
			return Some(false);
		};
		Some(remaining.remove(interval))
	}

	fn literal(&mut self, value: &Value) -> Option<bool> {
		match (&mut self.remaining, &value.expression.kind) {
			(_, ExpressionKind::Integer(_) | ExpressionKind::Boolean(_)) => {
				self.cover(value.interval)
			}
			(Remaining::Flags { values: sets, .. }, ExpressionKind::Flags(bits)) => {
				Some(insert(sets, *bits))
			}
			(Remaining::BigIntegers(integers), ExpressionKind::BigInt(number)) => {
				Some(insert(integers, number.clone()))
			}
			(Remaining::Strings(strings), ExpressionKind::String(text)) => {
				Some(insert(strings, text.clone()))
			}
			(Remaining::Floats(floats), _) if let Some(number) = value.literal_float() => {
				Some(insert(floats, number))
			}
			// the literal of a literal type covers its one value
			(Remaining::All, _) if self.value_type == value.value_type() => {
				self.remaining = Remaining::Empty;
				Some(true)
			}
			(Remaining::Empty, _) if self.value_type == value.value_type() => Some(false),
			_ => None,
		}
	}

	fn missing(&self, checker: &Checker, subject: &Value) -> Option<String> {
		if self.is_empty() {
			return None;
		}
		if self.value_type == Type::None {
			return Some(unhandled("none"));
		}
		let Remaining::Integers(remaining) = &self.remaining else {
			return Some(unhandled(&checker.type_name(self.value_type)));
		};
		let range = Interval::of_type(self.value_type)?;
		let union = matches!(subject.value_type(), Type::Union(_));
		let known = if union {
			range
		} else {
			subject.side().interval
		};
		let gap = remaining.first_in(known)?;
		let bounds = Interval::bounds(checker.target);
		let Interval { minimum, maximum } = gap;
		let missing = if let Type::Enumeration(id) = self.value_type {
			let enumeration = checker.types.enumeration(id);
			let member = enumeration
				.members
				.iter()
				.find(|member| member.value == minimum)?;
			format!("{}.{}", enumeration.name, member.name)
		} else if union && gap == range {
			checker.type_name(self.value_type)
		} else if self.value_type.scalar_base() == Type::Boolean {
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

#[derive(Clone, Copy)]
enum Test {
	Alternative,
	Bound(Bound),
}

impl Patterns {
	fn new(checker: &Checker, local: LocalId, subject_type: Type) -> Patterns {
		Patterns {
			local,
			subject_type,
			alternatives: checker
				.types
				.members(&subject_type)
				.iter()
				.copied()
				.map(|item| Alternative::new(checker, item))
				.collect(),
			adds_values: false,
			member: None,
			matched: Vec::new(),
			impossible: Vec::new(),
		}
	}

	fn exclude(&mut self, span: SourceSpan) -> Option<(Value, bool)> {
		self.impossible.push(span);
		None
	}

	fn is_empty(&self) -> bool {
		self.alternatives.iter().all(Alternative::is_empty)
	}

	fn missing(&self, checker: &Checker, subject: &Value) -> Option<String> {
		self.alternatives
			.iter()
			.find_map(|item| item.missing(checker, subject))
	}
}

fn mutable_subject(body: &Body, subject: &Value) -> bool {
	matches!(subject.expression.kind, ExpressionKind::Local(local)
		if body.local(local).is_some_and(|state| state.kind.is_mutable()))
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
		let is_named = branches.iter().any(|branch| branch.binding.is_some());
		let source = if is_named {
			Wants::Reference
		} else {
			Wants::Value
		};
		let subject = self.subject_value(body, subject, source, "a `when`")?;
		let save = mutable_subject(body, &subject) && branches.iter().any(|branch| {
			matches!(branch.pattern, WhenBranchPattern::Expression(index) if syntax::pattern_may_write(self.tree, index))
		});
		let designates = !save
			&& is_named
			&& !matches!(subject.expression.kind, ExpressionKind::Local(_))
			&& self.matched_in_place(&subject);
		let test = |checker: &mut Self, body: &mut Body<'tree>, local| {
			checker.when_chain(body, local, branches, span, wants)
		};
		if !designates {
			return self.capture(body, subject, span, save, test);
		}
		// The names of a match stand for parts of its subject, not of a copy.
		self.holding_place(body, subject, span, test)
	}

	/// `value is pattern`, and its negation `value is not pattern`. A pattern with a range needs
	/// `in`: after the error, the test is checked as if the word was there.
	pub fn is_expression(
		&mut self,
		body: &mut Body<'tree>,
		value: usize,
		pattern: usize,
		negated: bool,
		span: SourceSpan,
	) -> Option<Value> {
		if self.tree.has_range(pattern) {
			self.range_without_in(value, pattern, negated);
		}
		self.pattern_expression(body, value, pattern, negated, span)
	}

	pub(crate) fn range_without_in(&mut self, value: usize, pattern: usize, negated: bool) {
		let operator = if negated { "is not in" } else { "is in" };
		let (subject, range) = (self.tree.text(value), self.tree.text(pattern));
		let advice = if subject.contains('\n') || range.contains('\n') {
			"add `in` before it".to_string()
		} else {
			format!("write `{subject} {operator} {range}`")
		};
		self.error(
			codes::RANGE_WITHOUT_IN,
			format!("A range is tested with `{operator}`: {advice}"),
			self.span(pattern),
		);
	}

	/// The test of a pattern, with `is` or, when it has a range, with `is in`. A pattern that the
	/// type of the value excludes, or that covers the type, decides the test: never true is an
	/// error, always true a warning, and its value is then `true` once the value is evaluated.
	pub fn pattern_expression(
		&mut self,
		body: &mut Body<'tree>,
		value: usize,
		pattern: usize,
		negated: bool,
		span: SourceSpan,
	) -> Option<Value> {
		let value_span = self.span(value);
		let subject = self.subject_value(body, value, Wants::Value, "`is`")?;
		let save = mutable_subject(body, &subject) && syntax::pattern_may_write(self.tree, pattern);
		self.capture(body, subject, span, save, |checker, body, local| {
			let subject = checker.local_value(body, local, span)?;
			let mut patterns = Patterns::new(checker, local, subject.value_type());
			let test = checker.pattern_test(body, &mut patterns, pattern);
			let alternatives = checker.tree.alternatives(pattern).len();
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
			checker.decided_test(
				subject,
				patterns.subject_type,
				matches,
				negated,
				pattern,
				span,
			)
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
		pattern: usize,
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
		let warning =
			if matches && matches!(syntax::view(self.tree, pattern), syntax::View::ErrorType) {
				codes::ALWAYS_ERROR
			} else {
				codes::ALWAYS_MATCHES
			};
		self.warning(warning, message, span);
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
		wants: Wants,
		construct: &str,
	) -> Option<Value> {
		let subject = self.value(body, subject, wants)?;
		self.check_borrowed_input(body, &subject);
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
		self.capture(body, subject, span, false, test)
	}

	/// Hold an operand until its operation, which runs after the code of a later operand:
	/// a compound value as the place that it is, any other value as it is now.
	pub fn held_operand(
		&mut self,
		body: &mut Body<'tree>,
		operand: Value,
		span: SourceSpan,
		later: bool,
		operation: impl FnOnce(&mut Self, &mut Body<'tree>, LocalId) -> Option<Value>,
	) -> Option<Value> {
		let is_place = self.types.has_places(operand.value_type())
			&& crate::iteration::place_root(&operand.expression).is_some();
		if later
			&& is_place
			&& operand.effects.completes
			&& !matches!(operand.expression.kind, ExpressionKind::Local(_))
		{
			return self.holding_place(body, operand, span, operation);
		}
		self.capture(body, operand, span, later && !is_place, operation)
	}

	fn holding_place(
		&mut self,
		body: &mut Body<'tree>,
		place: Value,
		span: SourceSpan,
		test: impl FnOnce(&mut Self, &mut Body<'tree>, LocalId) -> Option<Value>,
	) -> Option<Value> {
		self.holding(body, span, test, |checker, body| {
			let (statement, effects) = checker.borrow_place(body, None, None, place, false)?;
			let Statement::Borrow { local, .. } = statement else {
				unreachable!("a borrowed place")
			};
			Some((local, statement, effects))
		})
	}

	/// Capture a value before a later operand that could reassign its place.
	pub fn capture(
		&mut self,
		body: &mut Body<'tree>,
		subject: Value,
		span: SourceSpan,
		force: bool,
		test: impl FnOnce(&mut Self, &mut Body<'tree>, LocalId) -> Option<Value>,
	) -> Option<Value> {
		if !subject.effects.completes {
			return Some(subject.at(span));
		}
		if !force && let ExpressionKind::Local(local) = subject.expression.kind {
			return test(self, body, local);
		}
		self.holding(body, span, test, |checker, body| {
			let local = body.temporary(subject.span(), subject.value_type())?;
			body.locals[local.0 as usize].is_reading =
				!checker.fresh_input(body, &subject.expression);
			let (declaration, effects) =
				statements::initialize(checker, body, local, subject, None);
			Some((local, declaration, effects))
		})
	}

	/// Keep the subject in an unnamed local while its test and branches run.
	fn holding(
		&mut self,
		body: &mut Body<'tree>,
		span: SourceSpan,
		test: impl FnOnce(&mut Self, &mut Body<'tree>, LocalId) -> Option<Value>,
		hold: impl FnOnce(&mut Self, &mut Body<'tree>) -> Option<(LocalId, Statement, Effects)>,
	) -> Option<Value> {
		body.open_scope();
		let result = self.nested(span, 1, |checker| {
			let (local, declaration, effects) = hold(checker, body)?;
			let mut result = test(checker, body, local)?;
			let condition = result.condition.take();
			let mut block = result.into_block();
			block.prepend(declaration, effects);
			let mut result = block.into_value(span);
			result.condition = condition;
			Some(result)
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
			match branch.pattern {
				WhenBranchPattern::Expression(index) => {
					links.push((index, (index, branch.binding), branch.value))
				}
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
		// Exhaustiveness sees the exclusions proved on entry. The warnings
		// about earlier branches still compare patterns on the whole type.
		let excluded = match subject.value_type() {
			Type::Enumeration(id) => self
				.types
				.enumeration_members(id)
				.map(|member| member.value)
				.filter(|&number| !subject.side().may_equal(&body.facts, number))
				.collect::<Vec<_>>(),
			Type::Union(union)
				if let Some(ty @ Type::Enumeration(_)) =
					self.types.alternative(subject.value_type(), Kind::Number)
					&& let Some(payload) = &subject.integer_payload =>
			{
				body.facts
					.excluded_members(subject.holds(self, union, ty), **payload)
			}
			_ => Vec::new(),
		};
		let value = self.nested(span, links.len().saturating_sub(1), |checker| {
			checker.if_chain(
				body,
				&links,
				end,
				wants,
				|checker, body, (index, binding)| {
					let test = checker.pattern_test(body, &mut patterns, index);
					checker.branch_outcomes(body, &mut patterns, test, binding)
				},
			)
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
		} else {
			if let Some(item) = patterns
				.alternatives
				.iter_mut()
				.find(|item| matches!(item.value_type, Type::Enumeration(_)))
			{
				for number in excluded {
					item.cover(Some(Interval::exact(number)));
				}
			}
			if let Some(message) = patterns.missing(self, &subject) {
				self.error(codes::INCOMPLETE_WHEN, message, span);
				return None;
			}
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
		binding: Option<usize>,
	) -> Option<Box<BranchTest>> {
		for span in std::mem::take(&mut patterns.impossible) {
			self.impossible_pattern(patterns.subject_type, codes::IMPOSSIBLE_PATTERN, span);
		}
		let binding = match binding {
			Some(index) => {
				test.as_ref()?;
				Some(statements::Binding {
					pattern: index,
					subject: patterns.local,
					member: patterns.member,
					matched: std::mem::take(&mut patterns.matched),
				})
			}
			None => None,
		};
		if let Some(test) = &test
			&& !patterns.adds_values
		{
			self.warning(
				codes::COVERED_BRANCH,
				"Earlier branches already handle every pattern of this branch",
				test.span(),
			);
		}
		Some(Box::new(BranchTest {
			outcomes: self.outcomes(body, test, ConditionOf::When),
			binding,
		}))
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
		let alternatives = self.tree.alternatives(index);
		let span = self.span(index);
		patterns.adds_values = false;
		patterns.member = None;
		patterns.matched.clear();
		// One comparison under a chain of n - 1 alternatives.
		let mut test = self.nested(span, alternatives.len(), |checker| {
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
		if alternatives.len() != 1 {
			patterns.member = None;
		}
		if patterns.matched.iter().any(|(ty, _)| {
			matches!(
				ty,
				Type::Literal(_) | Type::FloatLiteral(_) | Type::BooleanLiteral(_)
			)
		}) && let Some(subject) = self.local_value(body, patterns.local, span)
			&& let Some(condition) = self.literal_test(
				body,
				&subject,
				patterns.matched.iter().map(|(ty, _)| *ty).collect(),
			) {
			test.condition = Some(condition);
		}
		self.covered_positions(body, patterns, &mut test);
		Some(test.at(span))
	}

	/// Several literals or ranges together can finish an alternative. In that case the
	/// remaining values at this position all match, even though no one comparison says so.
	fn covered_positions(&self, body: &Body, patterns: &mut Patterns, test: &mut Value) {
		if let Some(Type::Union(union)) = body
			.local(patterns.local)
			.and_then(|local| local.value_type)
			&& let Some(side) = body.facts.read(patterns.local)
		{
			let mut covered = Vec::new();
			for item in &mut patterns.alternatives {
				if let Remaining::Integers(values) = &item.remaining
					&& values.is_empty()
				{
					item.remaining = Remaining::Empty;
					covered.push(side.at_position(self.position(union, item.value_type)));
				}
			}
			if !covered.is_empty() {
				test.condition = Some(test.condition().covers(&covered));
			}
		}
	}

	fn pattern(
		&mut self,
		body: &mut Body<'tree>,
		patterns: &mut Patterns,
		index: usize,
	) -> Option<(Value, bool)> {
		let span = self.span(index);
		if let Some(fields) = self.flag_pattern(body, index, patterns.subject_type) {
			let literal = self.value(body, index, Wants::Type(fields))?;
			return self.match_literal(body, patterns, literal, span);
		}
		match syntax::pattern(self.tree, index) {
			Pattern::Type
				if let syntax::View::Name(name) = syntax::view(self.tree, index)
					&& let text = self.text(name)
					&& self.declared_type(text).is_none()
					&& crate::check::prelude_level(text).is_none()
					&& self.find_member(patterns.subject_type, text).is_some() =>
			{
				patterns.exclude(span)
			}
			Pattern::Type
				if let syntax::View::Name(name) = syntax::view(self.tree, index)
					&& let Some(local) = body.lookup(self.text(name))
					&& body
						.local(local)?
						.value_type
						.is_some_and(|value_type| self.is_range(value_type)) =>
			{
				self.error(
					codes::RANGE_WITHOUT_IN,
					"A stored range is a value: test it alone with `is in`",
					span,
				);
				None
			}
			Pattern::Type => {
				let expected = self.written_in(body, index, false)?;
				if let Type::Tagged(id) = expected
					&& self.types.tagged(id).union_name.is_empty()
				{
					patterns.member = Some(id);
				}
				self.type_pattern(body, patterns, expected, span)
			}
			Pattern::ImplicitMember(name) => {
				let message = format!(
					"Qualify a member pattern: write `{}.{}`",
					self.type_name(
						self.types
							.alternative(patterns.subject_type, Kind::Number)
							.unwrap_or(patterns.subject_type)
					),
					self.text(name)
				);
				self.error(codes::INVALID_MEMBER, message, span);
				None
			}
			Pattern::Member(first) => {
				if let Some(id) = self.inferred_member(
					body,
					index,
					MemberInput::Bare,
					Wants::Type(patterns.subject_type),
				)? {
					patterns.member = Some(id);
					return self.type_pattern(body, patterns, Type::Tagged(id), span);
				}
				let syntax::View::Access(operands) = syntax::view(self.tree, index) else {
					return None;
				};
				let qualifier = match self.qualified(Some(body), operands)? {
					Some((Reference::Type(owner), len)) if len == operands.len() => {
						let ty = self.resolved(owner, span)?;
						return self.type_pattern(body, patterns, ty, span);
					}
					Some((Reference::Type(owner), _)) => self.resolved(owner, span),
					_ => self.type_qualifier(body, first),
				};
				let Some(qualifier) = qualifier else {
					if let syntax::View::Name(name) = syntax::view(self.tree, first) {
						let name = self.text(name);
						if body.lookup(name).is_none() {
							self.written_in(body, first, false)?;
						}
					}
					self.error(
						codes::INVALID_MEMBER,
						"A member pattern needs the name of its type, as in `Color.red`",
						span,
					);
					return None;
				};
				if let Type::Enumeration(_) = qualifier {
					return self.literal_pattern(body, patterns, index);
				}
				let expected = self.written_in(body, index, false)?;
				if let Type::Tagged(id) = expected {
					patterns.member = Some(id);
				}
				self.type_pattern(body, patterns, expected, span)
			}
			Pattern::None | Pattern::Literal => self.literal_pattern(body, patterns, index),
			Pattern::Range(bounds) => self.range_pattern(body, patterns, bounds, span),
			Pattern::Tuple => {
				self.error(
					codes::TUPLE_PATTERN,
					"A pattern is never a tuple: test the parts separately",
					span,
				);
				None
			}
			Pattern::Invalid => {
				self.error(
					codes::IMPOSSIBLE_PATTERN,
					"Use a literal, a type, a qualified member or a range as the pattern",
					span,
				);
				None
			}
		}
	}

	fn impossible_pattern(&mut self, subject_type: Type, code: &'static str, span: SourceSpan) {
		let message = format!("This pattern cannot match {}", self.describe(subject_type));
		self.error(code, message, span);
	}

	fn type_pattern(
		&mut self,
		body: &mut Body<'tree>,
		patterns: &mut Patterns,
		expected: Type,
		span: SourceSpan,
	) -> Option<(Value, bool)> {
		let mut matching = Vec::new();
		let mut adds = false;
		let declared = body.local(patterns.local)?.value_type?;
		let mixed = self.types.both_integer_kinds(declared);
		for item in &mut patterns.alternatives {
			let actual = item.value_type;
			if let Type::Integer(given) = actual {
				for integer in self.types.integers(expected) {
					if mixed && given.base.is_wide() != integer.base.is_wide() {
						continue;
					}
					if let Some(added) = item.cover(Some(Interval::of(integer))) {
						let ty = Type::Integer(integer);
						if !matching.contains(&ty) {
							matching.push(ty);
							patterns.matched.push((ty, Some(Interval::of(integer))));
						}
						adds |= added;
					}
				}
			} else if self.matches_alternative(declared, expected, actual) {
				matching.push(actual);
				patterns.matched.push((actual, Interval::of_type(actual)));
				adds |= !item.is_empty();
				item.remaining = Remaining::Empty;
			} else if matches!(actual, Type::String | Type::Float | Type::Boolean) {
				for &ty in self.types.members(&expected) {
					if let Some(literal) = self.pattern_literal(ty, span)
						&& literal.value_type() == actual
					{
						adds |= !item.is_empty() && item.literal(&literal)?;
						matching.push(ty);
						patterns.matched.push((ty, literal.interval));
					}
				}
			} else if let Type::Enumeration(id) = actual
				&& let Some(wanted) = self.types.enumeration_id(expected)
				&& wanted.same_declaration(id)
			{
				let numbers: Vec<_> = self
					.types
					.enumeration_members(wanted)
					.map(|member| member.value)
					.filter(|&number| self.types.includes_member(id, number))
					.collect();
				for number in numbers {
					let ty = Type::Enumeration(self.types.enumeration_subset(id, vec![number]));
					let bounds = Some(Interval::exact(number));
					matching.push(ty);
					patterns.matched.push((ty, bounds));
					adds |= item.cover(bounds)?;
				}
			}
		}
		if matching.is_empty() {
			return patterns.exclude(span);
		}
		let test = self.nested(span, matching.len() - 1, |checker| {
			checker.logic_chain(
				body,
				LogicOperator::Or,
				&matching,
				span,
				|checker, body, item| checker.alternative_test(body, patterns.local, item, span),
			)
		})?;
		Some((test, adds))
	}

	/// A written object alternative in the subject names its own runtime tag.
	/// A pattern for a different shape can still match several alternatives.
	fn matches_alternative(&self, declared: Type, expected: Type, actual: Type) -> bool {
		let Type::Object(object) = actual else {
			return self.types.accepts(expected, actual);
		};
		self.types.members(&expected).iter().any(|&item| {
			if let Type::Object(other) = item
				&& self.types.members(&declared).contains(&item)
				&& self.types.distinct_origins(object, other)
			{
				return false;
			}
			self.types.accepts(item, actual)
		})
	}

	/// The value to compare when a literal type names part of an open type.
	fn pattern_literal(&self, ty: Type, span: SourceSpan) -> Option<Value> {
		match ty {
			Type::Literal(id) => {
				let text = self.types.literal(id);
				let mut value =
					Value::new(ExpressionKind::String(text.to_owned()), Type::String, span);
				value.interval = Some(Interval::units(text));
				Some(value)
			}
			Type::BooleanLiteral(value) => Some(Value::boolean(value, span)),
			Type::FloatLiteral(bits) => Some(Value::float(f64::from_bits(bits), Type::Float, span)),
			_ => None,
		}
	}

	pub fn alternative_test(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		alternative: Type,
		span: SourceSpan,
	) -> Option<Value> {
		let subject = self.local_value(body, local, span)?;
		if let Type::Integer(expected) = alternative {
			return self.integer_test(body, local, subject, expected, span);
		}
		if let Type::Enumeration(id) = alternative
			&& id.minimum == id.maximum
		{
			if !self.types.accepts(subject.value_type(), alternative) {
				return Some(Value::boolean(false, span));
			}
			let member = Value::integer(id.minimum.into(), alternative, span);
			return self.compared(vec![subject, member], &[ComparisonOperator::Equal], span);
		}
		if let Some(literal) = self.pattern_literal(alternative, span)
			&& self
				.types
				.accepts(subject.value_type(), literal.value_type())
		{
			return self.compared(vec![subject, literal], &[ComparisonOperator::Equal], span);
		}
		let Type::Union(union) = subject.value_type() else {
			return Some(Value::boolean(subject.value_type() == alternative, span));
		};
		if !self.types.alternatives(union).contains(&alternative) {
			return Some(Value::boolean(false, span));
		}
		// Compare constants directly. A member has its own tag even without data,
		// so testing it never needs to construct a tagged value.
		let constant = match alternative {
			Type::BooleanLiteral(value) => Some(ExpressionKind::Boolean(value)),
			Type::FloatLiteral(bits) => Some(ExpressionKind::Float(bits)),
			Type::None => Some(ExpressionKind::None),
			Type::Literal(id) => Some(ExpressionKind::String(self.types.literal(id).to_string())),
			_ => None,
		};
		if let Some(kind) = constant {
			let value = Value::new(kind, alternative, span);
			return self.compared(vec![subject, value], &[ComparisonOperator::Equal], span);
		}
		let mut test = Value::new(
			ExpressionKind::Is { local, alternative },
			Type::Boolean,
			span,
		);
		test.condition = Some(subject.holds(self, union, alternative));
		Some(test)
	}

	/// An IR kind test only selects the integer payload. Its bounds, when
	/// needed, are compared by the ordinary integer operations.
	fn integer_test(
		&mut self,
		body: &Body,
		local: LocalId,
		subject: Value,
		expected: IntegerType,
		span: SourceSpan,
	) -> Option<Value> {
		let wide = self
			.types
			.both_integer_kinds(body.local(local)?.value_type?)
			.then_some(expected.base.is_wide());
		let Some(hull) = self.types.integer_storage(subject.value_type(), wide) else {
			return Some(Value::boolean(false, span));
		};
		let range = Interval::of(expected);
		let kind = self.types.both_integer_kinds(subject.value_type())
			|| !self.types.only_integers(subject.value_type());
		let mut guard = if kind {
			let original = self
				.types
				.integer_storage(body.local(local)?.value_type?, Some(hull.base.is_wide()))?;
			let mut test = Value::new(
				ExpressionKind::Is {
					local,
					alternative: Type::Integer(original),
				},
				Type::Boolean,
				span,
			);
			test.condition = Some(subject.integer_kind(self, wide));
			Some(test)
		} else {
			None
		};
		if range.contains(Interval::of(hull)) {
			return Some(guard.unwrap_or_else(|| Value::boolean(true, span)));
		}
		if range.is_disjoint(Interval::of(hull)) {
			return Some(Value::boolean(false, span));
		}
		let mut values = Vec::new();
		if expected.minimum > hull.minimum {
			values.push(Value::integer(
				expected.minimum,
				Type::Integer(expected),
				span,
			));
		}
		values.push(subject.clone().into_integer_value(&self.types));
		if expected.maximum < hull.maximum {
			values.push(Value::integer(
				expected.maximum,
				Type::Integer(expected),
				span,
			));
		}
		let operators = vec![ComparisonOperator::LessOrEqual; values.len() - 1];
		let mut test = self.compared(values, &operators, span)?;
		test.condition = Some(subject.in_integer_range(self, range, test.condition(), wide));
		if let Some(first) = guard.take() {
			test.expression.kind = ExpressionKind::And {
				left: Box::new(first.expression),
				right: Box::new(test.expression.clone()),
			};
		}
		Some(test)
	}

	/// A literal tests equality directly. Equality already tests the kind and narrows
	/// the subject on success.
	fn literal_pattern(
		&mut self,
		body: &mut Body<'tree>,
		patterns: &mut Patterns,
		index: usize,
	) -> Option<(Value, bool)> {
		let span = self.span(index);
		let literal = self.value(body, index, Wants::NumericOperand(None))?;
		let literal = self.adapted(literal, patterns.subject_type)?;
		if let Type::Tagged(id) = literal.value_type() {
			patterns.member = Some(id);
			return self.type_pattern(body, patterns, Type::Tagged(id), span);
		}
		self.match_literal(body, patterns, literal, span)
	}

	fn match_literal(
		&mut self,
		body: &mut Body<'tree>,
		patterns: &mut Patterns,
		literal: Value,
		span: SourceSpan,
	) -> Option<(Value, bool)> {
		let subject = self.local_value(body, patterns.local, span)?;
		let mut adds = None;
		let mut possible = false;
		for item in &mut patterns.alternatives {
			let accepts = match (item.value_type, literal.value_type()) {
				(Type::Integer(integer), Type::Integer(_)) => {
					Interval::of(integer).contains(literal.side().interval)
				}
				(Type::Enumeration(_), Type::Enumeration(_)) => {
					self.types.accepts(item.value_type, literal.value_type())
				}
				_ => self.types.holds(item.value_type, literal.value_type()),
			};
			if accepts
				&& self.comparable(item.value_type, literal.value_type())
				&& let Some(added) = item.literal(&literal)
			{
				let matched = match &literal.expression.kind {
					ExpressionKind::String(text) => self.types.add_literal(text),
					ExpressionKind::Boolean(flag) => Type::BooleanLiteral(*flag),
					_ if item.value_type == Type::Float
						&& let Some(number) = literal.literal_float() =>
					{
						Type::float_literal(number)
					}
					_ if matches!(literal.value_type(), Type::Enumeration(_)) => {
						literal.value_type()
					}
					_ => item.value_type,
				};
				patterns.matched.push((matched, literal.interval));
				adds = Some(added || adds.unwrap_or(false));
				possible |= self
					.types
					.members(&subject.value_type())
					.contains(&item.value_type);
			}
		}
		let Some(adds) = adds else {
			return patterns.exclude(span);
		};
		if !possible {
			return Some((Value::boolean(false, span), adds));
		}
		let test = self.compared(vec![subject, literal], &[ComparisonOperator::Equal], span)?;
		Some((test, adds))
	}

	/// Test the integer alternative before evaluating any bounds.
	fn range_pattern(
		&mut self,
		body: &mut Body<'tree>,
		patterns: &mut Patterns,
		bounds: Vec<Bound>,
		span: SourceSpan,
	) -> Option<(Value, bool)> {
		let Some(integer) = self.types.integer_hull(patterns.subject_type) else {
			return patterns.exclude(span);
		};
		let local = patterns.local;
		let value_type = Type::Integer(integer);
		let subject = self.local_value(body, local, span)?;
		let mut tests = Vec::new();
		if !self.types.only_integers(subject.value_type()) {
			tests.push(Test::Alternative);
		}
		tests.extend(bounds.into_iter().map(Test::Bound));
		let mut range = Some(Interval::of(integer));
		let mut test = self.nested(span, tests.len().saturating_sub(1), |checker| {
			checker.logic_chain(
				body,
				LogicOperator::And,
				&tests,
				span,
				|checker, body, test| match test {
					Test::Alternative
						if checker.types.both_integer_kinds(patterns.subject_type) =>
					{
						checker.logic_chain(
							body,
							LogicOperator::Or,
							&[false, true],
							span,
							|checker, body, wide| {
								let integer = checker
									.types
									.integer_storage(patterns.subject_type, Some(wide))?;
								checker.alternative_test(body, local, Type::Integer(integer), span)
							},
						)
					}
					Test::Alternative => checker.alternative_test(body, local, value_type, span),
					Test::Bound(Bound::Start(index)) => {
						checker.lower_bound(body, local, value_type, index, &mut range)
					}
					Test::Bound(Bound::End(index, inclusive)) => {
						checker.upper_bound(body, local, value_type, index, inclusive, &mut range)
					}
				},
			)
		})?;
		let mut adds = None;
		for item in &mut patterns.alternatives {
			if matches!(item.value_type, Type::Integer(_))
				&& let Some(added) = item.cover(range)
			{
				adds = Some(added || adds.unwrap_or(false));
			}
		}
		let Some(adds) = adds else {
			return patterns.exclude(span);
		};
		patterns
			.matched
			.push((value_type, range.or_else(|| Interval::of_type(value_type))));
		if let Some(range) = range {
			test.condition = Some(subject.in_integer_range(self, range, test.condition(), None));
		}
		test.effects.has_effect |= range.is_none();
		Some((test, adds))
	}

	/// Even an unreachable operand of a covered pattern checks against its alternative.
	fn pattern_value(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		value_type: Type,
		span: SourceSpan,
	) -> Option<Value> {
		let subject = self.local_value(body, local, span)?;
		if !body.facts.is_reached() && subject.value_type() != value_type {
			return Some(Value::new(ExpressionKind::Local(local), value_type, span));
		}
		Some(subject.into_integer_value(&self.types))
	}

	/// Only literal bounds contribute to coverage. Every bound contributes
	/// its ordinary comparison and the facts that follow from it.
	fn lower_bound(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		value_type: Type,
		index: usize,
		range: &mut Option<Interval>,
	) -> Option<Value> {
		let span = self.span(index);
		let lower = self.value(body, index, Wants::NumericOperand(None))?;
		if !lower.effects.completes {
			*range = None;
			return Some(lower);
		}
		let subject = self.pattern_value(body, local, value_type, span)?;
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
		local: LocalId,
		value_type: Type,
		index: usize,
		inclusive: bool,
		range: &mut Option<Interval>,
	) -> Option<Value> {
		let span = self.span(index);
		let subject = self.pattern_value(body, local, value_type, span)?;
		let upper = self.value(body, index, Wants::NumericOperand(None))?;
		if !upper.effects.completes {
			*range = None;
			return Some(upper);
		}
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

fn integer_literal(value: &Value) -> Option<Integer> {
	match value.expression.kind {
		ExpressionKind::Integer(number) => Some(number),
		_ => None,
	}
}
