use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{Category, ExpressionKind, Statement, Type, VariadicItem};
use crate::codes;
use crate::intervals::Interval;
use crate::list_items::ListItems;
use crate::scopes::Body;
use crate::syntax::{self, Parameter};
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

	pub(crate) fn variadic_write(&mut self, span: SourceSpan) {
		self.error(
			codes::VARIADIC_WRITE,
			"A variadic parameter lends its items. Change a field or pass the collection as an array parameter",
			span,
		);
	}

	pub(super) fn variadic_value(
		&mut self,
		body: &mut Body<'tree>,
		tail: &[usize],
		span: SourceSpan,
		array: Type,
		mutable: bool,
		mut bindings: Option<&mut Vec<Statement>>,
	) -> Option<Value> {
		let item = self.types.array_item(array)?;
		let is_unique = self.types.ownership(item) == Category::Unique;
		if !mutable && !is_unique && !self.types.may_have_places(item) {
			return self.array_literal(body, ListItems::Arguments(tail), span, Wants::Type(array));
		}
		let mut values = Vec::<VariadicItem>::new();
		let mut sources = Vec::new();
		let mut effects = Effects::NONE;
		for &index in tail {
			let spread = syntax::spread(self.tree, index);
			let expected = if spread.is_some() { array } else { item };
			let wants = if spread.is_some_and(|inner| {
				!matches!(syntax::view(self.tree, inner), syntax::View::List(_))
			}) {
				Wants::Value
			} else {
				Wants::Type(expected)
			};
			let mut value = self.after_arguments(
				body,
				sources.iter().map(|source: &Value| &source.expression),
				|checker, body| checker.value(body, spread.unwrap_or(index), wants),
			)?;
			self.check_borrowed_input(body, &value);
			effects = effects.then(value.effects);
			if !effects.completes {
				let prefix = values
					.into_iter()
					.map(|item| item.value)
					.chain([value.expression]);
				return Some(Value::stopped_operands(prefix, effects, span));
			}
			if spread.is_some() {
				let element = self.spread_type(&value)?;
				if !self.types.accepts(item, element) {
					self.error(
						codes::TYPE_MISMATCH,
						"Spread a collection with compatible elements",
						value.span(),
					);
					return None;
				}
				if !mutable && is_unique {
					self.error(
						codes::UNIQUE_COPY,
						"Spreading this collection would copy a resource",
						value.span(),
					);
					return None;
				}
				if self.types.changes_records(element, item) {
					value = self.collect_items(body, value, array)?;
				}
			}
			sources.push(value.clone());
			if mutable
				&& crate::iteration::place_root(&value.expression).is_none()
				&& !self.fresh_input(body, &value.expression)
			{
				self.error(
					codes::MUTABLE_RECEIVER,
					"Each argument must be a mutable place",
					value.span(),
				);
				return None;
			}
			let expression = if let Some(statements) = &mut bindings {
				let (span, ty) = (value.span(), value.value_type());
				let local = if mutable || crate::iteration::place_root(&value.expression).is_some()
				{
					self.borrow_argument(body, value, statements)?
				} else {
					self.bind_argument(body, ty, value, statements)?
				};
				self.whole_argument(body, local, ty, span)?.expression
			} else {
				value.expression
			};
			values.push(VariadicItem {
				value: expression,
				spread: spread.is_some(),
				start: Interval::exact(0),
				end: Interval::exact(0),
			});
		}
		// The call reads each collection after the last argument has run.
		let mut length = Interval::exact(0);
		for (part, mut source) in values.iter_mut().zip(sources) {
			part.start = length;
			if part.spread {
				self.measure(body, &mut source);
				let range = source.side().interval;
				length.minimum += range.minimum;
				length.maximum += range.maximum;
			} else {
				length = length.plus(1);
			}
			part.end = length;
		}
		Some(Value::new(ExpressionKind::Gather(values), array, span).with(Some(length), effects))
	}
}
