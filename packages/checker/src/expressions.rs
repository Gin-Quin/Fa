//! Expressions: the dispatch over their kinds, whether a value goes where a type is expected,
//! literals, templates and names.

use fa_parser::nodes::{IntegerLiteral, StringPart};
use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{
	ExpressionKind, IntegerBase, IntegerType, LocalId, Target, TemplatePart, Type,
};
use crate::codes;
use crate::intervals::Interval;
use crate::scopes::{Body, OffsetRule};
use crate::statements;
use crate::syntax::{self, View, later};
use crate::values::{Effects, Value, Wants, known};

impl<'tree> Checker<'tree> {
	/// `an Integer`, `a UInt8`, `a Boolean`, …
	pub fn describe(&self, value_type: Type) -> String {
		if !value_type.has_values() {
			return "no value".to_string();
		}
		let name = self.type_name(value_type);
		let article = if name.starts_with('I') { "an" } else { "a" };
		format!("{article} `{name}`")
	}

	pub fn type_name(&self, value_type: Type) -> String {
		match value_type {
			Type::Integer(integer) => integer.name(self.target),
			Type::Float => "Float".to_string(),
			Type::Boolean => "Boolean".to_string(),
			Type::String => "String".to_string(),
			Type::None => "None".to_string(),
			Type::Optional(inner) => format!("{}?", self.type_name(self.types.get(inner))),
			Type::Object(object) => self.object_name(object),
			Type::Void => "Void".to_string(),
			Type::Never => "Never".to_string(),
		}
	}

	/// What the place wants of a value, besides the guarantees, where a `T` goes where a `T?` is
	/// expected as it goes where a `T` is.
	pub fn wanted(&self, wants: Wants) -> Wants {
		match wants.value() {
			Wants::Type(expected) => Wants::Type(self.without_none(expected).unwrap_or(expected)),
			wants => wants,
		}
	}

	/// Refuses an operand that may be `none`: no operation reads through an optional yet.
	pub fn present(&mut self, value: &Value, operator: &str) -> Option<()> {
		if !value.value_type().may_be_none() {
			return Some(());
		}
		let message = format!(
			"{} may be `none`, and `{operator}` needs a value",
			self.subject(value.span())
		);
		self.error(codes::MAY_BE_NONE, message, value.span());
		None
	}

	/// `Integer` on the target.
	pub fn integer(&self) -> IntegerType {
		IntegerBase::Integer.whole(self.target)
	}

	/// Checks an expression, one level deeper, and its type when one is expected.
	pub fn value(&mut self, body: &mut Body<'tree>, index: usize, wants: Wants) -> Option<Value> {
		self.checked_value(body, index, wants, false)
	}

	/// The last expression of a block: a value of the expected type, or no value, which leaves
	/// the block without one for its caller to report.
	pub fn tail(&mut self, body: &mut Body<'tree>, index: usize, wants: Wants) -> Option<Value> {
		self.checked_value(body, index, wants, true)
	}

	fn checked_value(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
		accepts_void: bool,
	) -> Option<Value> {
		let span = self.span(index);
		let value = self.nested(span, 1, |checker| checker.expression(body, index, wants))?;
		self.typed(body, value, wants, accepts_void)
	}

	/// The value, when it has the type expected. A value that the function returns, unless an
	/// `if` hands it to its arms, proves the guarantees of the function.
	pub fn typed(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		wants: Wants,
		accepts_void: bool,
	) -> Option<Value> {
		let is_void = value.value_type() == Type::Void;
		if let Wants::Type(expected) = wants.value()
			&& value.effects.completes
			&& !(accepts_void && is_void)
			&& !self.goes_into(body, &value, expected)
		{
			return None;
		}
		let hands_down = matches!(
			value.expression.kind,
			ExpressionKind::If { .. } | ExpressionKind::Do(_) | ExpressionKind::Loop { .. }
		);
		if let Wants::Result(expected) = wants
			&& value.effects.completes
			&& !is_void
			&& !hands_down
		{
			let returned = value.saved(&mut body.facts, expected);
			self.prove_guarantees(body, Some(returned), value.span());
		}
		Some(value)
	}

