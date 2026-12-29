//! The places that the elements of a component name. They last as long as the component.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{Category, LocalId, Type};
use crate::codes;
use crate::intervals::Interval;
use crate::scopes::Body;

impl<'tree> Checker<'tree> {
	/// Refuses to keep a value that can hold the places of a component.
	pub(crate) fn kept_type(&mut self, ty: Type, span: SourceSpan) -> bool {
		if !self.types.holds_lent(ty) || self.displays() {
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
		// The code that names an item runs again when its collection changes.
		if state.kind.is_reactive() && (state.item_of.is_none() || state.in_component) {
			let message = format!(
				"An element can last longer than `{name}`. Declare it at the top of a component or of a file, or read it before the element: `let value = {name}`"
			);
			self.error(codes::OBSERVER_ESCAPE, message, span);
			return None;
		}
		if self.types.ownership(state.value_type?) == Category::Unique {
			let message = format!(
				"The code that this element keeps would copy `{name}`, which can't be copied. Create it inside this code, or declare it at the top of the component"
			);
			self.error(codes::UNIQUE_COPY, message, span);
			return None;
		}
		Some(())
	}

	/// Completes the errors of a property, from `known`, about a value that the code around the
	/// element knows to be there: it can be `none` when the component reads the property.
	pub(super) fn explain_narrowed(&mut self, body: &Body, property: usize, known: usize) {
		let is_there = |&local: &LocalId| {
			let ty = body.local(local).and_then(|state| state.value_type);
			let range = ty.filter(|ty| ty.may_be_none()).and_then(Interval::tracked);
			let side = body.facts.read(local);
			body.is_lasting(local)
				&& (range.zip(side))
					.is_some_and(|(range, side)| side.interval.minimum > range.minimum)
		};
		let mut names = self.names(property).into_iter();
		let narrowed = names.find(|&name| body.lookup(self.text(name)).filter(is_there).is_some());
		let Some(name) = narrowed.map(|name| self.text(name)) else {
			return;
		};
		let advice = format!(
			". A component reads this property later, when `{name}` can have changed: name the value before the element, `let value = {name}`"
		);
		let mut errors = self.diagnostics.iter_mut().skip(known);
		let error = errors.find(|error| error.code == Some(codes::MAY_BE_NONE));
		if let Some(error) = error.filter(|error| !error.message.ends_with(&advice)) {
			error.message.push_str(&advice);
		}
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
	pub(crate) fn lends_function(
		&mut self,
		body: &mut Body,
		local: LocalId,
		expected: Type,
		span: SourceSpan,
	) -> bool {
		let mut members = self.types.members(&expected).iter();
		let Some(&Type::Function(lent)) = members.find(|&&ty| self.types.is_lent(ty)) else {
			return false;
		};
		let writes = body.access.captures.changes(local);
		if self.types.function(lent).result.has_values() {
			let known = body
				.local(local)
				.and_then(|state| state.local_function.as_ref());
			if let Some(code) = known.and_then(|function| function.code) {
				self.only_computes(code, span);
			}
			if !writes.is_empty() {
				self.impure_property(span);
			}
		}
		if !body.is_lasting(local) {
			return false;
		}
		for write in writes {
			let (root, paths) = write.places(body, &self.types);
			for path in paths {
				body.share_write(&self.types, root, &path);
			}
		}
		true
	}
}
