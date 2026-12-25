//! Compatibility of written resource owners in structural projections.
//! The checker uses it for writes through a view. Ownership analysis also
//! needs to know which parts of an owned source still require destruction.

use std::collections::HashSet;

use super::{Category, Field, Type, Types};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cleanup {
	/// The destination retains every resource under its original owner.
	Same,
	/// Some part of the source must be destroyed at the transfer.
	Partial,
	/// A resource would acquire a different destructor, or the projection
	/// would move data out from under its own destructor.
	Incompatible,
}

impl Types {
	pub fn cleanup_projection(&self, source: Type, target: Type) -> Cleanup {
		let mut pending = vec![(source, target)];
		let mut seen = HashSet::new();
		let mut result = Cleanup::Same;
		while let Some((source, target)) = pending.pop() {
			if source == target || !seen.insert((source, target)) {
				continue;
			}
			if self.ownership(source) != Category::Unique
				&& self.ownership(target) != Category::Unique
			{
				continue;
			}
			if matches!(source, Type::Union(_)) || matches!(target, Type::Union(_)) {
				for &member in self.members(&source) {
					if let Some(visible) = self.alternative_for(target, member) {
						pending.push((member, visible));
					}
				}
				continue;
			}
			if self.ownership(target) == Category::Ordinary {
				// Plain fields can be read without taking their owner.
				result = Cleanup::Partial;
				continue;
			}
			if self.destructor(source) != self.destructor(target) {
				return Cleanup::Incompatible;
			}
			match (source, target) {
				(Type::Object(from), Type::Object(to)) => {
					for field in self.fields(from) {
						if let Some((_, visible)) = Field::find(self.fields(to), &field.name) {
							pending.push((field.value_type, visible.value_type));
						} else if self.ownership(field.value_type) == Category::Unique {
							result = Cleanup::Partial;
						}
					}
				}
				(Type::Tagged(from), Type::Tagged(to)) => {
					pending.extend(self.tagged(from).data().zip(self.tagged(to).data()));
				}
				_ => pending.extend(
					self.collection_item(source)
						.zip(self.collection_item(target)),
				),
			}
		}
		result
	}
}
