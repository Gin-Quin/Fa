//! Comparisons: chains of comparisons, and the conditions that they give the facts.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ComparisonOperator, ExpressionKind, Type};
use crate::codes;
use crate::facts::{Condition, Side};
use crate::intervals::Interval;
use crate::scopes::{Body, gather};
use crate::syntax::{self, View};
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

	/// `!=` for `==` and the reverse. An ordering has no opposite: with a float NaN, `a < b`
	/// and `a >= b` are both false.
	pub fn opposite_equality(self) -> Option<Self> {
		match self {
			Self::Equal => Some(Self::NotEqual),
			Self::NotEqual => Some(Self::Equal),
			_ => None,
		}
	}
}

/// Comparisons constrain values of integers and Booleans, and positions in unions.
fn comparison_condition(
	checker: &Checker,
	left: &Value,
	operator: ComparisonOperator,
	right: &Value,
) -> Option<Condition> {
	let order = |first: &Value, second: &Value, maximum| {
		let ((Type::Integer(_), Type::Integer(_)) | (Type::BigInt, Type::BigInt)) =
			(first.value_type(), second.value_type())
		else {
			return None;
		};
		Some(Condition::at_most(first.side(), second.side(), maximum))
	};
	match operator {
		ComparisonOperator::Less => order(left, right, -1),
		ComparisonOperator::LessOrEqual => order(left, right, 0),
		ComparisonOperator::Greater => order(right, left, -1),
		ComparisonOperator::GreaterOrEqual => order(right, left, 0),
		ComparisonOperator::Equal => equality_condition(checker, left, right),
		ComparisonOperator::NotEqual => {
			let equal = equality_condition(checker, left, right)?;
			Some(Condition::Not(Box::new(equal)))
		}
	}
}

/// Equal values have the same alternative. Its position alone decides equality
/// only when the alternative has a single value.
fn equality_condition(checker: &Checker, left: &Value, right: &Value) -> Option<Condition> {
	let (value, union, other) = match (left.value_type(), right.value_type()) {
		(Type::Union(_), Type::Union(_)) => return None,
		(Type::Union(union), other) => (left, union, other),
		(other, Type::Union(union)) => (right, union, other),
		// Equal lengths do not imply equal items.
		(Type::Table(_), Type::Table(_))
		| (Type::Array(_), Type::Array(_))
		| (Type::String, Type::String) => return None,
		_ => {
			Interval::of_type(left.value_type())?;
			Interval::of_type(right.value_type())?;
			return known_boolean(left, right)
				.or_else(|| known_boolean(right, left))
				.or_else(|| Some(Condition::equal(left.side(), right.side())));
		}
	};
	if matches!(other, Type::Integer(_)) && checker.types.integer_hull(value.value_type()).is_some()
	{
		let number = if matches!(left.value_type(), Type::Integer(_)) {
			left
		} else {
			right
		};
		let equal = Condition::equal(value.numeric_side(&checker.types), number.side());
		if number.constant().is_some() {
			return Some(value.in_integer_range(checker, number.side().interval, equal, None));
		}
		return Some(Condition::And(
			Box::new(value.integer_kind(checker, None)),
			Box::new(equal),
		));
	}
	// a `String` beside a union of literals is in no alternative of its own
	let alternative = checker.types.alternative_for(Type::Union(union), other)?;
	let position = value.holds(checker, union, alternative);
	if checker.types.has_one_value(alternative) {
		return Some(position);
	}
	let test = if matches!(alternative, Type::Enumeration(_))
		&& let Some(payload) = &value.integer_payload
	{
		let member = if matches!(left.value_type(), Type::Enumeration(_)) {
			left
		} else {
			right
		};
		Condition::equal(**payload, member.side())
	} else {
		Condition::holds(Side::within(Interval::of_type(Type::Boolean)?))
	};
	Some(Condition::And(Box::new(position), Box::new(test)))
}

/// `known == other` for two Booleans when `known` is a constant, `true` or `false`: what
/// `other` says, or its negation. The sides alone would lose what a test says.
fn known_boolean(known: &Value, other: &Value) -> Option<Condition> {
	if other.value_type() != Type::Boolean {
		return None;
	}
	Some(match known.constant()? {
		value if value == 0 => Condition::Not(Box::new(other.condition())),
		_ => other.condition(),
	})
}

