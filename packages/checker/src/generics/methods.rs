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

	/// Resolve the type qualifier of an associated function or an unbound
	/// method. A receiver value is resolved later by ordinary expression checking.
	pub(super) fn member_template(
		&mut self,
		body: Option<&Body>,
		target: usize,
	) -> Option<Template<'tree>> {
		let View::Access(operands) = syntax::view(self.tree, target) else {
			return None;
		};
		let (&last, prefix) = operands.split_last()?;
		let name = self.text(syntax::identifier(self.tree, last)?);
		let &first = prefix.first()?;
		let owner = if syntax::application(self.tree, first).is_some() {
			let span = self.span(first);
			let ty = self.nested(span, 1, |checker| {
				let (template, arguments) = checker.generic_at(body, first)?;
				if template.is_function() {
					return None;
				}
				checker.applied_type(template, arguments.unwrap_or_default(), span)
			})?;
			self.method_owner_for(ty)?
		} else {
			let text = self.text(syntax::identifier(self.tree, first)?);
			if body.is_some_and(|body| body.lookup(text).is_some()) {
				return None;
			}
			if prefix.len() == 1 {
				self.declared_type(text)?
			} else {
				let Some((Reference::Type(owner), len)) = self.qualified(body, operands)? else {
					return None;
				};
				if len != prefix.len() {
					return None;
				}
				owner
			}
		};
		self.owned_template(owner, name)
	}
}
