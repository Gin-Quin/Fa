//! A variadic formal is one array in the checked body. The caller collects
//! positional arguments and splices each spread in evaluation order.

use fa_parser::SourceSpan;

use crate::array_methods::Change;
use crate::check::Checker;
use crate::checked::{Block, ExpressionKind, Statement, Type};
use crate::codes;
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::syntax::{self, Parameter, View};
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	pub(super) fn check_variadic(&mut self, parameters: &[usize]) -> Option<bool> {
		for (position, &index) in parameters.iter().enumerate() {
			if syntax::variadic(self.tree, index) {
				if position + 1 != parameters.len()
					|| matches!(
						syntax::parameter(self.tree, index),
						Parameter::Typed {
							default: Some(_),
							..
						}
					) {
					self.error(
						codes::VARIADIC_POSITION,
						"A variadic parameter comes last and has no default",
						self.span(index),
					);
					return None;
				}
				return Some(true);
			}
		}
		Some(false)
	}

	pub(super) fn formal_type(&mut self, index: usize, ty: Type) -> Type {
		if syntax::variadic(self.tree, index) {
			self.types.array(ty)
		} else {
			ty
		}
	}

	pub(super) fn variadic_arguments<'a>(
		&mut self,
		arguments: &'a [usize],
		fixed: usize,
		variadic: &str,
	) -> Option<(&'a [usize], &'a [usize])> {
		let mut named = false;
		for (position, &index) in arguments.iter().enumerate() {
			if let Some((name, _)) = syntax::supplied_argument(self.tree, index) {
				if self.text(name) == variadic {
					self.error(
						codes::NAMED_VARIADIC,
						"Pass variadic arguments by position",
						name.span(),
					);
					return None;
				}
				named = true;
			} else if position < fixed && syntax::spread(self.tree, index).is_some() {
				self.error(
					codes::INVALID_SPREAD,
					"Spread a collection only after all fixed arguments",
					self.span(index),
				);
				return None;
			}
		}
		let count = if named {
			arguments.len()
		} else {
			arguments.len().min(fixed)
		};
		Some(arguments.split_at(count))
	}

	pub(super) fn variadic_array(
		&mut self,
		body: &mut Body<'tree>,
		arguments: &[usize],
		ty: Type,
		span: SourceSpan,
	) -> Option<Value> {
		if !arguments
			.iter()
			.any(|&i| syntax::spread(self.tree, i).is_some())
		{
			return self.array_literal(body, arguments, span, Wants::Type(ty));
		}
		let item = self.types.array_item(ty)?;
		let local = body.temporary(span, ty)?;
		let array = Value::new(ExpressionKind::Local(local), ty, span);
		let empty = Value::new(ExpressionKind::Array(Vec::new()), ty, span);
		let mut statements = vec![Statement::Declare {
			local,
			value: empty.expression,
		}];
		let mut length = Interval::exact(0);
		let mut effects = Effects::NONE;
		for &index in arguments {
			let spread = syntax::spread(self.tree, index);
			let value = match spread {
				Some(index) => {
					let wants = if matches!(syntax::view(self.tree, index), View::List(_)) {
						Wants::Type(ty)
					} else {
						Wants::Value
					};
					self.value(body, index, wants)?
				}
				None => self.value(body, index, Wants::Type(item))?,
			};
			effects = effects.then(value.effects);
			if !effects.completes {
				statements.push(Statement::Expression(value.expression));
				return Some(Value::stopped(statements, effects, span));
			}
			if spread.is_some() {
				if self.types.collection_item(value.value_type()).is_none() {
					self.error(
						codes::INVALID_SPREAD,
						"A spread requires a collection",
						value.span(),
					);
					return None;
				}
				let size = value.side().interval;
				length.minimum += size.minimum;
				length.maximum += size.maximum;
				let folded = self.fold_collection(
					body,
					value,
					array.clone(),
					|checker, body, _, output, element, _| {
						let element = checker.typed(body, element, Wants::Type(item), false)?;
						let push = Change::Push.call(vec![output, element], Type::Void, span);
						Some(Block {
							statements: vec![Statement::Expression(push.expression)],
							result: None,
						})
					},
				)?;
				statements.push(Statement::Assign {
					local,
					path: Vec::new(),
					value: folded.expression,
				});
			} else {
				length = length.plus(1);
				let push = Change::Push.call(vec![array.clone(), value], Type::Void, span);
				statements.push(Statement::Expression(push.expression));
			}
		}
		let block = Block {
			statements,
			result: Some(Box::new(array.expression)),
		};
		Some(Value::new(ExpressionKind::Do(block), ty, span).with(Some(length), effects))
	}
}
