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
		let members = match syntax::view(self.tree, value) {
			View::Object(members)
			| View::Enumeration(members)
			| View::NamedUnion { members, .. } => members,
			_ => return,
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
		let owner_type = match ty {
			Type::Object(object) => {
				return self.owned_function(self.types.object_owner(object)?, name);
			}
			Type::Enumeration(id) => Type::Enumeration(self.types.whole_enumeration(id)),
			Type::Union(_) | Type::Tagged(_) => {
				let members = self.types.members(&ty);
				let Type::Tagged(first) = *members.first()? else {
					return None;
				};
				let owner = self.types.tagged(first).union;
				if !members.iter().all(
					|member| matches!(member, Type::Tagged(id) if self.types.tagged(*id).union == owner),
				) {
					return None;
				}
				owner
			}
			_ => return None,
		};
		self.functions
			.iter()
			.position(|entry| {
				entry.name == name
					&& entry
						.owner
						.is_some_and(|owner| self.declared_types[owner].resolved_as(owner_type))
			})
			.map(|position| FunctionId(position as u32))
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
		let entry = &self.functions[function.0 as usize];
		self.require_access(entry.owner, entry.name, span)?;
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
