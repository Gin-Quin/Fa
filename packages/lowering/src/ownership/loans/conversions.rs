//! The objects that a call converts. One given to a union, or to another union, is built again in
//! a temporary: the callee receives this copy, and never the place that the source names.

use std::collections::BTreeSet;

use fa_ir::{Function, Kind, LocalId, Operand, Place, Statement, Type, Value};
use rustc_hash::FxHashMap as HashMap;

use super::super::flow::Flow;

#[derive(Default)]
pub(super) struct Conversions<'ir> {
	/// The places whose value each temporary holds, none for a value of its own.
	places: HashMap<LocalId, Vec<&'ir Place>>,
	converted: BTreeSet<LocalId>,
}

impl<'ir> Conversions<'ir> {
	pub fn new(function: &'ir Function, flow: &Flow<'ir>) -> Self {
		let mut found = Self::default();
		for step in &flow.steps {
			let (local, value) = match step {
				Statement::Declare {
					local,
					value: Some(value),
				} => (*local, value),
				Statement::Assign { place, value } if place.path.is_empty() => (place.local, value),
				_ => continue,
			};
			let is_temporary = function.local(local).name.starts_with('%');
			if is_temporary && !matches!(value, Value::Module(_)) {
				found.hold(function, local, value);
			}
		}
		found
	}

	fn hold(&mut self, function: &'ir Function, local: LocalId, value: &'ir Value) {
		let (is_whole, converts) = match value {
			Value::Use(_) => (true, false),
			Value::Tag(tag, _) if chooses_object(&function.local(local).value_type, tag) => {
				(true, true)
			}
			_ => (false, false),
		};
		self.places.entry(local).or_default();
		for input in value.inputs() {
			let Operand::Place(place) = input else {
				continue;
			};
			if place.value_type(function).is_none_or(Type::is_scalar) {
				continue;
			}
			let is_converted = self.converted.contains(&place.local);
			let places = match self.places.get(&place.local) {
				Some(places) if is_whole || is_converted => places.clone(),
				None if is_whole => vec![place],
				_ => continue,
			};
			if converts || is_converted {
				self.converted.insert(local);
			}
			self.places.entry(local).or_default().extend(places);
		}
	}

	/// The places that this one is a conversion of.
	pub fn of(&self, place: &Place) -> Option<&[&'ir Place]> {
		let is_converted = self.converted.contains(&place.local);
		is_converted.then(|| &self.places[&place.local][..])
	}
}

/// Whether the tag is that of an object of a union, which the source does not write.
fn chooses_object(ty: &Type, tag: &str) -> bool {
	matches!(ty.alternative(Kind::Tagged(tag)), Some(Type::Tagged(member)) if member.is_transparent())
}