	/// Whether a value goes where `expected` is. A `T` goes where a `T?` is expected as it goes
	/// where a `T` is, `none` goes where any optional is, and a `U?` where a `T?` is when every
	/// `U` is a `T`.
	fn goes_into(&mut self, body: &Body<'tree>, value: &Value, expected: Type) -> bool {
		let actual = value.value_type();
		let target = if actual.may_be_none() {
			expected
		} else {
			self.without_none(expected).unwrap_or(expected)
		};
		let message = match (target, actual) {
			// An exact offset in a clause can exceed even its own type.
			(Type::Integer(target), Type::Integer(_)) => {
				let is_literal = matches!(value.expression.kind, ExpressionKind::Integer(_));
				let interval = known(value.interval, actual);
				return self.fits(value.span(), is_literal, interval, target, body.offsets);
			}
			_ if self.types.same_values(actual, target) => return true,
			(Type::Optional(_), Type::None) => return true,
			(Type::Optional(_), Type::Optional(_)) => {
				let inner = (self.without_none(target), self.without_none(actual));
				if let (Some(Type::Integer(target)), Some(Type::Integer(actual))) = inner
					&& Interval::of(target).contains(Interval::of(actual))
				{
					return true;
				}
				None
			}
			(_, Type::None) if matches!(value.expression.kind, ExpressionKind::None) => Some((
				codes::NONE_NOT_ACCEPTED,
				format!(
					"Expected {} here, which is never `none`: write the type `{}?` to accept it",
					self.describe(target),
					self.type_name(target)
				),
			)),
			_ if actual.may_be_none() && !target.may_be_none() => Some((
				codes::MAY_BE_NONE,
				format!(
					"{} may be `none`, but {} is expected here",
					self.subject(value.span()),
					self.describe(target)
				),
			)),
			_ => None,
		};
		let (code, message) = message.unwrap_or_else(|| {
			let expected = self.describe(expected);
			let actual = self.describe(actual);
			let message = match value.expression.kind {
				ExpressionKind::Arithmetic { .. } | ExpressionKind::Negate { .. } => {
					format!("The result is {actual}, not {expected}")
				}
				_ => format!("Expected {expected} here, but this is {actual}"),
			};
			(codes::TYPE_MISMATCH, message)
		});
		self.error(code, message, value.span());
		false
	}

	/// Whether an integer value goes where `expected` is: its interval must be inside the range.
	/// A literal of one value is named by that value. `rule` chooses the advice: a clause holds
	/// no test.
	pub fn fits(
		&mut self,
		span: SourceSpan,
		is_literal: bool,
		interval: Interval,
		expected: IntegerType,
		rule: OffsetRule,
	) -> bool {
		let range = Interval::of(expected);
		if range.contains(interval) {
			return true;
		}
		let (code, subject, [be, fit, exceed]) = match interval.minimum {
			value if is_literal && value == interval.maximum => (
				codes::LITERAL_DOES_NOT_FIT,
				value.to_string(),
				["is", "doesn't fit", "exceeds"],
			),
			_ => (
				codes::MAY_NOT_FIT,
				self.subject(span),
				["may be", "may not fit", "may exceed"],
			),
		};
		let is_below = interval.minimum < range.minimum;
		// a value that may be negative says so; a whole type is named; a ranged one gives the
		// bound it breaks
		let is_ranged = expected != expected.base.whole(self.target);
		let problem = match (is_below, is_ranged) {
			(true, _) if expected.minimum == 0 && code == codes::MAY_NOT_FIT => {
				format!("{be} negative")
			}
			(_, false) => format!("{fit} in {}", self.describe(Type::Integer(expected))),
			(true, true) => format!("{be} less than the minimum value of {}", expected.minimum),
			(false, true) => format!("{exceed} the maximum value of {}", expected.maximum),
		};
		let advice = match rule {
			_ if code != codes::MAY_NOT_FIT => "",
			OffsetRule::Exact => ": state its range in an earlier `where`",
			_ => ": narrow it with a test first",
		};
		self.error(code, format!("{subject} {problem}{advice}"), span);
		false
	}

	/// Checks an expression whose value is used: it must complete.
	pub fn operand(&mut self, body: &mut Body<'tree>, index: usize, wants: Wants) -> Option<Value> {
		let value = self.value(body, index, wants)?;
		self.completing(value)
	}

	/// An operand that may give no value, which its caller reports with its own code.
	pub fn operand_or_void(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
	) -> Option<Value> {
		let value = self.tail(body, index, wants)?;
		self.completing(value)
	}

	fn completing(&mut self, value: Value) -> Option<Value> {
		if !value.effects.completes {
			self.later(
				later("a value that never exists (`Never`)", 1),
				value.span(),
			);
			return None;
		}
		Some(value)
	}

