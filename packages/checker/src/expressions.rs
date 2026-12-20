//! Expressions: their types, their intervals, what evaluating them may do, and the shapes of
//! the checked program they become.

use fa_parser::nodes::{IntegerLiteral, StringPart};
use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, Block, ComparisonOperator, Expression, ExpressionKind, Overflow, Statement,
	Target, TemplatePart, Type,
};
use crate::codes;
use crate::intervals::{self, Interval, Verdict};
use crate::scopes::Body;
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

/// A checked expression, with the interval of its value when it is an integer (`None` for the
/// bounds of `Integer`) and its effects.
pub struct Value {
	pub expression: Expression,
	pub interval: Option<Interval>,
	pub effects: Effects,
}

impl Value {
	pub fn new(kind: ExpressionKind, value_type: Type, span: SourceSpan) -> Self {
		Value {
			expression: Expression {
				kind,
				value_type,
				span,
			},
			interval: None,
			effects: Effects::NONE,
		}
	}

	fn with(mut self, interval: Option<Interval>, effects: Effects) -> Self {
		self.interval = interval;
		self.effects = effects;
		self
	}

	/// The value of a folded chain, which covers the whole chain, parentheses included.
	fn at(mut self, span: SourceSpan) -> Self {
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

/// What the place of an expression does with its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wants {
	/// A statement: the value is dropped, an `if` needs no `else`.
	Discard,
	/// The body of a function whose result is inferred: any value, or none.
	Any,
	/// A value of any type.
	Value,
	/// A value of this type.
	Type(Type),
}

/// `an Integer`, `a Boolean`, …
pub fn describe(value_type: Type) -> &'static str {
	match value_type {
		Type::Integer => "an `Integer`",
		Type::Boolean => "a `Boolean`",
		Type::String => "a `String`",
		Type::Void => "no value",
	}
}