impl<'tree> Checker<'tree> {
	/// One type must accept the other. Integers of any ranges and
	/// members of the same enumeration also compare.
	pub fn comparable(&self, first: Type, second: Type) -> bool {
		if first != Type::None
			&& second != Type::None
			&& (self.lacks_equality(first) || self.lacks_equality(second))
		{
			return false;
		}
		let numbers: fn(Type, Type) -> bool = |first, second| {
			matches!(
				(first, second),
				(Type::Integer(_), Type::Integer(_)) | (Type::Enumeration(_), Type::Enumeration(_))
			)
		};
		self.types.accepts_with(first, second, numbers)
			|| self.types.accepts_with(second, first, numbers)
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
		let mut values = self.compared_operands(body, operands, operators)?;
		if values.last().is_some_and(|value| !value.effects.completes) {
			let stop = values.pop()?;
			return Some(match values.len() {
				0 => stop.at(span),
				1 => stop.after(values.pop()?).at(span),
				_ => {
					let operands_before_stop = values.len() - 1;
					let test = self.compared(values, &operators[..operands_before_stop], span)?;
					Self::leaving_test(test, stop, true, span)
				}
			});
		}
		// Record alternatives and arrays of records compare in the same
		// representation, just as on a store into the wider operand.
		if operators.iter().all(|op| op.opposite_equality().is_some())
			&& let Some(target) = values.iter().map(Value::value_type).find(|&target| {
				values
					.iter()
					.all(|value| self.types.accepts(target, value.value_type()))
			}) {
			values = values
				.into_iter()
				.map(|value| {
					let mut value = self.record_store(body, value, target)?;
					// The list `[]` becomes the pool that it is compared with.
					if matches!(value.expression.kind, ExpressionKind::Array(_))
						&& self.types.holds_data(vec![target], Type::is_pool)
					{
						value.expression.value_type = target;
					}
					Some(value)
				})
				.collect::<Option<_>>()?;
			(values.iter()).for_each(|value| self.check_borrowed_input(body, value));
		}
		let literal = match (&values[..], operators) {
			([left, right], [ComparisonOperator::Equal | ComparisonOperator::NotEqual]) => {
				[(left, right), (right, left)]
					.into_iter()
					.find_map(|(value, other)| {
						let literal = match &other.expression.kind {
							ExpressionKind::String(text) => self.types.add_literal(text),
							ExpressionKind::Boolean(flag)
								if matches!(value.value_type(), Type::Union(_)) =>
							{
								Type::BooleanLiteral(*flag)
							}
							_ if other.value_type() == Type::Float => {
								Type::float_literal(other.known_float(Some(body))?)
							}
							_ => return None,
						};
						self.literal_test(body, value, vec![literal])
					})
			}
			_ => None,
		};
		let mut result = self.compared(values, operators, span)?;
		if let Some(test) = literal {
			result.condition = Some(if operators[0] == ComparisonOperator::NotEqual {
				Condition::Not(Box::new(test))
			} else {
				test
			});
		}
		Some(result)
	}

