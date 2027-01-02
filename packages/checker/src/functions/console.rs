//! A stored console function is a sink for one line. Each use supplies
//! the text of its own argument list, using ordinary template formatting.

use fa_parser::SourceSpan;

use crate::array_methods::Change;
use crate::check::{Checker, checked_body};
use crate::checked::{
	Block, Callee, ExpressionKind, FunctionType, Statement, StringOperation, TemplatePart, Type,
};
use crate::codes;
use crate::contracts::Contract;
use crate::list_items::assigned_list;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax;
use crate::values::{CallFact, Effects, Value};

impl<'tree> Checker<'tree> {
	pub(crate) fn console_reference(
		&mut self,
		body: &Body<'tree>,
		operands: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let callee = self.builtin(body, operands, span)?;
		let mut wrapper = Body::new(ReturnRule::Written(Type::Void));
		let local = wrapper
			.declare("", span, LocalKind::Parameter, Some(Type::String))
			.ok()?;
		let line = self.local_value(&mut wrapper, local, span)?;
		let call = ExpressionKind::Call {
			callee,
			arguments: vec![line.expression],
		};
		let value =
			Value::new(call, Type::Void, span).called(CallFact::Result(None), Effects::NONE);
		let checked = checked_body(wrapper, value.into_block().block)?;
		let function = self.generated_function("console", span, 1, Type::Void, checked);
		let ty = self.add_signature(FunctionType {
			is_async: false,
			prints_arguments: true,
			is_lent: false,
			variadic: false,
			names: Vec::new(),
			parameters: vec![Type::String],
			result: Type::Void,
			errors: Type::Never,
			contract: Contract::default(),
		});
		Some(Value::new(
			ExpressionKind::Closure(function, Vec::new()),
			ty,
			span,
		))
	}

	pub(super) fn console_arguments(
		&mut self,
		body: &mut Body<'tree>,
		arguments: &[usize],
		callee: Option<Callee>,
		span: SourceSpan,
	) -> (Option<Vec<Value>>, Effects) {
		let (spreads, operands): (Vec<_>, Vec<_>) = arguments
			.iter()
			.map(|&index| {
				let spread = syntax::spread(self.tree, index);
				(spread.is_some(), spread.unwrap_or(index))
			})
			.unzip();
		if !spreads.contains(&true) {
			return self.arguments(body, arguments, &[], callee);
		}
		let (values, effects) = self.arguments(body, &operands, &[], None);
		let values = values.and_then(|mut values| {
			// Still check and evaluate earlier arguments if a later one never returns.
			let stopped = if effects.completes {
				None
			} else {
				values.pop()
			};
			let line = self.spread_line(body, spreads.into_iter().zip(values), span)?;
			Some(std::iter::once(line).chain(stopped).collect())
		});
		(values, effects)
	}

	/// A spread can contribute zero items or many. Format one string per
	/// actual item, so an empty collection never adds a separator.
	pub(super) fn spread_line(
		&mut self,
		body: &mut Body<'tree>,
		parts: impl Iterator<Item = (bool, Value)>,
		span: SourceSpan,
	) -> Option<Value> {
		let mut items = Vec::new();
		for (spread, value) in parts {
			if spread {
				self.spread_type(&value)?;
				items.push((true, value));
			} else {
				let at = value.span();
				items.push((false, self.console_line(vec![value], at)?));
			}
		}
		let strings = self.types.array(Type::String);
		let kind = self.spread_items(body, items, strings, span, Self::append_printed)?;
		let array = Value::new(kind, strings, span);
		let space = Value::new(ExpressionKind::String(" ".to_owned()), Type::String, span);
		Some(self.string_transformation(array, StringOperation::Join, vec![space], span))
	}

	fn append_printed(
		&mut self,
		body: &mut Body<'tree>,
		source: Value,
		lines: Value,
	) -> Option<Statement> {
		let span = source.span();
		let list = lines.expression.clone();
		let folded =
			self.fold_collection(body, source, lines, |checker, _, _, result, item, _| {
				let text = checker.console_line(vec![item], span)?;
				let push = Change::Push.call(vec![result, text], Type::Void, span);
				Some(Block {
					statements: vec![Statement::Expression(push.expression)],
					result: None,
				})
			})?;
		Some(assigned_list(&list, folded))
	}

	pub(super) fn console_item(&mut self, value: &Value) -> Option<()> {
		self.printable(value)?;
		if value.value_type() == Type::Void {
			self.error(
				codes::PRINT_VOID,
				"This expression gives no value: there is nothing to print",
				value.span(),
			);
			return None;
		}
		Some(())
	}

	pub(super) fn console_line(&mut self, values: Vec<Value>, span: SourceSpan) -> Option<Value> {
		let mut parts = Vec::new();
		for value in values {
			self.console_item(&value)?;
			if !parts.is_empty() {
				parts.push(TemplatePart::Text(" ".to_owned()));
			}
			parts.push(TemplatePart::Expression(value.expression));
		}
		Some(Value::new(
			ExpressionKind::Template(parts),
			Type::String,
			span,
		))
	}
}
