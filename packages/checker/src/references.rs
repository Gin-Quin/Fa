//! A local reference keeps the path selected by its initializer. Branches
//! and loops carry validity alongside the ordinary value and length facts.

use std::collections::BTreeMap;
use std::rc::Rc;

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{ExpressionKind, FieldPath, Integer, LocalId, PathStep, Statement, Type};
use crate::codes;
use crate::facts::Side;
use crate::intervals::Interval;
use crate::iteration::{overlaps, place};
use crate::scopes::{Body, LocalKind};
use crate::statements;
use crate::syntax;
use crate::values::{Effects, Value, Wants};

/// Which descendants can lose their storage on a successful write.
pub enum Change {
	Replace,
	RemoveFrom(Integer),
	RetainItems,
}

impl Change {
	fn invalidates(&self, reference: &Reference, depth: usize) -> bool {
		match self {
			Self::RetainItems => false,
			Self::RemoveFrom(start) => {
				let Some(PathStep::Index(_, index)) = reference.path.get(depth) else {
					return false;
				};
				if last_index(&reference.path) == Some(depth) {
					reference
						.selected
						.is_none_or(|range| range.maximum >= *start)
				} else {
					!matches!(index.kind, ExpressionKind::Integer(position) if position < *start)
				}
			}
			Self::Replace => reference.owning_edge.is_some_and(|step| step >= depth),
		}
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Invalidation {
	operation: SourceSpan,
	possible: bool,
}

/// A present place may itself hold `none`. Only the designation
/// determines whether a store needs a proof of presence.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Designation {
	Present,
	Absent,
	Maybe,
}

#[derive(Clone)]
struct Reference {
	root: LocalId,
	path: Rc<FieldPath>,
	storage: Type,
	designation: Designation,
	/// The deepest edge whose storage a replacement may destroy.
	owning_edge: Option<usize>,
	/// The last collection index, captured when the reference is bound.
	/// A join keeps the hull for effects removing a suffix of the collection.
	selected: Option<Interval>,
	mutable: bool,
	invalid: Option<Invalidation>,
}

impl Reference {
	fn merge(&mut self, local: LocalId, other: &Self) -> bool {
		let before = (self.invalid, self.selected, self.designation);
		if self.designation != other.designation {
			self.designation = Designation::Maybe;
		}
		self.invalid = match (self.invalid, other.invalid) {
			(None, None) => None,
			(Some(first), Some(second)) => Some(Invalidation {
				possible: first.possible || second.possible,
				..first
			}),
			(Some(change), _) | (_, Some(change)) => Some(Invalidation {
				possible: true,
				..change
			}),
		};
		if self.mutable && self.selected != other.selected {
			self.selected = self.selected.zip(other.selected).map(|(a, b)| a.hull(b));
			// Use the binding as an opaque index identity in the overlap
			// analysis. This path is never emitted as an expression.
			if let Some(index) = last_index(&self.path)
				&& let PathStep::Index(_, key) = &mut Rc::make_mut(&mut self.path)[index]
			{
				key.kind = ExpressionKind::Local(local);
			}
		}
		before != (self.invalid, self.selected, self.designation)
	}
}

#[derive(Clone, Default)]
pub struct References(BTreeMap<LocalId, Reference>);

impl References {
	pub fn contains(&self, local: LocalId) -> bool {
		self.0.contains_key(&local)
	}

	pub fn movable(&self, local: LocalId) -> bool {
		self.0
			.get(&local)
			.is_some_and(|reference| reference.mutable)
	}

	pub fn expand(&self, local: LocalId, path: &[PathStep]) -> Option<(LocalId, FieldPath)> {
		let reference = self.0.get(&local)?;
		let mut full = (*reference.path).clone();
		full.extend_from_slice(path);
		Some((reference.root, full))
	}

	pub fn join(&self, other: &Self) -> Self {
		let mut result = self.clone();
		result.0.retain(|local, reference| {
			let Some(second) = other.0.get(local) else {
				return false;
			};
			reference.merge(*local, second);
			true
		});
		result
	}

	pub fn apply(&mut self, changes: &Self) {
		for (local, reference) in &changes.0 {
			if let Some(initial) = self.0.get_mut(local) {
				*initial = reference.clone();
			}
		}
	}

