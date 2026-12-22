//! A result written Type<parameter> or inferred from the parameter itself
//! carries the argument's full object type. The original declaration checks
//! which fields the body can use. A specialization checks narrower writes.

use fa_parser::{Name, SourceSpan};

use super::{Argument, Definition, Instance, Template};
use crate::check::Checker;
use crate::checked::{FunctionId, Type};
use crate::codes;
use crate::scopes::Body;
use crate::syntax::{self, Parameter};

#[derive(Clone, Copy)]
pub(super) struct Returned<'tree> {
	template: Template<'tree>,
	parameter: Name,
	position: usize,
}

impl<'tree> Checker<'tree> {
	pub(crate) fn register_returned_parameter(
		&mut self,
		name: Name,
		statement: usize,
		owner: Option<usize>,
	) {
		let Ok(signature) = syntax::signature(self.tree, statement) else {
			return;
		};
		let result = match signature.result_type {
			Some(index) => {
				let Some((constructor, [value])) = syntax::generic_type(self.tree, index) else {
					return;
				};
				if self.text(constructor) != "Type" {
					return;
				}
				*value
			}
			None => signature.body,
		};
		let Some(result) = syntax::identifier(self.tree, result) else {
			return;
		};
		for (position, &index) in signature.parameters.iter().enumerate() {
			if let Parameter::Typed {
				name: parameter, ..
			} = syntax::parameter(self.tree, index)
				&& self.text(parameter) == self.text(result)
				&& !syntax::variadic(self.tree, index)
			{
				let template = Template {
					name,
					owner,
					parameters: &[],
					definition: Definition::Function {
						statement,
						is_predicate: false,
					},
				};
				self.generics.returned.insert(
					self.functions.len(),
					Returned {
						template,
						parameter,
						position,
					},
				);
				break;
			}
		}
	}

	pub(crate) fn returned_binding(&self, name: Name) -> Option<Type> {
		self.generics
			.active
			.0
			.iter()
			.find_map(|(site, argument)| match argument {
				Argument::Type(ty) if *site == name => Some(*ty),
				_ => None,
			})
	}

	pub(crate) fn returned_instance(
		&mut self,
		function: FunctionId,
		body: &Body<'tree>,
		arguments: &[usize],
		receiver: bool,
		span: SourceSpan,
	) -> FunctionId {
		let index = function.0 as usize;
		let Some(&Returned {
			template,
			parameter,
			position,
		}) = self.generics.returned.get(&index)
		else {
			return function;
		};
		let Some(expected @ Type::Object(_)) = self.functions[index]
			.parameters()
			.get(position)
			.and_then(|p| p.value_type)
		else {
			return function;
		};
		let source =
			arguments.iter().enumerate().find_map(
				|(i, &argument)| match syntax::supplied_argument(self.tree, argument) {
					Some((name, value)) => {
						(self.text(name) == self.text(parameter)).then_some(value)
					}
					None => (i + usize::from(receiver) == position).then_some(argument),
				},
			);
		let Some(actual @ Type::Object(_)) = source.and_then(|node| self.probe_type(body, node))
		else {
			return function;
		};
		if actual == expected || !self.types.accepts(expected, actual) {
			return function;
		}
		let start = self.diagnostics.len();
		let root = template
			.owner
			.map_or(template.name, |owner| self.type_root(owner));
		let instance = self.nested(span, 1, |checker| {
			checker.in_declaration(root, |checker| {
				if let Some(owner) = template.owner {
					checker.activate_type(owner);
				}
				let bound = Argument::Type(actual);
				checker.generics.active.0.push((parameter, bound.clone()));
				Some(checker.specialize(template, vec![bound]))
			})
		});
		for error in &mut self.diagnostics[start..] {
			if error.code == Some(codes::TYPE_MISMATCH) {
				error.code = Some(codes::NARROWER_WRITE);
				error.related.push((
					error.span,
					"The returned value must retain all fields of the supplied argument".into(),
				));
				error.span = span;
			}
		}
		match instance {
			Some(Instance::Function(index)) => FunctionId(index as u32),
			_ => function,
		}
	}
}
