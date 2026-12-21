//! Facts about field paths of locals. The checker names each observed path once.
//! Reads and writes still use the original place in the checked program.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{LocalId, PathStep, Type};
use crate::facts::{Facts, Side};
use crate::intervals::Interval;
use crate::iteration::{overlaps, place};
use crate::scopes::Body;
use crate::values::Value;

pub enum FieldChange<'a> {
	/// The right side can be missing after a diagnostic. In that case the
	/// next pass of a loop cannot rely on anything about the old value.
	Store(Option<&'a Value>),
	Contents,
}

#[derive(Clone)]
pub struct Observation {
	root: LocalId,
	fields: Vec<String>,
	declared: Type,
	slot: LocalId,
	initial: Side,
}

impl Observation {
	/// The right operand of a short circuit may be the first read of this path.
	/// A path skipped on the other branch has its full range there.
	pub fn include(&self, read: &Facts, skipped: &mut Facts) {
		if read
			.read(self.slot)
			.is_some_and(|side| side.origin == self.initial.origin)
		{
			skipped.include_field(
				self.slot,
				self.initial,
				matches!(self.declared, Type::Union(_)),
			);
		}
	}
}

impl Body<'_> {
	/// The length of a narrowed collection has its own identity. Keeping the
	/// alternative selected does not keep its old length after a mutation.
	pub fn payload_length(
		&mut self,
		slot: LocalId,
		collection: Type,
		span: SourceSpan,
	) -> Option<Side> {
		let (root, fields) = self
			.observations
			.iter()
			.find(|known| known.slot == slot)
			.map_or((slot, Vec::new()), |known| {
				(known.root, known.fields.clone())
			});
		let length = self.observe(root, fields, collection, span)?;
		self.facts.read(length)
	}

	/// Allocate the fact slot lazily. Neither a declaration nor a copy is
	/// emitted for it. A join can forget a slot observed on only one arm.
	fn observe(
		&mut self,
		root: LocalId,
		fields: Vec<String>,
		declared: Type,
		span: SourceSpan,
	) -> Option<LocalId> {
		let range = Interval::of_type(declared)?;
		let existing = self.observations.iter().position(|known| {
			known.root == root && known.fields == fields && known.declared == declared
		});
		let slot = match existing {
			Some(index) => self.observations[index].slot,
			None => self.temporary(span, declared)?,
		};
		if self.facts.read(slot).is_none() {
			let initial = self.facts.new_value(range);
			self.facts
				.declare(slot, range, initial, matches!(declared, Type::Union(_)));
			match existing {
				Some(index) => self.observations[index].initial = initial,
				None => self.observations.push(Observation {
					root,
					fields,
					declared,
					slot,
					initial,
				}),
			}
		}
		Some(slot)
	}
}

impl<'tree> Checker<'tree> {
	/// Use names across alternative records whose fields have different positions.
	/// A tagged member's data projection has no source field of its own.
	fn field_names(&self, path: &[PathStep]) -> Option<Vec<String>> {
		let mut names = Vec::new();
		for step in path {
			match step {
				PathStep::Field(Type::Object(id), field) => {
					names.push(self.types.fields(*id)[*field].name.clone())
				}
				PathStep::Field(Type::Tagged(_), 0) => {}
				PathStep::Shared(field) => names.push(field.name.clone()),
				_ => return None,
			}
		}
		Some(names)
	}

	/// A narrowed read does not change the type of the destination of a store.
	pub fn field_type(&self, path: &[PathStep]) -> Option<Type> {
		match path.last()? {
			PathStep::Field(Type::Object(id), field) => {
				Some(self.types.fields(*id)[*field].value_type)
			}
			PathStep::Shared(field) if field.has_one_type(&self.types) => {
				let first = field.choices[0];
				Some(self.types.fields(first.object)[first.field].value_type)
			}
			_ => None,
		}
	}

	pub fn observed_field(&mut self, body: &mut Body<'tree>, field: Value) -> Option<Value> {
		let mut path = Vec::new();
		if field.discriminant.is_none()
			&& let Some(root) = place(&field.expression, Some(&mut path))
			&& let Some(fields) = self.field_names(&path)
			&& let Some(slot) = body.observe(root, fields, field.value_type(), field.span())
		{
			return self.read_facts(body, slot, field);
		}
		Some(field)
	}

	/// A direct collection uses its own fact slot. A field or a narrowed
	/// alternative uses the same slot that received its length at the read.
	pub fn length_slot(
		&self,
		body: &mut Body,
		local: LocalId,
		path: &[PathStep],
		collection: Type,
		span: SourceSpan,
	) -> Option<LocalId> {
		if path.is_empty() && body.local(local)?.value_type == Some(collection) {
			return Some(local);
		}
		body.observe(local, self.field_names(path)?, collection, span)
	}

	/// A replacement invalidates descendants. A method only changes the
	/// collection's contents, so an optional still holds the same alternative.
	pub fn change_fields(
		&self,
		body: &mut Body,
		local: LocalId,
		path: &[PathStep],
		change: FieldChange<'_>,
		span: SourceSpan,
	) {
		let names = self.field_names(path);
		let stored = if let FieldChange::Store(Some(value)) = change
			&& let Some(fields) = &names
			&& let Some(declared) = self.field_type(path)
			&& let Some(slot) = body.observe(local, fields.clone(), declared, span)
		{
			let side = value.saved(self, &mut body.facts, declared);
			body.facts.assign(slot, side);
			Some(slot)
		} else {
			None
		};
		let (root, changed) = body.expand_path(local, path);
		for field in &body.observations {
			if Some(field.slot) == stored {
				continue;
			}
			let alias;
			let prefix = if field.root == local {
				&names
			} else {
				// An indexed write can replace the item of a surrounding loop.
				// It cannot prove which iteration is affected.
				let (owner, item) = body.expand_path(field.root, &[]);
				if owner != root || changed.len() < item.len() || !overlaps(&changed, &item) {
					continue;
				}
				alias = self.field_names(&changed[item.len()..]);
				&alias
			};
			if let Some(prefix) = prefix
				&& field.fields.starts_with(prefix)
				&& (matches!(change, FieldChange::Store(_))
					|| matches!(field.declared, Type::Array(_) | Type::String))
				&& let Some(range) = Interval::of_type(field.declared)
			{
				body.facts.assign(field.slot, Side::within(range));
			}
		}
	}
}