	pub fn update(&self, back: &Self, changes: &mut Self) -> bool {
		let mut changed = false;
		for (&local, initial) in &self.0 {
			if let Some(next) = back.0.get(&local) {
				let mut combined = initial.clone();
				if combined.merge(local, next) {
					changes.0.insert(local, combined);
					changed = true;
				}
			}
		}
		changed
	}
}

impl<'tree> Checker<'tree> {
	/// A whole-slot write is visible under every name for the slot. A
	/// payload and its optional owner store different facts about the value.
	pub fn sync_aliases(&self, body: &mut Body, local: LocalId, value: Option<&Value>) {
		if body.facts.references.0.is_empty() {
			return;
		}
		let (root, path) = body.expand_path(local, &[]);
		if !path.is_empty() {
			return;
		}
		let Some(side) = body.facts.read(local) else {
			return;
		};
		let mut targets = vec![root];
		for (&alias, reference) in &body.facts.references.0 {
			if reference.root == root
				&& reference.path.is_empty()
				&& reference.invalid.is_none()
				&& reference.designation == Designation::Present
			{
				targets.push(alias);
			}
		}
		let source = body.local(local).and_then(|state| state.value_type);
		for target in targets {
			if target == local {
				continue;
			}
			let Some(ty) = body.local(target).and_then(|state| state.value_type) else {
				continue;
			};
			if Some(ty) == source {
				body.facts.assign(target, side);
			} else if let Some(value) = value {
				let converted = value.saved(self, &mut body.facts, ty);
				body.facts.assign(target, converted);
			}
		}
	}

	pub fn reference_declaration(
		&mut self,
		body: &mut Body<'tree>,
		name: Name,
		annotation: Option<usize>,
		source: usize,
		mutable: bool,
	) -> Option<(Statement, Effects)> {
		let result = self
			.reference_value(body, source)
			.and_then(|value| self.borrow_place(body, Some(name), annotation, value, mutable));
		if result.is_none() && body.in_innermost_scope(self.text(name)).is_none() {
			let _ = self.declare(body, name, LocalKind::Let, None);
		}
		result
	}

	pub(super) fn reference_value(
		&mut self,
		body: &mut Body<'tree>,
		source: usize,
	) -> Option<Value> {
		body.selecting(|body, mark| {
			let mut target = source;
			while let syntax::View::Try(covered) = syntax::view(self.tree, target) {
				target = covered;
			}
			let wants = match syntax::view(self.tree, target) {
				syntax::View::Call { .. } => Wants::Reference,
				_ => Wants::Value,
			};
			let value = self.value(body, source, wants)?;
			let mut path = Vec::new();
			if let Some(local) = place(&value.expression, Some(&mut path))
				&& body.invalidated(mark, local, &path, false)
			{
				self.error(
					codes::CONFLICTING_CHANGE,
					"An index changes the selected place. Compute the index before borrowing",
					value.span(),
				);
				return None;
			}
			Some(value)
		})
	}

	/// A narrowed expression records the active alternative. Recover the
	/// declared layout at each step to include the implicit payload edge.
	fn owning_edge(&self, body: &Body, root: LocalId, path: &[PathStep]) -> Option<usize> {
		let mut parent = body.local(root)?.value_type?;
		let mut edge = None;
		for (i, step) in path.iter().enumerate() {
			if matches!(parent, Type::Union(_) | Type::Tagged(_))
				|| matches!(step, PathStep::Index(..) | PathStep::Shared(_))
			{
				edge = Some(i);
			}
			parent = match step {
				PathStep::Index(Type::Array(id), _) => self.types.item_type(*id),
				_ => self.field_type(&path[..=i]).unwrap_or(Type::Void),
			};
		}
		edge
	}