	/// The chain of comparisons of checked operands.
	pub fn compared(
		&mut self,
		mut values: Vec<Value>,
		operators: &[ComparisonOperator],
		span: SourceSpan,
	) -> Option<Value> {
		// a literal adapts to the other operands: an integer literal in a chain of floats,
		// optional or not, is a float, and a string literal beside literal types is one
		let types: Vec<Type> = values.iter().map(Value::value_type).collect();
		self.check_operands(values.iter(), Wants::Operand)?;
		values = values
			.into_iter()
			.map(|value| {
				types
					.iter()
					.try_fold(value, |value, &other| self.adapted(value, other))
			})
			.collect::<Option<_>>()?;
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
		if operators.iter().any(is_ordering) {
			if !ascending && !descending {
				self.error(
					codes::MIXED_CHAIN,
					"A chain of comparisons goes in one direction: use `<` and `<=`, or `>` and `>=`",
					span,
				);
				return None;
			}
			values = values
				.into_iter()
				.map(|value| self.present(value, operators[0].symbol()))
				.collect::<Option<_>>()?;
			if let Some(unordered) = values
				.iter()
				.find(|value| !value.value_type().is_number() && value.value_type() != Type::String)
			{
				let (code, advice) = match unordered.value_type() {
					Type::Enumeration(_) => (
						codes::UNORDERED_ENUMERATION,
						"compare the integers with `Integer(value)`",
					),
					_ => (
						codes::NOT_ORDERED,
						"only numbers and strings are compared with `<`",
					),
				};
				let message = format!(
					"{} has no order: {advice}",
					self.describe(unordered.value_type())
				);
				self.error(code, message, span);
				return None;
			}
		}
		let first_type = values.first()?.value_type();
		// An optional containing a function can be compared with none.
		// Comparing the first operand with itself would reject that test.
		if let Some((position, other)) =
			values
				.iter()
				.enumerate()
				.skip(1)
				.find(|&(position, value)| {
					!self.comparable(value.value_type(), first_type)
						|| first_type == Type::Void
						|| (first_type == Type::None
							&& !self
								.comparable(value.value_type(), values[position - 1].value_type()))
				}) {
			let mut is_number =
				|value_type| self.without_none(value_type).is_some_and(Type::is_number);
			if is_number(first_type) && is_number(other.value_type()) {
				self.mixed_numbers(
					&values[position - 1],
					operators[position - 1].symbol(),
					other,
				);
				return None;
			}
			let message = if self.lacks_equality(first_type) {
				format!(
					"This compares {}: a function, a task, a subscription and a shared value have no equality",
					self.describe(first_type)
				)
			} else {
				format!(
					"This compares {} with {}: compare two values of the same type",
					self.describe(first_type),
					self.describe(other.value_type())
				)
			};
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
				[left, right] => comparison_condition(self, left, operator, right),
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

	/// The operands of a chain of comparisons. One after the second runs only when the
	/// comparisons before it are true, so it is checked with their facts, and the facts after the
	/// chain join each way out.
	fn compared_operands(
		&mut self,
		body: &mut Body<'tree>,
		operands: &[usize],
		operators: &[ComparisonOperator],
	) -> Option<Vec<Value>> {
		// A leading implicit member has no effects. Read its type from the other side.
		if let &[first, second] = operands
			&& operators[0].opposite_equality().is_some()
		{
			if syntax::key_set(self.tree, first) {
				let (literal, value) =
					self.key_set_operands(body, first, second, Wants::Operand)?;
				return Some(vec![literal, value]);
			}
			for (member, other) in [(first, second), (second, first)] {
				if let View::ImplicitMember(name) = syntax::view(self.tree, member) {
					let value = self.value(body, other, Wants::Operand)?;
					if !value.effects.completes {
						return Some(vec![value]);
					}
					// The operand supplies a declaration, not a destination.
					let literal = self.implicit_member(
						name,
						self.span(member),
						Wants::Type(value.value_type()),
					)?;
					return Some(if member == first {
						vec![literal, value]
					} else {
						vec![value, literal]
					});
				}
			}
		}
		let mut leaving = None;
		let mut values: Vec<Option<Value>> = Vec::with_capacity(operands.len());
		for (position, &operand) in operands.iter().enumerate() {
			if let [.., Some(left), Some(right)] = values.as_slice() {
				if let Some(condition) =
					comparison_condition(self, left, operators[position - 2], right)
				{
					body.split(&condition, true, &mut leaving);
				} else {
					gather(&mut leaving, body.facts.clone());
				}
			}
			let other = values
				.last()
				.and_then(Option::as_ref)
				.map_or(Wants::Value, |left| Wants::Type(left.value_type()));
			let wants = self.key_set_wants(operand, other, Wants::NumericOperand(None));
			let value = body.selecting(|body, mark| {
				let next = self.value(body, operand, wants)?;
				if let Some(Some(previous)) = values.last() {
					self.check_held(body, &previous.expression, mark, next.span())?;
				}
				Some(next)
			});
			let stopped = value.as_ref().is_some_and(|value| !value.effects.completes);
			values.push(value);
			if stopped {
				break;
			}
		}
		body.rejoin_tests(leaving);
		values.into_iter().collect()
	}
}
