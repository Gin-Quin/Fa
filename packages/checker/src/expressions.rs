//! Expressions: their types, their intervals, what evaluating them may do, and the shapes of
//! the checked program they become.

use fa_parser::nodes::{IntegerLiteral, StringPart};
use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, Block, ComparisonOperator, Expression, ExpressionKind, IntegerBase,
	IntegerType, LocalId, Overflow, Statement, Target, TemplatePart, Type,
};
use crate::codes;
use crate::facts::{Condition, Facts, Origin, Proof, Side};
use crate::intervals::{self, Interval, Verdict};
use crate::scopes::{Body, OffsetRule, gather};
use crate::statements;
use crate::syntax::{self, LogicOperator, View, later};

/// What running some code may do: have an effect, reach a `break` of the innermost loop
/// around it, and complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effects {
	pub has_effect: bool,
	pub breaks: bool,
	pub completes: bool,
}

impl Effects {
	pub const NONE: Effects = Effects {
		has_effect: false,
		breaks: false,
		completes: true,
	};

	/// Code that has an effect, may reach a `break`, and may complete.
	pub const fn effect(breaks: bool, completes: bool) -> Effects {
		Effects {
			has_effect: true,
			breaks,
			completes,
		}
	}

	/// The effects of two pieces of code run one after the other.
	pub fn then(self, next: Effects) -> Effects {
		Effects {
			has_effect: self.has_effect || next.has_effect,
			breaks: self.breaks || next.breaks,
			completes: self.completes && next.completes,
		}
	}
}

/// What a call gives the facts in addition to its type.
pub enum CallFact {
	Result(Option<Side>),
	Predicate(Condition),
}

/// A checked expression, with its effects and what the facts need of it.
pub struct Value {
	pub expression: Expression,
	/// For an integer or a `Boolean`, the interval of its value, and for an optional, the
	/// interval of its presence: `None` stands for the range of its type.
	pub interval: Option<Interval>,
	/// The immutable value and exact offset, when known.
	origin: Option<Origin>,
	/// For a predicate call, comparison, `not`, `and` or `or`, what it says when it is true.
	condition: Option<Condition>,
	pub effects: Effects,
}

impl Value {
	fn boolean(value: bool, span: SourceSpan) -> Self {
		let interval = Interval::exact(i128::from(value));
		Value::new(ExpressionKind::Boolean(value), Type::Boolean, span)
			.with(Some(interval), Effects::NONE)
	}

	fn float(value: f64, span: SourceSpan) -> Self {
		Value::new(ExpressionKind::Float(value.to_bits()), Type::Float, span)
	}

	/// Explicit conversion, also used for both operands of integer division.
	pub fn into_float(self) -> Self {
		if self.value_type() == Type::Float {
			return self;
		}
		let span = self.span();
		let kind = ExpressionKind::ToFloat(Box::new(self.expression));
		Value::new(kind, Type::Float, span).with(None, self.effects)
	}

	pub fn new(kind: ExpressionKind, value_type: Type, span: SourceSpan) -> Self {
		Value {
			expression: Expression {
				kind,
				value_type,
				span,
			},
			interval: None,
			origin: None,
			condition: None,
			effects: Effects::NONE,
		}
	}

	/// The value as a side of a bound.
	pub fn side(&self) -> Side {
		Side {
			interval: known(self.interval, self.value_type()),
			origin: self.origin,
		}
	}

	/// The value as a side that the facts keep in a place of type `place`: a local, a parameter,
	/// a returned value. A condition is the side of its remembered test (design/checker.md,
	/// section 5.9), and the place of an optional keeps the presence of the value.
	pub fn saved(&self, facts: &mut Facts, place: Type) -> Side {
		match &self.condition {
			_ if place.may_be_none() => self.presence(),
			Some(condition) => facts.test(condition),
			None => self.side(),
		}
	}

