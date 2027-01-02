//! Arithmetic: negation and the binary operators, the type each result is checked against,
//! the overflow verdict, and the operands that division and power must not get.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, ComparisonOperator, Expression, ExpressionKind, FloatFunction, Integer,
	IntegerBase, IntegerType, Kind, Overflow, Target, TemplatePart, Type,
};
use crate::codes;
use crate::facts::{Condition, Origin, Proof, Side};
use crate::intervals::{self, Interval, Verdict};
use crate::scopes::{Body, OffsetRule};
use crate::syntax;
use crate::values::{Value, Wants, known};

/// Keep the bases that actually occur. A literal contributes its exact value
/// but no base, whereas a constant such as `UInt64.maxValue` carries a base.
fn bases(expression: &Expression, found: &mut Vec<IntegerBase>) {
	match &expression.kind {
		ExpressionKind::Negate { operand, .. } => bases(operand, found),
		ExpressionKind::Arithmetic {
			left,
			right,
			overflow: Overflow::Impossible | Overflow::Possible,
			..
		} => {
			bases(left, found);
			bases(right, found);
		}
		_ => {
			if let Type::Integer(integer) = expression.value_type
				&& (!matches!(expression.kind, ExpressionKind::Integer(_))
					|| integer.base.is_wide())
				&& !found.contains(&integer.base)
			{
				found.push(integer.base);
			}
		}
	}
}

impl IntegerBase {
	/// The computation type of an intermediate result. A wide destination
	/// contributes its width even when every operand is a literal.
	pub(crate) fn intermediate(operands: &[Self], hint: Option<Self>) -> Self {
		let has = |base| operands.contains(&base) || hint == Some(base);
		if has(Self::UInt128) {
			Self::UInt128
		} else if has(Self::Int128) || has(Self::UInt64) {
			Self::Int128
		} else if has(Self::Int64) {
			Self::Int64
		} else {
			Self::Integer
		}
	}
}

impl ArithmeticOperator {
	fn symbol(self) -> &'static str {
		match self {
			Self::Add => "+",
			Self::Subtract => "-",
			Self::Multiply => "*",
			Self::Divide => "/",
			Self::FloorDivide => "//",
			Self::FloorRemainder => "%%",
			Self::Power => "**",
		}
	}
}

impl<'tree> Checker<'tree> {
	/// `a + b + c`, folded from the left: each operator after the first nests one level deeper.
	/// Only the last operation gives the result that `wants` checks; the others are intermediate.
	pub fn arithmetic(
		&mut self,
		body: &mut Body<'tree>,
		operator: ArithmeticOperator,
		operands: &[usize],
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		self.nested(span, operands.len() - 2, |checker| {
			// A later operand may establish facts that cannot justify an earlier operation.
			let intermediate = checker.numeric_operand(wants);
			let first = checker.key_set_wants(operands[0], wants, intermediate);
			let (mut value, start) =
				if !matches!(first, Wants::Type(_)) && syntax::key_set(checker.tree, operands[0]) {
					let (left, right) =
						checker.key_set_operands(body, operands[0], operands[1], intermediate)?;
					(checker.binary(body, operator, left, right, wants), 2)
				} else {
					(checker.value(body, operands[0], first), 1)
				};
			for (position, &operand) in operands.iter().enumerate().skip(start) {
				if value.as_ref().is_some_and(|value| !value.effects.completes) {
					break;
				}
				let other = value
					.as_ref()
					.map_or(wants, |left| Wants::Type(left.value_type()));
				let expected = checker.key_set_wants(operand, other, intermediate);
				let held = value.as_ref().map(|left| left.expression.clone());
				let right = checker.after_arguments(body, held.as_ref(), |checker, body| {
					checker.value(body, operand, expected)
				});
				let destination = if position + 1 == operands.len() {
					wants
				} else {
					intermediate
				};
				value = value.zip(right).and_then(|(left, right)| {
					checker.binary(body, operator, left, right, destination)
				});
			}
			value.map(|value| value.at(span))
		})
	}

