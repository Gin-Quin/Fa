//! The places that the elements of a component name. They last as long as the component.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{Category, LocalId, Type};
use crate::codes;
use crate::scopes::Body;

impl<'tree> Checker<'tree> {
	/// Refuses to keep a value that can hold the places of a component.
	pub(crate) fn kept_type(&mut self, ty: Type, span: SourceSpan) -> bool {
		if !self.types.holds_lent(ty) {
			return true;
		}
		let message = format!(
			"{} can use the values of a component, so nothing can keep it longer: declare it with `let`, inside a function or a component",
			self.describe(ty)
		);
		self.error(codes::LENT_VALUE_KEPT, message, span);
		false
	}

	/// An element copies this value, which its code declares outside the top of a component.
	pub(crate) fn copied_by_element(
		&mut self,
		outer: &Body,
		source: LocalId,
		span: SourceSpan,
	) -> Option<()> {
		let state = outer.local(source)?;
		let name = self.written_name(state);
		if state.local_function.is_some() && !outer.access.captures.changes(source).is_empty() {
			let message = format!(
				"An element can last longer than the function `{name}`, which changes a value around it. Declare it at the top of the component, or write it in the element: `() => …`"
			);
			self.error(codes::OBSERVER_ESCAPE, message, span);
			return None;
		}
		if state.kind.is_reactive() {
			let message = format!(
				"An element can last longer than `{name}`. Declare it at the top of a component or of a file, or read it before the element: `let value = {name}`"
			);
			self.error(codes::OBSERVER_ESCAPE, message, span);
			return None;
		}
		if self.types.ownership(state.value_type?) == Category::Unique {
			let message = format!("An element would copy `{name}`, which can't be copied");
			self.error(codes::UNIQUE_COPY, message, span);
			return None;
		}
		Some(())
	}

	/// The function that a component receives reads and changes the places around it, wherever it
	/// is called.
	pub(crate) fn lend_places(&self, body: &mut Body, outer: &mut Body) {
		for state in &mut body.locals {
			state.is_followed |= state.capture_from.is_some() && !state.is_snapshot;
		}
		outer.give_places(&self.types, body);
	}

	/// Names a function that a component receives, without storing it apart from its places.
	pub(crate) fn lends_function(&self, body: &mut Body, local: LocalId, expected: Type) -> bool {
		if !body.is_lasting(local)
			|| !(self.types.members(&expected).iter()).any(|&ty| self.types.is_lent(ty))
		{
			return false;
		}
		for write in body.access.captures.changes(local) {
			let (root, paths) = write.places(body, &self.types);
			for path in paths {
				body.share_write(&self.types, root, &path);
			}
		}
		true
	}
}