	/// The presence of the value where it goes into an optional (design/checker.md, section
	/// 5.16): exactly 1 for a value that is never `none`, and for a value that may be, its own
	/// side, which is its presence (exactly 0 for `None`).
	pub fn presence(&self) -> Side {
		if self.value_type().may_be_none() {
			self.side()
		} else {
			Side::within(Interval::exact(1))
		}
	}

	/// A predicate has only the effects of its arguments. A call of a function of type `Never`
	/// never completes.
	pub fn called(mut self, fact: CallFact, arguments: Effects) -> Self {
		match fact {
			CallFact::Predicate(condition) => {
				self.effects = arguments;
				self.condition = Some(condition);
			}
			CallFact::Result(side) => {
				let completes = self.value_type() != Type::Never;
				self.effects = arguments.then(Effects::effect(false, completes));
				if let Some(side) = side {
					self.interval = Some(side.interval);
					self.origin = side.origin;
				}
			}
		}
		self
	}

	/// What a `Boolean` says when it is true: its own condition, or else that it is 1.
	pub fn condition(&self) -> Condition {
		let own = self.condition.clone();
		own.unwrap_or_else(|| Condition::holds(self.side()))
	}

	/// The value of an integer or of a Boolean that is a constant.
	fn constant(&self) -> Option<i128> {
		self.interval
			.filter(|interval| interval.minimum == interval.maximum)
			.map(|interval| interval.minimum)
	}

	fn offset_by(&self, constant: Option<i128>) -> Option<Origin> {
		Some(self.origin?.plus(constant?))
	}

	pub fn with(mut self, interval: Option<Interval>, effects: Effects) -> Self {
		self.interval = interval;
		self.effects = effects;
		self
	}

	/// The value of a folded chain, which covers the whole chain, parentheses included.
	pub fn at(mut self, span: SourceSpan) -> Self {
		self.expression.span = span;
		self
	}

	pub fn value_type(&self) -> Type {
		self.expression.value_type
	}

	pub fn span(&self) -> SourceSpan {
		self.expression.span
	}

	/// The block made of this expression alone.
	pub fn into_block(self) -> BlockValue {
		let has_value = self.effects.completes && self.value_type() != Type::Void;
		let value_type = if has_value {
			self.value_type()
		} else {
			Type::Void
		};
		let block = if has_value {
			Block {
				statements: Vec::new(),
				result: Some(Box::new(self.expression)),
			}
		} else {
			Block {
				statements: vec![Statement::Expression(self.expression)],
				result: None,
			}
		};
		BlockValue {
			block,
			value_type,
			interval: self.interval,
			effects: self.effects,
		}
	}
}

/// A checked block: its value is its result, `Void` when it has none.
pub struct BlockValue {
	pub block: Block,
	pub value_type: Type,
	pub interval: Option<Interval>,
	pub effects: Effects,
}

/// What a join reads of one way to a value: a branch of an `if`, the value of a `break`.
#[derive(Clone, Copy)]
pub struct Way {
	/// `None` for a way that never completes: it adds nothing.
	value_type: Option<Type>,
	interval: Option<Interval>,
	/// A literal, or an `if` whose values are: it adapts to the other ways.
	is_literal: bool,
	span: SourceSpan,
}

impl Way {
	fn of_branch(branch: &BlockValue, span: SourceSpan) -> Way {
		Way {
			value_type: branch.effects.completes.then_some(branch.value_type),
			interval: branch.interval,
			is_literal: branch.block.result.as_deref().is_none_or(is_literal),
			span,
		}
	}

	pub fn of_value(value: &Value) -> Way {
		Way {
			value_type: Some(value.value_type()),
			interval: value.interval,
			is_literal: is_literal(&value.expression),
			span: value.span(),
		}
	}

	pub fn value_type(&self) -> Type {
		self.value_type.unwrap_or(Type::Void)
	}

	pub fn interval(&self) -> Option<Interval> {
		self.interval
	}
}

