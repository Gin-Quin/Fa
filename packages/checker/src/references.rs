//! A local reference keeps the path selected by its initializer. Branches
//! and loops carry validity alongside the ordinary value and length facts.

mod ages;
mod shared;
mod targets;

use std::collections::BTreeMap;
use std::rc::Rc;

use fa_parser::{Name, SourceSpan};

pub(crate) use self::shared::detach;
use self::targets::Target;
use crate::access::{Access, StructuralView};
use crate::check::Checker;
use crate::checked::{
	Expression, ExpressionKind, FieldPath, Index, IndexInput, Integer, LocalId, PathStep,
	Selection, Statement, Type, Types,
};
use crate::codes;
use crate::facts::Side;
use crate::intervals::Interval;
use crate::iteration::{optional_place, overlaps, place, unclear};
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::statements;
use crate::syntax;
use crate::values::{Effects, Value, Wants};

/// Which descendants can lose their storage on a successful write.
#[derive(Clone, PartialEq)]
pub enum Change {
	/// The place gets another value.
	Assign,
	/// Everything in the value can change, but the place keeps it.
	Replace,
	/// A write through a narrowed place. The union there keeps its alternative.
	Payload,
	Remove(Box<Removal>),
	/// The place itself leaves the pool that holds it.
	Element,
	RetainItems,
	Capacity,
	/// The tasks of the place end.
	Cancel,
	Table {
		key: Box<Index>,
		removed: bool,
	},
}

/// Endpoints as they were before the call. A symbolic offset can
/// prove disjointness even when the numeric intervals overlap.
#[derive(Clone, PartialEq)]
pub struct Removal {
	pub first: Side,
	pub last: Option<Side>,
	pub written: Side,
	pub pop: bool,
}

impl Removal {
	pub fn contains(&self, selected: Side) -> bool {
		use crate::access::before;
		!before(selected, self.first) && !self.last.is_some_and(|last| before(last, selected))
	}
}

impl Change {
	pub fn pop(length: Side) -> Self {
		let last = length.plus(-1);
		Self::Remove(Box::new(Removal {
			first: last,
			last: Some(last),
			written: last,
			pop: true,
		}))
	}

	pub fn remove_from(written: Side, position: Side) -> Self {
		Self::Remove(Box::new(Removal {
			first: position,
			last: None,
			written,
			pop: false,
		}))
	}

	/// The same change for a body which numbers its locals otherwise.
	pub(crate) fn detach(
		&mut self,
		body: &Body,
		alias: LocalId,
		names: impl Fn(LocalId) -> Option<LocalId>,
	) {
		if let Self::Table { key, .. } = self {
			key.detach(body, alias, names);
		}
	}

