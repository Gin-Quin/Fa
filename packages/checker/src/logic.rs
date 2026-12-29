//! Booleans: `not`, `and`, `or` and `??`, which split the facts between their operands, and
//! the condition of an `if`, a `while`, an `assert` or a clause, with the facts of its outcomes.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ExpressionKind, Type};
use crate::codes;
use crate::facts::{Condition, Facts};
use crate::scopes::Body;
use crate::syntax::LogicOperator;
use crate::values::{ConditionOf, Value, Wants, Way};

impl<'tree> Checker<'tree> {
	pub fn not(
		&mut self,
		body: &mut Body<'tree>,
		operand: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let operand = self.value(body, operand, Wants::Value)?;
		if !operand.effects.completes {
			return Some(operand.at(span));
		}
		let operand = self.present(operand, "not")?;
		let operand = self.as_boolean(operand)?;
		Some(Self::negation(operand).at(span))
	}

	/// The negation of a Boolean: `not (a == b)` is `a != b`, and `not (a != b)` is `a == b`.
	pub fn negation(operand: Value) -> Value {
		if !operand.effects.completes {
			return operand;
		}
		let condition = Condition::Not(Box::new(operand.condition()));
		let span = operand.span();
		let mut expression = operand.expression;
		let kind = if let ExpressionKind::Comparison { rest, .. } = &mut expression.kind
			&& let [(operator, _)] = rest.as_mut_slice()
			&& let Some(opposite) = operator.opposite_equality()
		{
			*operator = opposite;
			expression.kind
		} else {
			ExpressionKind::Not(Box::new(expression))
		};
		let mut value = Value::new(kind, Type::Boolean, span).with(None, operand.effects);
		value.condition = Some(condition);
		value
	}

	pub fn logic(
		&mut self,
		body: &mut Body<'tree>,
		operator: LogicOperator,
		operands: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		self.nested(span, operands.len() - 2, |checker| {
			checker.logic_chain(body, operator, operands, span, Self::boolean)
		})
	}

