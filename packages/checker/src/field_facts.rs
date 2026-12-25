//! Facts about field paths of locals. The checker names each observed path once.
//! Reads and writes still use the original place in the checked program.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{Expression, ExpressionKind, LocalId, ObjectPart, PathStep, Type};
use crate::facts::{Facts, Side};
use crate::intervals::Interval;
use crate::iteration::{overlaps, place, unclear};
use crate::scopes::{Body, LocalKind};
use crate::values::Value;

#[derive(Clone, Copy)]
pub enum FieldChange<'a> {
	/// The right side can be missing after a diagnostic. In that case the
	/// next pass of a loop cannot rely on anything about the old value.
	Store(Option<&'a Value>),
	/// A write through a narrowed place. The union there keeps its alternative.
	Payload,
	Contents,
}

#[derive(Clone)]
pub struct Observation {
	pub(crate) root: LocalId,
	pub(crate) fields: Vec<String>,
	pub(crate) declared: Type,
	pub(crate) slot: LocalId,
	pub(crate) initial: Side,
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
	/// The value or length of a narrowed alternative has its own identity.
	/// A mutation can change it without changing the selected alternative.
	pub fn payload_facts(
		&mut self,
		slot: LocalId,
		alternative: Type,
		span: SourceSpan,
	) -> Option<Side> {
		let (root, fields) = self
			.observations
			.iter()
			.find(|known| known.slot == slot)
			.map_or((slot, Vec::new()), |known| {
				(known.root, known.fields.clone())
			});
		let value = self.observe(root, fields, alternative, span)?;
		self.facts.read(value)
	}

	/// Whether no code can change this local while it is in scope.
	fn is_fixed(&self, local: LocalId) -> bool {
		self.access.is_read_only(local)
			|| self
				.local(local)
				.is_some_and(|state| matches!(state.kind, LocalKind::Parameter | LocalKind::Let))
	}

