//! Type-producing control flow selects one branch for the whole argument.
//! Conditions use only literals and closed expressions over generic bindings.

use std::cmp::Ordering;

use fa_parser::SourceSpan;
use fa_parser::nodes::WhenBranchPattern;

use crate::check::Checker;
use crate::checked::{ComparisonOperator, IntegerBase, Type};
use crate::codes;
use crate::compile_time::Data;
use crate::constants::ConstantError;
use crate::scopes::LocalKind;
use crate::syntax::{self, LogicOperator, View};
use crate::values::Wants;

impl Checker<'_> {
	pub(crate) fn type_function_result(
		&mut self,
		index: usize,
		value: usize,
		span: SourceSpan,
	) -> Option<Type> {
		if self.generics.type_calls.contains(&index) {
			self.error(
				codes::TYPE_FUNCTION_DEPTH,
				"This type function applies itself without changing its arguments",
				span,
			);
			return None;
		}
		let start = self.diagnostics.len();
		self.generics.type_calls.push(index);
		let result = self.resolved(index, span);
		self.generics.type_calls.pop();
		let source = self.span(value);
		for problem in &mut self.diagnostics[start..] {
			if problem.is_error()
				&& source.start <= problem.span.start
				&& problem.span.end <= source.end
			{
				if problem.code == Some(codes::DEPTH_LIMIT) && !self.generics.type_calls.is_empty()
				{
					problem.code = Some(codes::TYPE_FUNCTION_DEPTH);
					problem.message = "This type function reaches the type nesting limit".into();
				}
				if problem.related.is_empty() {
					problem
						.related
						.push((problem.span, "In this type function".into()));
				}
				problem.span = span;
			}
		}
		result
	}

	pub(crate) fn type_logic(&mut self, index: usize, is_result: bool) -> Option<Type> {
		let outer = self.generics.active.clone();
		let result = self.branch_type(index, is_result);
		self.generics.active = outer;
		result
	}

	fn branch_type(&mut self, mut index: usize, is_result: bool) -> Option<Type> {
		loop {
			index = match syntax::view(self.tree, index) {
				View::If {
					condition,
					then_body,
					else_body,
				} => {
					if self.type_condition(condition)? {
						then_body
					} else if let Some(other) = else_body {
						other
					} else {
						return Some(Type::None);
					}
				}
				View::When { subject, branches } => {
					let subject = self.written_type(subject, false)?;
					let mut selected = None;
					for branch in branches {
						if let WhenBranchPattern::Expression(pattern) = branch.pattern {
							let wanted = self.written_type(pattern, false)?;
							if !self.types.accepts(wanted, subject) {
								continue;
							}
						}
						selected = Some(branch.value);
						break;
					}
					let Some(selected) = selected else {
						self.error(
							codes::TYPE_FUNCTION_BRANCH,
							format!("No branch accepts the type `{}`", self.type_name(subject)),
							self.span(index),
						);
						return None;
					};
					selected
				}
				View::Do(body) => body,
				View::Block(items) => {
					let Some((&last, previous)) = items.split_last() else {
						return Some(Type::None);
					};
					for &item in previous {
						let View::Declaration {
							kind: LocalKind::Let,
							name,
							value: Some(value),
							type_expression,
						} = syntax::view(self.tree, item)
						else {
							self.error(
								codes::GENERIC_CONSTANT,
								"A type block can only bind constants before its result",
								self.span(item),
							);
							return None;
						};
						self.bind_constant(name, value, type_expression)?;
					}
					last
				}
				_ => return self.written_type(index, is_result),
			};
		}
	}

	pub(crate) fn type_condition(&mut self, index: usize) -> Option<bool> {
		let span = self.span(index);
		self.nested(span, 1, |checker| {
			match syntax::view(checker.tree, index) {
				View::Not(inner) => return Some(!checker.type_condition(inner)?),
				View::Logic { operator, operands } => {
					let stop = matches!(operator, LogicOperator::Or);
					for &operand in operands {
						if checker.type_condition(operand)? == stop {
							return Some(stop);
						}
					}
					return Some(!stop);
				}
				View::Is {
					value,
					pattern,
					negated,
				} if !checker.is_only_value(value) => {
					let subject = checker.written_type(value, false)?;
					let wanted = checker.written_type(pattern, false)?;
					return Some(checker.types.accepts(wanted, subject) != negated);
				}
				View::Comparison {
					operands,
					operators,
				} => {
					let mut previous = checker.constant_operand(operands[0])?;
					for (operator, &next) in operators.into_iter().zip(&operands[1..]) {
						let next = checker.constant_operand(next)?;
						let Some(order) = compare(&previous, &next) else {
							checker.error(
								codes::TYPE_MISMATCH,
								"A type condition must compare constants of the same type",
								span,
							);
							return None;
						};
						if matches!(previous, Data::Boolean(_))
							&& operator.opposite_equality().is_none()
						{
							checker.error(
								codes::NOT_ORDERED,
								"Boolean values have no ordering",
								span,
							);
							return None;
						}
						let holds = match operator {
							ComparisonOperator::Equal => order.is_eq(),
							ComparisonOperator::NotEqual => order.is_ne(),
							ComparisonOperator::Less => order.is_lt(),
							ComparisonOperator::LessOrEqual => order.is_le(),
							ComparisonOperator::Greater => order.is_gt(),
							ComparisonOperator::GreaterOrEqual => order.is_ge(),
						};
						if !holds {
							return Some(false);
						}
						previous = next;
					}
					return Some(true);
				}
				_ => {}
			}
			if let Data::Boolean(value) = checker.constant_operand(index)? {
				return Some(value);
			}
			checker.error(
				codes::TYPE_MISMATCH,
				"A type condition must be Boolean",
				span,
			);
			None
		})
	}

	/// Whether an expression names a constant that no type can stand for, like a schema.
	fn is_only_value(&mut self, index: usize) -> bool {
		let constant = self.constant_path(None, index).flatten();
		constant.is_some_and(|constant| self.exact_type(&constant).is_none())
	}

	fn constant_operand(&mut self, index: usize) -> Option<Data> {
		let span = self.span(index);
		match syntax::view(self.tree, index) {
			View::Boolean(value) => return Some(Data::Boolean(value)),
			View::String(value) => return Some(Data::String(value.into())),
			_ => {}
		}
		if let Ok(number) = self.constant_expression(index, IntegerBase::Integer) {
			return Some(Data::Integer(number.value));
		}
		match self.constant_at(index, Wants::Value) {
			Ok(found) => {
				if let Data::Boolean(_) | Data::Integer(_) | Data::String(_) = &found.data {
					return Some(found.data.clone());
				}
			}
			Err(ConstantError::Reported) => return None,
			Err(ConstantError::Invalid) => {}
		}
		self.error(
			codes::GENERIC_CONSTANT,
			"A type condition must be known at compile time",
			span,
		);
		None
	}
}

/// The order of two numbers, Booleans or texts.
fn compare(first: &Data, second: &Data) -> Option<Ordering> {
	Some(match (first, second) {
		(Data::Integer(a), Data::Integer(b)) => a.cmp(b),
		(Data::Boolean(a), Data::Boolean(b)) => a.cmp(b),
		(Data::String(a), Data::String(b)) => a.encode_utf16().cmp(b.encode_utf16()),
		_ => return None,
	})
}