	/// Written operands or tests supplied by a pattern. A range can have
	/// one bound or none, in which case every integer matches.
	pub fn logic_chain<T: Copy>(
		&mut self,
		body: &mut Body<'tree>,
		operator: LogicOperator,
		operands: &[T],
		span: SourceSpan,
		mut read: impl FnMut(&mut Self, &mut Body<'tree>, T) -> Option<Value>,
	) -> Option<Value> {
		match operands {
			[] => Some(Value::boolean(operator == LogicOperator::And, span)),
			&[only] => read(self, body, only),
			_ => self
				.logic_operands(body, operator, operands, read)
				.map(|value| value.at(span)),
		}
	}

	fn logic_operands<T: Copy>(
		&mut self,
		body: &mut Body<'tree>,
		operator: LogicOperator,
		operands: &[T],
		mut read: impl FnMut(&mut Self, &mut Body<'tree>, T) -> Option<Value>,
	) -> Option<Value> {
		// `and` checks each operand with the ones before true, `or` with them false; the facts
		// after the chain join each way out
		let goes_on_when = operator == LogicOperator::And;
		let mut leaving = None;
		let mut previous: Option<Condition> = None;
		let mut values = Some(Vec::with_capacity(operands.len()));
		for &operand in operands {
			if let Some(previous) = &previous {
				body.split(previous, goes_on_when, &mut leaving);
			}
			let value = read(self, body, operand);
			let stops = value.as_ref().is_some_and(|value| !value.effects.completes);
			previous = value.as_ref().map(Value::condition);
			match (value, &mut values) {
				(Some(value), Some(values)) => values.push(value),
				_ => values = None,
			}
			if stops {
				break;
			}
		}
		body.rejoin_tests(leaving);
		let mut values = values?.into_iter();
		let first = values.next()?;
		Some(values.fold(first, |left, right| {
			let span = SourceSpan::new(left.span().start, right.span().end);
			if !right.effects.completes {
				return Self::leaving_test(left, right, goes_on_when, span);
			}
			let effects = left.effects.then(right.effects);
			let condition = (Box::new(left.condition()), Box::new(right.condition()));
			let (left, right) = (Box::new(left.expression), Box::new(right.expression));
			let (kind, condition) = match operator {
				LogicOperator::And => (
					ExpressionKind::And { left, right },
					Condition::And(condition.0, condition.1),
				),
				LogicOperator::Or => (
					ExpressionKind::Or { left, right },
					Condition::Or(condition.0, condition.1),
				),
			};
			let mut value = Value::new(kind, Type::Boolean, span).with(None, effects);
			value.condition = Some(condition);
			value
		}))
	}

	/// The test completes only by skipping its right side. Keep that fact for
	/// the value of the test as well as for the operands that follow.
	pub fn leaving_test(left: Value, right: Value, goes_on_when: bool, span: SourceSpan) -> Value {
		let constant = Value::boolean(!goes_on_when, span);
		let interval = constant.interval;
		let (yes, no) = if goes_on_when {
			(right, constant)
		} else {
			(constant, right)
		};
		let mut result = Value::choice(left, yes, no, Type::Boolean, span);
		result.interval = interval;
		result
	}

	/// `a ?? b ?? c`, folded from the left: each `??` after the first nests one level deeper. The
	/// type expected goes to the right sides, and its optional to the left ones.
	pub fn fallback(
		&mut self,
		body: &mut Body<'tree>,
		operands: &[usize],
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let (wants, left_wants) = match wants.value() {
			Wants::Type(expected) => (Wants::Type(expected), Wants::Type(self.optional(expected))),
			_ => (Wants::Value, Wants::Value),
		};
		self.nested(span, operands.len() - 2, |checker| {
			let mut value = checker.value(body, operands[0], left_wants);
			for (position, &operand) in operands.iter().enumerate().skip(1) {
				if value.as_ref().is_some_and(|value| !value.effects.completes) {
					break;
				}
				let right_wants = if position + 1 == operands.len() {
					wants
				} else {
					left_wants
				};
				value = checker.fallback_step(body, value, operand, right_wants);
			}
			value.map(|value| value.at(span))
		})
	}

	/// `left ?? right`: the right side runs only when the left side is `none`, so it is checked
	/// with the left side absent, and the facts after join both ways, as for `or`. The value is
	/// the type of two ways, the left side without `none` and the right side.
	pub fn fallback_step(
		&mut self,
		body: &mut Body<'tree>,
		left: Option<Value>,
		right: usize,
		wants: Wants,
	) -> Option<Value> {
		let left = left.and_then(|left| {
			self.optional_operand(
				left,
				codes::FALLBACK_NOT_OPTIONAL,
				"is never `none` here, so the value after `??` is never used: remove it",
				"is always `none` here: write the value after `??` alone",
			)
		});
		let mut leaving = None;
		if let Some(left) = &left
			&& let Type::Union(union) = left.value_type()
		{
			body.split(&left.holds(self, union, Type::None), true, &mut leaving);
		}
		let right = self.value(body, right, wants);
		body.rejoin(leaving);
		let (left, right) = (left?, right?);
		let inner = self.without_none(left.value_type())?;
		let right = self.adapted(right, inner)?;
		let left_way = Way {
			value_type: Some(inner),
			interval: None,
			is_literal: false,
			span: left.span(),
		};
		let joined = self.join(left_way, Way::of_value(&right), wants)?;
		let span = SourceSpan::new(left.span().start, right.span().end);
		let effects = left.effects.then(right.effects.optional());
		let result = joined.value_type();
		let left_type = if self.types.changes_records(inner, result) {
			self.optional(result)
		} else {
			left.value_type()
		};
		let kind = ExpressionKind::Fallback {
			left: Box::new(self.joined_record(body, left.expression, left_type)?),
			right: Box::new(self.joined_record(body, right.expression, result)?),
		};
		Some(Value::new(kind, joined.value_type(), span).with(joined.interval, effects))
	}

	/// The left side of `??` or of `?.`, which must be an optional, narrowing included. A value
	/// that is never `none`, or always is, gets `code` with the reason of its case.
	pub fn optional_operand(
		&mut self,
		left: Value,
		code: &'static str,
		never: &str,
		always: &str,
	) -> Option<Value> {
		let reason = match left.value_type() {
			value_type if value_type.is_optional() => return Some(left),
			Type::None => always,
			_ => never,
		};
		let message = format!("{} {reason}", self.subject(left.span()));
		self.error(code, message, left.span());
		None
	}

	/// An expression that must be a `Boolean`.
	pub fn boolean(&mut self, body: &mut Body<'tree>, index: usize) -> Option<Value> {
		let value = self.value(body, index, Wants::Value)?;
		if value.effects.completes {
			self.as_boolean(value)
		} else {
			Some(value)
		}
	}

	fn as_boolean(&mut self, value: Value) -> Option<Value> {
		if value.value_type().scalar_base() != Type::Boolean {
			let advice = if value.value_type().may_be_none() {
				"test it instead, like `value is not none`"
			} else {
				"compare it instead, like `count > 0`"
			};
			self.error(
				codes::NOT_BOOLEAN,
				format!(
					"Expected a `Boolean`, found {}: nothing else is true or false, {advice}",
					self.describe(value.value_type())
				),
				value.span(),
			);
			return None;
		}
		Some(value)
	}

	/// The condition of an `if`, `while`, `assert` or `where`, and the facts when it is true and
	/// when it is false. A condition that the facts decide, a literal included, is a warning.
	/// The code of the outcome that the facts exclude is still checked, as code that is never
	/// reached.
	pub fn condition(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		context: ConditionOf,
	) -> (Option<Value>, Facts, Facts) {
		let read = self.compile_time.read;
		let condition = self.boolean(body, index);
		// The same code can have another constant.
		let context = match self.compile_time.read == read {
			true => context,
			false => ConditionOf::When,
		};
		self.outcomes(body, condition, context)
	}

	pub fn outcomes(
		&mut self,
		body: &Body,
		condition: Option<Value>,
		context: ConditionOf,
	) -> (Option<Value>, Facts, Facts) {
		let Some(condition) = condition else {
			return (None, body.facts.clone(), body.facts.clone());
		};
		if !condition.effects.completes {
			return (Some(condition), body.facts.clone(), body.facts.clone());
		}
		let (when_true, when_false) = body.facts.outcomes(&condition.condition());
		let decided = match (when_true.is_reached(), when_false.is_reached()) {
			_ if context == ConditionOf::When || !body.facts.is_reached() => None,
			// The facts can come from the constants of this instance alone.
			_ if self.bound_constants().next().is_some() => None,
			(false, _) => Some(false),
			(_, false) => Some(true),
			_ => None,
		};
		if let Some(value) = decided {
			let advice = match (context, value) {
				_ if condition.effects.has_effect => "only its effects matter",
				(ConditionOf::While, true) => "use `loop` to repeat forever",
				(ConditionOf::Assert, true) => "remove the `assert`",
				(ConditionOf::Assert, false) => "the program always stops here",
				(ConditionOf::Where, true) => "remove this `where` clause",
				(ConditionOf::Where, false) => "no call can satisfy this `where` clause",
				(ConditionOf::Ensures, true) => "remove this `ensures` clause",
				(ConditionOf::Ensures, false) => "no return can satisfy this `ensures` clause",
				_ => "remove the test",
			};
			self.warning(
				codes::CONSTANT_CONDITION,
				format!("This condition is always {value}: {advice}"),
				condition.span(),
			);
		}
		(Some(condition), when_true, when_false)
	}
}