/// What the place of an expression does with its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wants {
	/// A statement: the value is dropped, to no place of its own; an `if` needs no `else`.
	Discard,
	/// The body of a function whose result is inferred: any value, or none.
	Any,
	/// A value of any type.
	Value,
	/// A value of any type that goes to no place of its own: an operator computes with it, or it
	/// is printed or written in a template. Arithmetic there is an intermediate result, checked
	/// against `Integer` only.
	Operand,
	/// A value of this type.
	Type(Type),
	/// A value of this type that the function returns: each value that an `if` does not hand
	/// to its arms proves the guarantees of the function.
	Result(Type),
}

impl Wants {
	/// What the place wants of a value, besides the guarantees.
	fn value(self) -> Wants {
		match self {
			Wants::Result(expected) => Wants::Type(expected),
			wants => wants,
		}
	}
}

/// Where the condition appears, for the advice when the facts decide it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConditionOf {
	If,
	When,
	While,
	Assert,
	Where,
	Ensures,
}

/// The interval of an integer or a `Boolean`: the one known, or else the range of its type.
fn known(interval: Option<Interval>, value_type: Type) -> Interval {
	interval
		.or(Interval::of_type(value_type))
		.unwrap_or(Interval::exact(0))
}

/// The range of the base type of the operands of an arithmetic expression, or `None` when they
/// are all literals, which adapt to the other operands.
fn base_range(expression: &Expression, target: Target) -> Option<Interval> {
	match &expression.kind {
		ExpressionKind::Integer(_) => None,
		ExpressionKind::Negate { operand, .. } => base_range(operand, target),
		ExpressionKind::Arithmetic { left, right, .. } => {
			match (base_range(left, target), base_range(right, target)) {
				(Some(left), Some(right)) => Some(left.hull(right)),
				(left, right) => left.or(right),
			}
		}
		_ => match expression.value_type {
			Type::Integer(integer) => Some(Interval::of(integer.base.whole(target))),
			_ => None,
		},
	}
}