	fn invalidates(&self, reference: &Target, depth: usize) -> bool {
		match self {
			Self::RetainItems | Self::Capacity | Self::Cancel => false,
			Self::Element => true,
			Self::Table { key, removed } => {
				let Some(PathStep::Index(Type::Table(_), selected)) = reference.path.get(depth)
				else {
					return false;
				};
				key.same_entry(selected)
					&& (*removed || reference.owning_edge.is_some_and(|edge| edge > depth))
			}
			Self::Remove(removal) => {
				if let Some(PathStep::View(_, bounds)) = reference.path.get(depth) {
					return view_extent(bounds).is_none_or(|(start, end)| {
						end > start
							&& removal.contains(Side::within(Interval {
								minimum: start,
								maximum: end - 1,
							}))
					});
				}
				let Some(PathStep::Index(_, index)) = reference.path.get(depth) else {
					return false;
				};
				index
					.position()
					.is_none_or(|position| removal.contains(position))
			}
			Self::Assign | Self::Replace | Self::Payload => {
				reference.owning_edge.is_some_and(|step| step >= depth)
			}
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
pub(crate) struct Reference {
	root: LocalId,
	targets: Rc<Vec<Target>>,
	/// While a collection has several possible targets, ownership follows
	/// that particular choice. A later `reuse` creates a different choice.
	owner_choice: Option<Rc<Vec<Target>>>,
	storage: Type,
	designation: Designation,
	mutable: bool,
	invalid: Option<Invalidation>,
	way: Way,
}

/// How the body knows the way from the owner to the place, from the best to the worst.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Way {
	Known,
	/// A parameter or the result of a call gives the place with its way.
	Given,
	/// The reference of an enclosing body gives the place alone.
	Lost(LocalId),
}

/// A module stores a selection relative to the original declaration, not
/// the local numbers of its initializer. Importing it restores that path.
#[derive(Clone)]
pub(crate) struct ModuleReference {
	pub owner: Name,
	reference: Reference,
	view: Option<StructuralView>,
}

impl ModuleReference {
	pub(crate) fn new(body: &Body, local: LocalId, owner: Name) -> Option<Self> {
		let mut reference = body.facts.references.known.get(&local)?.clone();
		for target in Rc::make_mut(&mut reference.targets) {
			for step in &mut target.path {
				match step {
					PathStep::Index(Type::Array(id), index) if id.is_pool() => index.repeated(),
					PathStep::Index(_, index) => index.facts.forget_origins(),
					_ => {}
				}
			}
		}
		Some(Self {
			owner,
			reference,
			view: body.access.views.get(&local).copied(),
		})
	}

	pub(crate) fn install(self, body: &mut Body, alias: LocalId, root: LocalId) {
		let mut reference = self.reference;
		if let Some(ty) = self.view {
			body.access.views.insert(alias, ty);
		}
		reference.root = root;
		for target in Rc::make_mut(&mut reference.targets) {
			body.facts.references.date(&mut target.path);
		}
		let state = &mut body.locals[alias.0 as usize];
		state.item_of = Some(root);
		state.is_module_value = true;
		body.facts.references.known.insert(alias, reference);
	}
}

impl Reference {
	/// Designate the proven payload of an optional slot, not the slot.
	fn select_payload(&mut self, payload: Type) {
		for target in Rc::make_mut(&mut self.targets) {
			// This edge leads into the payload.
			target.owning_edge = Some(target.path.len());
		}
		self.storage = payload;
		self.designation = Designation::Present;
	}

	fn merge(&mut self, other: &Self, back_edge: bool) -> bool {
		let mut changed = self.join_targets(other, back_edge);
		if self.owner_choice.is_some()
			&& other.designation != Designation::Absent
			&& !same_choice(self.owner_choice.as_ref(), other.owner_choice.as_ref())
		{
			self.owner_choice = None;
			changed = true;
		}
		self.way = self.way.max(other.way);
		let before = (self.invalid, self.designation);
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
		changed || before != (self.invalid, self.designation)
	}
}

#[derive(Clone, Default)]
pub struct References {
	pub(crate) known: BTreeMap<LocalId, Reference>,
	/// The last moment when an element came in a pool.
	clock: Integer,
	/// The moment when the body started.
	opening: Integer,
}

impl References {
	fn owner_choice(&self, local: LocalId, steps: &[PathStep]) -> Option<&Rc<Vec<Target>>> {
		let source = self.known.get(&local)?;
		if last_index(steps).is_some() {
			Some(&source.targets)
		} else {
			source.owner_choice.as_ref()
		}
	}

	/// The local that holds the place behind this name.
	pub(crate) fn root(&self, local: LocalId) -> Option<LocalId> {
		self.known.get(&local).map(|reference| reference.root)
	}

	pub(crate) fn selection(&self, alias: LocalId, owner: Type) -> Option<Selection> {
		let reference = self.known.get(&alias)?;
		Some(Selection {
			owner,
			item: reference.storage,
			optional: reference.designation != Designation::Present,
		})
	}

	pub(crate) fn module_risk(&self, body: &Body, local: LocalId) -> Option<&'static str> {
		let reference = self.known.get(&local)?;
		if !body.local(local)?.is_module_value {
			return None;
		}
		if reference.mutable {
			return Some(codes::CAPTURED_MUTABLE_REFERENCE);
		}
		let owner = self.owner_of_item(local)?;
		(body.local(owner)?.kind != LocalKind::Let).then_some(codes::MODULE_REFERENCE)
	}

	/// The value that this local names an item of.
	pub(crate) fn owner_of_item(&self, local: LocalId) -> Option<LocalId> {
		let reference = self.known.get(&local)?;
		let mut targets = reference.targets.iter();
		let is_item = targets.any(|target| target.owning_edge.is_some());
		is_item.then_some(reference.root)
	}

	pub fn contains(&self, local: LocalId) -> bool {
		self.known.contains_key(&local)
	}

	pub(crate) fn dependent_path<'a>(
		&self,
		root: LocalId,
		path: &'a [PathStep],
		access: &Access,
	) -> Option<(LocalId, &'a [PathStep])> {
		for (&id, reference) in &self.known {
			if access.dependent(id.0 as usize).is_some()
				&& reference.root == root
				&& path.starts_with(&reference.targets[0].path)
			{
				return Some((id, &path[reference.targets[0].path.len()..]));
			}
		}
		None
	}

