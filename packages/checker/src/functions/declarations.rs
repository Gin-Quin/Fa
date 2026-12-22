//! An annotated declaration gets its public names and contract from the written
//! type. An alias without an annotation preserves the original defaults too.

use fa_parser::SourceSpan;

use super::{ResultState, Signature};
use crate::check::{Checker, checked_body};
use crate::checked::{ExpressionKind, Function, LocalId, Type};
use crate::codes;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax::{self, View, later};
use crate::values::{Value, Wants};

impl<'tree> Checker<'tree> {
	pub(super) fn expression_signature(
		&mut self,
		annotation: Option<usize>,
		expression: usize,
	) -> Option<(Signature<'tree>, ResultState)> {
		let span = self.span(expression);
		let mut scope = Body::new(ReturnRule::FieldDefault);
		let mut inherited = None;
		let ty = if let Some(written) = annotation {
			self.written_type(written, false)?
		} else if matches!(
			syntax::view(self.tree, expression),
			View::Name(_) | View::Access(_)
		) {
			let value = self.value(&mut scope, expression, Wants::Value)?;
			if let ExpressionKind::Closure(source, _) = &value.expression.kind
				&& let Some(entry) = self.functions.get(source.0 as usize)
				&& let Some(signature) = &entry.signature
			{
				inherited = Some(signature.defaults.clone());
			}
			value.value_type()
		} else {
			self.later(later("a computed function declaration", 2), span);
			return None;
		};
		let Type::Function(id) = ty else {
			self.error(
				codes::TYPE_MISMATCH,
				"A function declaration requires a function type",
				span,
			);
			return None;
		};
		let interface = self.types.function(id);
		let mut start = Body::new(ReturnRule::Written(interface.result));
		start.declared_errors = Some(interface.errors);
		for (position, &parameter) in interface.parameters.iter().enumerate() {
			let name = interface.names.get(position).copied().unwrap_or_default();
			let text = if name.is_empty() { "" } else { self.text(name) };
			start
				.declare(text, name.span(), LocalKind::Parameter, Some(parameter))
				.ok()?;
		}
		let defaults = inherited.unwrap_or_else(|| vec![None; interface.parameters.len()]);
		Some((
			Signature {
				start,
				defaults,
				contract: interface.contract.clone(),
				condition: None,
				errors: None,
				parameter_nodes: &[],
				body: expression,
				forward: Some(ty),
			},
			ResultState::Known(interface.result),
		))
	}

	pub(super) fn forwarder(
		&mut self,
		function: usize,
		ty: Type,
		expression: usize,
		span: SourceSpan,
	) -> Option<Function> {
		if !syntax::lambda(self.tree, expression)
			&& !matches!(
				syntax::view(self.tree, expression),
				View::Name(_) | View::Access(_)
			) {
			self.later(
				later("a computed function declaration", 2),
				self.span(expression),
			);
			return None;
		}
		let mut scope = Body::new(ReturnRule::FieldDefault);
		let target = self.value(&mut scope, expression, Wants::Type(ty))?;
		if !matches!(target.expression.kind, ExpressionKind::Closure(..)) {
			self.later(
				later("a computed function declaration", 2),
				self.span(expression),
			);
			return None;
		}
		let Type::Function(id) = ty else { return None };
		let interface = self.types.function(id);
		let parameter_count = interface.parameters.len();
		let mut body = self.functions[function].signature.as_ref()?.start.clone();
		let arguments = interface
			.parameters
			.iter()
			.enumerate()
			.map(|(i, &ty)| Value::new(ExpressionKind::Local(LocalId(i as u32)), ty, span))
			.collect();
		let call = target.invoke_callback(arguments, parameter_count, interface.result, span);
		body.errors = interface.errors;
		Some(Function {
			name: self.function_label(function),
			span,
			parameter_count,
			result: interface.result,
			body: checked_body(body, call.into_block().block)?,
		})
	}
}