	/// Allocate the fact slot lazily. Neither a declaration nor a copy is
	/// emitted for it. A join can forget a slot observed on only one arm.
	pub(crate) fn observe(
		&mut self,
		root: LocalId,
		fields: Vec<String>,
		declared: Type,
		span: SourceSpan,
	) -> Option<LocalId> {
		let range = Interval::tracked(declared)?;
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
	/// A projected argument still describes the fields of the original place.
	/// The caller snapshots the fields it needs before checking the next argument.
	pub(crate) fn field_source(&self, value: &Value) -> Option<(LocalId, Vec<String>)> {
		if let Some(source) = value.projected_from.as_deref() {
			return Some(source.clone());
		}
		let mut path = Vec::new();
		let root = place(&value.expression, Some(&mut path))?;
		Some((root, self.field_names(&path)?))
	}

	/// All names of the same stable field path use the owner's fact slot.
	/// A dynamic index can distinguish two aliases, so keep its own slot.
	pub(crate) fn observation_path(
		&self,
		body: &Body,
		local: LocalId,
		fields: Vec<String>,
	) -> (LocalId, Vec<String>) {
		let (root, paths) = body.expand_paths(&self.types, local, &[]);
		let [path] = paths.as_slice() else {
			// A choice of fields is stable under its own name only.
			return (local, fields);
		};
		if path.is_empty() {
			return (root, fields);
		}
		if let Some(mut prefix) = self.field_names(path) {
			prefix.extend(fields);
			(root, prefix)
		} else {
			(local, fields)
		}
	}

	/// Nothing changes an immutable place between the creation of a closure and any of its calls,
	/// so the closure starts with what is known of the place that it captures. The pairs are the
	/// captures with their places outside.
	pub(crate) fn inherit_facts(
		&self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		captures: &[(LocalId, LocalId)],
	) {
		let mut inherited = None;
		for &(local, source) in captures {
			let (owner, _) = outer.expand_paths(&self.types, source, &[]);
			if !outer.is_fixed(owner) || outer.facts.references.movable(source) {
				continue;
			}
			let base = *inherited.get_or_insert_with(|| body.facts.inherit(&outer.facts));
			if let Some(side) = outer.facts.read(source) {
				body.facts.assign(local, side.renumbered(base));
			}
			let span = body.locals[local.0 as usize].name_span;
			let (root, prefix) = self.observation_path(outer, source, Vec::new());
			for known in outer.observations.iter().filter(|known| known.root == root) {
				if let Some(fields) = known.fields.strip_prefix(prefix.as_slice())
					&& let Some(side) = outer.facts.read(known.slot)
					&& let Some(slot) = body.observe(local, fields.to_vec(), known.declared, span)
				{
					body.facts.assign(slot, side.renumbered(base));
				}
			}
		}
	}

	/// Initial fields of a mutable record must take part in joins and writes.
	pub(crate) fn store_fields(
		&self,
		body: &mut Body,
		root: LocalId,
		names: &mut Vec<String>,
		value: &Expression,
	) {
		let (Type::Object(id), ExpressionKind::Object(parts)) = (value.value_type, &value.kind)
		else {
			return;
		};
		if parts
			.iter()
			.any(|part| matches!(part, ObjectPart::Spread { .. }))
		{
			return;
		}
		for part in parts {
			let ObjectPart::Value(i, expr) = part else {
				continue;
			};
			let field = &self.types.fields(id)[*i];
			names.push(field.name.clone());
			self.store_fields(body, root, names, expr);
			if !matches!(field.value_type, Type::Union(_))
				&& let Some(range) = literal_range(expr)
				&& let Some(slot) = body.observe(root, names.clone(), field.value_type, expr.span)
			{
				body.facts.assign(slot, Side::within(range));
			}
			names.pop();
		}
	}

	/// Use names across alternative records whose fields have different positions.
	/// A tagged member's data projection has no source field of its own.
	pub(crate) fn field_names(&self, path: &[PathStep]) -> Option<Vec<String>> {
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

	/// The declared type of a place, whatever the tests before it.
	pub(crate) fn place_type(
		&self,
		body: &Body,
		local: LocalId,
		path: &[PathStep],
	) -> Option<Type> {
		match path.last() {
			None => body.local(local)?.value_type,
			Some(PathStep::Index(ty, _)) => self.types.collection_item(*ty),
			Some(PathStep::View(ty, _)) => Some(*ty),
			Some(_) => self.field_type(path),
		}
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
			&& let (root, fields) = self.observation_path(body, root, fields)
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
		let (local, fields) = self.observation_path(body, local, self.field_names(path)?);
		if fields.is_empty() && body.local(local)?.value_type == Some(collection) {
			return Some(local);
		}
		body.observe(local, fields, collection, span)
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
		let (root, paths) = body.expand_paths(&self.types, local, path);
		// After `reuse` on a branch the write can affect any one of
		// the possible destinations. None is known to hold the new value.
		let change = if paths.len() > 1 && matches!(change, FieldChange::Store(_)) {
			FieldChange::Store(None)
		} else {
			change
		};
		for changed in &paths {
			let (local, path) = if self.field_names(changed).is_some() {
				(root, changed.as_ref())
			} else {
				(local, path)
			};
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
			for field in &body.observations {
				if Some(field.slot) == stored {
					continue;
				}
				let keeps = matches!(change, FieldChange::Payload)
					&& matches!(field.declared, Type::Union(_));
				let below = |prefix: &[String]| {
					field.fields.starts_with(prefix)
						&& !(keeps && field.fields.len() == prefix.len())
				};
				let affected = if field.root == local {
					names.as_deref().is_some_and(below)
				} else {
					// An indexed write can replace a loop item or a possible
					// target of a reference selected in a branch.
					let (owner, items) = body.expand_paths(&self.types, field.root, &[]);
					owner == root
						&& items.iter().any(|item| {
							let tail = changed.get(item.len()..).unwrap_or_default();
							overlaps(changed, item)
								&& (unclear(changed, item).is_some()
									|| tail.contains(&PathStep::Within)
									|| self.field_names(tail).is_some_and(|prefix| below(&prefix)))
						})
				};
				if affected
					&& (matches!(change, FieldChange::Store(_) | FieldChange::Payload)
						|| matches!(
							field.declared,
							Type::Array(_) | Type::String | Type::Table(_)
						))
					&& let Some(range) = Interval::tracked(field.declared)
				{
					body.facts.assign(field.slot, Side::within(range));
				}
			}
			if let FieldChange::Store(Some(value)) = change
				&& let Some(mut fields) = names
			{
				self.store_fields(body, local, &mut fields, &value.expression);
			}
		}
	}
}

pub(crate) fn literal_range(expr: &Expression) -> Option<Interval> {
	Some(match &expr.kind {
		ExpressionKind::Integer(value) => Interval::exact(*value),
		ExpressionKind::Boolean(value) => Interval::exact(i128::from(*value)),
		ExpressionKind::String(text) => Interval::units(text),
		ExpressionKind::Array(items) if matches!(expr.value_type, Type::Array(_)) => {
			Interval::exact(items.len() as i128)
		}
		_ => return None,
	})
}
