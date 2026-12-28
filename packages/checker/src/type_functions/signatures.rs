//! Type<value> inspects an expression without scheduling its evaluation.
//! Its local inputs have their declared type, even inside a narrowed branch.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{Field, FieldMode, Type};
use crate::codes;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax;
use crate::values::Wants;

impl<'tree> Checker<'tree> {
	/// Expose only the names used at the written Type<value> sites. Resolving
	/// other declarations on demand cannot pick up locals of the caller.
	pub(crate) fn written_in(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		is_result: bool,
	) -> Option<Type> {
		let start = self.reflected_locals.len();
		for operand in syntax::type_operands(self.tree, index) {
			for name in syntax::identifiers(self.tree, operand) {
				if let Some(local) = body.lookup(self.text(name))
					&& let Some(ty) = body.local(local).and_then(|state| state.value_type)
				{
					self.reflected_locals.push((name, ty));
					body.mark_read(local);
				}
			}
		}
		let result = self.written_type(index, is_result);
		self.reflected_locals.truncate(start);
		result
	}

	fn value_type_of(&mut self, index: usize) -> Option<Type> {
		let mut scope = Body::new(ReturnRule::NotWritten);
		for name in syntax::identifiers(self.tree, index) {
			let text = self.text(name);
			if scope.lookup(text).is_none()
				&& let Some(&(_, ty)) = self
					.reflected_locals
					.iter()
					.rev()
					.find(|(site, _)| *site == name)
			{
				scope
					.declare(text, name.span(), LocalKind::Parameter, Some(ty))
					.ok()?;
			}
		}
		// The value never runs. Each rehearsal of a loop asks for it again.
		let caller = self.caller.take();
		let value = self.value(&mut scope, index, Wants::Value);
		self.caller = caller;
		let value = value?;
		self.inferred_type(value.value_type(), value.span())
	}

	pub(crate) fn signature_type(
		&mut self,
		name: &str,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Type> {
		let [argument] = arguments else {
			self.error(
				codes::UNKNOWN_TYPE,
				format!("{name} expects one argument"),
				span,
			);
			return None;
		};
		if name == "Type" {
			return self.value_type_of(*argument);
		}
		let subject = self.written_type(*argument, false)?;
		let Type::Function(id) = subject else {
			self.error(
				codes::TYPE_FUNCTION_SUBJECT,
				format!(
					"{name} expects a function type, found {}",
					self.describe(subject)
				),
				span,
			);
			return None;
		};
		let signature = self.types.function(id);
		if name == "Return" {
			return Some(signature.result);
		}
		let mut fields = Vec::new();
		for (position, &value_type) in signature.parameters.iter().enumerate() {
			let name = signature.names.get(position).copied().unwrap_or_default();
			if name.is_empty() {
				self.error(
					codes::UNNAMED_PARAMETER,
					format!(
						"Parameters requires named parameters. Give parameter {} a name",
						position + 1
					),
					span,
				);
				return None;
			}
			fields.push(Field {
				required_method: false,
				name: self.text(name).to_string(),
				value_type,
				mode: FieldMode::Plain,
				default: None,
			});
		}
		Some(Type::Object(self.types.add_object(fields)))
	}
}