	/// Both the suffix and the constructor divide the operand by 100.
	pub fn percentage(&mut self, value: Value, span: SourceSpan) -> Option<Value> {
		if !matches!(value.value_type(), Type::Integer(_)) && !value.value_type().is_float() {
			let source = self.describe(value.value_type());
			self.error(
				codes::TYPE_MISMATCH,
				format!("Cannot convert {source} to `Percentage`: expected an integer or a float"),
				value.span(),
			);
			return None;
		}
		let written = match value.expression.kind {
			ExpressionKind::Integer(number) => Some(number.as_f64()),
			_ => value.literal_float(),
		};
		let kind = match written {
			Some(number) => ExpressionKind::Float((number / 100.0).to_bits()),
			None => ExpressionKind::ToPercentage(Box::new(value.expression)),
		};
		Some(Value::new(kind, Type::Percentage, span).with(None, value.effects))
	}

	pub fn negate(
		&mut self,
		body: &mut Body<'tree>,
		operand: usize,
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let operand = self.value(body, operand, self.numeric_operand(wants))?;
		if !operand.effects.completes {
			return Some(operand.at(span));
		}
		self.check_operands([&operand], wants)?;
		let operand = self.present(operand, "-")?;
		let (value_type, overflow, interval) = match operand.value_type() {
			number if number.is_float() || number == Type::Percentage => {
				(number, Overflow::Impossible, None)
			}
			Type::BigInt => (
				Type::BigInt,
				Overflow::Impossible,
				Some(operand.side().interval.negated()),
			),
			Type::Integer(_) => {
				let exact = known(operand.interval, operand.value_type());
				let destination =
					self.result_destination(wants, &[&operand.expression], exact.negated(), span)?;
				let verdict = intervals::negate(exact, Interval::of(destination));
				let (overflow, interval) = self.overflow(verdict, destination, span)?;
				(Type::Integer(destination), overflow, Some(interval))
			}
			_ => {
				self.not_a_number(&operand, "-");
				return None;
			}
		};
		let effects = operand.effects;
		let kind = ExpressionKind::Negate {
			operand: Box::new(operand.expression),
			overflow,
		};
		Some(Value::new(kind, value_type, span).with(interval, effects))
	}

	fn wide_hint(&self, wants: Wants) -> Option<IntegerBase> {
		match wants.value() {
			Wants::Type(expected) => self
				.types
				.integer_storage(expected, Some(true))
				.map(|n| n.base),
			Wants::NumericOperand(base) => base,
			_ => None,
		}
	}

	pub fn numeric_operand(&self, wants: Wants) -> Wants {
		if self.wanted(wants, Kind::Number) == Wants::Type(Type::BigInt)
			&& !matches!(wants.value(), Wants::Type(ty) if self.types.both_numeric_kinds(ty))
		{
			return Wants::Type(Type::BigInt);
		}
		Wants::NumericOperand(self.wide_hint(wants))
	}