	/// Every arm is a call: the frame of this function is on the stack once per level of
	/// nesting, and it stays small only that way.
	fn expression(&mut self, body: &mut Body<'tree>, index: usize, wants: Wants) -> Option<Value> {
		let span = self.span(index);
		match syntax::view(self.tree, index) {
			View::Template(parts) => self.template(body, parts, span),
			View::Name(name) => self.name(body, name, span),
			View::Negate(operand) => self.negate(body, operand, span, wants),
			View::Not(operand) => self.not(body, operand, span),
			View::Arithmetic { operator, operands } => {
				self.arithmetic(body, operator, operands, span, wants)
			}
			View::Comparison {
				operands,
				operators,
			} => self.comparison(body, operands, operators, span),
			View::Is {
				value,
				pattern,
				negated,
			} => self.is_expression(body, value, pattern, negated, span),
			View::Logic { operator, operands } => self.logic(body, operator, operands, span),
			View::Fallback(operands) => self.fallback(body, operands, span, wants),
			View::Call { callee, arguments } => self.call(body, index, callee, arguments),
			View::Access(operands) => self.access(body, operands, span),
			View::Object(members) => self.object_literal(body, None, members, span, wants),
			View::TypedObject { type_name, members } => {
				self.object_literal(body, Some(type_name), members, span, wants)
			}
			View::Tuple {
				items,
				is_grouped: true,
			} => self.tuple_literal(body, items, span, wants),
			View::Tuple { items, .. } => self.tuple_without_parentheses(items, span),
			View::Index { target, index } => self.item(body, target, index, span),
			View::If { .. } => self.if_expression(body, index, wants),
			View::When { subject, branches } => {
				self.when_expression(body, subject, branches, span, wants)
			}
			View::Do(block) => self.do_block(body, block, span, wants),
			View::Loop(loop_body) => {
				statements::loop_expression(self, body, loop_body, span, wants)
			}
			view => self.simple(view, span, wants),
		}
	}

	/// A literal, or an expression refused without looking inside.
	fn simple(&mut self, view: View<'tree>, span: SourceSpan, wants: Wants) -> Option<Value> {
		let refusal = match view {
			View::Integer(_) | View::Float(_) | View::String(_) if self.parser_reported(span) => {
				return None;
			}
			View::Integer(literal) => return self.literal(literal, span, wants),
			View::Float(value) if value.is_finite() => return Some(Value::float(value, span)),
			View::Float(_) => {
				self.error(
					codes::FLOAT_LITERAL_DOES_NOT_FIT,
					"This literal is too large for a `Float`",
					span,
				);
				return None;
			}
			View::Boolean(value) => return Some(Value::boolean(value, span)),
			View::String(text) => {
				return Some(Value::new(
					ExpressionKind::String(text.to_string()),
					Type::String,
					span,
				));
			}
			View::None => return Some(Value::new(ExpressionKind::None, Type::None, span)),
			View::Invalid => return None,
			View::EmptyGroup => {
				self.error(
					codes::TOO_FEW_ITEMS,
					"`()` is not a value: write a value between the parentheses",
					span,
				);
				return None;
			}
			View::Placeholder => {
				self.error(
					codes::LATER_LEVEL,
					"`...` leaves out code in an example: write the code it stands for",
					span,
				);
				return None;
			}
			View::Later(later, _) => later,
			View::Optional(_) => later("an optional type used as a value", 1),
			View::Function { .. } => later("a function declared inside a block", 2),
			View::For(_) | View::While { .. } => {
				self.error(
					codes::LOOP_WITHOUT_VALUE,
					"A `for` or a `while` may run zero times, so it has no value: use a `loop` and `break` with the value",
					span,
				);
				return None;
			}
			_ => later("a statement used as a value", 1),
		};
		self.later(refusal, span);
		None
	}