	pub(crate) fn dependent(
		&mut self,
		local: LocalId,
		root: LocalId,
		mut path: FieldPath,
		storage: Type,
		optional: bool,
	) {
		self.date(&mut path);
		let owning_edge = path
			.iter()
			.rposition(|step| matches!(step, PathStep::Index(..) | PathStep::Within));
		self.known.insert(
			local,
			Reference {
				root,
				targets: Rc::new(vec![Target::new(path, owning_edge)]),
				owner_choice: None,
				storage,
				designation: if optional {
					Designation::Maybe
				} else {
					Designation::Present
				},
				mutable: false,
				invalid: None,
				way: Way::Given,
			},
		);
	}

	/// The way to a place, which the body knows when it finds the element there itself.
	fn way(&self, local: LocalId, path: &[PathStep]) -> Way {
		match self.known.get(&local) {
			Some(reference) if owner_path(path).is_none() => reference.way,
			_ => Way::Known,
		}
	}

	/// The reference taken around this body that a place comes from.
	pub(crate) fn lent(&self, local: LocalId, path: &[PathStep]) -> Option<LocalId> {
		match self.way(local, path) {
			Way::Lost(reference) => Some(reference),
			_ => None,
		}
	}

	pub fn movable(&self, local: LocalId) -> bool {
		self.known
			.get(&local)
			.is_some_and(|reference| reference.mutable)
	}

	pub fn is_view(&self, local: LocalId) -> bool {
		self.known.get(&local).is_some_and(|r| {
			r.targets
				.iter()
				.any(|t| matches!(t.path.last(), Some(PathStep::View(..))))
		})
	}

	pub fn expand(&self, local: LocalId, path: &[PathStep]) -> Option<(LocalId, Vec<FieldPath>)> {
		let reference = self.known.get(&local)?;
		let paths = reference
			.targets
			.iter()
			.map(|target| target.extend(local, path))
			.collect();
		Some((reference.root, paths))
	}

	pub fn join(&self, other: &Self) -> Self {
		let mut result = self.clone();
		result.clock = self.clock.max(other.clock);
		result.known.retain(|local, reference| {
			let Some(second) = other.known.get(local) else {
				return false;
			};
			reference.merge(second, false);
			true
		});
		result
	}

	/// The references at the start of a round of a loop, which `changes` the ways back to it.
	pub fn apply(&mut self, changes: &Self) {
		self.start_round();
		for (local, reference) in &changes.known {
			if let Some(initial) = self.known.get_mut(local) {
				initial.merge(reference, true);
			}
		}
	}