	/// Capture the storage type even when a read has a narrower type.
	fn reference_target(
		&mut self,
		body: &Body,
		value: &Value,
	) -> Option<(Reference, Type, LocalKind)> {
		let mut steps = Vec::new();
		let Some(local) = place(&value.expression, Some(&mut steps)) else {
			self.error(
				codes::EXPECTED_PLACE,
				"`use` needs a variable, field or element. Use `let` to keep a computed value",
				value.span(),
			);
			return None;
		};
		let source = body.local(local)?;
		let declared = if steps.is_empty() {
			source.value_type?
		} else {
			self.field_type(&steps).unwrap_or(value.value_type())
		};
		let kind = match source.kind {
			kind @ (LocalKind::Mutable | LocalKind::ReadOnlyModule(_))
				if self.mutable_path(&steps) && source.capture_from.is_none() =>
			{
				kind
			}
			_ => LocalKind::Let,
		};
		// Indices belonging to a previous binding have already been evaluated.
		let inherited = body.facts.references.0.get(&local);
		let (storage, designation) = if let Some(array) = value.expression.guarded_receiver() {
			(self.types.array_item(array.value_type)?, Designation::Maybe)
		} else if steps.is_empty()
			&& let Some(source) = inherited
		{
			(source.storage, source.designation)
		} else {
			(declared, Designation::Present)
		};
		let selected = if last_index(&steps).is_none()
			&& let Some(previous) = inherited
		{
			previous.selected
		} else {
			freeze_indices(&value.index_ranges, &mut steps)
		};
		let (root, path) = body.expand_path(local, &steps);
		let owning_edge = match inherited {
			Some(parent) if steps.is_empty() => parent.owning_edge,
			_ => self.owning_edge(body, root, &path),
		};
		Some((
			Reference {
				root,
				storage,
				designation,
				owning_edge,
				path: Rc::new(path),
				selected,
				mutable: false,
				invalid: None,
			},
			declared,
			kind,
		))
	}

	pub fn reuse(
		&mut self,
		body: &mut Body<'tree>,
		name: Name,
		source: usize,
	) -> Option<(Statement, Effects)> {
		let Some(local) = body.lookup(self.text(name)) else {
			self.unknown_name(body, self.text(name), name.span());
			return None;
		};
		body.mark_read(local);
		let declared = body.local(local)?.value_type?;
		let Some(previous) = body
			.facts
			.references
			.0
			.get(&local)
			.filter(|r| r.mutable)
			.cloned()
		else {
			self.error(
				codes::FIXED_REFERENCE,
				"Only a `mutable use` reference can move with `reuse`",
				name.span(),
			);
			return None;
		};
		let value = self.reference_value(body, source)?;
		let mut next = if matches!(value.expression.kind, ExpressionKind::None) {
			if !declared.is_optional() {
				self.error(
					codes::REFERENCE_TYPE,
					"Only an optional reference can be cleared",
					value.span(),
				);
				return None;
			}
			Reference {
				designation: Designation::Absent,
				invalid: None,
				..previous
			}
		} else {
			let (next, read, kind) = self.reference_target(body, &value)?;
			if next.storage != previous.storage
				|| (read != declared && !declared.is_optional())
				|| kind != body.local(local)?.kind
				|| !same_owner(&previous, &next)
			{
				self.error(
					codes::REFERENCE_TYPE,
					"`reuse` needs the same type, owner and write access",
					value.span(),
				);
				return None;
			}
			if !same_projection(&previous.path, &next.path) {
				self.later(
					syntax::later("changing the projection of a reference", 3),
					value.span(),
				);
				return None;
			}
			next
		};
		if let Some(writes) = &mut body.selections {
			writes.push((local, Vec::new()));
		}
		for observation in body.observations.iter().filter(|o| o.root == local) {
			if let Some(range) = self.fact_range(observation.declared) {
				body.facts.assign(observation.slot, Side::within(range));
			}
		}
		if let Some(range) = self.fact_range(declared) {
			let side = if value.value_type() == declared {
				value.saved(self, &mut body.facts, declared)
			} else {
				Side::within(range)
			};
			body.facts.assign(local, side);
		}
		next.mutable = true;
		body.facts.references.0.insert(local, next);
		Some((
			Statement::Reuse {
				local,
				value: value.expression,
			},
			value.effects.then(Effects::effect(false, true)),
		))
	}

