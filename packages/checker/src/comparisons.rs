//! Comparisons: chains of comparisons and `is none`, and the conditions that they give the
//! facts.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{Block, ComparisonOperator, ExpressionKind, Statement, Type};
use crate::codes;
use crate::facts::{Condition, Side};
use crate::intervals::Interval;
use crate::scopes::{Body, gather};
use crate::values::{Effects, Value, Wants};

impl ComparisonOperator {
	fn symbol(self) -> &'static str {
		match self {
			Self::Equal => "==",
			Self::NotEqual => "!=",
			Self::Less => "<",
			Self::LessOrEqual => "<=",
			Self::Greater => ">",
			Self::GreaterOrEqual => ">=",
		}
	}
}

/// What `left operator right` says: bounds between two integers or two Booleans, the presence
/// of an optional, nothing for other values. `a != b` is the negation of `a == b`.
fn comparison_condition(
	left: &Value,
	operator: ComparisonOperator,
	right: &Value,
) -> Option<Condition> {
	if left.value_type().may_be_none() || right.value_type().may_be_none() {
		return presence_condition(left, operator, right);
	}
	Interval::of_type(left.value_type()).and(Interval::of_type(right.value_type()))?;
	let equal = || {
		known_boolean(left, right)
			.or_else(|| known_boolean(right, left))
			.unwrap_or_else(|| Condition::equal(left.side(), right.side()))
	};
	let (left, right) = (left.side(), right.side());
	Some(match operator {
		ComparisonOperator::Less => Condition::at_most(left, right, -1),
		ComparisonOperator::LessOrEqual => Condition::at_most(left, right, 0),
		ComparisonOperator::Greater => Condition::at_most(right, left, -1),
		ComparisonOperator::GreaterOrEqual => Condition::at_most(right, left, 0),
		ComparisonOperator::Equal => equal(),
		ComparisonOperator::NotEqual => Condition::Not(Box::new(equal())),
	})
}

/// What `==` and `!=` say when a side may be `none`: equal to `none`, the presence of the other
/// side is 0; equal to a value that is never `none`, the optional holds one. Two optionals say
/// nothing: their presences are not their values.
fn presence_condition(
	left: &Value,
	operator: ComparisonOperator,
	right: &Value,
) -> Option<Condition> {
	let (optional, other) = match left.value_type() {
		Type::Optional(_) => (left, right),
		_ => (right, left),
	};
	let present = Condition::holds(optional.presence());
	let equal = match other.value_type() {
		Type::None => Condition::Not(Box::new(present)),
		other_type if other_type.may_be_none() => return None,
		// a false test may be another value: the `and` of the presence and of the test itself,
		// which no fact knows
		_ => {
			let test = Condition::holds(Side::within(Interval::of_type(Type::Boolean)?));
			Condition::And(Box::new(present), Box::new(test))
		}
	};
	match operator {
		ComparisonOperator::Equal => Some(equal),
		ComparisonOperator::NotEqual => Some(Condition::Not(Box::new(equal))),
		_ => None,
	}
}

/// `known == other` for two Booleans when `known` is a constant, `true` or `false`: what
/// `other` says, or its negation. The sides alone would lose what a test says.
fn known_boolean(known: &Value, other: &Value) -> Option<Condition> {
	if other.value_type() != Type::Boolean {
		return None;
	}
	Some(match known.constant()? {
		0 => Condition::Not(Box::new(other.condition())),
		_ => other.condition(),
	})
}

impl<'tree> Checker<'tree> {
	/// Whether two values can be compared: two integers always are, a value that may be `none`
	/// with one of the type of its other values, and `none` with a value that may be `none`.
	fn comparable(&self, first: Type, second: Type) -> bool {
		match (self.without_none(first), self.without_none(second)) {
			(Some(first), Some(second)) => {
				self.types.same_values(first, second)
					|| matches!((first, second), (Type::Integer(_), Type::Integer(_)))
			}
			_ => first.may_be_none() && second.may_be_none(),
		}
	}

	/// A chain of comparisons; `a == b` is a chain of one.
	pub fn comparison(
		&mut self,
		body: &mut Body<'tree>,
		operands: &[usize],
		operators: Vec<ComparisonOperator>,
		span: SourceSpan,
	) -> Option<Value> {
		self.nested(span, operands.len().saturating_sub(2), |checker| {
			checker.comparison_chain(body, operands, &operators, span)
		})
	}

	fn comparison_chain(
		&mut self,
		body: &mut Body<'tree>,
		operands: &[usize],
		operators: &[ComparisonOperator],
		span: SourceSpan,
	) -> Option<Value> {
		let values = self.compared_operands(body, operands, operators)?;
		self.compared(values, operators, span)
	}