	pub fn update(&self, back: &Self, changes: &mut Self) -> bool {
		let mut changed = false;
		for (&local, initial) in &self.known {
			if let Some(next) = back.known.get(&local) {
				let mut combined = initial.clone();
				// The start of a round already forgot the choice that it changed.
				let is_new_choice = initial.chooses_apart(next)
					&& (changes.known.get(&local))
						.is_none_or(|known| Rc::ptr_eq(&known.targets, &initial.targets));
				let mut next = next.clone();
				if next.targets.iter().any(Target::has_moment) {
					for target in Rc::make_mut(&mut next.targets) {
						self.age(local, &mut target.path);
					}
				}
				if combined.merge(&next, true) || is_new_choice {
					changes.known.insert(local, combined);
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
		if body.facts.references.known.is_empty() {
			return;
		}
		let (root, paths) = body.expand_paths(&self.types, local, &[]);
		if paths.iter().any(|path| !path.is_empty()) {
			return;
		}
		let Some(side) = body.facts.read(local) else {
			return;
		};
		let mut targets = vec![root];
		for (&alias, reference) in &body.facts.references.known {
			if reference.root == root
				&& reference
					.targets
					.iter()
					.all(|target| target.path.is_empty())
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
		let result = match self.opened(source) {
			Some(cell) => self.open_cell(body, name, cell, mutable),
			None => (self.reference_value(body, source))
				.and_then(|value| self.borrow_place(body, Some(name), annotation, value, mutable)),
		};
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
		let value = self.place_value(body, source)?;
		let root = place(&value.expression, None);
		let root = root.map(|local| body.expand_paths(&self.types, local, &[]).0);
		if root.is_some_and(|root| body.derived.contains_key(&root)) {
			self.error(
				codes::EXPECTED_PLACE,
				"A `derived` value is computed when it is read: `use` can't name it. Use `let` to keep its value",
				value.span(),
			);
			return None;
		}
		Some(value)
	}

	pub(super) fn place_value(&mut self, body: &mut Body<'tree>, source: usize) -> Option<Value> {
		let mut target = source;
		while let syntax::View::Try(covered) = syntax::view(self.tree, target) {
			target = covered;
		}
		let wants = match syntax::view(self.tree, target) {
			syntax::View::Call { .. } => Wants::Reference,
			_ => Wants::Value,
		};
		let mut value = self.value(body, source, wants)?;
		value.borrow_view();
		Some(value)
	}

	/// A narrowed expression records the active alternative. Recover the
	/// declared layout at each step to include the implicit payload edge.
	fn owning_edge(&self, body: &Body, root: LocalId, path: &[PathStep]) -> Option<usize> {
		let mut parent = body.local(root)?.value_type?;
		let mut edge = None;
		for (i, step) in path.iter().enumerate() {
			if matches!(parent, Type::Union(_) | Type::Tagged(_))
				|| matches!(
					step,
					PathStep::Index(..) | PathStep::View(..) | PathStep::Shared(_)
				) {
				edge = Some(i);
			}
			parent = match step {
				PathStep::View(ty, _) => *ty,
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
		held: bool,
	) -> Option<(Reference, Type, LocalKind)> {
		let optional = matches!(value.expression.kind, ExpressionKind::OptionalField { .. });
		let selected = optional_place(&value.expression).filter(|_| held || !optional);
		let Some((local, steps)) = selected else {
			self.error(
				codes::EXPECTED_PLACE,
				"`use` needs a variable, field or element. Use `let` to keep a computed value",
				value.span(),
			);
			return None;
		};
		let source = body.local(local)?;
		let declared = if optional
			|| value.expression.guarded_receiver().is_some()
			|| matches!(
				value.expression.kind,
				ExpressionKind::Index {
					input: Some(IndexInput::Returned { .. }),
					..
				}
			) {
			value.value_type()
		} else if steps.is_empty() {
			source.value_type?
		} else {
			self.field_type(&steps).unwrap_or(value.value_type())
		};
		let kind = match source.kind {
			kind @ (LocalKind::Mutable | LocalKind::State | LocalKind::ReadOnlyModule(_))
				if self.mutable_path(&steps)
					&& self.mutable_path(&body.storage_path(&self.types, local, &steps)) =>
			{
				kind
			}
			_ => LocalKind::Let,
		};
		// Indices belonging to a previous binding have already been evaluated.
		let inherited = body.facts.references.known.get(&local);
		let (storage, designation) = if let ExpressionKind::Index {
			input: Some(IndexInput::Returned {
				selection,
				temporary,
				..
			}),
			..
		} = &value.expression.kind
		{
			if *temporary && !held {
				self.error(
					codes::EXPECTED_PLACE,
					"The temporary owner ends here. Bind the collection before borrowing the result",
					value.span(),
				);
				return None;
			}
			(
				selection.item,
				if selection.optional {
					Designation::Maybe
				} else {
					Designation::Present
				},
			)
		} else if let Some(array) = value.expression.guarded_receiver() {
			let storage = match array.value_type {
				Type::Table(id) if id.is_map() => self.types.map_pair(id)?.1,
				Type::Table(id) => self.types.table_item(id),
				ty => self.types.array_item(ty)?,
			};
			(storage, Designation::Maybe)
		} else if optional {
			(
				self.field_type(&steps).unwrap_or(declared),
				Designation::Maybe,
			)
		} else if steps.is_empty()
			&& let Some(source) = inherited
		{
			(source.storage, source.designation)
		} else {
			(declared, Designation::Present)
		};
		let storage = body.storage(&self.types, local, &steps).unwrap_or(storage);
		let way = match returns_selection(&value.expression) {
			true => Way::Given,
			false => body.facts.references.way(local, &steps),
		};
		let (root, targets) = if let Some(parent) = inherited
			&& steps.is_empty()
		{
			(parent.root, parent.targets.clone())
		} else {
			let (root, paths) = body.expand_paths(&self.types, local, &steps);
			let targets = paths
				.into_iter()
				.enumerate()
				.map(|(i, mut path)| {
					body.facts.references.date(&mut path);
					if let Some(parent) = inherited
						&& parent.targets[i].descendants
					{
						return parent.targets[i].clone();
					}
					let edge = self.owning_edge(body, root, &path);
					Target::new(path, edge)
				})
				.collect();
			(root, Rc::new(targets))
		};
		Some((
			Reference {
				root,
				storage,
				designation,
				targets,
				owner_choice: body.facts.references.owner_choice(local, &steps).cloned(),
				mutable: false,
				invalid: None,
				way,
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
			.known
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
		if (body.iterations.iter()).any(|iteration| iteration.name == local) {
			self.error(
				codes::ITERATION_WRITE,
				"Cannot move the reference that a loop iterates over. Give the loop another `use` of the place",
				name.span(),
			);
			return None;
		}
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
			let (mut next, mut read, kind) = self.reference_target(body, &value, false)?;
			if next.storage != declared
				&& value.value_type() == declared
				&& self.without_none(next.storage) == Some(declared)
			{
				next.select_payload(declared);
				read = declared;
			}
			// A cursor can start on the root and then follow optional children.
			// Its write type must still fit the original non-optional slot.
			if next.storage == declared && self.without_none(declared) == Some(previous.storage) {
				next.storage = previous.storage;
			}
			if next.storage != previous.storage
				|| (read != declared
					&& !declared.is_optional()
					&& !self.types.accepts(declared, read))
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
			let mut path = Vec::new();
			if let Some(taken) = place(&value.expression, Some(&mut path)) {
				self.check_own_element(body, (taken, &path), value.span())?;
			}
			if !same_projection(&previous.targets[0].path, &next.targets[0].path)
				|| [previous.way, next.way] != [Way::Known; 2]
			{
				let owner = body.local(next.root)?.value_type?;
				body.access.projections.insert(
					local,
					Selection {
						owner,
						item: next.storage,
						optional: declared.may_be_none() && next.storage != declared,
					},
				);
			}
			next
		};
		if let Some(writes) = &mut body.selections {
			writes.push((local, Vec::new(), Change::Assign));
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
		body.facts.references.known.insert(local, next);
		Some((
			Statement::Reuse {
				local,
				value: value.expression,
			},
			value.effects.then(Effects::effect(false, true)),
		))
	}

	/// Whether a match names this value in place. A value with nothing below it
	/// is loaded instead.
	pub(crate) fn matched_in_place(&self, value: &Value) -> bool {
		!self.loaded(value.value_type()) && optional_place(&value.expression).is_some()
	}

	/// A name of a match designates its part of the subject. Another
	/// alternative can replace that part, which ends the reference.
	pub(super) fn name_payload(&mut self, body: &mut Body, local: LocalId, value: &Value) {
		if !self.matched_in_place(value) {
			return;
		}
		let Some((mut reference, ..)) = self.reference_target(body, value, true) else {
			return;
		};
		if reference.storage != value.value_type() {
			for target in Rc::make_mut(&mut reference.targets) {
				target.owning_edge = Some(target.path.len());
			}
			reference.storage = value.value_type();
		}
		reference.designation = Designation::Present;
		body.locals[local.0 as usize].item_of = Some(reference.root);
		body.facts.references.known.insert(local, reference);
	}

	pub(super) fn borrow_place(
		&mut self,
		body: &mut Body<'tree>,
		name: Option<Name>,
		annotation: Option<usize>,
		value: Value,
		mutable: bool,
	) -> Option<(Statement, Effects)> {
		let (mut reference, mut declared, kind) =
			self.reference_target(body, &value, name.is_none())?;
		let input = declared;
		if let Some(annotation) = annotation {
			let written = self.reference_type(body, annotation, &value.expression)?;
			let view = written.may_be_none() == declared.may_be_none()
				&& self.types.has_fields(written)
				&& self.types.accepts(written, declared);
			if view || mutable && self.without_none(written) == Some(declared) {
				declared = written;
			} else if written != declared {
				if value.value_type().may_be_none() || self.without_none(declared) != Some(written)
				{
					self.error(
						codes::REFERENCE_TYPE,
						format!("This place holds {}", self.describe(declared)),
						self.span(annotation),
					);
					return None;
				}
				reference.select_payload(written);
				declared = written;
			}
		}
		if let Some(name) = name
			&& let Some(previous) = body.in_innermost_scope(self.text(name))
			&& let Some(existing) = body.facts.references.known.get(&previous)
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
		// A guarded lookup has an optional read even when the selected slot
		// cannot hold `none`. The physical view includes that guard too.
		let read = if declared.may_be_none() {
			self.optional(reference.storage)
		} else {
			reference.storage
		};
		if declared != read {
			let (source, steps) = optional_place(&value.expression)?;
			let input = body
				.view_input(&self.types, source, &steps)
				.unwrap_or(input);
			let input = if self.types.changes_records(input, declared) {
				let span = annotation.map_or(value.span(), |index| self.span(index));
				self.check_view_choices(input, declared, span)?;
				Some(input)
			} else {
				None
			};
			body.access.views.insert(
				alias,
				StructuralView {
					storage: read,
					input,
				},
			);
		}
		if mutable
			&& (returns_selection(&value.expression)
				|| (reference.storage != read && reference.designation == Designation::Present))
		{
			let owner = body.local(reference.root)?.value_type?;
			body.access.projections.insert(
				alias,
				Selection {
					owner,
					item: reference.storage,
					optional: reference.storage != read,
				},
			);
		}
		reference.mutable = mutable;
		body.facts.references.known.insert(alias, reference);
		let (statement, effects) = statements::initialize(self, body, alias, value, None);
		let Statement::Declare { local, mut value } = statement else {
			unreachable!("initialized alias")
		};
		value.value_type = declared;
		body.locals[local.0 as usize].is_borrowed = true;
		Some((Statement::Borrow { local, value }, effects))
	}

	fn reference_type(
		&mut self,
		body: &mut Body<'tree>,
		annotation: usize,
		source: &Expression,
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
		let mut path = Vec::new();
		let matches = place(&value.expression, Some(&mut steps))
			.zip(place(source, Some(&mut path)))
			.is_some_and(|(owner, local)| {
				body.proves_owner(&self.types, owner, &steps, local, &path)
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
			.known
			.get(&local)
			.is_some_and(|r| r.designation != Designation::Present)
			&& self
				.local_value(body, local, span)?
				.value_type()
				.may_be_none()
		{
			let message = match body.local(local)?.name.as_ref() {
				"" => "The argument may designate nothing. Test the reference first".to_owned(),
				name => format!(
					"`{name}` may designate nothing. Test `{name} is not none` before writing"
				),
			};
			self.error(codes::ABSENT_REFERENCE, message, span);
			return None;
		}
		// Once the guard proves that a lookup selected a slot, assigning
		// `none` changes its contents without undoing that proof.
		if let Some(reference) = body.facts.references.known.get_mut(&local) {
			reference.designation = Designation::Present;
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
		let Some(reference) = body.facts.references.known.get(&local) else {
			return state.value_type;
		};
		if state.kind == LocalKind::Let {
			let code = if owner_path(&reference.targets[0].path).is_some() {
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

	/// A number or a boolean is loaded before the next operand runs.
	/// A compound value still has a place to protect until the operation.
	pub(crate) fn loaded(&self, ty: Type) -> bool {
		ty.is_number()
			|| matches!(
				ty,
				Type::Boolean
					| Type::BooleanLiteral(_)
					| Type::Enumeration(_)
					| Type::Fields(_)
					| Type::Cell(_)
					| Type::None
			)
			|| matches!(
				ty,
				Type::Union(id) if self.types.alternatives(id).iter().all(|member| member.is_number())
			)
	}

	pub(crate) fn check_held(
		&mut self,
		body: &Body,
		previous: &Expression,
		mark: usize,
		span: SourceSpan,
	) -> Option<()> {
		let previous = self.types.given(previous);
		if !self.loaded(previous.value_type)
			&& let Some((local, path)) = optional_place(previous)
		{
			self.check_reference(body, local, previous.span)?;
			if body.invalidated(&self.types, mark, local, &path, false) {
				self.report_held(span);
				return None;
			}
		}
		Some(())
	}

	pub(crate) fn report_held(&mut self, span: SourceSpan) {
		self.error(
			codes::ARGUMENT_ALIAS,
			"This code changes a value that an earlier part of the expression still uses, or waits while other tasks can change it. Put its result in a `let` first",
			span,
		);
	}

	pub fn check_reference(&mut self, body: &Body, local: LocalId, span: SourceSpan) -> Option<()> {
		if let Some(captures) = body.borrowed_captures.get(&local)
			&& body.local(local)?.direct_function
		{
			for &source in captures.keys() {
				self.check_validity(body, source, span)?;
			}
		}
		self.check_validity(body, local, span)
	}

	fn check_validity(&mut self, body: &Body, local: LocalId, span: SourceSpan) -> Option<()> {
		if !matches!(
			body.return_rule,
			ReturnRule::TopLevel | ReturnRule::Initializer
		) && let Some(code) = body.facts.references.module_risk(body, local)
		{
			self.module_reference_error(code, span);
			return None;
		}
		let Some(change) = body
			.facts
			.references
			.known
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
		let operation = match operation.split_once('\n') {
			Some((first, _)) => format!("`{first} …`"),
			None if operation.is_empty() => "the other tasks that the loop lets run".to_string(),
			None => format!("`{operation}`"),
		};
		let (_, line, _) = self
			.tree
			.source_map
			.file_position("", change.operation.start);
		let name = &body.local(local)?.name;
		let provider = body.providers().any(|(_, id)| id == local);
		let subject = if provider {
			"The provided place".to_string()
		} else if name.is_empty() {
			"This argument".to_string()
		} else {
			format!("`{name}`")
		};
		let repair = if provider {
			"Provide a valid place before this call"
		} else if name.is_empty() {
			"Evaluate it after the change"
		} else if body.facts.references.known[&local].mutable {
			"Move it with `reuse`"
		} else {
			"Use it before the change, or bind its place again with `use`"
		};
		self.error(
			code,
			format!(
				"{subject} {reason} by {operation} on line {}. {repair}",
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
		change: &Change,
	) {
		if matches!(change, Change::Capacity) {
			return;
		}
		let leaves = matches!(change, Change::Element);
		let payload = matches!(change, Change::Payload)
			|| !leaves
				&& body
					.facts
					.references
					.known
					.get(&local)
					.is_some_and(|binding| {
						binding.targets.iter().any(|target| {
							target.path.len() == path.len()
								&& target.owning_edge == Some(path.len())
								&& overlaps(&target.path, path)
						})
					});
		let replaces = matches!(change, Change::Assign | Change::Replace | Change::Payload);
		let written = self.field_type(path);
		// A write to an unclear or deeper place loses only a selection that the
		// written value can contain.
		let owns = |storage: Type| {
			let selected = self.types.members(&storage);
			written.is_none_or(|ty| self.types.contains_type([ty], |ty| selected.contains(&ty)))
		};
		let mut forgotten = Vec::new();
		for (&alias, reference) in &mut body.facts.references.known {
			if reference.invalid.is_some()
				|| reference.designation == Designation::Absent
				|| reference.root != root
			{
				continue;
			}
			let is_union = matches!(
				body.locals[alias.0 as usize].value_type,
				Some(Type::Union(_))
			);
			let mut forget = false;
			for target in reference.targets.iter() {
				if !overlaps(path, &target.path) {
					continue;
				}
				let forgets =
					alias != local && !(payload && is_union && target.path.len() == path.len());
				if let Some(depth) = unclear(path, &target.path) {
					if owns(reference.storage)
						&& target.owning_edge.is_some_and(|edge| edge >= depth)
					{
						reference.invalid = Some(Invalidation {
							operation: span,
							possible: true,
						});
						break;
					}
					forget |= forgets;
					continue;
				}
				if path.len() > target.path.len() && !target.descendants {
					continue;
				}
				if !leaves
					&& matches!(path.last(), Some(PathStep::Index(..)))
					&& target.path.get(path.len() - 1..).is_some_and(|remaining| {
						remaining.iter().all(|p| matches!(p, PathStep::View(..)))
					}) {
					continue;
				}
				let remaining = target.path.get(path.len()..).unwrap_or_default();
				// A store through the payload leaves the enclosing optional in place.
				let keeps_payload = payload
					&& target.owning_edge == Some(path.len())
					&& !matches!(
						remaining.first(),
						Some(PathStep::Index(..) | PathStep::View(..))
					);
				if !keeps_payload
					&& (change.invalidates(target, path.len())
						|| target.descendants
							&& alias != local
							&& replaces
							&& owns(reference.storage))
				{
					reference.invalid = Some(Invalidation {
						operation: span,
						possible: false,
					});
					break;
				}
				forget |= forgets && (remaining.is_empty() || replaces);
			}
			if forget {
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
pub(crate) fn owner_path(path: &[PathStep]) -> Option<&[PathStep]> {
	Some(&path[..last_index(path)?])
}

fn view_extent(mut value: &Expression) -> Option<(Integer, Integer)> {
	while let ExpressionKind::Sequence(block) = &value.kind {
		value = block.result.as_deref()?;
	}
	let ExpressionKind::Slice(args) = &value.kind else {
		return None;
	};
	if let (ExpressionKind::Integer(a), ExpressionKind::Integer(b)) = (&args[1].kind, &args[2].kind)
	{
		Some((*a, *b))
	} else {
		None
	}
}

fn last_index(path: &[PathStep]) -> Option<usize> {
	path.iter()
		.rposition(|step| matches!(step, PathStep::Index(..) | PathStep::View(..)))
}

fn same_choice(left: Option<&Rc<Vec<Target>>>, right: Option<&Rc<Vec<Target>>>) -> bool {
	left.zip(right).is_some_and(|(a, b)| Rc::ptr_eq(a, b))
}

impl Body<'_> {
	/// The name of this body that designates the longest part of a path before its last step, and
	/// the length of this part. An index on the way can have changed since, so only a name says
	/// which item it was.
	pub(crate) fn name_on_way(
		&self,
		root: LocalId,
		steps: &[PathStep],
	) -> Option<(LocalId, usize)> {
		let needed = last_index(steps).map_or(1, |last| last + 1);
		let references = self.facts.references.known.iter();
		let references = references.filter_map(|(&local, reference)| {
			let [target] = reference.targets.as_slice() else {
				return None;
			};
			let is_usable = reference.invalid.is_none() && !self.access.views.contains_key(&local);
			(is_usable && reference.root == root).then_some((local, &target.path))
		});
		let items = self.iterations.iter().flat_map(|loops| loops.items(root));
		(references.chain(items))
			.filter(|(_, path)| (needed..steps.len()).contains(&path.len()))
			.filter(|(_, path)| same_path(path, &steps[..path.len()]))
			.map(|(local, path)| (local, path.len()))
			.max_by_key(|&(_, length)| length)
	}

	/// The nearest collection must agree on every incoming path. When two
	/// names each have a choice, compare alternatives only if both still
	/// refer to the very same choice, not two independent branch outcomes.
	pub(crate) fn proves_owner(
		&self,
		types: &Types,
		owner: LocalId,
		prefix: &[PathStep],
		local: LocalId,
		suffix: &[PathStep],
	) -> bool {
		let (root, expected) = self.expand_paths(types, owner, prefix);
		let (base, selected) = self.expand_paths(types, local, suffix);
		if root != base {
			return false;
		}
		let matches = |path: &FieldPath, prefix: &FieldPath| {
			owner_path(path).is_some_and(|steps| same_path(steps, prefix))
		};
		if let [prefix] = expected.as_slice() {
			return selected.iter().all(|path| matches(path, prefix));
		}
		let refs = &self.facts.references;
		same_choice(
			refs.known.get(&owner).map(|r| &r.targets),
			refs.owner_choice(local, suffix),
		) && expected.len() == selected.len()
			&& selected
				.iter()
				.zip(&expected)
				.all(|(path, prefix)| matches(path, prefix))
	}
}

fn same_owner(first: &Reference, next: &Reference) -> bool {
	if first.root != next.root {
		return false;
	}
	let same = |a: &Target, b: &Target| match (owner_path(&a.path), owner_path(&b.path)) {
		(Some(a), Some(b)) => same_path(a, b),
		(None, None) => true,
		_ => false,
	};
	if same_choice(first.owner_choice.as_ref(), next.owner_choice.as_ref())
		&& first.targets.len() == next.targets.len()
	{
		return first
			.targets
			.iter()
			.zip(next.targets.iter())
			.all(|(a, b)| same(a, b));
	}
	first
		.targets
		.iter()
		.chain(next.targets.iter())
		.all(|target| same(&first.targets[0], target))
}

/// Whether a call gives the place, or what holds it.
pub(crate) fn returns_selection(mut value: &Expression) -> bool {
	loop {
		match &value.kind {
			ExpressionKind::Index {
				input: Some(IndexInput::Returned { .. }),
				..
			} => return true,
			ExpressionKind::Field { object, .. } | ExpressionKind::Index { array: object, .. } => {
				value = object
			}
			_ => return false,
		}
	}
}

fn same_projection(left: &[PathStep], right: &[PathStep]) -> bool {
	left.len() == right.len()
		&& left.iter().zip(right).all(|(a, b)| {
			matches!(
				(a, b),
				(PathStep::Index(..), PathStep::Index(..))
					| (PathStep::View(..), PathStep::View(..))
			) || a == b
		})
}

/// Whether two values are the same number, whatever it is.
pub(crate) fn same_position(left: Side, right: Side) -> bool {
	let is_exact = |side: Side| side.interval.minimum == side.interval.maximum;
	left.origin.is_some() && left.origin == right.origin
		|| is_exact(left) && left.interval == right.interval
}

fn same_path(left: &[PathStep], right: &[PathStep]) -> bool {
	left.len() == right.len()
		&& left
			.iter()
			.zip(right)
			.all(|(left, right)| match (left, right) {
				(PathStep::Index(_, a), PathStep::Index(_, b)) => {
					match (a.position(), b.position()) {
						(Some(x), Some(y)) if same_position(x, y) => true,
						_ => a == b || crate::tables::same_literal(&a.operand, &b.operand),
					}
				}
				_ => left == right,
			})
}
