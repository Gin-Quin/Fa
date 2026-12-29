//! Type<value> inspects an expression without scheduling its evaluation.
//! Its local inputs have their declared type, even inside a narrowed branch.

use fa_parser::{Name, SourceSpan};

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
		self.read_reflected(body, index);
		self.reflecting(Some(body), &[index], |checker| {
			checker.written_type(index, is_result)
		})
	}

	/// Notes the use of the locals that `Type<value>` inspects, and gives their types.
	pub(crate) fn read_reflected(&self, body: &mut Body<'tree>, index: usize) -> Vec<u64> {
		let mut types = Vec::new();
		for name in self.inspected(index) {
			if let Some(local) = body.lookup(name) {
				body.mark_read(local);
				let ty = body.local(local).and_then(|state| state.value_type);
				types.extend(ty.map(|ty| self.types.identity(ty)));
			}
		}
		types
	}

	/// The names in each `Type<value>` of this code.
	pub(crate) fn inspected(&self, index: usize) -> Vec<&'tree str> {
		let operands = syntax::type_operands(self.tree, index).into_iter();
		let names = operands.flat_map(|operand| syntax::identifiers(self.tree, operand));
		names.map(|name| self.text(name)).collect()
	}

	/// The names of this code that the body around it declares. They hide neither a type nor the
	/// value of the module that they are.
	pub(crate) fn locals_around(
		&self,
		body: &Body<'tree>,
		index: usize,
	) -> Vec<(&'tree str, Option<Type>)> {
		let names = syntax::identifiers(self.tree, index).into_iter();
		let found = names.filter_map(|name| {
			let text = self.text(name);
			let local = body.local(body.lookup(text)?)?;
			let hides = |declared: Name| {
				declared.span() != local.name_span && self.type_named(declared).is_none()
			};
			(self.modules.lookup(text).is_none_or(hides)).then_some((text, local.value_type))
		});
		found.collect()
	}

	/// Reads types or constants. The locals of the body around it have a type there, and no
	/// value.
	pub(crate) fn reflecting<T>(
		&mut self,
		body: Option<&Body<'tree>>,
		code: &[usize],
		work: impl FnOnce(&mut Self) -> T,
	) -> T {
		let saved = self.modules.current;
		if let (Some(body), Some(&first)) = (body, code.first()) {
			self.see_around(body, code, self.span(first));
		}
		let result = work(self);
		self.modules.current = saved;
		result
	}

	/// Enters a scope where the names of this code are locals of the body around it.
	pub(crate) fn see_around(&mut self, body: &Body<'tree>, code: &[usize], bounds: SourceSpan) {
		let locals = code.iter().map(|&index| self.locals_around(body, index));
		let locals: Vec<_> = locals.flatten().collect();
		if !locals.is_empty() {
			let bindings = self.generics.active.clone();
			self.modules.see(bounds, bindings, locals.into_iter());
		}
	}

	fn value_type_of(&mut self, index: usize) -> Option<Type> {
		let mut scope = Body::new(ReturnRule::NotWritten);
		for name in syntax::identifiers(self.tree, index) {
			let text = self.text(name);
			if scope.lookup(text).is_none()
				&& let Some(ty) = self.modules.local_type(text)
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
