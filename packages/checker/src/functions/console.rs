//! A stored console function is a sink for one line. Each use supplies
//! the text of its own argument list, using ordinary template formatting.

use fa_parser::SourceSpan;

use crate::check::{Checker, checked_body};
use crate::checked::{ExpressionKind, FunctionType, TemplatePart, Type};
use crate::codes;
use crate::contracts::Contract;
use crate::scopes::{Body, LocalKind, ReturnRule};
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
		let ty = self.types.function_type(FunctionType {
			prints_arguments: true,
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

	pub(super) fn console_line(&mut self, values: Vec<Value>, span: SourceSpan) -> Option<Value> {
		let mut parts = Vec::new();
		for value in values {
			self.printable(&value)?;
			if value.value_type() == Type::Void {
				self.error(
					codes::PRINT_VOID,
					"This expression has no value to print",
					value.span(),
				);
				return None;
			}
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