	/// The chain of comparisons of checked operands.
	pub fn compared(
		&mut self,
		mut values: Vec<Value>,
		operators: &[ComparisonOperator],
		span: SourceSpan,
	) -> Option<Value> {
		// an integer literal in a chain of floats, optional or not, is a float
		if values
			.iter()
			.any(|value| self.without_none(value.value_type()) == Some(Type::Float))
		{
			values = values
				.into_iter()
				.map(|value| self.adapted(value, Type::Float))
				.collect::<Option<_>>()?;
		}
		let is_ordering = |operator: &ComparisonOperator| {
			!matches!(
				operator,
				ComparisonOperator::Equal | ComparisonOperator::NotEqual
			)
		};
		let ascending = operators.iter().all(|operator| {
			matches!(
				operator,
				ComparisonOperator::Less | ComparisonOperator::LessOrEqual
			)
		});
		let descending = operators.iter().all(|operator| {
			matches!(
				operator,
				ComparisonOperator::Greater | ComparisonOperator::GreaterOrEqual
			)
		});
		let first_type = values.first()?.value_type();
		if operators.iter().any(is_ordering) {
			if !ascending && !descending {
				self.error(
					codes::MIXED_CHAIN,
					"A chain of comparisons goes in one direction: use `<` and `<=`, or `>` and `>=`",
					span,
				);
				return None;
			}
			for value in &values {
				self.present(value, operators[0].symbol())?;
			}
			if let Some(unordered) = values
				.iter()
				.find(|value| !value.value_type().is_number() && value.value_type() != Type::String)
			{
				let message = format!(
					"{} has no order: only numbers and strings are compared with `<`",
					self.describe(unordered.value_type())
				);
				self.error(codes::NOT_ORDERED, message, span);
				return None;
			}
		}
		if let Some(position) = values.iter().position(|value| {
			!self.comparable(value.value_type(), first_type) || first_type == Type::Void
		}) {
			let other = &values[position];
			let is_number = |value_type| self.without_none(value_type).is_some_and(Type::is_number);
			if is_number(first_type) && is_number(other.value_type()) {
				self.mixed_numbers(
					&values[position - 1],
					operators[position - 1].symbol(),
					other,
				);
				return None;
			}
			let message = format!(
				"This compares {} with {}: compare two values of the same type",
				self.describe(first_type),
				self.describe(other.value_type())
			);
			self.error(codes::INCOMPATIBLE_COMPARISON, message, span);
			return None;
		}
		let effects = values
			.iter()
			.fold(Effects::NONE, |effects, value| effects.then(value.effects));
		let condition = values
			.windows(2)
			.zip(operators)
			.filter_map(|(pair, &operator)| match pair {
				[left, right] => comparison_condition(left, operator, right),
				_ => None,
			})
			.reduce(|left, right| Condition::And(Box::new(left), Box::new(right)));
		let mut values = values.into_iter();
		let first = values.next()?;
		let rest = operators
			.iter()
			.copied()
			.zip(values.map(|value| value.expression))
			.collect();
		let kind = ExpressionKind::Comparison {
			first: Box::new(first.expression),
			rest,
		};
		let mut value = Value::new(kind, Type::Boolean, span).with(None, effects);
		value.condition = condition;
		Some(value)
	}

	/// `value is none` is `value == none`, and `is not none` is `!=`. On a value that is never
	/// `none`, or always, the test is decided: never true is an error, always true a warning, and
	/// its value is then `true` once the value is evaluated.
	pub fn is_none(
		&mut self,
		body: &mut Body<'tree>,
		value: usize,
		negated: bool,
		span: SourceSpan,
	) -> Option<Value> {
		let value = self.operand(body, value, Wants::Operand)?;
		if let Type::Optional(_) = value.value_type() {
			return self.none_test(value, negated, span);
		}
		let is_always_none = value.value_type() == Type::None;
		let reason = if is_always_none {
			"is always `none`"
		} else {
			"is never `none`"
		};
		let subject = self.subject(value.span());
		if is_always_none == negated {
			let message = format!("{subject} {reason}, so this test is never true");
			self.error(codes::NEVER_MATCHES, message, span);
			return None;
		}
		let message = format!("{subject} {reason}, so this test is always true: remove it");
		self.warning(codes::ALWAYS_MATCHES, message, span);
		let effects = value.effects;
		let always = Value::new(ExpressionKind::Boolean(true), Type::Boolean, span);
		let block = Block {
			statements: vec![Statement::Expression(value.expression)],
			result: Some(Box::new(always.expression)),
		};
		Some(Value::new(ExpressionKind::Do(block), Type::Boolean, span).with(None, effects))
	}

	/// A written presence test on an optional, or a test supplied by a pattern.
	pub fn none_test(&mut self, value: Value, negated: bool, span: SourceSpan) -> Option<Value> {
		if !matches!(value.value_type(), Type::Optional(_)) {
			return Some(Value::boolean(
				(value.value_type() == Type::None) != negated,
				span,
			));
		}
		let operator = if negated {
			ComparisonOperator::NotEqual
		} else {
			ComparisonOperator::Equal
		};
		let none = Value::new(ExpressionKind::None, Type::None, span);
		self.compared(vec![value, none], &[operator], span)
	}

	/// The operands of a chain of comparisons. One after the second runs only when the
	/// comparisons before it are true, so it is checked with their facts, and the facts after the
	/// chain join each way out.
	fn compared_operands(
		&mut self,
		body: &mut Body<'tree>,
		operands: &[usize],
		operators: &[ComparisonOperator],
	) -> Option<Vec<Value>> {
		let mut leaving = None;
		let mut values: Vec<Option<Value>> = Vec::with_capacity(operands.len());
		for (position, &operand) in operands.iter().enumerate() {
			if let [.., Some(left), Some(right)] = values.as_slice() {
				if let Some(condition) = comparison_condition(left, operators[position - 2], right)
				{
					body.split(&condition, true, &mut leaving);
				} else {
					gather(&mut leaving, body.facts.clone());
				}
			}
			values.push(self.operand(body, operand, Wants::Operand));
		}
		body.rejoin(leaving);
		values.into_iter().collect()
	}
}
