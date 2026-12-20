//! Expressions: their types, their intervals, and the shapes of the checked program they become.

use fa_parser::nodes::{ComparisonOperator as SyntaxComparison, IntegerLiteral, StringPart};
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
use crate::syntax::{self, Later, LogicOperator, View};

/// A checked expression, with the interval of its value when it is an integer (`None` for the
/// bounds of `Integer`).
pub struct Value {
	pub expression: Expression,
	pub interval: Option<Interval>,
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
		}
	}

	fn with_interval(mut self, interval: Interval) -> Self {
		self.interval = Some(interval);
		self
	}

	fn value_type(&self) -> Type {
		self.expression.value_type
	}

	fn span(&self) -> SourceSpan {
		self.expression.span
	}
}

/// Whether the place of an expression needs a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wants {
	/// An initializer, an operand, an argument, a declared result.
	Value,
	/// The body of a function whose result is inferred: an `if` without `else` gives nothing.
	Any,
}

/// How the code at the end of a block or a body ends.
pub enum Outcome {
	Value {
		value_type: Type,
		interval: Option<Interval>,
		span: SourceSpan,
	},
	/// It completes without a value.
	Void,
	/// It never completes: it returns, or leaves a loop.
	Leaves,
}

/// An expression at the end of a block, with how it ends.
pub struct Ending {
	pub expression: Expression,
	pub interval: Option<Interval>,
	pub outcome: Outcome,
}

impl Ending {
	fn of(value: Value) -> Self {
		let outcome = if value.value_type() == Type::Void {
			Outcome::Void
		} else {
			Outcome::Value {
				value_type: value.value_type(),
				interval: value.interval,
				span: value.span(),
			}
		};
		Ending {
			expression: value.expression,
			interval: value.interval,
			outcome,
		}
	}

	/// The block made of this expression alone.
	pub fn into_block(self) -> (Block, Outcome) {
		let block = match self.outcome {
			Outcome::Value { .. } => Block {
				statements: Vec::new(),
				result: Some(Box::new(self.expression)),
			},
			Outcome::Void | Outcome::Leaves => Block {
				statements: vec![Statement::Expression(self.expression)],
				result: None,
			},
		};
		(block, self.outcome)
	}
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
	/// Checks an expression whose value is used.
	pub fn value(&mut self, body: &mut Body<'tree>, index: usize) -> Option<Value> {
		let ending = self.tail(body, index, Wants::Value)?;
		match ending.outcome {
			Outcome::Leaves => {
				let span = self.span(index);
				self.later(
					Later {
						construct: "a value that never exists (`Never`)",
						level: 1,
					},
					span,
				);
				None
			}
			Outcome::Value { .. } | Outcome::Void => Some(Value {
				expression: ending.expression,
				interval: ending.interval,
			}),
		}
	}

	/// Checks an expression at the end of a block, which may be an `if` that never completes.
	pub fn tail(&mut self, body: &mut Body<'tree>, index: usize, wants: Wants) -> Option<Ending> {
		match syntax::view(self.tree, index) {
			View::If {
				condition,
				then_body,
				else_body,
			} => self.if_value(body, index, condition, then_body, else_body, wants),
			_ => self.expression(body, index).map(Ending::of),
		}
	}

	/// Reports `E-TYPE-1` when the value is not of the expected type.
	pub fn expect_type(
		&mut self,
		value_type: Type,
		span: SourceSpan,
		expected: Type,
		place: &str,
	) -> bool {
		if value_type == expected {
			return true;
		}
		self.error(
			codes::TYPE_MISMATCH,
			format!(
				"{place} expects {}, but this is {}",
				describe(expected),
				describe(value_type)
			),
			span,
		);
		false
	}