	fn literal(
		&mut self,
		literal: IntegerLiteral,
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		if self.wanted(wants) == Wants::Type(Type::Float) {
			return self.float_literal(literal.magnitude, literal.is_negative, span);
		}
		let native = Interval::bounds(Target::Native);
		let Some(value) = literal
			.to_i128()
			.filter(|value| native.contains(Interval::exact(*value)))
		else {
			self.error(
				codes::LITERAL_TOO_LARGE,
				format!("{literal} doesn't fit in an `Integer`, which holds −2^63 to 2^63 − 1"),
				span,
			);
			return None;
		};
		if !Interval::bounds(self.target).contains(Interval::exact(value)) {
			self.error(
				codes::OUTSIDE_JAVASCRIPT_BOUNDS,
				format!(
					"{literal} doesn't fit in an `Integer` on JavaScript, which holds ±(2^53 − 1)"
				),
				span,
			);
			return None;
		}
		let kind = ExpressionKind::Integer(value);
		let value_type = Type::Integer(self.integer());
		Some(Value::new(kind, value_type, span).with(Some(Interval::exact(value)), Effects::NONE))
	}

	/// An integer literal as a float: it adapts when its significant bits fit the significand.
	/// The integer zero has no sign.
	fn float_literal(
		&mut self,
		magnitude: u128,
		is_negative: bool,
		span: SourceSpan,
	) -> Option<Value> {
		let sign = if is_negative && magnitude != 0 {
			"-"
		} else {
			""
		};
		let bits = u128::BITS - magnitude.leading_zeros();
		if bits > f64::MANTISSA_DIGITS + magnitude.trailing_zeros() {
			self.error(
				codes::FLOAT_LITERAL_DOES_NOT_FIT,
				format!("A `Float` cannot represent {sign}{magnitude} exactly"),
				span,
			);
			return None;
		}
		let value = magnitude as f64;
		Some(Value::float(
			if sign.is_empty() { value } else { -value },
			span,
		))
	}

	/// An integer literal beside a float is that float: `ratio * 2` multiplies by `2.0`.
	pub fn adapted(&mut self, value: Value, other: Type) -> Option<Value> {
		match value.expression.kind {
			ExpressionKind::Integer(number) if other == Type::Float => {
				self.float_literal(number.unsigned_abs(), number < 0, value.span())
			}
			_ => Some(value),
		}
	}

	fn template(
		&mut self,
		body: &mut Body<'tree>,
		parts: &'tree [StringPart],
		span: SourceSpan,
	) -> Option<Value> {
		let mut checked = Some(Vec::new());
		let mut effects = Effects::NONE;
		for part in parts {
			let part = match part {
				StringPart::Literal(text) => Some(TemplatePart::Text(text.clone())),
				StringPart::Expression(index) => self.interpolated(body, *index).map(|value| {
					effects = effects.then(value.effects);
					TemplatePart::Expression(value.expression)
				}),
			};
			match (&mut checked, part) {
				(Some(checked), Some(part)) => checked.push(part),
				_ => checked = None,
			}
		}
		Some(Value::new(ExpressionKind::Template(checked?), Type::String, span).with(None, effects))
	}

	fn interpolated(&mut self, body: &mut Body<'tree>, index: usize) -> Option<Value> {
		let value = self.operand(body, index, Wants::Operand)?;
		if value.value_type() == Type::Void {
			self.error(
				codes::INTERPOLATE_VOID,
				"This expression gives no value: there is nothing to write in the string",
				value.span(),
			);
			return None;
		}
		Some(value)
	}

	fn name(&mut self, body: &mut Body<'tree>, name: Name, span: SourceSpan) -> Option<Value> {
		let text = self.text(name);
		let Some(local) = body.lookup(text) else {
			if self.function_named(text).is_some() {
				self.later(later("a function used as a value", 2), span);
			} else if self.declared_type(text).is_some() {
				self.later(later("a type used as a value", 2), span);
			} else {
				self.unknown_name(body, text, span);
			}
			return None;
		};
		self.local_value(body, local, span)
	}

	/// A value read from a local, with its interval from the facts. A `Boolean` local says
	/// that it is 1. An optional that the facts prove present is read as its inner type, one
	/// proved absent as `None`, both known by their type only.
	pub fn local_value(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		span: SourceSpan,
	) -> Option<Value> {
		body.mark_read(local);
		let value_type = body.local(local)?.value_type?;
		let mut value = Value::new(ExpressionKind::Local(local), value_type, span);
		let Some(side) = body.facts.read(local) else {
			return Some(value);
		};
		let narrowed = match (value_type, side.interval) {
			(Type::Optional(inner), Interval { minimum: 1, .. }) => self.types.get(inner),
			(Type::Optional(_), Interval { maximum: 0, .. }) => Type::None,
			_ => {
				value.interval = Some(side.interval);
				value.origin = side.origin;
				return Some(value);
			}
		};
		value.expression.value_type = narrowed;
		Some(value)
	}
}
