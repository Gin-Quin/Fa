//! A generic member belongs to a concrete instance of its enclosing type.
//! Inference supplies only the member's own parameters.

use crate::check::Checker;
use crate::checked::Type;
use crate::modules::Reference;
use crate::scopes::Body;
use crate::syntax::{self, View};

use super::Template;

impl<'tree> Checker<'tree> {
	pub fn owned_template(&self, owner: usize, name: &str) -> Option<Template<'tree>> {
		self.generics
			.templates
			.values()
			.copied()
			.find(|template| template.owner == Some(owner) && self.text(template.name) == name)
	}

	pub fn generic_method(&self, ty: Type, name: &str) -> Option<Template<'tree>> {
		let owner = self.method_owner_for(ty)?;
		self.owned_template(owner, name)
			.filter(|template| template.is_function())
	}

	/// A nested type can also be named inside the owner of its declaration.
	pub(super) fn lexical_template(&self, name: &str) -> Option<Template<'tree>> {
		let mut scope = self.method_owner.or(self.type_scope);
		while let Some(owner) = scope {
			if let Some(template) = self.owned_template(owner, name) {
				return (!template.is_function()).then_some(template);
			}
			if self.nested_type(owner, name).is_some() {
				break;
			}
			scope = self.declared_types[owner].parent;
		}
		None
	}

	/// A qualifier such as Outer<Integer> can itself start with an applied
	/// type. Each step resolves a smaller expression within the depth limit.
	pub fn applied_owner(&mut self, body: Option<&Body>, index: usize) -> Option<usize> {
		syntax::application(self.tree, index)?;
		let span = self.span(index);
		self.nested(span, 1, |checker| {
			let (template, arguments) = checker.generic_at(body, index)?;
			if template.is_function() {
				return None;
			}
			let ty = checker.applied_type(template, arguments.unwrap_or_default(), span)?;
			checker.method_owner_for(ty)
		})
	}

	/// Resolve the type qualifier of a generic declaration. A receiver value
	/// is resolved later by ordinary expression checking.
	pub(super) fn member_template(
		&mut self,
		body: Option<&Body>,
		target: usize,
	) -> Option<Template<'tree>> {
		let View::Access(operands) = syntax::view(self.tree, target) else {
			return None;
		};
		self.member_on_path(body, operands)
	}

	/// A nested union constructor can omit its generic arguments. Its
	/// qualifier then occupies the prefix of a longer member path.
	pub(super) fn member_on_path(
		&mut self,
		body: Option<&Body>,
		operands: &[usize],
	) -> Option<Template<'tree>> {
		let (&last, prefix) = operands.split_last()?;
		let name = self.text(syntax::identifier(self.tree, last)?);
		let owner = match *prefix {
			[first] if syntax::application(self.tree, first).is_some() => {
				self.applied_owner(body, first)?
			}
			[first] => {
				let text = self.text(syntax::identifier(self.tree, first)?);
				if body.is_some_and(|body| body.lookup(text).is_some()) {
					return None;
				}
				if text == "Self"
					&& let Some(nested) = self.lexical_template(name)
				{
					return Some(nested);
				}
				self.declared_type(text)?
			}
			_ => {
				let Some((Reference::Type(owner), len)) = self.qualified(body, operands)? else {
					return None;
				};
				if len != prefix.len() {
					return None;
				}
				owner
			}
		};
		let owner = self.method_declaration(owner, self.span(last))?;
		self.owned_template(owner, name)
	}
}