	/// A literal without a wide neighbour or destination must fit `Integer`.
	pub fn check_operands<'value>(
		&mut self,
		values: impl IntoIterator<Item = &'value Value> + Clone,
		wants: Wants,
	) -> Option<()> {
		let wide = |value: &Value| {
			let ty = value.value_type();
			self.types.integer_storage(ty, Some(true)).is_some()
				|| self.types.alternative(ty, Kind::Number) == Some(Type::BigInt)
		};
		if self.wide_hint(wants).is_none() && !values.clone().into_iter().any(wide) {
			for value in values {
				if let ExpressionKind::Integer(number) = value.expression.kind {
					self.default_integer(number, value.span())?;
				}
			}
		}
		Some(())
	}

	/// A mixed destination offers two choices for the result check. Keep
	/// the operand representation if it suffices, and use the other kind
	/// if only that kind can hold the entire result interval.
	fn result_destination(
		&mut self,
		wants: Wants,
		operands: &[&Expression],
		range: Interval,
		span: SourceSpan,
	) -> Option<IntegerType> {
		if let Wants::Type(expected) = wants.value()
			&& self.types.both_integer_kinds(expected)
		{
			let mut found = Vec::new();
			for operand in operands {
				bases(operand, &mut found);
			}
			let wide = found.into_iter().any(IntegerBase::is_wide);
			let selected = self
				.types
				.integer_destination(expected, range, wide)
				.unwrap_or(wide);
			return self.types.integer_storage(expected, Some(selected));
		}
		self.destination(wants, operands, span)
	}

	pub(super) fn destination(
		&mut self,
		wants: Wants,
		operands: &[&Expression],
		span: SourceSpan,
	) -> Option<IntegerType> {
		if let Wants::Type(Type::Integer(expected)) = self.wanted(wants, Kind::Number) {
			return Some(expected);
		}
		let mut found = Vec::new();
		for operand in operands {
			bases(operand, &mut found);
		}
		if matches!(
			wants,
			Wants::Operand | Wants::NumericOperand(_) | Wants::Number | Wants::Discard
		) {
			let base = IntegerBase::intermediate(&found, self.wide_hint(wants));
			return Some(base.whole(self.target));
		}
		// On native targets `Int64` and `Integer` have equal ranges. An explicit
		// Int64 wins so inference is the same on both targets.
		if found.contains(&IntegerBase::Int64) {
			found.retain(|&base| base != IntegerBase::Integer);
		}
		let ranges = found.into_iter().map(|base| base.whole(self.target));
		let Some(hull) = ranges.clone().map(Interval::of).reduce(Interval::hull) else {
			return Some(self.integer());
		};
		let base = ranges
			.into_iter()
			.find(|whole| Interval::of(*whole) == hull);
		if base.is_none() {
			self.error(
				codes::MIXED_INTEGER_TYPES,
				"These integers have types of which none contains the others: write the type of the result",
				span,
			);
		}
		base
	}

	/// The verdict of an operation, or an error when it always overflows.
	pub(super) fn overflow(
		&mut self,
		verdict: Verdict,
		destination: IntegerType,
		span: SourceSpan,
	) -> Option<(Overflow, Interval)> {
		let interval = match verdict {
			Verdict::Impossible(interval) => return Some((Overflow::Impossible, interval)),
			Verdict::Possible => return Some((Overflow::Possible, Interval::of(destination))),
			Verdict::Certain(interval) => interval,
		};
		// outside the JavaScript bounds alone: past a bound of `Integer`, inside the native ones
		let (range, bounds) = (Interval::of(destination), Interval::bounds(self.target));
		let is_javascript_only = destination.base == IntegerBase::Integer
			&& self.target.is_javascript()
			&& !interval.is_disjoint(Interval::bounds(Target::Native))
			&& ((interval.minimum > range.maximum && range.maximum == bounds.maximum)
				|| (interval.maximum < range.minimum && range.minimum == bounds.minimum));
		let (code, note) = if is_javascript_only {
			(
				codes::OUTSIDE_JAVASCRIPT_BOUNDS,
				", which holds ±(2^53 − 1) on JavaScript",
			)
		} else {
			(codes::CERTAIN_OVERFLOW, "")
		};
		let destination = self.describe(Type::Integer(destination));
		let message = if interval.minimum == Integer::MIN || interval.maximum == Integer::MAX {
			format!("This result is always outside {destination}{note}")
		} else if interval.minimum == interval.maximum {
			format!("{} doesn't fit in {destination}{note}", interval.minimum)
		} else {
			format!(
				"This always overflows: its result is between {} and {}, outside {destination}{note}",
				interval.minimum, interval.maximum
			)
		};
		self.error(code, message, span);
		None
	}

	fn not_a_number(&mut self, operand: &Value, operator: &str) {
		if self.unconstrained_operation(operand.value_type(), operator, operand.span()) {
			return;
		}
		let message = format!(
			"`{operator}` works on numbers, but this is {}",
			self.describe(operand.value_type())
		);
		self.error(codes::NOT_NUMBER, message, operand.span());
	}

	pub fn subject(&self, span: SourceSpan) -> String {
		let text = self.source(span);
		match text.is_empty() || text.contains('\n') {
			true => "This value".to_string(),
			false => format!("`{text}`"),
		}
	}

	/// The code there.
	pub(crate) fn source(&self, span: SourceSpan) -> &'tree str {
		(self.tree.source.get(span.start..span.end)).unwrap_or_default()
	}

	/// A possible failure guards the right operand. The ordinary lowering of a
	/// binary operation still evaluates the left first, even if the guard throws.
	pub fn checked_operand(
		&mut self,
		body: &mut Body<'tree>,
		operator: ArithmeticOperator,
		right: Value,
	) -> Option<Value> {
		let zero = Side::within(Interval::exact(0));
		let (condition, role, invalid, error, comparison) = match operator {
			ArithmeticOperator::FloorDivide | ArithmeticOperator::FloorRemainder => (
				Condition::Not(Box::new(Condition::equal(right.side(), zero))),
				"divisor",
				"zero",
				"DivisionByZero",
				ComparisonOperator::NotEqual,
			),
			ArithmeticOperator::Power => (
				Condition::at_most(zero, right.side(), 0),
				"exponent",
				"negative",
				"ArithmeticError",
				ComparisonOperator::GreaterOrEqual,
			),
			_ => return Some(right),
		};
		let span = right.span();
		match body.facts.prove_condition(&condition) {
			Proof::Always => return Some(right),
			Proof::Never => {
				self.error(
					codes::INVALID_OPERAND,
					format!(
						"This {role} is always {invalid}: the operation can never give a result"
					),
					span,
				);
				return None;
			}
			Proof::Unknown => {}
		}
		let power = operator == ArithmeticOperator::Power;
		if body.cover.is_none() {
			let test = if power { ">= 0" } else { "!= 0" };
			let subject = self.subject(span);
			let name = match right.expression.kind {
				ExpressionKind::Local(_) => subject.trim_matches('`'),
				_ => role,
			};
			self.error(
				codes::UNHANDLED_ERROR,
				format!(
					"{subject} can be {invalid}. Test it first with `if {name} {test}`, or handle `{error}` with `try` or `catch`."
				),
				span,
			);
			return None;
		}
		let mut interval = right.side().interval;
		let fields = if power {
			interval.minimum = 0.into();
			vec![Value::new(
				ExpressionKind::String("negative exponent".to_owned()),
				Type::String,
				span,
			)]
		} else {
			Vec::new()
		};
		let failure = self.operation_failure(body, operator.symbol(), error, fields, span)?;
		let mut guarded = self.held(body, right, span, |checker, body, local| {
			let value = checker.local_value(body, local, span)?;
			let value_type = value.value_type();
			let zero = Value::integer_literal(0.into(), Type::Integer(checker.integer()), span);
			let valid = checker.compared(vec![value.clone(), zero], &[comparison], span)?;
			Some(Value::choice(valid, value, failure, value_type, span))
		})?;
		guarded.interval = Some(interval);
		Some(guarded)
	}

	/// A literal can be converted during checking. The dynamic path evaluates
	/// the argument and its rounded value once each, before checking the range.
	pub fn rounded_integer(
		&mut self,
		body: &mut Body<'tree>,
		destination: IntegerType,
		function: FloatFunction,
		input: Value,
		operation: &str,
		span: SourceSpan,
	) -> Option<Value> {
		let input = self.present(input, operation)?;
		let input = self.adapted(input, Type::Float)?;
		if !input.value_type().is_float() {
			let source = self.describe(input.value_type());
			self.error(
				codes::TYPE_MISMATCH,
				format!("`{operation}` expects a float, found {source}"),
				input.span(),
			);
			return None;
		}
		let result = Type::Integer(destination);
		let name = self.type_name(result);
		// The lower bound and *exclusive* end of each built-in integer
		// interval are exact in binary64, even for UInt128.
		let minimum = destination.minimum.as_f64();
		let end = (destination.maximum + 1).as_f64();
		if let Some(number) = input.known_float(Some(body)) {
			let rounded = match function {
				FloatFunction::Round => number.round(),
				FloatFunction::Floor => number.floor(),
				FloatFunction::Ceiling => number.ceil(),
				FloatFunction::Truncate => number.trunc(),
				_ => unreachable!("rounding method"),
			};
			if !(minimum..end).contains(&rounded) {
				self.error(
					codes::CERTAIN_OVERFLOW,
					format!("The rounded value never fits in `{name}`"),
					span,
				);
				return None;
			}
			let integer = if rounded < 0.0 {
				Integer::new(rounded as i128)
			} else {
				Integer::from(rounded as u128)
			};
			return Some(Value::integer(integer, result, span));
		}

		let checked = self.held(body, input, span, |checker, body, local| {
			let original = checker.local_value(body, local, span)?;
			let rounded = original
				.clone()
				.into_float(Type::Float)
				.float_method(function, span);
			checker.held(body, rounded, span, |checker, body, local| {
				let rounded = checker.local_value(body, local, span)?;
				let fits = checker.compared(
					vec![
						Value::float(minimum, Type::Float, span),
						rounded.clone(),
						Value::float(end, Type::Float, span),
					],
					&[ComparisonOperator::LessOrEqual, ComparisonOperator::Less],
					span,
				)?;
				let message = |suffix| {
					Value::new(
						ExpressionKind::Template(vec![
							TemplatePart::Expression(original.expression.clone()),
							TemplatePart::Text(suffix),
						]),
						Type::String,
						span,
					)
				};
				let problem = Value::choice(
					original.clone().float_method(FloatFunction::IsFinite, span),
					message(format!(" doesn't fit in {name}")),
					message(" is not a finite number".to_owned()),
					Type::String,
					span,
				);
				let failure = checker.operation_failure(
					body,
					operation,
					"ArithmeticError",
					vec![problem],
					span,
				)?;
				Some(Value::choice(fits, rounded, failure, Type::Float, span))
			})
		})?;
		let kind = ExpressionKind::ToInteger(Box::new(checked.expression));
		Some(Value::new(kind, result, span).with(Some(Interval::of(destination)), checked.effects))
	}

	/// An explicit integer conversion has a checked path when only some inputs fit.
	pub fn integer_conversion(
		&mut self,
		body: &mut Body<'tree>,
		destination: IntegerType,
		value: Value,
		span: SourceSpan,
	) -> Option<Value> {
		let value_type = Type::Integer(destination);
		let name = self.type_name(value_type);
		let value = self.present(value, &name)?;
		if !matches!(value.value_type(), Type::Integer(_) | Type::BigInt) {
			let advice = if value.value_type().is_float() {
				"choose how to round it with `round`, `floor`, `ceil` or `truncate`"
			} else {
				"expected an integer"
			};
			self.error(
				codes::CONVERSION_TOO_NARROW,
				format!(
					"Cannot convert {} to `{name}`: {advice}",
					self.describe(value.value_type())
				),
				value.span(),
			);
			return None;
		}
		let source = value.side().interval;
		let range = Interval::of(destination);
		let origin = value.origin;
		let checked = match intervals::verdict(source, range) {
			Verdict::Impossible(_) => value,
			Verdict::Certain(_) => {
				self.error(
					codes::CERTAIN_OVERFLOW,
					format!("This value never fits in `{name}`"),
					span,
				);
				return None;
			}
			Verdict::Possible => self.held(body, value, span, |checker, body, local| {
				let value = checker.local_value(body, local, span)?;
				let source_type = value.value_type();
				let mut values = Vec::new();
				if source.minimum < range.minimum {
					values.push(Value::integer_literal(range.minimum, value_type, span));
				}
				values.push(value.clone());
				if source.maximum > range.maximum {
					values.push(Value::integer_literal(range.maximum, value_type, span));
				}
				let operators = vec![ComparisonOperator::LessOrEqual; values.len() - 1];
				let fits = checker.compared(values, &operators, span)?;
				let message = Value::new(
					ExpressionKind::Template(vec![
						TemplatePart::Expression(value.expression.clone()),
						TemplatePart::Text(format!(" doesn't fit in {name}")),
					]),
					Type::String,
					span,
				);
				let failure = checker.operation_failure(
					body,
					&name,
					"ArithmeticError",
					vec![message],
					span,
				)?;
				Some(Value::choice(fits, value, failure, source_type, span))
			})?,
		};
		let interval = Interval {
			minimum: source.minimum.max(range.minimum),
			maximum: source.maximum.min(range.maximum),
		};
		let kind = ExpressionKind::ToInteger(Box::new(checked.expression));
		let mut result = Value::new(kind, value_type, span).with(Some(interval), checked.effects);
		result.origin = origin;
		Some(result)
	}

	pub fn mixed_numbers(&mut self, left: &Value, symbol: &str, right: &Value) {
		let first = self.describe(left.value_type());
		let second = self.describe(right.value_type());
		let action = match symbol {
			"*" => format!("multiply {first} by {second}"),
			"/" => format!("divide {first} by {second}"),
			"+" => format!("add {first} and {second}"),
			"-" => format!("subtract {second} from {first}"),
			"//" | "%%" | "**" => format!("use `{symbol}` on {first} and {second}"),
			_ => format!("compare {first} with {second}"),
		};
		// the conversion goes to the wider float of the two: `Float32(count)`, `Float(single)`
		let numbers = [left, right].map(|value| self.without_none(value.value_type()));
		let target =
			if numbers.contains(&Some(Type::Float)) || numbers.contains(&Some(Type::Percentage)) {
				Type::Float
			} else if numbers.contains(&Some(Type::Float32)) {
				Type::Float32
			} else {
				Type::BigInt
			};
		let name = self.type_name(target);
		let converted = |value: &Value, number| {
			let span = value.span();
			let source = self.tree.source.get(span.start..span.end).unwrap_or("…");
			if number == Some(target) || symbol == "*" && number == Some(Type::Percentage) {
				source.to_owned()
			} else {
				format!("{name}({source})")
			}
		};
		let message = format!(
			"Cannot {action}: write `{} {symbol} {}`",
			converted(left, numbers[0]),
			converted(right, numbers[1])
		);
		self.error(
			codes::MIXED_NUMBERS,
			message,
			SourceSpan::new(left.span().start, right.span().end),
		);
	}

	/// `left operator right`, on two numbers or, for `+`, on two strings.
	pub fn binary(
		&mut self,
		body: &mut Body<'tree>,
		operator: ArithmeticOperator,
		left: Value,
		right: Value,
		wants: Wants,
	) -> Option<Value> {
		use ArithmeticOperator::*;
		if !right.effects.completes {
			return Some(right.after(left));
		}
		let left = self.present(left, operator.symbol())?;
		// Preserving the union can prove nonzero even when the hull spans zero.
		let excludes_zero = matches!(operator, FloorDivide | FloorRemainder)
			&& matches!(right.value_type(), Type::Union(_))
			&& self.types.only_integers(right.value_type())
			&& self
				.types
				.integers(right.value_type())
				.all(|n| n.maximum < 0 || n.minimum > 0);
		let right = self.present(right, operator.symbol())?;
		self.check_operands([&left, &right], wants)?;
		let mut left = self.adapted(left, right.value_type())?;
		let mut right = self.adapted(right, left.value_type())?;
		let span = SourceSpan::new(left.span().start, right.span().end);
		let mut effects = left.effects.then(right.effects);
		let (left_type, right_type) = (left.value_type(), right.value_type());
		let (value_type, overflow, interval, origin) = match (left_type, right_type, operator) {
			(Type::Fields(_), _, _) | (_, Type::Fields(_), _) => {
				return self.flag_arithmetic(left, right, operator, span);
			}
			(Type::String, Type::String, Add) => {
				let length = left.side().interval.concatenated(right.side().interval);
				let kind = ExpressionKind::Concatenate {
					left: Box::new(left.expression),
					right: Box::new(right.expression),
				};
				return Some(Value::new(kind, Type::String, span).with(Some(length), effects));
			}
			(Type::String, _, Add) | (_, Type::String, Add) => {
				let other = if left_type == Type::String {
					&right
				} else {
					&left
				};
				self.error(
					codes::CONCATENATE_NOT_STRING,
					format!(
						"`+` joins two strings, but this is {}: write it in a template, like \"text {{value}}\"",
						self.describe(other.value_type())
					),
					other.span(),
				);
				return None;
			}
			(Type::Integer(_), Type::Integer(_), Divide) | (Type::BigInt, Type::BigInt, Divide) => {
				left = left.into_float(Type::Float);
				right = right.into_float(Type::Float);
				(Type::Float, Overflow::Impossible, None, None)
			}
			(Type::Percentage, Type::Percentage, Add | Subtract | Multiply) => {
				(Type::Percentage, Overflow::Impossible, None, None)
			}
			(Type::Percentage, Type::Percentage, Divide) => {
				(Type::Float, Overflow::Impossible, None, None)
			}
			(float, Type::Percentage, Multiply) | (Type::Percentage, float, Multiply)
				if float.is_float() =>
			{
				(float, Overflow::Impossible, None, None)
			}
			(float, other, _) if float.is_float() && float == other => {
				(float, Overflow::Impossible, None, None)
			}
			(Type::BigInt, Type::BigInt, _) => {
				right = self.checked_operand(body, operator, right)?;
				effects = left.effects.then(right.effects);
				let interval =
					Interval::big_operation(operator, left.side().interval, right.side().interval);
				(Type::BigInt, Overflow::Impossible, Some(interval), None)
			}
			(Type::Integer(_), Type::Integer(_), _) => {
				if !excludes_zero {
					right = self.checked_operand(body, operator, right)?;
				}
				effects = left.effects.then(right.effects);
				let (destination, overflow, interval, origin) =
					self.integer_arithmetic(body, operator, &left, &right, wants, span)?;
				(Type::Integer(destination), overflow, Some(interval), origin)
			}
			_ if left_type.is_number() && right_type.is_number() => {
				self.mixed_numbers(&left, operator.symbol(), &right);
				return None;
			}
			_ => {
				let wrong = if left_type.is_number() { &right } else { &left };
				self.not_a_number(wrong, operator.symbol());
				return None;
			}
		};
		let kind = ExpressionKind::Arithmetic {
			operator,
			left: Box::new(left.expression),
			right: Box::new(right.expression),
			overflow,
		};
		let mut value = Value::new(kind, value_type, span).with(interval, effects);
		value.origin = origin;
		Some(value)
	}

	fn integer_arithmetic(
		&mut self,
		body: &Body,
		operator: ArithmeticOperator,
		left: &Value,
		right: &Value,
		wants: Wants,
		span: SourceSpan,
	) -> Option<(IntegerType, Overflow, Interval, Option<Origin>)> {
		let operands = [&left.expression, &right.expression];
		let exact = intervals::arithmetic(operator, left.side().interval, right.side().interval);
		let destination = self.result_destination(wants, &operands, exact, span)?;
		let verdict = intervals::verdict(exact, Interval::of(destination));
		let (overflow, interval) = match body.offsets {
			OffsetRule::Exact => (Overflow::Impossible, exact),
			OffsetRule::MustFit if !matches!(verdict, Verdict::Impossible(_)) => {
				self.error(
					codes::PREDICATE_OVERFLOW,
					"This operation can overflow, and a predicate must be exact: narrow its operands with an earlier test, like `i < length and i + 1 < length`",
					span,
				);
				return None;
			}
			_ => self.overflow(verdict, destination, span)?,
		};
		// an offset is a fact only when its operation has no check (section 6.6)
		let origin = match (overflow, operator) {
			(Overflow::Impossible, ArithmeticOperator::Add) => left
				.offset_by(right.constant())
				.or_else(|| right.offset_by(left.constant())),
			(Overflow::Impossible, ArithmeticOperator::Subtract) => {
				left.offset_by(right.constant().map(|constant| -constant))
			}
			_ => None,
		};
		Some((destination, overflow, interval, origin))
	}
}
