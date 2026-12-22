//! Methods are functions declared inside a type. The declaration supplies
//! their scope and the first parameter of an instance method.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{FunctionId, Type};
use crate::codes;
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::Value;

impl<'tree> Checker<'tree> {
	/// Reserve the same kind of function number as for a top-level declaration.
	pub fn declare_methods(&mut self, owner: usize, value: usize) {
		let View::Object(members) = syntax::view(self.tree, value) else {
			return;
		};
		for &member in members {
			if let View::Function { name, is_predicate } = syntax::view(self.tree, member) {
				self.declare_function(name, is_predicate, member, Some(owner));
			}
		}
	}

	pub fn owned_function(&self, owner: usize, name: &str) -> Option<FunctionId> {
		self.functions
			.iter()
			.position(|entry| entry.owner == Some(owner) && entry.name == name)
			.map(|position| FunctionId(position as u32))
	}

	pub fn method_id(&self, ty: Type, name: &str) -> Option<FunctionId> {
		let Type::Object(object) = ty else {
			return None;
		};
		self.owned_function(self.types.object_owner(object)?, name)
	}

	pub(super) fn in_function<T>(
		&mut self,
		function: usize,
		check: impl FnOnce(&mut Self) -> T,
	) -> T {
		let entry = &self.functions[function];
		let owner = entry.owner;
		let name = owner.map_or(entry.declaration, |owner| self.declared_types[owner].name);
		self.in_declaration(name, |checker| {
			checker.method_owner = owner;
			check(checker)
		})
	}

	pub fn user_call(
		&mut self,
		body: &mut Body<'tree>,
		function: FunctionId,
		receiver: Option<Value>,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let callee = self.record_call(function, span)?;
		let entry = &self.functions[function.0 as usize];
		if receiver.is_some()
			&& entry.signature.is_some()
			&& !entry.parameters().first().is_some_and(|p| p.name == "self")
		{
			let name = entry.name;
			self.error(
				codes::UNKNOWN_MEMBER,
				format!("Call `{name}` through its type. It takes no `self`"),
				span,
			);
			return None;
		}
		self.direct_call(body, Some(callee), receiver, arguments, span)
	}
}