	pub(super) fn borrow_place(
		&mut self,
		body: &mut Body<'tree>,
		name: Option<Name>,
		annotation: Option<usize>,
		value: Value,
		mutable: bool,
	) -> Option<(Statement, Effects)> {
		let (mut reference, mut declared, kind) = self.reference_target(body, &value)?;
		if let Some(annotation) = annotation {
			let written = self.reference_type(body, annotation, reference.root, &reference.path)?;
			if written != declared {
				if value.value_type().may_be_none() || self.without_none(declared) != Some(written)
				{
					self.error(
						codes::REFERENCE_TYPE,
						format!("This place holds {}", self.describe(declared)),
						self.span(annotation),
					);
					return None;
				}
				// This edge leads into the proven payload of the final slot.
				reference.owning_edge = Some(reference.path.len());
				reference.storage = written;
				reference.designation = Designation::Present;
				declared = written;
			}
		}
		if let Some(name) = name
			&& let Some(previous) = body.in_innermost_scope(self.text(name))
			&& let Some(existing) = body.facts.references.0.get(&previous)
		{
			if existing.mutable || existing.invalid.is_none() {
				self.error(
					if existing.mutable {
						codes::REPEATED_MUTABLE_REFERENCE
					} else {
						codes::REPEATED_REFERENCE
					},
					if existing.mutable {
						format!("Move `{}` with `reuse`", self.text(name))
					} else {
						format!("`{}` is still valid. Choose another name", self.text(name))
					},
					name.span(),
				);
				return None;
			}
			body.retire_reference(previous);
		}
		let alias = match name {
			Some(name) => self.declare(body, name, kind, Some(declared))?,
			None => {
				let local = body.temporary(value.span(), declared)?;
				body.locals[local.0 as usize].kind = kind;
				local
			}
		};
		body.locals[alias.0 as usize].item_of = Some(reference.root);
		reference.mutable = mutable;
		body.facts.references.0.insert(alias, reference);
		let (statement, effects) = statements::initialize(self, body, alias, value, None);
		let Statement::Declare { local, mut value } = statement else {
			unreachable!("initialized alias")
		};
		value.value_type = declared;
		Some((Statement::Borrow { local, value }, effects))
	}

	fn reference_type(
		&mut self,
		body: &mut Body<'tree>,
		annotation: usize,
		root: LocalId,
		path: &[PathStep],
	) -> Option<Type> {
		let (inner, optional) = match syntax::view(self.tree, annotation) {
			syntax::View::Optional(inner) => (inner, true),
			_ => (annotation, false),
		};
		let Some((written, owner)) = syntax::reference_type(self.tree, inner) else {
			return self.written_in(body, annotation, false);
		};
		// A type names a path. Resolving it must never run the path.
		let value = self.value(&mut body.clone(), owner, Wants::Value)?;
		let mut steps = Vec::new();
		let expected = place(&value.expression, Some(&mut steps)).map(|local| {
			freeze_indices(&value.index_ranges, &mut steps);
			body.expand_path(local, &steps)
		});
		let matches = expected.is_some_and(|(local, steps)| {
			local == root && owner_path(path).is_some_and(|prefix| same_path(prefix, &steps))
		});
		if !matches || value.effects.has_effect {
			self.error(
				codes::REFERENCE_TYPE,
				"This place belongs to another owner",
				self.span(owner),
			);
			return None;
		}
		let stored = self.written_in(body, written, false)?;
		Some(if optional {
			self.optional(stored)
		} else {
			stored
		})
	}

	/// Presence is independent of the stored value. A non-`none` test
	/// proves both until the reference moves or control flow joins.
	pub fn check_designation(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		span: SourceSpan,
	) -> Option<()> {
		if body
			.facts
			.references
			.0
			.get(&local)
			.is_some_and(|r| r.designation != Designation::Present)
			&& self
				.local_value(body, local, span)?
				.value_type()
				.may_be_none()
		{
			let name = &body.local(local)?.name;
			self.error(
				codes::ABSENT_REFERENCE,
				format!("`{name}` may designate nothing. Test `{name} is not none` before writing"),
				span,
			);
			return None;
		}
		Some(())
	}

	pub fn reference_destination(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		span: SourceSpan,
	) -> Option<Type> {
		let state = body.local(local)?;
		let Some(reference) = body.facts.references.0.get(&local) else {
			return state.value_type;
		};
		if state.kind == LocalKind::Let {
			let code = if owner_path(&reference.path).is_some() {
				codes::READ_ONLY_ELEMENT
			} else {
				codes::READ_ONLY_ALIAS
			};
			self.error(
				code,
				format!("`{}` designates a read-only place", state.name),
				span,
			);
			return None;
		}
		let storage = reference.storage;
		self.check_designation(body, local, span)?;
		Some(storage)
	}

	pub fn check_reference(&mut self, body: &Body, local: LocalId, span: SourceSpan) -> Option<()> {
		if let Some(captures) = body.borrowed_captures.get(&local)
			&& body.local(local)?.direct_function
		{
			for &source in captures {
				self.check_validity(body, source, span)?;
			}
		}
		self.check_validity(body, local, span)
	}

