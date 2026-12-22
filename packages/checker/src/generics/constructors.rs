//! An omitted argument list on a union constructor can be learned from its
//! context and payload. The resulting member is an ordinary nominal tag.

use crate::check::Checker;
use crate::checked::{TaggedId, Type};
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::Wants;

use super::{Definition, Instance, Template, Usage};

pub enum MemberInput<'a> {
	Bare,
	Arguments(&'a [usize]),
	Fields(&'a [usize]),
}

impl<'tree> Checker<'tree> {
	/// The outer option propagates an error while the inner one distinguishes
	/// ordinary member access from a generic constructor.
	pub fn inferred_member(
		&mut self,
		body: &Body<'tree>,
		index: usize,
		input: MemberInput,
		wants: Wants,
	) -> Option<Option<TaggedId>> {
		if self.generics.templates.is_empty() {
			return Some(None);
		}
		let View::Access(operands) = syntax::view(self.tree, index) else {
			return Some(None);
		};
		let (&last, prefix) = operands.split_last()?;
		let Some(name) = syntax::identifier(self.tree, last) else {
			return Some(None);
		};
		let Some((template, arguments)) = self.union_prefix(body, prefix) else {
			return Some(None);
		};
		let Definition::Type { value } = template.definition else {
			return Some(None);
		};
		let View::NamedUnion {
			members,
			are_errors,
		} = syntax::view(self.tree, value)
		else {
			return Some(None);
		};
		let Some(payload) = members.iter().find_map(|&node| {
			let syntax::Member::Field {
				name: field, value, ..
			} = syntax::member(self.tree, node)
			else {
				return None;
			};
			(self.text(field) == self.text(name)).then_some(value.filter(|&value| value != node))
		}) else {
			return Some(None);
		};
		let expected = match wants.value() {
			Wants::Type(ty) => Some(ty),
			_ if are_errors => body.declared_errors,
			_ => None,
		};
		let span = self.span(index);
		// An expected Error can contain every specialization, including the
		// one this payload will introduce. Infer from the payload in that case.
		let expected = expected.filter(|&ty| !are_errors || !self.includes_error_family(ty));
		let usage = Usage::Member(body, payload, input, expected);
		let Instance::Type(owner) = self.application(template, arguments, span, usage)? else {
			return None;
		};
		let ty = self.resolved(owner, span)?;
		self.union_member(ty, last, span).map(Some)
	}

	fn union_prefix(
		&mut self,
		body: &Body,
		operands: &[usize],
	) -> Option<(Template<'tree>, &'tree [usize])> {
		if let &[first] = operands {
			let (template, explicit) = self.generic_at(Some(body), first)?;
			return Some((template, explicit.unwrap_or_default()));
		}
		let template = match self.referenced_path(Some(body), operands)? {
			Some(name) => self.template_named(name)?,
			None => self.member_on_path(Some(body), operands)?,
		};
		Some((template, &[]))
	}

	/// A context can contain several members of one instance. If it contains
	/// two instances of the same declaration it cannot determine the arguments.
	pub(super) fn expected_instance(&self, template: Template, ty: Type) -> Option<usize> {
		let mut found = None;
		for &item in self.types.members(&ty) {
			let Type::Tagged(_) = item else { continue };
			let Some(owner) = self.method_owner_for(item) else {
				continue;
			};
			let declaration = &self.declared_types[owner];
			if declaration.name == template.name && declaration.parent == template.owner {
				if found.is_some_and(|other| other != owner) {
					return None;
				}
				found = Some(owner);
			}
		}
		found
	}
}