impl<'tree> Checker<'tree> {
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
		if let Wants::Type(expected) = wants
			&& value.effects.completes
			&& !(accepts_void && value.value_type() == Type::Void)
			&& value.value_type() != expected
		{
			self.error(
				codes::TYPE_MISMATCH,
				format!(
					"Expected {} here, but this is {}",
					describe(expected),
					describe(value.value_type())
				),
				value.span(),
			);
			return None;
		}
		Some(value)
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
			View::Negate(operand) => self.negate(body, operand, span),
			View::Not(operand) => self.not(body, operand, span),
			View::Arithmetic { operator, operands } => {
				self.arithmetic(body, operator, operands, span)
			}
			View::Comparison {
				operands,
				operators,
			} => self.comparison(body, operands, operators, span),
			View::Logic { operator, operands } => self.logic(body, operator, operands, span),
			View::Call { callee, arguments } => self.call(body, index, callee, arguments),
			View::If { .. } => self.if_expression(body, index, wants),
			view => self.simple(view, span),
		}
	}

	/// A literal, or an expression refused without looking inside.
	fn simple(&mut self, view: View<'tree>, span: SourceSpan) -> Option<Value> {
		let refusal = match view {
			View::Integer(literal) => return self.literal(literal, span),
			View::Boolean(value) => {
				return Some(Value::new(
					ExpressionKind::Boolean(value),
					Type::Boolean,
					span,
				));
			}
			// a string the parser reported has no value
			View::String(_) if self.parser_reported(span) => return None,
			View::String(text) => {
				return Some(Value::new(
					ExpressionKind::String(text.to_string()),
					Type::String,
					span,
				));
			}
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
			View::Access(_) => later("a field or a method used as a value", 1),
			View::Function(_) => later("a function declared inside a block", 2),
			_ => later("a statement used as a value", 1),
		};
		self.later(refusal, span);
		None
	}

	fn not(&mut self, body: &mut Body<'tree>, operand: usize, span: SourceSpan) -> Option<Value> {
		let operand = self.boolean(body, operand)?;
		let effects = operand.effects;
		let kind = ExpressionKind::Not(Box::new(operand.expression));
		Some(Value::new(kind, Type::Boolean, span).with(None, effects))
	}

	/// `a + b + c`, folded from the left: each operator nests one level deeper.
	fn arithmetic(
		&mut self,
		body: &mut Body<'tree>,
		operator: ArithmeticOperator,
		operands: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		self.nested(span, operands.len() - 1, |checker| {
			let mut values = checker.operands(body, operands)?.into_iter();
			let first = values.next()?;
			let value = values.try_fold(first, |left, right| checker.binary(operator, left, right));
			value.map(|value| value.at(span))
		})
	}

	fn literal(&mut self, literal: IntegerLiteral, span: SourceSpan) -> Option<Value> {
		if self.parser_reported(span) {
			return None;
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
		Some(
			Value::new(kind, Type::Integer, span).with(Some(Interval::exact(value)), Effects::NONE),
		)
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
		let value = self.operand(body, index, Wants::Value)?;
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
			} else {
				self.unknown_name(body, text, span);
			}
			return None;
		};
		body.mark_read(local);
		let state = body.local(local)?;
		let interval = state.interval;
		Some(
			Value::new(ExpressionKind::Local(local), state.value_type?, span)
				.with(interval, Effects::NONE),
		)
	}

	/// The interval of an integer value.
	fn interval(&self, value: &Value) -> Interval {
		value.interval.unwrap_or(Interval::bounds(self.target))
	}

	fn negate(
		&mut self,
		body: &mut Body<'tree>,
		operand: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let operand = self.operand(body, operand, Wants::Value)?;
		if operand.value_type() != Type::Integer {
			self.not_a_number(&operand, "`-`");
			return None;
		}
		let verdict = intervals::negate(self.interval(&operand), self.target);
		let (overflow, interval) = self.overflow(verdict, span)?;
		let effects = operand.effects;
		let kind = ExpressionKind::Negate {
			operand: Box::new(operand.expression),
			overflow,
		};
		Some(Value::new(kind, Type::Integer, span).with(Some(interval), effects))
	}

	/// The verdict of an operation, or an error when it always overflows.
	fn overflow(&mut self, verdict: Verdict, span: SourceSpan) -> Option<(Overflow, Interval)> {
		let interval = match verdict {
			Verdict::Impossible(interval) => return Some((Overflow::Impossible, interval)),
			Verdict::Possible(interval) => return Some((Overflow::Possible, interval)),
			Verdict::Certain(interval) => interval,
		};
		let (code, bounds) = if interval.is_disjoint(Interval::bounds(Target::Native)) {
			(codes::CERTAIN_OVERFLOW, "−2^63 to 2^63 − 1")
		} else {
			(
				codes::OUTSIDE_JAVASCRIPT_BOUNDS,
				"±(2^53 − 1) on JavaScript",
			)
		};
		self.error(
			code,
			format!(
				"This always overflows: its result is between {} and {}, outside the `Integer` bounds {bounds}",
				interval.minimum, interval.maximum
			),
			span,
		);
		None
	}

	fn not_a_number(&mut self, operand: &Value, operator: &str) {
		self.error(
			codes::NOT_NUMBER,
			format!(
				"{operator} works on integers, but this is {}",
				describe(operand.value_type())
			),
			operand.span(),
		);
	}

	/// The values of several operands.
	pub fn operands(&mut self, body: &mut Body<'tree>, operands: &[usize]) -> Option<Vec<Value>> {
		self.each(body, operands, |checker, body, operand| {
			checker.operand(body, operand, Wants::Value)
		})
	}

	/// The values that `check` gives for several operands, every one checked even when an
	/// earlier one has an error.
	fn each(
		&mut self,
		body: &mut Body<'tree>,
		operands: &[usize],
		mut check: impl FnMut(&mut Self, &mut Body<'tree>, usize) -> Option<Value>,
	) -> Option<Vec<Value>> {
		let mut values = Some(Vec::with_capacity(operands.len()));
		for &operand in operands {
			match (check(self, body, operand), &mut values) {
				(Some(value), Some(values)) => values.push(value),
				_ => values = None,
			}
		}
		values
	}

	/// `left operator right`, on two integers or, for `+`, on two strings.
	pub fn binary(
		&mut self,
		operator: ArithmeticOperator,
		left: Value,
		right: Value,
	) -> Option<Value> {
		let span = SourceSpan::new(left.span().start, right.span().end);
		let effects = left.effects.then(right.effects);
		let (left_type, right_type) = (left.value_type(), right.value_type());
		match (left_type, right_type, operator) {
			(Type::Integer, Type::Integer, _) => {
				let verdict = intervals::arithmetic(
					operator,
					self.interval(&left),
					self.interval(&right),
					self.target,
				);
				let (overflow, interval) = self.overflow(verdict, span)?;
				let kind = ExpressionKind::Arithmetic {
					operator,
					left: Box::new(left.expression),
					right: Box::new(right.expression),
					overflow,
				};
				Some(Value::new(kind, Type::Integer, span).with(Some(interval), effects))
			}
			(Type::String, Type::String, ArithmeticOperator::Add) => {
				let kind = ExpressionKind::Concatenate {
					left: Box::new(left.expression),
					right: Box::new(right.expression),
				};
				Some(Value::new(kind, Type::String, span).with(None, effects))
			}
			(Type::String, _, ArithmeticOperator::Add)
			| (_, Type::String, ArithmeticOperator::Add) => {
				let other = if left_type == Type::String {
					&right
				} else {
					&left
				};
				self.error(
					codes::CONCATENATE_NOT_STRING,
					format!(
						"`+` joins two strings, but this is {}: write it in a template, like \"text {{value}}\"",
						describe(other.value_type())
					),
					other.span(),
				);
				None
			}
			_ => {
				let symbol = match operator {
					ArithmeticOperator::Add => "`+`",
					ArithmeticOperator::Subtract => "`-`",
					ArithmeticOperator::Multiply => "`*`",
				};
				let wrong = if left_type == Type::Integer {
					&right
				} else {
					&left
				};
				self.not_a_number(wrong, symbol);
				None
			}
		}
	}

	/// A chain of comparisons; `a == b` is a chain of one.
	fn comparison(
		&mut self,
		body: &mut Body<'tree>,
		operands: &[usize],
		operators: Vec<ComparisonOperator>,
		span: SourceSpan,
	) -> Option<Value> {
		self.nested(span, operands.len() - 1, |checker| {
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
		let values = self.operands(body, operands)?;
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
			if let Some(unordered) = values
				.iter()
				.find(|value| !matches!(value.value_type(), Type::Integer | Type::String))
			{
				let message = format!(
					"{} has no order: only integers and strings are compared with `<`",
					describe(unordered.value_type())
				);
				self.error(codes::NOT_ORDERED, message, span);
				return None;
			}
		}
		if let Some(other) = values
			.iter()
			.find(|value| value.value_type() != first_type || first_type == Type::Void)
		{
			let message = format!(
				"This compares {} with {}: compare two values of the same type",
				describe(first_type),
				describe(other.value_type())
			);
			self.error(codes::INCOMPATIBLE_COMPARISON, message, span);
			return None;
		}
		let effects = values
			.iter()
			.fold(Effects::NONE, |effects, value| effects.then(value.effects));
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
		Some(Value::new(kind, Type::Boolean, span).with(None, effects))
	}

	fn logic(
		&mut self,
		body: &mut Body<'tree>,
		operator: LogicOperator,
		operands: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		self.nested(span, operands.len() - 1, |checker| {
			let value = checker.logic_chain(body, operator, operands);
			value.map(|value| value.at(span))
		})
	}

	fn logic_chain(
		&mut self,
		body: &mut Body<'tree>,
		operator: LogicOperator,
		operands: &[usize],
	) -> Option<Value> {
		let mut values = self.each(body, operands, Self::boolean)?.into_iter();
		let first = values.next()?;
		Some(values.fold(first, |left, right| {
			let span = SourceSpan::new(left.span().start, right.span().end);
			let effects = left.effects.then(right.effects);
			let (left, right) = (Box::new(left.expression), Box::new(right.expression));
			let kind = match operator {
				LogicOperator::And => ExpressionKind::And { left, right },
				LogicOperator::Or => ExpressionKind::Or { left, right },
			};
			Value::new(kind, Type::Boolean, span).with(None, effects)
		}))
	}

	/// An expression that must be a `Boolean`.
	pub fn boolean(&mut self, body: &mut Body<'tree>, index: usize) -> Option<Value> {
		let value = self.operand(body, index, Wants::Value)?;
		if value.value_type() != Type::Boolean {
			self.error(
				codes::NOT_BOOLEAN,
				format!(
					"Expected a `Boolean`, found {}: nothing else is true or false, compare it instead, like `count > 0`",
					describe(value.value_type())
				),
				value.span(),
			);
			return None;
		}
		Some(value)
	}

	/// The condition of an `if` or a `while`.
	pub fn condition(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		is_loop: bool,
	) -> Option<Value> {
		let condition = self.boolean(body, index)?;
		if let ExpressionKind::Boolean(value) = condition.expression.kind {
			let advice = if is_loop && value {
				"use `loop` to repeat forever"
			} else {
				"remove the test"
			};
			self.warning(
				codes::CONSTANT_CONDITION,
				format!("This condition is always {value}: {advice}"),
				condition.span(),
			);
		}
		Some(condition)
	}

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
		self.nested(span, links.len().saturating_sub(1), |checker| {
			checker.if_chain(body, &links, last_else, wants)
		})
	}

	/// The links of an `if` chain, each an `if`, its condition and its block, then the last
	/// `else` block, if any.
	fn if_chain(
		&mut self,
		body: &mut Body<'tree>,
		links: &[(usize, usize, usize)],
		last_else: Option<usize>,
		wants: Wants,
	) -> Option<Value> {
		let needs_else = matches!(wants, Wants::Value | Wants::Type(_));
		let branch_wants = if last_else.is_none() && !needs_else {
			Wants::Discard
		} else {
			wants
		};
		let mut branches = Vec::with_capacity(links.len());
		for &(_, condition, then_body) in links {
			branches.push(self.if_branch(body, condition, then_body, branch_wants));
		}
		let else_branch = match last_else {
			Some(last_else) => Some(statements::block(self, body, last_else, branch_wants)),
			None if needs_else => {
				let (last, _, _) = links.last()?;
				let span = self.span(*last);
				self.error(
					codes::IF_WITHOUT_ELSE,
					"An `if` used as a value needs an `else`, so that it always has a value",
					span,
				);
				return None;
			}
			None => None,
		};
		self.build_if(links, branches, else_branch, last_else)
	}

	fn if_branch(
		&mut self,
		body: &mut Body<'tree>,
		condition: usize,
		then_body: usize,
		wants: Wants,
	) -> (Option<Value>, Option<BlockValue>) {
		let condition = self.condition(body, condition, false);
		(condition, statements::block(self, body, then_body, wants))
	}

	/// The `if` of a checked chain, built from its last link: the `if` of each link is the
	/// `else` block of the link before.
	fn build_if(
		&mut self,
		links: &[(usize, usize, usize)],
		branches: Vec<(Option<Value>, Option<BlockValue>)>,
		else_branch: Option<Option<BlockValue>>,
		last_else: Option<usize>,
	) -> Option<Value> {
		let mut else_branch = else_branch
			.map(|branch| branch.ok_or(()))
			.transpose()
			.ok()?;
		let mut else_body = last_else;
		let mut value: Option<Value> = None;
		for (&(index, _, then_body), (condition, then_branch)) in links.iter().zip(branches).rev() {
			if let Some(inner) = value.take() {
				else_branch = Some(inner.into_block());
			}
			let (condition, then_branch) = (condition?, then_branch?);
			let (value_type, interval) =
				self.join(&then_branch, else_branch.as_ref(), then_body, else_body)?;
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

	/// The type and the interval of an `if`, from the values of the branches that complete.
	fn join(
		&mut self,
		then_branch: &BlockValue,
		else_branch: Option<&BlockValue>,
		then_body: usize,
		else_body: Option<usize>,
	) -> Option<(Type, Option<Interval>)> {
		let (Some(else_branch), Some(else_body)) = (else_branch, else_body) else {
			return Some((Type::Void, None));
		};
		let completing =
			|branch: &BlockValue| branch.effects.completes.then_some(branch.value_type);
		match (completing(then_branch), completing(else_branch)) {
			(Some(first), Some(second)) if first == second => {
				let interval = then_branch
					.interval
					.zip(else_branch.interval)
					.map(|(first, second)| first.hull(second));
				Some((first, interval))
			}
			(Some(value_type), None) => Some((value_type, then_branch.interval)),
			(None, Some(value_type)) => Some((value_type, else_branch.interval)),
			(None, None) => Some((Type::Void, None)),
			(Some(Type::Void), Some(_)) => self.branch_without_value(then_body),
			(Some(_), Some(Type::Void)) => self.branch_without_value(else_body),
			(Some(_), Some(_)) => {
				let span = SourceSpan::new(self.span(then_body).start, self.span(else_body).end);
				self.later(later("a union of two types", 1), span);
				None
			}
		}
	}

	fn branch_without_value(&mut self, branch: usize) -> Option<(Type, Option<Interval>)> {
		let span = self.span(branch);
		self.error(
			codes::BRANCH_WITHOUT_VALUE,
			"This branch gives no value, but the other one does: end it with a value",
			span,
		);
		None
	}
}