/// Whether every result is an integer literal and can adapt in a join.
fn is_literal(expression: &Expression) -> bool {
	match &expression.kind {
		ExpressionKind::Integer(_) => true,
		ExpressionKind::Do(block) => block.result.as_deref().is_some_and(is_literal),
		ExpressionKind::If {
			then_block,
			else_block,
			..
		} => std::iter::once(then_block)
			.chain(else_block)
			.all(|block| block.result.as_deref().is_none_or(is_literal)),
		_ => false,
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

	/// Whether two values can be compared: two integers always are, a value that may be `none`
	/// with one of the type of its other values, and `none` with a value that may be `none`.
	fn comparable(&self, first: Type, second: Type) -> bool {
		match (self.without_none(first), self.without_none(second)) {
			(Some(first), Some(second)) => {
				first == second || matches!((first, second), (Type::Integer(_), Type::Integer(_)))
			}
			_ => first.may_be_none() && second.may_be_none(),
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
	fn integer(&self) -> IntegerType {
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
			_ if actual == target => return true,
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
	fn fits(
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
			View::IsNone { value, negated } => self.is_none(body, value, negated, span),
			View::Logic { operator, operands } => self.logic(body, operator, operands, span),
			View::Fallback(operands) => self.fallback(body, operands, span, wants),
			View::Call { callee, arguments } => self.call(body, index, callee, arguments),
			View::Access(operands) => self.access(body, operands, span),
			View::Object(members) => self.object_literal(body, None, members, span, wants),
			View::TypedObject { type_name, members } => {
				self.object_literal(body, Some(type_name), members, span, wants)
			}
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
					codes::EMPTY_GROUP,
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

	fn not(&mut self, body: &mut Body<'tree>, operand: usize, span: SourceSpan) -> Option<Value> {
		let operand = self.operand(body, operand, Wants::Value)?;
		self.present(&operand, "not")?;
		let operand = self.as_boolean(operand)?;
		let condition = Condition::Not(Box::new(operand.condition()));
		let kind = ExpressionKind::Not(Box::new(operand.expression));
		let mut value = Value::new(kind, Type::Boolean, span).with(None, operand.effects);
		value.condition = Some(condition);
		Some(value)
	}

	/// `a + b + c`, folded from the left: each operator after the first nests one level deeper.
	/// Only the last operation gives the result that `wants` checks; the others are intermediate.
	fn arithmetic(
		&mut self,
		body: &mut Body<'tree>,
		operator: ArithmeticOperator,
		operands: &[usize],
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		self.nested(span, operands.len() - 2, |checker| {
			// A later operand may establish facts that cannot justify an earlier operation.
			let mut value = checker.operand(body, operands[0], Wants::Operand);
			for (position, &operand) in operands.iter().enumerate().skip(1) {
				let right = checker.operand(body, operand, Wants::Operand);
				let destination = if position + 1 == operands.len() {
					wants
				} else {
					Wants::Operand
				};
				value = value.zip(right).and_then(|(left, right)| {
					checker.binary(body, operator, left, right, destination)
				});
			}
			value.map(|value| value.at(span))
		})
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
		self.printable(&value)?;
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

	fn negate(
		&mut self,
		body: &mut Body<'tree>,
		operand: usize,
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let operand = self.operand(body, operand, Wants::Operand)?;
		self.present(&operand, "-")?;
		let (value_type, overflow, interval) = match operand.value_type() {
			Type::Float => (Type::Float, Overflow::Impossible, None),
			Type::Integer(_) => {
				let destination = self.destination(wants, &[&operand.expression], span)?;
				let exact = known(operand.interval, operand.value_type());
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

	/// The type an arithmetic result is checked against: the integer type expected, `Integer`
	/// for an intermediate result, or else the base type of its operands, the one whose range
	/// contains the others.
	fn destination(
		&mut self,
		wants: Wants,
		operands: &[&Expression],
		span: SourceSpan,
	) -> Option<IntegerType> {
		match self.wanted(wants) {
			Wants::Type(Type::Integer(expected)) => return Some(expected),
			Wants::Operand | Wants::Discard => return Some(self.integer()),
			_ => {}
		}
		let operands = operands.iter();
		let Some(hull) = operands
			.filter_map(|operand| base_range(operand, self.target))
			.reduce(Interval::hull)
		else {
			return Some(self.integer());
		};
		let base = IntegerBase::ALL
			.into_iter()
			.map(|base| base.whole(self.target))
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
	fn overflow(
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
		let is_javascript_only = !interval.is_disjoint(Interval::bounds(Target::Native))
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
		let message = if interval.minimum == i128::MIN || interval.maximum == i128::MAX {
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
		let message = format!(
			"`{operator}` works on numbers, but this is {}",
			self.describe(operand.value_type())
		);
		self.error(codes::NOT_NUMBER, message, operand.span());
	}

	fn subject(&self, span: SourceSpan) -> String {
		let text = self.tree.source.get(span.start..span.end);
		let text = text.filter(|text| !text.contains('\n'));
		text.map_or("This value".to_string(), |text| format!("`{text}`"))
	}

	/// The right operand must meet the precondition of its operation.
	fn prove_operand(
		&mut self,
		body: &Body,
		operator: ArithmeticOperator,
		right: &Value,
	) -> Option<()> {
		let zero = Side::within(Interval::exact(0));
		let (condition, role, invalid, error, test) = match operator {
			ArithmeticOperator::FloorDivide | ArithmeticOperator::FloorRemainder => (
				Condition::Not(Box::new(Condition::equal(right.side(), zero))),
				"divisor",
				"zero",
				"DivisionByZero",
				"!= 0",
			),
			ArithmeticOperator::Power => (
				Condition::at_most(zero, right.side(), 0),
				"exponent",
				"negative",
				"ArithmeticError",
				">= 0",
			),
			_ => return Some(()),
		};
		let span = right.span();
		match body.facts.prove_condition(&condition) {
			Proof::Always => return Some(()),
			Proof::Never => self.error(
				codes::INVALID_OPERAND,
				format!("This {role} is always {invalid}: the operation can never give a result"),
				span,
			),
			Proof::Unknown => {
				let advice = match right.expression.kind {
					ExpressionKind::Local(local) => {
						format!(
							"test it first, like `if {} {test}`",
							body.local(local)?.name
						)
					}
					_ => format!(
						"name it with `let {role} = …` and test it first, like `if {role} {test}`"
					),
				};
				self.error(
					codes::UNHANDLED_ERROR,
					format!(
						"{} can be {invalid}, and nothing handles the `{error}` that it would throw: {advice}",
						self.subject(span)
					),
					span,
				);
			}
		}
		None
	}

	fn mixed_numbers(&mut self, left: &Value, symbol: &str, right: &Value) {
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
		let converted = |value: &Value| {
			let span = value.span();
			let source = self.tree.source.get(span.start..span.end).unwrap_or("…");
			if self.without_none(value.value_type()) == Some(Type::Float) {
				source.to_owned()
			} else {
				format!("Float({source})")
			}
		};
		let message = format!(
			"Cannot {action}: write `{} {symbol} {}`",
			converted(left),
			converted(right)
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
		body: &Body<'tree>,
		operator: ArithmeticOperator,
		left: Value,
		right: Value,
		wants: Wants,
	) -> Option<Value> {
		use ArithmeticOperator::*;
		self.present(&left, operator.symbol())?;
		self.present(&right, operator.symbol())?;
		let mut left = self.adapted(left, right.value_type())?;
		let mut right = self.adapted(right, left.value_type())?;
		let span = SourceSpan::new(left.span().start, right.span().end);
		let effects = left.effects.then(right.effects);
		let (left_type, right_type) = (left.value_type(), right.value_type());
		let (value_type, overflow, interval, origin) = match (left_type, right_type, operator) {
			(Type::String, Type::String, Add) => {
				let kind = ExpressionKind::Concatenate {
					left: Box::new(left.expression),
					right: Box::new(right.expression),
				};
				return Some(Value::new(kind, Type::String, span).with(None, effects));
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
			(Type::Integer(_), Type::Integer(_), Divide)
			| (Type::Float, Type::Float, Add | Subtract | Multiply | Divide) => {
				left = left.into_float();
				right = right.into_float();
				(Type::Float, Overflow::Impossible, None, None)
			}
			(Type::Integer(_), Type::Integer(_), _) => {
				let (destination, overflow, interval, origin) =
					self.integer_arithmetic(body, operator, &left, &right, wants, span)?;
				(Type::Integer(destination), overflow, Some(interval), origin)
			}
			(Type::Float, Type::Float, _) => {
				self.later(
					later("floor division, remainder or power on floats", 1),
					span,
				);
				return None;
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
		self.prove_operand(body, operator, right)?;
		let operands = [&left.expression, &right.expression];
		let destination = self.destination(wants, &operands, span)?;
		let exact = intervals::arithmetic(operator, left.side().interval, right.side().interval);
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

	/// A chain of comparisons; `a == b` is a chain of one.
	fn comparison(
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
		if values
			.iter()
			.all(|value| self.is_object(value.value_type()))
		{
			self.later(later("comparing two objects", 1), span);
			return None;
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
	fn is_none(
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

	fn logic(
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
			previous = value.as_ref().map(Value::condition);
			match (value, &mut values) {
				(Some(value), Some(values)) => values.push(value),
				_ => values = None,
			}
		}
		body.rejoin(leaving);
		let mut values = values?.into_iter();
		let first = values.next()?;
		Some(values.fold(first, |left, right| {
			let span = SourceSpan::new(left.span().start, right.span().end);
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

	/// `a ?? b ?? c`, folded from the left: each `??` after the first nests one level deeper. The
	/// type expected goes to the right sides, and its optional to the left ones.
	fn fallback(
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
			let mut value = checker.operand(body, operands[0], left_wants);
			for (position, &operand) in operands.iter().enumerate().skip(1) {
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
	fn fallback_step(
		&mut self,
		body: &mut Body<'tree>,
		left: Option<Value>,
		right: usize,
		wants: Wants,
	) -> Option<Value> {
		let left = left.and_then(|left| self.fallback_left(left));
		let mut leaving = None;
		if let Some(left) = &left {
			body.split(&Condition::holds(left.presence()), false, &mut leaving);
		}
		let right = self.operand(body, right, wants);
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
		let effects = left.effects.then(right.effects);
		let kind = ExpressionKind::Fallback {
			left: Box::new(left.expression),
			right: Box::new(right.expression),
		};
		Some(Value::new(kind, joined.value_type(), span).with(joined.interval, effects))
	}

	/// The left side of `??`, which must be an optional, narrowing included.
	fn fallback_left(&mut self, left: Value) -> Option<Value> {
		let reason = match left.value_type() {
			Type::Optional(_) => return Some(left),
			Type::None => "is always `none` here: write the value after `??` alone",
			_ => "is never `none` here, so the value after `??` is never used: remove it",
		};
		let message = format!("{} {reason}", self.subject(left.span()));
		self.error(codes::FALLBACK_NOT_OPTIONAL, message, left.span());
		None
	}

	/// An expression that must be a `Boolean`.
	pub fn boolean(&mut self, body: &mut Body<'tree>, index: usize) -> Option<Value> {
		let value = self.operand(body, index, Wants::Value)?;
		self.as_boolean(value)
	}

	fn as_boolean(&mut self, value: Value) -> Option<Value> {
		if value.value_type() != Type::Boolean {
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
		let condition = self.boolean(body, index);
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
		let (when_true, when_false) = body.facts.outcomes(&condition.condition());
		let decided = match (when_true.is_reached(), when_false.is_reached()) {
			_ if context == ConditionOf::When || !body.facts.is_reached() => None,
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

	/// A `do` block, part of the body around it: its value is the value of its block, which
	/// gets what the place of the `do` wants.
	fn do_block(
		&mut self,
		body: &mut Body<'tree>,
		block: usize,
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let block = statements::block(self, body, block, wants)?;
		let wants_value = !matches!(wants, Wants::Discard | Wants::Any);
		if wants_value && block.effects.completes && block.value_type == Type::Void {
			self.error(
				codes::DO_WITHOUT_VALUE,
				"This `do` block gives no value: end it with the expression that gives it",
				span,
			);
			return None;
		}
		Some(block.into_value(span))
	}
}

impl BlockValue {
	pub fn prepend(&mut self, statement: Statement, effects: Effects) {
		self.block.statements.insert(0, statement);
		self.effects = effects.then(self.effects);
	}

	pub fn into_value(self, span: SourceSpan) -> Value {
		// like an `if`, a `do` that drops its value is a statement, whose own code warns
		let effects = Effects::effect(self.effects.breaks, self.effects.completes);
		let kind = ExpressionKind::Do(self.block);
		Value::new(kind, self.value_type, span).with(self.interval, effects)
	}
}

#[derive(Clone, Copy)]
pub enum ChainEnd {
	Open,
	Else(usize),
	/// The final test holds on every path that reaches it.
	Exhaustive,
}

impl<'tree> Checker<'tree> {
	/// An `if`, as a statement or as a value: `wants` says which. An `else if` chain is
	/// checked link by link, without recursion, but each link nests one level deeper.
	fn if_expression(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
	) -> Option<Value> {
		let mut links = Vec::new();
		let mut last_else = Some(index);
		while let Some(current) = last_else {
			let View::If {
				condition,
				then_body,
				else_body,
			} = syntax::view(self.tree, current)
			else {
				break;
			};
			links.push((current, condition, then_body));
			last_else = else_body;
		}
		let span = self.span(index);
		let end = last_else.map_or(ChainEnd::Open, ChainEnd::Else);
		self.nested(span, links.len().saturating_sub(1), |checker| {
			checker.if_chain(body, &links, end, wants, |checker, body, index| {
				checker.condition(body, index, ConditionOf::If)
			})
		})
	}

	/// Each link names its expression, test and block. The test supplies the facts
	/// of both paths, whether it is a written condition or a pattern.
	pub fn if_chain(
		&mut self,
		body: &mut Body<'tree>,
		links: &[(usize, usize, usize)],
		end: ChainEnd,
		wants: Wants,
		mut test: impl FnMut(&mut Self, &mut Body<'tree>, usize) -> (Option<Value>, Facts, Facts),
	) -> Option<Value> {
		// an `if` is never an intermediate result: its value has a type
		let wants = match wants {
			Wants::Operand => Wants::Value,
			wants => wants,
		};
		let needs_else = matches!(wants.value(), Wants::Value | Wants::Type(_));
		let branch_wants = if matches!(end, ChainEnd::Open) && !needs_else {
			Wants::Discard
		} else {
			wants
		};
		let mut ends = None;
		let mut branches = Vec::with_capacity(links.len());
		for &(_, condition, then_body) in links {
			let (condition, when_true, when_false) = test(self, body, condition);
			body.facts = when_true;
			let then_branch = statements::block(self, body, then_body, branch_wants);
			gather(&mut ends, std::mem::replace(&mut body.facts, when_false));
			branches.push(condition.zip(then_branch));
		}
		let else_branch = match end {
			ChainEnd::Else(index) => statements::block(self, body, index, branch_wants),
			ChainEnd::Exhaustive => {
				body.facts.never_reached();
				None
			}
			ChainEnd::Open => None,
		};
		body.rejoin(ends);
		if needs_else && matches!(end, ChainEnd::Open) {
			let (last, _, _) = links.last()?;
			self.error(
				codes::IF_WITHOUT_ELSE,
				"An `if` used as a value needs an `else`, so that it always has a value",
				self.span(*last),
			);
			return None;
		}
		self.build_if(links, branches, else_branch, end, wants)
	}

	/// The `if` of a checked chain, built from its last link: the `if` of each link is the
	/// `else` block of the link before.
	fn build_if(
		&mut self,
		links: &[(usize, usize, usize)],
		mut branches: Vec<Option<(Value, BlockValue)>>,
		else_branch: Option<BlockValue>,
		end: ChainEnd,
		wants: Wants,
	) -> Option<Value> {
		let (mut else_body, mut else_branch) = match end {
			ChainEnd::Open => (None, None),
			ChainEnd::Else(index) => (Some(index), Some(else_branch?)),
			ChainEnd::Exhaustive => {
				let (_, _, index) = *links.last()?;
				let (test, mut branch) = branches.pop()??;
				// A bound in an alternative can have effects even when the test always holds.
				if test.effects.has_effect {
					branch.prepend(Statement::Expression(test.expression), test.effects);
				}
				(Some(index), Some(branch))
			}
		};
		if branches.is_empty() {
			return Some(else_branch?.into_value(self.span(else_body?)));
		}
		let mut value: Option<Value> = None;
		for (&(index, _, then_body), branch) in links.iter().zip(branches).rev() {
			if let Some(inner) = value.take() {
				else_branch = Some(inner.into_block());
			}
			let (condition, then_branch) = branch?;
			let (value_type, interval) = match (&else_branch, else_body) {
				(Some(else_branch), Some(else_body)) => {
					let then_way = Way::of_branch(&then_branch, self.span(then_body));
					let else_way = Way::of_branch(else_branch, self.span(else_body));
					let joined = self.join(then_way, else_way, wants)?;
					(joined.value_type(), joined.interval)
				}
				_ => (Type::Void, None),
			};
			let else_effects = else_branch.as_ref().map(|branch| branch.effects);
			let effects = Effects::effect(
				then_branch.effects.breaks || else_effects.is_some_and(|effects| effects.breaks),
				then_branch.effects.completes
					|| else_effects.is_none_or(|effects| effects.completes),
			);
			let kind = ExpressionKind::If {
				condition: Box::new(condition.expression),
				then_block: then_branch.block,
				else_block: else_branch.take().map(|branch| branch.block),
			};
			let span = self.span(index);
			value = Some(
				Value::new(kind, value_type, span).with(interval, condition.effects.then(effects)),
			);
			else_body = Some(index);
		}
		value
	}

	/// The type and the interval of the values of two ways, from those that complete: the
	/// branches of an `if`, or the `break`s of a `loop` one after the other.
	pub fn join(&mut self, first: Way, second: Way, wants: Wants) -> Option<Way> {
		let span = SourceSpan::new(first.span.start, second.span.end);
		let (value_type, interval) = match (first.value_type, second.value_type) {
			(Some(first_type), Some(second_type)) if first_type == second_type => {
				let interval = first.interval.zip(second.interval);
				(
					first.value_type,
					interval.map(|(first, second)| first.hull(second)),
				)
			}
			(_, None) => (first.value_type, first.interval),
			(None, _) => (second.value_type, second.interval),
			(Some(Type::Void), _) => return self.way_without_value(first.span),
			(_, Some(Type::Void)) => return self.way_without_value(second.span),
			(Some(Type::Integer(first_type)), Some(Type::Integer(second_type))) => {
				let ways = [(first, second_type), (second, first_type)];
				let integer = self.join_integers(ways, wants, span)?;
				let interval = known(first.interval, Type::Integer(first_type))
					.hull(known(second.interval, Type::Integer(second_type)));
				(Some(Type::Integer(integer)), Some(interval))
			}
			// the optional of what the other values give together, whose presence is unknown: a
			// way that is an optional of known presence is read as its inner type or `None`
			(Some(first_type), Some(second_type))
				if first_type.may_be_none() || second_type.may_be_none() =>
			{
				let value_type = match wants.value() {
					// each way went where the optional is expected
					Wants::Type(expected) if expected.may_be_none() => expected,
					_ => {
						let first = Way {
							value_type: self.without_none(first_type),
							..first
						};
						let second = Way {
							value_type: self.without_none(second_type),
							..second
						};
						let joined = self.join(first, second, wants)?;
						self.optional(joined.value_type())
					}
				};
				(Some(value_type), None)
			}
			_ => {
				self.later(later("a union of two types", 1), span);
				return None;
			}
		};
		Some(Way {
			value_type,
			interval: value_type.and(interval),
			is_literal: first.is_literal && second.is_literal,
			span,
		})
	}

	/// The type of two ways that give two integer types: the type expected, or else the type of
	/// the way that is not a literal, which the literal must fit. Each way comes with the type of
	/// the other one.
	fn join_integers(
		&mut self,
		ways: [(Way, IntegerType); 2],
		wants: Wants,
		span: SourceSpan,
	) -> Option<IntegerType> {
		if let Wants::Type(Type::Integer(expected)) = self.wanted(wants) {
			return Some(expected);
		}
		for (way, other) in ways {
			if way.is_literal {
				let interval = known(way.interval, way.value_type());
				let fits = self.fits(way.span, true, interval, other, OffsetRule::Checked);
				return fits.then_some(other);
			}
		}
		let [(_, second), (_, first)] = ways;
		if Interval::of(first).is_disjoint(Interval::of(second)) {
			self.later(later("a union of two types", 1), span);
		} else {
			let message = format!(
				"The values are {} and {}, whose ranges overlap: write the type of the value",
				self.describe(Type::Integer(first)),
				self.describe(Type::Integer(second))
			);
			self.error(codes::OVERLAPPING_BRANCHES, message, span);
		}
		None
	}

	fn way_without_value(&mut self, span: SourceSpan) -> Option<Way> {
		self.error(
			codes::BRANCH_WITHOUT_VALUE,
			"This branch gives no value, but the other one does: end it with a value",
			span,
		);
		None
	}
}