	fn expression(&mut self, body: &mut Body<'tree>, index: usize) -> Option<Value> {
		let span = self.span(index);
		match syntax::view(self.tree, index) {
			View::Integer(literal) => self.literal(literal, span),
			View::Boolean(value) => Some(Value::new(
				ExpressionKind::Boolean(value),
				Type::Boolean,
				span,
			)),
			View::String(text) => Some(Value::new(
				ExpressionKind::String(text.to_string()),
				Type::String,
				span,
			)),
			View::Template(parts) => self.template(body, parts, span),
			View::Name(name) => self.name(body, name),
			View::Group(inner) => self.value(body, inner),
			View::Negate(operand) => self.negate(body, operand, span),
			View::Not(operand) => {
				let operand = self.boolean(body, operand)?;
				Some(Value::new(
					ExpressionKind::Not(Box::new(operand)),
					Type::Boolean,
					span,
				))
			}
			View::Arithmetic { operator, operands } => self.arithmetic(body, operator, operands),
			View::Equality {
				is_equal,
				left,
				right,
			} => self.equality(body, is_equal, left, right, span),
			View::Comparison {
				operands,
				operators,
			} => self.comparison(body, operands, operators, span),
			View::Logic { operator, operands } => self.logic(body, operator, operands),
			View::Call { callee, arguments } => self.call(body, index, callee, arguments),
			View::If { .. } => self.value(body, index),
			View::Invalid => None,
			View::EmptyGroup => {
				self.error(
					codes::EMPTY_GROUP,
					"`()` is not a value: write a value between the parentheses",
					span,
				);
				None
			}
			View::Placeholder => {
				self.error(
					codes::LATER_LEVEL,
					"`...` leaves out code in an example: write the code it stands for",
					span,
				);
				None
			}
			View::Later(later) => {
				self.later(later, span);
				None
			}
			other => {
				self.later(statement_as_value(&other), span);
				None
			}
		}
	}

