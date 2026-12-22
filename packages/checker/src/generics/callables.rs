//! A concrete callback expectation fixes the generic parameters of a lambda.
//! The enclosing declaration's own bindings stay in scope for its body.

use fa_parser::Name;

use super::{Definition, Template, Usage};
use crate::check::Checker;
use crate::checked::FunctionType;
use crate::codes;
use crate::scopes::Body;
use crate::syntax;
use crate::values::Value;

impl<'tree> Checker<'tree> {
	pub(crate) fn generic_storage(&mut self, index: usize) {
		self.error(
			codes::GENERIC_STORAGE,
			"A generic function type is only valid on a parameter of a named function",
			self.span(index),
		);
	}

	pub(crate) fn generic_lambda(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		expected: &FunctionType,
		infer_result: bool,
	) -> Option<Value> {
		let span = self.span(index);
		let parameters = syntax::function_generics(self.tree, index);
		let template = Template {
			name: Name::default(),
			owner: None,
			parameters,
			definition: Definition::Function {
				statement: index,
				is_predicate: false,
			},
		};
		let usage = Usage::Callback(
			&expected.parameters,
			(!infer_result).then_some(expected.result),
		);
		let mut slots = vec![None; parameters.len()];
		self.infer_arguments(template, usage, &mut slots, span)?;
		let old = self.generics.active.0.len();
		let value = self
			.bind_generic_arguments(parameters, slots, span)
			.and_then(|_| {
				self.with_declaration(body, index, Some(expected), infer_result, &mut None)
			});
		self.generics.active.0.truncate(old);
		value
	}
}