	fn check_validity(&mut self, body: &Body, local: LocalId, span: SourceSpan) -> Option<()> {
		let Some(change) = body
			.facts
			.references
			.0
			.get(&local)
			.and_then(|reference| reference.invalid)
		else {
			return Some(());
		};
		let (code, reason) = if change.possible {
			(
				codes::POSSIBLY_INVALIDATED_REFERENCE,
				"may have been invalidated",
			)
		} else {
			(codes::INVALIDATED_REFERENCE, "was invalidated")
		};
		let operation = self
			.tree
			.source
			.get(change.operation.start..change.operation.end)
			.unwrap_or("a write");
		let (_, line, _) = self
			.tree
			.source_map
			.file_position("", change.operation.start);
		let name = &body.local(local)?.name;
		let repair = if body.facts.references.0[&local].mutable {
			"Move it with `reuse`"
		} else {
			"Declare it again with `use`"
		};
		self.error(
			code,
			format!(
				"`{name}` {reason} by `{operation}` on line {}. {repair}",
				line + 1
			),
			span,
		);
		None
	}

	/// Replacing a place keeps its inline fields. Storage reached through
	/// a collection or a conditional payload can disappear.
	pub fn change_references(
		&self,
		body: &mut Body,
		local: LocalId,
		root: LocalId,
		path: &[PathStep],
		span: SourceSpan,
		change: Change,
	) {
		let payload = body.facts.references.0.get(&local).is_some_and(|binding| {
			binding.path.len() == path.len() && binding.owning_edge == Some(path.len())
		});
		let mut forgotten = Vec::new();
		for (&alias, reference) in &mut body.facts.references.0 {
			if reference.invalid.is_some()
				|| reference.designation == Designation::Absent
				|| reference.root != root
				|| path.len() > reference.path.len()
				|| !overlaps(path, &reference.path)
			{
				continue;
			}
			let remaining = &reference.path[path.len()..];
			// A store through the payload leaves the enclosing optional in place.
			let keeps_payload = payload
				&& reference.owning_edge == Some(path.len())
				&& !matches!(remaining.first(), Some(PathStep::Index(..)));
			if !keeps_payload && change.invalidates(reference, path.len()) {
				reference.invalid = Some(Invalidation {
					operation: span,
					possible: false,
				});
			} else if alias != local && (remaining.is_empty() || matches!(change, Change::Replace))
			{
				forgotten.push(alias);
			}
		}
		for alias in forgotten {
			if let Some(range) = body
				.local(alias)
				.and_then(|state| state.value_type)
				.and_then(|ty| self.fact_range(ty))
			{
				body.facts.assign(alias, Side::within(range));
			}
		}
	}
}

/// The nearest collection contains the selected element, even when the
/// reference designates an inline field of that element.
fn owner_path(path: &[PathStep]) -> Option<&[PathStep]> {
	Some(&path[..last_index(path)?])
}

fn last_index(path: &[PathStep]) -> Option<usize> {
	path.iter()
		.rposition(|step| matches!(step, PathStep::Index(..)))
}

fn same_owner(first: &Reference, next: &Reference) -> bool {
	first.root == next.root
		&& match (owner_path(&first.path), owner_path(&next.path)) {
			(Some(a), Some(b)) => same_path(a, b),
			(None, None) => true,
			_ => false,
		}
}

fn same_projection(left: &[PathStep], right: &[PathStep]) -> bool {
	left.len() == right.len()
		&& left
			.iter()
			.zip(right)
			.all(|(a, b)| matches!((a, b), (PathStep::Index(..), PathStep::Index(..))) || a == b)
}

fn same_path(left: &[PathStep], right: &[PathStep]) -> bool {
	left.len() == right.len()
		&& left
			.iter()
			.zip(right)
			.all(|(left, right)| match (left, right) {
				(PathStep::Index(_, a), PathStep::Index(_, b)) => a.kind == b.kind,
				_ => left == right,
			})
}

/// An exact index belongs to the reference even if the variable used to
/// select the item later changes. The executable expression is untouched.
fn freeze_indices(ranges: &[Interval], path: &mut [PathStep]) -> Option<Interval> {
	let last = last_index(path)?;
	let mut ranges = ranges.iter().rev();
	let mut selected = None;
	for (i, step) in path.iter_mut().enumerate().rev() {
		if let PathStep::Index(Type::Array(_), index) = step
			&& let Some(&range) = ranges.next()
		{
			if i == last {
				selected = Some(range);
			}
			if range.minimum == range.maximum {
				index.kind = ExpressionKind::Integer(range.minimum);
			}
		}
	}
	selected
}