	fn literal(&mut self, literal: IntegerLiteral, span: SourceSpan) -> Option<Value> {
		let native = Interval::bounds(Target::Native);
		let value = literal
			.to_i128()
			.filter(|value| native.contains(Interval::exact(*value)));
		let Some(value) = value else {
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
		Some(
			Value::new(ExpressionKind::Integer(value), Type::Integer, span)
				.with_interval(Interval::exact(value)),
		)
	}

	fn template(
		&mut self,
		body: &mut Body<'tree>,
		parts: &'tree [StringPart],
		span: SourceSpan,
	) -> Option<Value> {
		let mut checked = Some(Vec::new());
		for part in parts {
			let part = match part {
				StringPart::Literal(text) => Some(TemplatePart::Text(text.clone())),
				StringPart::Expression(index) => self.interpolated(body, *index),
			};
			match (&mut checked, part) {
				(Some(checked), Some(part)) => checked.push(part),
				_ => checked = None,
			}
		}
		Some(Value::new(
			ExpressionKind::Template(checked?),
			Type::String,
			span,
		))
	}

	fn interpolated(&mut self, body: &mut Body<'tree>, index: usize) -> Option<TemplatePart> {
		let value = self.value(body, index)?;
		if value.value_type() == Type::Void {
			self.error(
				codes::INTERPOLATE_VOID,
				"This expression gives no value: there is nothing to write in the string",
				value.span(),
			);
			return None;
		}
		Some(TemplatePart::Expression(value.expression))
	}

	fn name(&mut self, body: &mut Body<'tree>, name: Name) -> Option<Value> {
		let text = self.text(name);
		let span = name.span();
		let Some(local) = body.lookup(text) else {
			if self.function_named(text).is_some() {
				self.later(
					Later {
						construct: "a function used as a value",
						level: 2,
					},
					span,
				);
			} else {
				self.unknown_name(body, text, span);
			}
			return None;
		};
		body.mark_read(local);
		let state = body.local(local)?;
		let value = Value::new(ExpressionKind::Local(local), state.value_type?, span);
		Some(match state.interval {
			Some(interval) => value.with_interval(interval),
			None => value,
		})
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
		let operand = self.value(body, operand)?;
		if operand.value_type() != Type::Integer {
			self.not_a_number(&operand, "`-`");
			return None;
		}
		let verdict = intervals::negate(self.interval(&operand), self.target);
		let (overflow, interval) = self.overflow(verdict, span)?;
		let kind = ExpressionKind::Negate {
			operand: Box::new(operand.expression),
			overflow,
		};
		Some(Value::new(kind, Type::Integer, span).with_interval(interval))
	}

	/// The verdict of an operation, or an error when it always overflows.
	fn overflow(&mut self, verdict: Verdict, span: SourceSpan) -> Option<(Overflow, Interval)> {
		match verdict {
			Verdict::Impossible(interval) => Some((Overflow::Impossible, interval)),
			Verdict::Possible(interval) => Some((Overflow::Possible, interval)),
			Verdict::Certain(interval) => {
				let fits_native = !interval.is_disjoint(Interval::bounds(Target::Native));
				let (code, bounds) = if fits_native {
					(
						codes::OUTSIDE_JAVASCRIPT_BOUNDS,
						"±(2^53 − 1) on JavaScript",
					)
				} else {
					(codes::CERTAIN_OVERFLOW, "−2^63 to 2^63 − 1")
				};
				let result = if interval.minimum == interval.maximum {
					format!("is {}", interval.minimum)
				} else {
					format!("is between {} and {}", interval.minimum, interval.maximum)
				};
				self.error(
					code,
					format!(
						"this always overflows: its result {result}, outside the `Integer` bounds {bounds}"
					),
					span,
				);
				None
			}
		}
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

	/// The values of several operands, every one checked even when an earlier one has an error.
	fn values(&mut self, body: &mut Body<'tree>, operands: &[usize]) -> Option<Vec<Value>> {
		let values: Vec<Option<Value>> = operands
			.iter()
			.map(|&operand| self.value(body, operand))
			.collect();
		values.into_iter().collect()
	}

	fn arithmetic(
		&mut self,
		body: &mut Body<'tree>,
		operator: ArithmeticOperator,
		operands: &[usize],
	) -> Option<Value> {
		let mut values = self.values(body, operands)?.into_iter();
		let first = values.next()?;
		values.try_fold(first, |left, right| self.binary(operator, left, right))
	}

	/// `left operator right`, on two integers or, for `+`, on two strings.
	pub fn binary(
		&mut self,
		operator: ArithmeticOperator,
		left: Value,
		right: Value,
	) -> Option<Value> {
		let span = SourceSpan::new(left.span().start, right.span().end);
		let symbol = match operator {
			ArithmeticOperator::Add => "`+`",
			ArithmeticOperator::Subtract => "`-`",
			ArithmeticOperator::Multiply => "`*`",
		};
		match (left.value_type(), right.value_type()) {
			(Type::Integer, Type::Integer) => {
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
				Some(Value::new(kind, Type::Integer, span).with_interval(interval))
			}
			(Type::String, Type::String) if operator == ArithmeticOperator::Add => {
				let kind = ExpressionKind::Concatenate {
					left: Box::new(left.expression),
					right: Box::new(right.expression),
				};
				Some(Value::new(kind, Type::String, span))
			}
			(Type::String, _) | (_, Type::String) if operator == ArithmeticOperator::Add => {
				let other = if left.value_type() == Type::String {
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
			(Type::Integer, _) => {
				self.not_a_number(&right, symbol);
				None
			}
			_ => {
				self.not_a_number(&left, symbol);
				None
			}
		}
	}

	fn equality(
		&mut self,
		body: &mut Body<'tree>,
		is_equal: bool,
		left: usize,
		right: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let left = self.value(body, left);
		let right = self.value(body, right);
		let (left, right) = (left?, right?);
		if left.value_type() != right.value_type() || left.value_type() == Type::Void {
			self.error(
				codes::INCOMPATIBLE_COMPARISON,
				format!(
					"This compares {} with {}: compare two values of the same type",
					describe(left.value_type()),
					describe(right.value_type())
				),
				span,
			);
			return None;
		}
		let operator = if is_equal {
			ComparisonOperator::Equal
		} else {
			ComparisonOperator::NotEqual
		};
		let kind = ExpressionKind::Comparison {
			first: Box::new(left.expression),
			rest: vec![(operator, right.expression)],
		};
		Some(Value::new(kind, Type::Boolean, span))
	}

	fn comparison(
		&mut self,
		body: &mut Body<'tree>,
		operands: &[usize],
		operators: &[SyntaxComparison],
		span: SourceSpan,
	) -> Option<Value> {
		let values = self.values(body, operands)?;
		let ascending = operators.iter().all(|operator| {
			matches!(
				operator,
				SyntaxComparison::LessThan | SyntaxComparison::LessThanOrEqual
			)
		});
		let descending = operators.iter().all(|operator| {
			matches!(
				operator,
				SyntaxComparison::GreaterThan | SyntaxComparison::GreaterThanOrEqual
			)
		});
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
			self.error(
				codes::NOT_ORDERED,
				format!(
					"{} has no order: only integers and strings are compared with `<`",
					describe(unordered.value_type())
				),
				span,
			);
			return None;
		}
		let mut values = values.into_iter();
		let first = values.next()?;
		let compared = first.value_type();
		if let Some(other) = values
			.as_slice()
			.iter()
			.find(|value| value.value_type() != compared)
		{
			self.error(
				codes::INCOMPATIBLE_COMPARISON,
				format!(
					"This compares {} with {}: compare two values of the same type",
					describe(compared),
					describe(other.value_type())
				),
				span,
			);
			return None;
		}
		let rest = operators
			.iter()
			.zip(values)
			.map(|(operator, value)| (ordering(*operator), value.expression))
			.collect();
		let kind = ExpressionKind::Comparison {
			first: Box::new(first.expression),
			rest,
		};
		Some(Value::new(kind, Type::Boolean, span))
	}

	fn logic(
		&mut self,
		body: &mut Body<'tree>,
		operator: LogicOperator,
		operands: &[usize],
	) -> Option<Value> {
		let values: Vec<Option<Expression>> = operands
			.iter()
			.map(|&operand| self.boolean(body, operand))
			.collect();
		let mut values = values.into_iter().collect::<Option<Vec<_>>>()?.into_iter();
		let first = values.next()?;
		let folded = values.fold(first, |left, right| {
			let span = SourceSpan::new(left.span.start, right.span.end);
			let (left, right) = (Box::new(left), Box::new(right));
			let kind = match operator {
				LogicOperator::And => ExpressionKind::And { left, right },
				LogicOperator::Or => ExpressionKind::Or { left, right },
			};
			Value::new(kind, Type::Boolean, span).expression
		});
		Some(Value {
			expression: folded,
			interval: None,
		})
	}

	/// An expression that must be a `Boolean`.
	pub fn boolean(&mut self, body: &mut Body<'tree>, index: usize) -> Option<Expression> {
		let value = self.value(body, index)?;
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
		Some(value.expression)
	}

	/// The condition of an `if` or a `while`.
	pub fn condition(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		is_loop: bool,
	) -> Option<Expression> {
		let condition = self.boolean(body, index)?;
		if let ExpressionKind::Boolean(value) = condition.kind {
			let advice = if is_loop && value {
				"use `loop` to repeat forever"
			} else {
				"remove the test"
			};
			self.warning(
				codes::CONSTANT_CONDITION,
				format!("This condition is always {value}: {advice}"),
				condition.span,
			);
		}
		Some(condition)
	}

	/// An `if` whose value may be used.
	fn if_value(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		condition: usize,
		then_body: usize,
		else_body: Option<usize>,
		wants: Wants,
	) -> Option<Ending> {
		let span = self.span(index);
		let condition = self.condition(body, condition, false);
		let Some(else_body) = else_body else {
			let then_wants = (wants == Wants::Value).then_some(wants);
			let then_block = statements::block(self, body, then_body, then_wants);
			if wants == Wants::Value {
				self.error(
					codes::IF_WITHOUT_ELSE,
					"An `if` used as a value needs an `else`, so that it always has a value",
					span,
				);
				return None;
			}
			let kind = ExpressionKind::If {
				condition: Box::new(condition?),
				then_block: then_block?.0,
				else_block: None,
			};
			return Some(Ending::of(Value::new(kind, Type::Void, span)));
		};
		let then_branch = statements::block(self, body, then_body, Some(wants));
		let else_branch = match syntax::view(self.tree, else_body) {
			View::If { .. } => self.tail(body, else_body, wants).map(Ending::into_block),
			_ => statements::block(self, body, else_body, Some(wants)),
		};
		let ((then_block, then_outcome), (else_block, else_outcome)) = (then_branch?, else_branch?);
		let outcome = self.join(then_outcome, else_outcome, then_body, else_body)?;
		let (value_type, interval) = match &outcome {
			Outcome::Value {
				value_type,
				interval,
				..
			} => (*value_type, *interval),
			Outcome::Void | Outcome::Leaves => (Type::Void, None),
		};
		let kind = ExpressionKind::If {
			condition: Box::new(condition?),
			then_block,
			else_block: Some(else_block),
		};
		let outcome = match outcome {
			Outcome::Value {
				value_type,
				interval,
				..
			} => Outcome::Value {
				value_type,
				interval,
				span,
			},
			other => other,
		};
		Some(Ending {
			expression: Expression {
				kind,
				value_type,
				span,
			},
			interval,
			outcome,
		})
	}

	/// How an `if` ends, from how its two branches end.
	fn join(
		&mut self,
		then_outcome: Outcome,
		else_outcome: Outcome,
		then_body: usize,
		else_body: usize,
	) -> Option<Outcome> {
		match (then_outcome, else_outcome) {
			(Outcome::Leaves, Outcome::Leaves) => Some(Outcome::Leaves),
			(value @ Outcome::Value { .. }, Outcome::Leaves)
			| (Outcome::Leaves, value @ Outcome::Value { .. }) => Some(value),
			(Outcome::Void | Outcome::Leaves, Outcome::Void | Outcome::Leaves) => {
				Some(Outcome::Void)
			}
			(Outcome::Value { .. }, Outcome::Void) => self.branch_without_value(else_body),
			(Outcome::Void, Outcome::Value { .. }) => self.branch_without_value(then_body),
			(
				Outcome::Value {
					value_type,
					interval,
					span,
				},
				Outcome::Value {
					value_type: other_type,
					interval: other_interval,
					..
				},
			) => {
				if value_type != other_type {
					let span = SourceSpan::new(span.start, self.span(else_body).end);
					self.later(
						Later {
							construct: "a union of two types",
							level: 1,
						},
						span,
					);
					return None;
				}
				let interval = interval
					.zip(other_interval)
					.map(|(first, second)| first.hull(second));
				Some(Outcome::Value {
					value_type,
					interval,
					span,
				})
			}
		}
	}

	fn branch_without_value(&mut self, branch: usize) -> Option<Outcome> {
		let span = self.span(branch);
		self.error(
			codes::BRANCH_WITHOUT_VALUE,
			"This branch gives no value, but the other one does: end it with a value",
			span,
		);
		None
	}
}

fn ordering(operator: SyntaxComparison) -> ComparisonOperator {
	match operator {
		SyntaxComparison::LessThan => ComparisonOperator::Less,
		SyntaxComparison::LessThanOrEqual => ComparisonOperator::LessOrEqual,
		SyntaxComparison::GreaterThan => ComparisonOperator::Greater,
		SyntaxComparison::GreaterThanOrEqual => ComparisonOperator::GreaterOrEqual,
	}
}

/// A statement written where a value is expected.
fn statement_as_value(view: &View<'_>) -> Later {
	let construct = match view {
		View::Declaration { .. } | View::Assignment { .. } => {
			"a declaration or an assignment used as a value"
		}
		View::Function(_) => "a function declared inside a block",
		View::While { .. } | View::Loop(_) => "a loop used as a value",
		View::Block(_) => "a block used as a value",
		View::Access(_) => "a field or a method used as a value",
		_ => "`return`, `break` or `continue` used as a value (`Never`)",
	};
	let level = if matches!(view, View::Function(_)) {
		2
	} else {
		1
	};
	Later { construct, level }
}
