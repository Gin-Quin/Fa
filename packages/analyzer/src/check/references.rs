//! The reference checker (advanced brief §4–§5): `use`, `mutable use`,
//! `reuse`, and the validity of local references along the flow.
//!
//! - `use x = place` declares an alias of a place (`aliases`): reads and
//!   writes of `x` are reads and writes of the place, and its state in the
//!   flow (`FlowState::refs`) is valid.
//! - An effect (`effects.rs`) invalidates the references it may reach:
//!   `invalidates P` those that may designate `P` or below, `mutates P`
//!   those strictly below `P` through an element of a collection or a
//!   string (an owning edge, §5.5).
//! - A use of an invalidated reference is `REF001`, of one invalidated on
//!   some paths only (after a branch, a loop) `REF002`. `use x` again in
//!   the same scope is allowed only then (`REF003` otherwise).
//! - `reuse x = place` moves a `mutable use` (`REF005` for anything else)
//!   and makes it valid again.
//! - A reference bound from a lookup that may find nothing, or reseated
//!   with `reuse x = none`, may designate nothing (`RefState::absent`)
//!   until a narrowing proves it present: a write through it is `REF022`.

use std::sync::Arc;

use smallvec::SmallVec;

use crate::analysis::NodeFlags;
use crate::check::Walker;
use crate::check::conditional::Condition;
use crate::check::effects::Assigns;
use crate::diagnostics::codes::advanced::{
	REF001, REF002, REF003, REF004, REF005, REF006, REF007, REF011, REF012, REF022, REF023,
};
use crate::flow::Step;
use crate::flow::refs::RefState;
use crate::ids::{NodeId, PlaceId, SymbolId, TypeId};
use crate::symbols::{DeclState, Resolution, Symbol, SymbolKind};
use crate::syntax::{self, Name, NodeList, View};
use crate::types::{CollKind, TypeKind};

/// A reference held from where it is evaluated to where it is used
/// ([`Walker::hold`]).
pub(crate) struct Held {
	/// The evaluated expression.
	node: NodeId,
	/// Its row in `FlowState::refs`: the symbol of a name, or the symbol
	/// with no name declared by `node`.
	symbol: SymbolId,
	/// The operation that replaced the variable it was loaded from.
	replaced: Option<NodeId>,
}

/// What an expression does with its operands ([`Walker::open_operands`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
	/// Its children are not the operands of one operation.
	Nothing,
	/// Reads its operands when it runs.
	Reads,
	/// A literal: its items are stored when they are evaluated, but the
	/// values spread in it (`Walker::spread_values`); a template: each part
	/// is converted to its text when it is evaluated.
	Stores,
	/// A call of the callee: a member holds its receiver.
	Call(NodeId),
	/// Its operands are used: what is checked now is not one of them.
	Released,
}

/// The operation of an expression being checked and the operands it read.
pub(crate) struct Operands {
	operation: Operation,
	/// The length of `Walker::held` when it opened.
	mark: u32,
	/// Where its operands read and not held yet start in
	/// `Walker::pending_operands`.
	pending: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReferenceReach {
	Owned,
	ReadOnly,
}

impl Walker<'_> {
	// ── declaring references ──────────────────────────────────────────────

	/// `use name = place` and `mutable use name = place`.
	pub(super) fn check_use(
		&mut self,
		n: NodeId,
		name: Name,
		annotation: Option<NodeId>,
		value: NodeId,
		mutable: bool,
	) -> TypeId {
		// `use c = std.c` (foreign.rs)
		if !mutable && let Some(ty) = self.check_std_c_use(n, name, value) {
			return ty;
		}
		// `use Component = react.Component`: a name alias (D14, modules.rs)
		if !mutable && self.is_module_path(value) {
			return self.check_use_alias(n, name, value);
		}
		let declared = annotation.map(|annotation| self.check_reference_type_expr(annotation));
		let actual = self.check(value, declared);
		if let Some(declared) = declared {
			self.sink(value, actual, declared);
		}
		let place = self.reference_place(value);
		let mut origins = self.reference_origins(value);
		let kind = if mutable {
			SymbolKind::MutableUse
		} else {
			SymbolKind::Use
		};
		self.memo(n, |w| {
			if place.is_none() && !w.s.types.is_recovering(actual) {
				let tree = Arc::clone(&w.tree);
				let keyword = if mutable { "mutable use" } else { "use" };
				w.report_not_a_place(value, keyword, tree.name(name));
			}
			// a collection that owner fields point into (REL016, relations.rs)
			w.check_owned_collection_alias(value);
			if !name.is_empty() {
				// the place's declared type: a narrowing is a fact of the
				// alias, gone when the place changes (`box.value = none`)
				let ty = declared.unwrap_or_else(|| {
					place
						.and_then(|place| w.alias_place_type(place, value))
						.filter(|&ty| w.s.types.satisfies(actual, ty))
						.unwrap_or_else(|| w.s.types.widen(actual))
				});
				let symbol = w.declare_reference(n, name, kind);
				let entry = w.a.symbols.symbol_mut(symbol);
				entry.ty = ty;
				entry.state = DeclState::Sequential;
				if place.is_none() {
					w.refused_write_roots.insert(symbol);
				}
			}
			TypeId::VOID
		});
		self.set_flag(value, NodeFlags::PLACE);
		let Some(symbol) = self.a.symbols.symbol_of_decl(n) else {
			return TypeId::VOID;
		};
		// declaring the name again: only over an invalidated `use`
		self.check_declared_again(n, name, symbol);
		if let Some(place) = place {
			let place = self.designated_payload(place, &mut origins, declared, value);
			self.bind_reference(symbol, place, origins, value);
			if self.body.flow.reachable {
				// the narrowing of the place, as a fact of the alias
				let declared_ty = self.a.symbols.symbol(symbol).ty;
				let narrowed = self.s.types.widen(actual);
				if annotation.is_none()
					&& narrowed != declared_ty
					&& self.is_union_like(declared_ty)
					&& !self.s.types.is_recovering(narrowed)
					&& self.s.types.satisfies(narrowed, declared_ty)
				{
					let own = self.places.symbol(symbol);
					let mut state = std::mem::take(&mut self.body.flow);
					self.narrow_place_in(&mut state, own, declared_ty, narrowed, n);
					self.body.flow = state;
				}
			}
		}
		TypeId::VOID
	}

	/// Below a narrowed receiver the path can lack the intermediate
	/// payload step. The final field still has its declared optional type.
	fn alias_place_type(&self, place: PlaceId, value: NodeId) -> Option<TypeId> {
		self.projected_place_type(place, true).or_else(|| {
			let ty = self.declared_type_of(value);
			self.has_none(ty).then_some(ty)
		})
	}

	/// A non-optional annotation or a reseat to a non-optional type
	/// designates the present payload, just like a `when … as` binding.
	fn designated_payload(
		&mut self,
		place: PlaceId,
		origins: &mut [PlaceId],
		expected: Option<TypeId>,
		value: NodeId,
	) -> PlaceId {
		if expected.is_some_and(|ty| !self.has_none(ty))
			&& self
				.alias_place_type(place, value)
				.is_some_and(|ty| self.has_none(ty))
		{
			let actual = self.type_of(value);
			for origin in origins {
				*origin = self.places.child(*origin, Step::Payload(actual));
			}
			return self.places.child(place, Step::Payload(actual));
		}
		place
	}

	/// Makes `symbol` a valid reference to `place`, the place of the
	/// evaluated expression `value` (`origins`: its places): what `use symbol
	/// = value` declares, and what [`Walker::hold`] holds without a name.
	fn bind_reference(
		&mut self,
		symbol: SymbolId,
		place: PlaceId,
		origins: Vec<PlaceId>,
		value: NodeId,
	) {
		self.aliases.insert(symbol, place);
		if !self.body.flow.reachable {
			return;
		}
		let origins_id = self.evaluated_origin_id(value);
		let evaluated = self.facts.origins.get(origins_id);
		let state = self.facts.refs.state(RefState {
			opaque: evaluated.opaque,
			bounds: evaluated.bounds.iter().copied().collect(),
			readonly: evaluated.readonly,
			absent: evaluated.absent,
			places: origins.iter().copied().collect(),
			..RefState::valid(place)
		});
		self.body.flow.set_ref_state(symbol, state);
		self.note_alias_places(symbol, &origins);
		self.note_alias_places(symbol, &[place]);
		self.bind_reference_identity(symbol, value);
	}

	// ── holding references ────────────────────────────────────────────────

	/// Holds the evaluated `value` until [`Walker::release`], where it is
	/// used: `rows[0]` in `rows[0][f()] = 7` (until the store) and in
	/// `show(rows[0], f())` (until the call) are what `use step = rows[0]`
	/// is until `step` is read. A name that designates a reference is asked
	/// its own state again there; anything else is a reference with no name,
	/// declared as `use` declares one, so whatever invalidates a `use`
	/// invalidates it. A variable written as itself is held when `loaded`.
	pub(crate) fn hold(&mut self, value: NodeId, loaded: bool) {
		let node = self.strip_groups(value);
		if self.held.last().is_some_and(|held| held.node == node) {
			return;
		}
		if matches!(self.view(node), View::Name(_)) {
			if let Resolution::Local(symbol) = self.a.resolution(node)
				&& self.body.flow.ref_state(symbol).is_some()
			{
				return self.held.push(Held {
					node,
					symbol,
					replaced: None,
				});
			}
			if !loaded {
				return;
			}
		}
		let origins = self.reference_origins(value);
		self.hold_places(node, origins, self.type_of(value));
	}

	/// [`Walker::hold`] of what is not a named reference: the reference with
	/// no name that `node` declares, to `places` (none: a value that
	/// references nothing is not held).
	fn hold_places(&mut self, node: NodeId, places: Vec<PlaceId>, ty: TypeId) {
		let Some(&place) = places.first().filter(|_| self.body.flow.reachable) else {
			return;
		};
		let symbol = match self.unnamed.get(&node) {
			Some(&symbol) => symbol,
			None => {
				let name = self.s.types.syms.intern("");
				let symbol = Symbol::new(name, SymbolKind::Use, node, self.span(node));
				let symbol = self.a.symbols.unnamed(symbol);
				self.unnamed.insert(node, symbol);
				symbol
			}
		};
		self.a.symbols.symbol_mut(symbol).ty = ty;
		self.bind_reference(symbol, place, places, node);
		self.held.push(Held {
			node,
			symbol,
			replaced: None,
		});
	}

	/// The use of the references held since `mark`, which are let go: the
	/// first one invalidated since its evaluation is reported, a named one
	/// as at any read (`REF001`), an unnamed one or a replaced variable at
	/// the operation that did it (`REF013`), with the fix of computing that
	/// operation first.
	pub(crate) fn release(&mut self, mark: usize) {
		let mut reported = !self.body.flow.reachable;
		while self.held.len() > mark {
			let held = self.held.remove(mark);
			let unnamed = self.a.symbols.symbol(held.symbol).decl_node == held.node;
			let state = self.body.flow.ref_state(held.symbol);
			let invalidated = state.and_then(|state| self.facts.refs.get(state).invalidated);
			if unnamed {
				self.body.flow.refs.retain(|entry| entry.0 != held.symbol);
			} else if invalidated.is_none() {
				// flushed while held: a read, conditional on the `watch` blocks
				self.check_reference_valid(held.node, held.symbol, None);
			}
			if reported {
				continue;
			}
			let (by, verb, condition) = match (invalidated, held.replaced) {
				(Some((by, true)), _) => (by, "may invalidate", None),
				(Some((by, false)), _) => (by, "invalidates", None),
				(None, Some(by)) => (by, "may replace what holds", None),
				(None, None)
					if unnamed
						&& let Some(state) = state
						&& let Some(by) = self.facts.refs.get(state).flushed =>
				{
					(
						by,
						"may invalidate",
						Some(Condition::Flushed(held.symbol, state)),
					)
				}
				_ => continue,
			};
			reported = condition.is_none();
			if !unnamed && invalidated.is_some() {
				self.check_reference_valid(held.node, held.symbol, None);
				continue;
			}
			let message = format!(
				"{} (line {}) {verb} `{}`, which is evaluated before it and used after it: compute the operation first with `let`",
				self.invalidation_text(by),
				self.line_of(by),
				self.tree.text(held.node.index())
			);
			let diagnostic =
				self.diagnostic(&crate::diagnostics::codes::advanced::REF013, by, message);
			self.report_when(None, diagnostic, condition);
		}
	}

	/// The operation `n` may assign `place` or what is below it (`assigns`:
	/// an assignment, a `reuse`, a function that does one): a held reference
	/// that designates such a place or goes through it was loaded before,
	/// and is stale. An index or a key that only may be the same is another.
	pub(crate) fn assign_held(&mut self, place: PlaceId, n: NodeId, assigns: Assigns) {
		if self.held.is_empty() || assigns == Assigns::Nothing {
			return;
		}
		let below = assigns == Assigns::Below;
		let variable = self.place_symbol(place);
		let assigned = self.canonical_reference_place(place);
		let prefix = self.place_steps(assigned);
		for index in 0..self.held.len() {
			let symbol = self.held[index].symbol;
			let places = match self.body.flow.ref_state(symbol) {
				Some(state) => self.facts.refs.get(state).places.to_vec(),
				None => Vec::new(),
			};
			// a `reuse` moves the reference the expression starts from
			let mut through = !below
				&& prefix.is_empty()
				&& variable.is_some()
				&& self.root_symbol(self.held[index].node) == variable;
			for designated in places {
				let designated = self.canonical_reference_place(designated);
				let steps = self.place_steps(designated);
				through |= self.places.get(designated).root == self.places.get(assigned).root
					&& steps.starts_with(&prefix)
					&& !(below && steps.len() == prefix.len());
			}
			if through {
				self.held[index].replaced.get_or_insert(n);
			}
		}
	}

	/// Opens the operation of the expression being checked (`view`): until
	/// [`Walker::close_operands`], every expression checked is one of its
	/// operands, whoever walks them. An operand is held from its evaluation
	/// to the operation ([`Walker::before_operand`]), but one that is stored
	/// or loaded when it is evaluated, and the children of what is not one
	/// operation (control flow, a body, a short-circuit, a binding, an
	/// assignment, whose target holds its own steps: `held_target`). A leaf
	/// opens nothing (false).
	#[inline]
	pub(super) fn open_operands(&mut self, view: &View<'_>) -> bool {
		let operation = match *view {
			View::Integer(_)
			| View::Float(_)
			| View::BigInt(_)
			| View::Boolean(_)
			| View::None
			| View::String(_)
			| View::Name(_)
			| View::ImplicitMember(_)
			| View::EmptyGroup
			| View::Continue
			| View::Error => return false,
			View::Module { .. }
			| View::Block { .. }
			| View::Do(_)
			| View::If { .. }
			| View::When { .. }
			| View::While { .. }
			| View::WhileLet { .. }
			| View::For { .. }
			| View::Loop(_)
			| View::Watch(_)
			| View::Test { .. }
			| View::Function { .. }
			| View::Lambda { .. }
			| View::Catch { .. }
			| View::Logic { .. }
			| View::Fallback { .. }
			| View::Declaration { .. }
			| View::Use { .. }
			| View::Reuse { .. }
			| View::Assignment { .. }
			| View::CompoundAssignment { .. }
			| View::UpdateFields { .. }
			| View::Destructuring { .. } => Operation::Nothing,
			View::Array { items }
			| View::Tuple { items }
			| View::Object { items }
			| View::TypedObject { members: items, .. } => {
				for item in items.iter() {
					if let View::Spread(value) = self.view(item) {
						self.spread_values.insert(value);
					}
				}
				Operation::Stores
			}
			View::Template { .. } => Operation::Stores,
			View::Call { callee, .. } => Operation::Call(callee),
			_ => Operation::Reads,
		};
		self.operands.push(Operands {
			operation,
			mark: self.held.len() as u32,
			pending: self.pending_operands.len() as u32,
		});
		true
	}

	/// Holds the operands read so far when `n`, the next one, can run code.
	#[inline]
	pub(super) fn before_operand(&mut self, n: NodeId) {
		let Some(&Operands {
			operation, pending, ..
		}) = self.operands.last()
		else {
			return;
		};
		if self.pending_operands.len() as u32 == pending || self.runs_nothing(n, true) {
			return;
		}
		let operands: SmallVec<[NodeId; 4]> =
			self.pending_operands.drain(pending as usize..).collect();
		for operand in operands {
			// a copy is a fresh value: it designates nothing
			if matches!(self.view(self.strip_groups(operand)), View::Copy(_)) {
				continue;
			}
			match operation {
				Operation::Call(callee) if callee == operand => self.hold_receiver(callee),
				_ => self.hold(operand, true),
			}
		}
	}

	/// `n`, just checked, is read by its operation unless it is stored when
	/// it is evaluated (an item of a literal but a spread one, a `copy`) or
	/// loaded (its type [`Walker::is_loaded`]). A callee that is a member
	/// is its receiver.
	#[inline]
	pub(super) fn after_operand(&mut self, n: NodeId) {
		let Some(frame) = self.operands.last() else {
			return;
		};
		let read = match frame.operation {
			Operation::Nothing | Operation::Released => false,
			Operation::Stores => self.spread_values.contains(&n),
			Operation::Call(callee)
				if callee == n
					&& matches!(
						self.view(self.strip_groups(n)),
						View::Access { .. } | View::OptionalAccess { .. }
					) =>
			{
				true
			}
			_ => !self.is_loaded(self.type_of(n)),
		};
		if read && self.body.flow.reachable {
			self.pending_operands.push(n);
		}
	}

	/// Closes the operation opened last: its operands are used.
	#[inline]
	pub(super) fn close_operands(&mut self) {
		if let Some(frame) = self.operands.pop() {
			self.pending_operands.truncate(frame.pending as usize);
			if frame.operation != Operation::Released && self.held.len() > frame.mark as usize {
				self.release(frame.mark as usize);
			}
		}
	}

	/// The operation being checked runs now, before its own effects (a call):
	/// its operands are used.
	pub(crate) fn release_operands(&mut self) {
		if let Some(frame) = self.operands.last_mut() {
			frame.operation = Operation::Released;
			let (mark, pending) = (frame.mark as usize, frame.pending as usize);
			self.pending_operands.truncate(pending);
			self.release(mark);
		}
	}

	/// What [`Walker::restore_operands`] returns to: the operands read so far.
	pub(crate) fn operands_snapshot(&self) -> (usize, SmallVec<[NodeId; 2]>) {
		let start = self
			.operands
			.last()
			.map_or(0, |frame| frame.pending as usize);
		(
			self.held.len(),
			self.pending_operands[start..].iter().copied().collect(),
		)
	}

	/// Checks the operands after `snapshot` again (a call whose lambdas are
	/// checked in a second round): what they held is let go.
	pub(crate) fn restore_operands(&mut self, snapshot: &(usize, SmallVec<[NodeId; 2]>)) {
		self.held.truncate(snapshot.0);
		let start = self
			.operands
			.last()
			.map_or(0, |frame| frame.pending as usize);
		self.pending_operands.truncate(start);
		self.pending_operands.extend_from_slice(&snapshot.1);
	}

	/// Whether a value of `ty` is loaded whole when it is evaluated, leaving
	/// nothing in its place to view: a flat value with no field, a union of
	/// such values but `none` (`1 | 2 | 3`). Proved natively with the leak
	/// check at -O0 and -O3 (`design/decisions.md`): an optional and a
	/// function are not loaded.
	pub(super) fn is_loaded(&self, ty: TypeId) -> bool {
		match self.s.types.kind(ty) {
			TypeKind::Union(list) => {
				// Different kinds or widths keep a boxed tag and payload.
				let members = self.s.types.list_items(list);
				let first = members.first().and_then(|&ty| self.s.types.as_int(ty));
				first.is_some_and(|first| {
					members.iter().all(|&member| {
						self.s
							.types
							.as_int(member)
							.is_some_and(|item| item.storage == first.storage)
					})
				})
			}
			TypeKind::Object(_) => self.s.types.fields_of(ty).is_empty(),
			_ => self.is_flat(ty),
		}
	}

	/// Holds the receiver of a method call until the call: `rows[0]` in
	/// `rows[0].push(f())` and in `rows[0]?.push(f())`; another callee is
	/// held itself (`actions[0](f())`).
	fn hold_receiver(&mut self, callee: NodeId) {
		let callee = self.strip_groups(callee);
		let (View::Access { target, members } | View::OptionalAccess { target, members }) =
			self.view(callee)
		else {
			return self.hold(callee, true);
		};
		let members: Vec<NodeId> = members.iter().collect();
		match members.split_last() {
			Some((_, receiver @ [.., last])) => {
				let places = self.access_places(target, receiver);
				self.hold_places(callee, places, self.type_of(*last));
			}
			_ => self.hold(target, true),
		}
	}

	/// Evaluates the target of an assignment (`place`) and holds its steps
	/// until the store, the [`Walker::release`] of the mark returned, when a
	/// later step or `value` can run code: the container of each step
	/// (`check_root_place`), then the place itself, but the entry a `plain`
	/// `=` may add to a map (its map is held).
	pub(crate) fn held_target<Place>(
		&mut self,
		target: NodeId,
		value: NodeId,
		plain: bool,
		place: impl FnOnce(&mut Self) -> Place,
	) -> (Place, usize) {
		let mark = self.held.len();
		let holds = !(self.runs_nothing(target, true) && self.runs_nothing(value, true));
		let outer = std::mem::replace(&mut self.holding, holds);
		let place = place(self);
		self.holding = outer;
		let inserts = plain
			&& matches!(self.view(self.strip_groups(target)), View::Index { target: map, .. }
				if self.map_key(self.type_of(self.strip_groups(map))).is_some());
		if holds && !inserts {
			self.hold(target, false);
		}
		(place, mark)
	}

	/// A slice is a range view, not a replaceable collection header. Item
	/// writes add an index step and therefore remain ordinary assignments.
	pub(super) fn is_slice_assignment_target(&self, target: NodeId) -> bool {
		let target = self.strip_groups(target);
		let slice_place = |place| {
			let entry = self.places.get(place);
			if matches!(entry.step, Some(Step::Index(_)))
				&& self.type_of(target) == TypeId::BYTES
				&& entry.parent.and_then(|parent| self.place_type(parent)) == Some(TypeId::BYTES)
			{
				return true;
			}
			matches!(
				self.places.get(place).step,
				Some(Step::All | Step::Range(..) | Step::Characters)
			)
		};
		match self.view(target) {
			View::Name(_) => self.reference_target_matches(target, slice_place),
			View::Index {
				target: owner,
				index,
			} => {
				self.type_of(self.strip_groups(index)) == TypeId::RANGE
					&& matches!(
						self.s.types.kind(self.type_of(self.strip_groups(owner))),
						TypeKind::Collection(CollKind::Array, ..)
							| TypeKind::Bytes
							| TypeKind::String
							| TypeKind::StringLit(_)
					)
			}
			_ => false,
		}
	}

	fn reference_target_matches(
		&self,
		target: NodeId,
		mut matches: impl FnMut(PlaceId) -> bool,
	) -> bool {
		let Resolution::Local(symbol) = self.a.resolution(self.strip_groups(target)) else {
			return false;
		};
		if let Some(state) = self.body.flow.ref_state(symbol) {
			return self
				.facts
				.refs
				.get(state)
				.places
				.iter()
				.copied()
				.any(|mut place| {
					for _ in 0..=self.reference_parameters.len() {
						if matches(place) {
							return true;
						}
						let Some(owner) = self
							.places
							.get(place)
							.parent
							.is_none()
							.then(|| self.place_symbol(place))
							.flatten()
							.and_then(|symbol| self.reference_parameters.get(&symbol))
						else {
							return false;
						};
						place = *owner;
					}
					false
				});
		}
		self.aliases.get(&symbol).copied().is_some_and(&mut matches)
	}

	/// A String's units are read-only, including through aliases of a unit.
	pub(super) fn is_string_item_assignment_target(&self, target: NodeId) -> bool {
		let target = self.strip_groups(target);
		match self.view(target) {
			View::Index {
				target: owner,
				index,
			} => {
				self.type_of(self.strip_groups(index)) != TypeId::RANGE
					&& crate::builtins::strings::is_string_like(
						&self.s.types,
						self.type_of(self.strip_groups(owner)),
					)
			}
			View::Name(_) => self.reference_target_matches(target, |place| {
				let place = self.places.get(place);
				matches!(place.step, Some(Step::Index(_)))
					&& place
						.parent
						.and_then(|p| self.place_type(p))
						.is_some_and(|ty| {
							crate::builtins::strings::is_string_like(&self.s.types, ty)
						})
			}),
			_ => false,
		}
	}

	/// Check both selection and calls: saving a bound method must not make
	/// a structural operation on a view legal. This runs on every flow visit.
	pub(super) fn reject_slice_structural_method(&mut self, callee: NodeId) -> bool {
		let callee = self.strip_groups(callee);
		let View::Access { members, .. } = self.view(callee) else {
			return false;
		};
		let Some(member) = members.last() else {
			return false;
		};
		let Resolution::Builtin(builtin) = self.a.resolution(member) else {
			return false;
		};
		let path = crate::builtins::get(builtin).path;
		if !matches!(
			path,
			"String#reserve"
				| "Array#push"
				| "Array#insert"
				| "Array#delete"
				| "Array#take"
				| "Array#pop"
				| "Array#clear"
				| "Array#reserve"
				| "Array#deleteWhere"
		) {
			return false;
		}
		let Some(receiver) = self.callee_receiver_node(callee) else {
			return false;
		};
		if !self.is_slice_assignment_target(receiver) {
			return false;
		}
		let diagnostic = self.diagnostic(
			&crate::diagnostics::codes::advanced::REF016,
			callee,
			"a slice view has no structural operations: change the owner, then `reuse` the view",
		);
		self.report_flow(diagnostic);
		true
	}

	/// A reference annotation, optionally parenthesized/optional. Containers
	/// of references are storage, not a dependent reference parameter/result.
	pub(super) fn reference_annotation(&self, n: NodeId) -> Option<NodeId> {
		match self.view(n) {
			View::Group(inner) | View::Optional(inner) => self.reference_annotation(inner),
			View::RefType { owner, .. } => Some(owner),
			_ => None,
		}
	}

	/// The portable collection path of an explicitly borrowed result/parameter.
	pub(super) fn reference_contract(&mut self, annotation: NodeId) -> Option<crate::ids::PathId> {
		let owner = self.reference_annotation(annotation)?;
		let mut type_nodes = vec![owner];
		while let Some(node) = type_nodes.pop() {
			self.set_flag(node, NodeFlags::TYPE_EXPR);
			type_nodes.extend(syntax::children(&self.tree, node));
		}
		let mut root = self.strip_groups(owner);
		while let View::Access { target, .. } = self.view(root) {
			root = self.strip_groups(target);
		}
		let allowed = if let View::Name(name) = self.view(root) {
			let sym = self.s.types.syms.intern(self.tree.name(name));
			self.a
				.symbols
				.lookup(self.body.scope, sym)
				.is_some_and(|symbol| {
					let entry = self.a.symbols.symbol(symbol);
					matches!(
						entry.kind,
						SymbolKind::Parameter { .. } | SymbolKind::SelfParameter
					) && entry.scope == self.body.scope
						|| self.declared_outside_functions(symbol)
				})
		} else {
			false
		};
		let path = if allowed {
			self.signature_path(owner).filter(|(_, ty)| {
				matches!(
					self.s.types.kind(*ty),
					TypeKind::Collection(..) | TypeKind::String | TypeKind::Bytes
				)
			})
		} else {
			None
		};
		if path.is_none() && self.reported_once.insert((owner, "REF008")) {
			let text = self.tree.text(owner.index()).to_string();
			let mut context_node = self.a.symbols.scope(self.body.scope).owner;
			let function = loop {
				if let Some(symbol) = self.a.symbols.symbol_of_decl(context_node)
					&& self.a.symbols.symbol(symbol).kind == SymbolKind::Function
				{
					break Some(
						self.s
							.types
							.syms
							.resolve(self.a.symbols.symbol(symbol).name)
							.to_string(),
					);
				}
				let Some(parent) = self.parent(context_node) else {
					break None;
				};
				context_node = parent;
			};
			let context = function
				.map(|name| format!(" of `{name}`"))
				.unwrap_or_else(|| " of this function".into());
			let diagnostic = self.diagnostic(&crate::diagnostics::codes::advanced::REF008, owner,
				format!("`{text}` must name a collection or string reached from a parameter{context} or a module-level value: pass `{text}` as a parameter of this function, then return a reference into it"));
			self.report(diagnostic);
		}
		path.map(|(path, _)| {
			let (data, steps) = self.s.types.path_data(path);
			if data.root == crate::types::PathRoot::SelfParam {
				let steps = steps.to_vec();
				self.s.types.path(crate::types::PathRoot::Param(0), &steps)
			} else {
				path
			}
		})
	}

	/// The flow place of that collection in the function's own scope.
	pub(super) fn reference_return_owner(&mut self, returns: NodeId) -> Option<PlaceId> {
		let owner = self.reference_annotation(returns)?;
		self.reference_contract(returns)?;
		self.quiet += 1;
		self.check(owner, None);
		self.quiet -= 1;
		self.place_of(owner)
	}

	pub(super) fn reference_is_fresh(&mut self, value: NodeId, owner: Option<PlaceId>) -> bool {
		let Some(owner) = owner else {
			return false;
		};
		let owner = self.canonical_reference_place(owner);
		let depth = self.place_steps(owner).len();
		if self.evaluated_origins(value).owned {
			return false;
		}
		let places = self.evaluated_origins(value).places.clone();
		places.into_iter().all(|place| {
			let place = self.canonical_reference_place(place);
			self.may_be_at_or_below(place, owner)
				&& matches!(
					self.place_steps(place).get(depth),
					Some(Step::Index(crate::flow::Identity::Fresh(_)))
				)
		})
	}

	fn bind_reference_identity(&mut self, symbol: SymbolId, value: NodeId) {
		let mut value = self.strip_groups(value);
		while let View::Try(inner) = self.view(value) {
			value = self.strip_groups(inner);
		}
		let captured = self
			.root_symbol(value)
			.and_then(|root| self.captured_origin(root));
		self.body.flow.bind_copied_reference(symbol, captured);
		let source = match self.view(value) {
			View::Name(_) => match self.a.resolution(value) {
				Resolution::Local(source) if self.body.flow.ref_state(source).is_some() => {
					Some(source)
				}
				_ => None,
			},
			_ => None,
		};
		self.body.flow.bind_reference_alias(symbol, source);
	}

	/// Reference origins use the same flow places as effects and calls.
	pub(super) fn reference_origins(&mut self, value: NodeId) -> Vec<PlaceId> {
		if let Some(id) = self.recorded_origin_id(value) {
			return self
				.facts
				.origins
				.get(id)
				.places
				.clone()
				.into_iter()
				.map(|place| self.reference_field_target(place))
				.collect();
		}
		self.ensure_builtin_reference(value);
		self.places_of(value)
			.into_iter()
			.map(|place| self.reference_field_target(place))
			.collect()
	}

	/// The result must cross an element of its declared owner. Metadata such
	/// as `values.length` is below the collection but is not an owned element.
	fn reference_is_inside(&mut self, place: PlaceId, owner: PlaceId) -> bool {
		let owner = self.canonical_reference_place(owner);
		let place = self.canonical_reference_place(place);
		self.may_be_at_or_below(place, owner)
			&& matches!(
				self.place_steps(place).get(self.place_steps(owner).len()),
				Some(Step::Index(_) | Step::All | Step::Range(..) | Step::Characters)
			)
	}

	pub(super) fn reference_result_valid(&mut self, value: NodeId, owner: Option<PlaceId>) -> bool {
		let Some(owner) = owner else {
			return true;
		};
		!self.evaluated_origins(value).owned
			&& self
				.reference_origins(value)
				.into_iter()
				.all(|place| self.reference_is_inside(place, owner))
	}

	/// Validate reference results with the same owner/identity paths used by
	/// local aliases. None carries no place; every other result must borrow.
	pub(super) fn check_returned_reference(&mut self, value: NodeId, owner: Option<PlaceId>) {
		let Some(owner) = owner else {
			return;
		};
		if !self.body.flow.reachable || matches!(self.view(self.strip_groups(value)), View::None) {
			return;
		}
		let summary = self.reference_value_summary(value);
		let valid = self.reference_result_valid(value, Some(owner));
		let fresh = self.reference_is_fresh(value, Some(owner));
		let layout = self.reference_result_layout(value, owner);
		if let Some(cx) = self.body.functions.last_mut()
			&& cx.ref_owner == Some(owner)
		{
			cx.ref_valid &= valid;
			cx.ref_origins.extend(summary);
			cx.ref_origins.sort_unstable();
			cx.ref_origins.dedup();
			cx.ref_fresh &= fresh;
			if let Some(layout) = layout {
				cx.ref_layout = Some(cx.ref_layout.map_or(layout, |old| old.joined(layout)));
			}
		}
		let owned = self.evaluated_origins(value).owned;
		let places = self.reference_origins(value);
		if owned {
			let diagnostic = self.diagnostic(&crate::diagnostics::codes::advanced::REF008, value,
				"this result has no borrowed place: return a reference into the declared collection, or declare an ordinary owned result");
			self.report_flow(diagnostic);
		}
		if places.into_iter().all(|place| {
			let place = self.canonical_reference_place(place);
			self.reference_is_inside(place, owner)
		}) {
			return;
		}
		let text = self.tree.text(value.index()).to_string();
		let owner_text = self.place_text(owner);
		let diagnostic = self.diagnostic(&crate::diagnostics::codes::advanced::REF009, value,
			format!("`{text}` is not inside `{owner_text}`, the declared owner: return an element of `{owner_text}`, or change the return type"));
		self.report_flow(diagnostic);
	}

	pub(super) fn reference_result_layout(
		&mut self,
		value: NodeId,
		owner: PlaceId,
	) -> Option<crate::analysis::ReferenceLayout> {
		use crate::analysis::ReferenceLayout;
		let origins_id = self.evaluated_origin_id(value);
		let origins = self.facts.origins.get(origins_id);
		if origins.places.is_empty() {
			return None;
		}
		if origins.opaque || origins.owned {
			return Some(ReferenceLayout::General);
		}
		if self.place_type(owner).is_some_and(|ty| {
			matches!(
				self.s.types.kind(ty),
				TypeKind::Collection(CollKind::Set | CollKind::GrowingSet, ..)
					| TypeKind::String
					| TypeKind::StringLit(_)
			)
		}) {
			return Some(ReferenceLayout::General);
		}

		if self
			.place_type(owner)
			.is_some_and(|ty| match self.s.types.kind(ty) {
				TypeKind::Collection(CollKind::Map | CollKind::GrowingMap, _, key) => {
					self.s.types.union_members(&key).contains(&TypeId::NONE)
						|| matches!(
							self.s.types.kind(key),
							TypeKind::Param(_) | TypeKind::Unknown
						)
				}
				_ => false,
			}) {
			return Some(ReferenceLayout::General);
		}
		if origins.places.iter().all(|&place| {
			self.places.get(place).parent == Some(owner)
				&& matches!(self.places.get(place).step, Some(Step::Index(_)))
		}) {
			return Some(ReferenceLayout::Owner);
		}
		let mut layout = None;
		for &place in &origins.places {
			let entry = self.places.get(place);
			let parent_is_map = entry
				.parent
				.and_then(|parent| self.place_type(parent))
				.is_some_and(|ty| {
					matches!(
						self.s.types.kind(ty),
						TypeKind::Collection(CollKind::Map | CollKind::GrowingMap, ..)
					)
				});
			let map_key = entry
				.parent
				.and_then(|parent| self.place_type(parent))
				.and_then(|ty| match self.s.types.kind(ty) {
					TypeKind::Collection(CollKind::Map | CollKind::GrowingMap, _, key)
						if !matches!(
							self.s.types.kind(key),
							TypeKind::Param(_) | TypeKind::Unknown
						) =>
					{
						Some(key)
					}
					_ => None,
				});
			let candidate = match (entry.step, map_key) {
				(Some(Step::Field(name)), _) => ReferenceLayout::Field(name),
				(Some(Step::Index(crate::flow::Identity::Exact(value))), Some(ty)) => {
					ReferenceLayout::Entry {
						key: self
							.s
							.types
							.constant(crate::types::ConstValue::Int(ethnum::I256::from(value))),
						ty,
					}
				}
				(Some(Step::Index(crate::flow::Identity::Key(key))), Some(ty))
					if !matches!(
						self.s.types.const_value(key),
						crate::types::ConstValue::Binding(_)
					) =>
				{
					ReferenceLayout::Entry { key, ty }
				}
				(Some(Step::Index(crate::flow::Identity::Exact(value))), None)
					if value >= 0 && !parent_is_map =>
				{
					ReferenceLayout::Index(value)
				}
				_ => ReferenceLayout::General,
			};
			layout = Some(layout.map_or(candidate, |old: ReferenceLayout| old.joined(candidate)));
		}
		layout
	}

	/// Check dependent arguments before the call effects; publish the result
	/// place afterwards. Runtime item types remain erased for the engines.
	pub(super) fn check_reference_default(&mut self, value: NodeId, owner: PlaceId) {
		if matches!(self.view(self.strip_groups(value)), View::None) {
			return;
		}
		let origins = self.reference_origins(value);
		if !origins.is_empty()
			&& origins.into_iter().all(|place| {
				let place = self.canonical_reference_place(place);
				self.reference_is_inside(place, owner)
			}) {
			return;
		}
		let owner = self.place_text(owner);
		let diagnostic = self.diagnostic(&crate::diagnostics::codes::advanced::REF020, value,
			format!("this default is not a reference into `{owner}`: borrow an element of `{owner}`, or pass the reference explicitly"));
		self.report_flow(diagnostic);
	}

	pub(super) fn check_reference_arguments(&mut self, n: NodeId, sig: crate::types::FnSig) {
		self.invalid_reference_arguments.remove(&n);
		let Some(call) = self.a.calls.get(&n).cloned() else {
			return;
		};
		let params = self.s.types.params(sig.params).to_vec();
		for (param, argument) in params.iter().zip(
			call.arguments
				.iter()
				.skip(call.arguments.len().saturating_sub(params.len())),
		) {
			let Some(path) = param.reference else {
				continue;
			};
			let crate::analysis::Argument::Given(value) = argument else {
				continue;
			};
			let owner = self
				.substitute_places(path, &call.arguments, None, (n, "reference argument"))
				.into_iter()
				.map(|(owner, _, _)| owner)
				.collect::<Vec<_>>();
			if matches!(self.view(self.strip_groups(*value)), View::None) {
				continue;
			}
			let origins = self.reference_origins(*value);
			let actual: Vec<_> = origins
				.into_iter()
				.map(|place| self.canonical_reference_place(place))
				.collect();
			if !owner.is_empty()
				&& owner.iter().all(|&owner| {
					!actual.is_empty()
						&& actual
							.iter()
							.all(|&place| self.reference_is_inside(place, owner))
				}) {
				continue;
			}
			let expected = if owner.is_empty() {
				"the owner argument (a temporary)".into()
			} else {
				owner
					.into_iter()
					.map(|owner| self.place_text(owner))
					.collect::<Vec<_>>()
					.join(" or ")
			};
			let actual = actual
				.first()
				.map(|&place| self.place_text(place))
				.unwrap_or_else(|| "an owned temporary".into());
			let diagnostic = self.diagnostic(
				&crate::diagnostics::codes::advanced::REF020,
				*value,
				format!(
					"expected a reference into `{expected}`; got `{actual}`: pass a reference from the same owner"
				),
			);
			self.invalid_reference_arguments.insert(n);
			self.report_flow(diagnostic);
		}
	}

	/// A whole dependent parameter denotes a collection element even after
	/// its ordinary runtime item type is erased.
	pub(super) fn declared_reference_parameter(
		&self,
		path: crate::ids::PathId,
	) -> Option<SymbolId> {
		let (data, steps) = self.s.types.path_data(path);
		if !steps.is_empty() {
			return None;
		}
		let crate::types::PathRoot::Param(index) = data.root else {
			return None;
		};
		// a function type's parameter has no flow state: its `in owner`
		let scope = self.a.symbols.scope(self.body.scope);
		scope.symbols.iter().copied().find(|&symbol| {
			let data = self.a.symbols.symbol(symbol);
			matches!(data.kind, SymbolKind::Parameter { index: position, .. } if position == index)
				&& (self.reference_parameters.contains_key(&symbol)
					|| matches!(self.view(data.decl_node), View::Assignment {
						annotation: Some(annotation),
						..
					} if self.reference_annotation(annotation).is_some()))
		})
	}

	/// The signature explicitly relates a dependent element and its owner.
	/// Other pairs of element arguments still need the ordinary disjointness proof.
	pub(super) fn declared_reference_overlap(
		&mut self,
		n: NodeId,
		from: Option<NodeId>,
		other: NodeId,
	) -> bool {
		self.dependent_reference_pairs(n)
			.iter()
			.any(|&(dependent, owner)| {
				from == Some(dependent) && other == owner
					|| from == Some(owner) && other == dependent
			})
	}

	pub(super) fn declared_reference_owner(&mut self, n: NodeId, argument: NodeId) -> bool {
		self.dependent_reference_pairs(n)
			.iter()
			.any(|&(_, owner)| owner == argument)
	}

	fn dependent_reference_pairs(&mut self, n: NodeId) -> Vec<(NodeId, NodeId)> {
		let View::Call { callee, .. } = self.view(n) else {
			return Vec::new();
		};
		let TypeKind::Function(sig) = self.s.types.kind(self.type_of(callee)) else {
			return Vec::new();
		};
		let sig = self.s.types.sig(sig);
		let Some(call) = self.a.calls.get(&n).cloned() else {
			return Vec::new();
		};
		let mut pairs = Vec::new();
		let params = self.s.types.params(sig.params).to_vec();
		let skip = call.arguments.len().saturating_sub(params.len());
		for (param, arg) in params.iter().zip(call.arguments.iter().skip(skip)) {
			let Some(path) = param.reference else {
				continue;
			};
			let crate::analysis::Argument::Given(dependent) = arg else {
				continue;
			};
			for (_, _, owner) in
				self.substitute_places(path, &call.arguments, None, (n, "dependent reference"))
			{
				pairs.push((*dependent, owner));
			}
		}
		pairs
	}

	/// Snapshot the evaluated leaves into portable formal paths. Unknown callable
	/// results retain their descendant bound, rather than inventing an element.
	pub(super) fn reference_value_summary(
		&mut self,
		value: NodeId,
	) -> Vec<crate::analysis::ReferenceOrigin> {
		let (places, bounds, readonly) = {
			let origins = self.evaluated_origins(value);
			(
				origins.places.clone(),
				origins.bounds.clone(),
				origins.readonly,
			)
		};
		let mut summary = Vec::new();
		for place in places {
			if let Some(path) = self.effect_path(place) {
				summary.push(crate::analysis::ReferenceOrigin {
					path,
					slice: matches!(
						self.places.get(place).step,
						Some(Step::Range(..) | Step::All | Step::Characters)
					),
					descendant: false,
					readonly: readonly || self.readonly_place(place),
				});
			}
		}
		for bound in bounds {
			if bound.formal.is_none()
				&& let Some(path) = self.effect_path(bound.place)
			{
				summary.push(crate::analysis::ReferenceOrigin {
					path,
					slice: false,
					descendant: true,
					readonly,
				});
			}
		}
		summary.sort_unstable();
		summary.dedup();
		summary
	}

	pub(super) fn reference_callee_resolution(&mut self, callee: NodeId) -> Resolution {
		let mut callee = self.strip_groups(callee);
		if let View::Call { callee: inner, .. } = self.view(callee)
			&& self.a.has_flags(callee, NodeFlags::GENERIC_APPLICATION)
		{
			callee = inner;
		}
		let resolved = match self.view(callee) {
			View::Access { members, .. } => members.last().unwrap_or(callee),
			_ => callee,
		};
		match self.a.resolution(resolved) {
			Resolution::Local(symbol) => self
				.external_value_key(symbol)
				.map_or(Resolution::Local(symbol), Resolution::External),
			other => other,
		}
	}

	pub(super) fn direct_reference_callee(&mut self, callee: NodeId) -> bool {
		match self.reference_callee_resolution(callee) {
			Resolution::Local(symbol) => self.a.symbols.symbol(symbol).kind == SymbolKind::Function,
			Resolution::External(key) => self
				.s
				.interface(self.s.types.decl_key_data(key).module)
				.is_some_and(|interface| {
					interface
						.keys
						.get(&key)
						.and_then(|entry| interface.declared.get(&entry.node))
						.is_some_and(|decl| decl.kind == SymbolKind::Function)
				}),
			_ => false,
		}
	}

	fn external_reference_summary(
		&self,
		key: crate::ids::DeclKey,
	) -> Option<Vec<crate::analysis::ReferenceOrigin>> {
		let interface = self.s.interface(self.s.types.decl_key_data(key).module)?;
		let decl = interface.keys.get(&key)?.node;
		interface
			.reference_origins
			.get(&decl)
			.or_else(|| {
				interface
					.declared
					.get(&decl)
					.and_then(|decl| decl.function)
					.and_then(|function| interface.reference_origins.get(&function))
			})
			.cloned()
	}

	fn callee_reference_summary(
		&mut self,
		call: NodeId,
		callee: NodeId,
	) -> Option<Vec<crate::analysis::ReferenceOrigin>> {
		use crate::flow::values::CallableOrigin;
		if let Resolution::External(key) = self.reference_callee_resolution(callee) {
			return self.external_reference_summary(key);
		}
		if let Some(crate::analysis::Callee::Function(decl)) =
			self.a.calls.get(&call).map(|info| info.callee)
		{
			return self.a.reference_origins.get(&decl).cloned();
		}
		let origins = self.facts.origins.get(self.evaluated_origin_id(callee));
		if origins.closures.is_empty() {
			return None;
		}
		let expected = match self.s.types.kind(self.type_of(callee)) {
			TypeKind::Function(sig) => self.s.types.sig(sig).reference,
			_ => return None,
		};
		let mut summary = Vec::new();
		for closure in &origins.closures {
			if !closure.projection.is_empty() {
				return None;
			}
			match closure.callable {
				CallableOrigin::Local(lambda) => {
					if self
						.a
						.functions
						.get(&lambda)
						.and_then(|info| info.sig)
						.is_some_and(|sig| self.s.types.sig(sig).reference != expected)
					{
						return None;
					}
					summary.extend(self.a.reference_origins.get(&lambda)?.iter().copied());
				}
				CallableOrigin::External { key, reference } => {
					if reference != expected {
						return None;
					}
					summary.extend(self.external_reference_summary(key)?);
				}
				CallableOrigin::Parameter(_) | CallableOrigin::Deferred(_) => return None,
			}
		}
		summary.sort_unstable();
		summary.dedup();
		Some(summary)
	}

	pub(super) fn record_reference_result(
		&mut self,
		n: NodeId,
		callee: NodeId,
		sig: crate::types::FnSig,
	) {
		use crate::flow::values::{ReferenceBound, ValueOrigins};
		self.reference_results.remove(&n);
		let Some(path) = sig.reference else {
			return;
		};
		self.set_flag(n, NodeFlags::PLACE);
		let Some(call) = self.a.calls.get(&n).cloned() else {
			return;
		};
		let owners =
			self.substitute_places(path, &call.arguments, Some(callee), (n, "reference result"));
		let mut result = ValueOrigins::default();
		let summary = if self.invalid_reference_arguments.contains(&n) {
			None
		} else {
			self.callee_reference_summary(n, callee)
		};
		if let Some(summary) = summary {
			for origin in summary {
				let root = self.s.types.path_data(origin.path).0.root;
				if let crate::types::PathRoot::Param(index) = root
					&& let Some(crate::analysis::Argument::Given(argument)) =
						call.arguments.get(index as usize)
				{
					let actual = self.evaluated_origins(*argument);
					result.bounds.extend_from_slice(&actual.bounds);
					result.readonly |= actual.readonly;
				}
				result.readonly |= origin.readonly;
				for (place, _, _) in self.substitute_places(
					origin.path,
					&call.arguments,
					Some(callee),
					(n, "reference projection"),
				) {
					if origin.descendant {
						result.bounds.push(ReferenceBound {
							place,
							formal: None,
						});
					} else {
						let place = if origin.slice {
							self.places.get(place).parent.map_or(place, |parent| {
								self.places.child(
									parent,
									Step::Range(
										crate::flow::Identity::Unknown,
										crate::flow::Identity::Unknown,
										false,
									),
								)
							})
						} else {
							place
						};
						result.places.push(place);
					}
				}
			}
		}
		if result.places.is_empty() {
			for &(owner, _, _) in &owners {
				if let Some(owner_ty) = self.place_type(owner) {
					result.readonly |=
						self.type_reference_reaches(owner_ty, sig.ret, ReferenceReach::ReadOnly);
				}
				result.places.push(
					self.places
						.child(owner, Step::Index(crate::flow::Identity::Unknown)),
				);
				result.bounds.push(ReferenceBound {
					place: owner,
					formal: None,
				});
			}
		}
		if sig.fresh && self.direct_reference_callee(callee) {
			self.body.flow.time += 1;
			let identity = crate::flow::Identity::Fresh(self.body.flow.time);
			for bound in &mut result.bounds {
				if bound.formal.is_none()
					&& owners.iter().any(|&(owner, _, _)| owner == bound.place)
				{
					bound.place = self.places.child(bound.place, Step::Index(identity));
				}
			}
			for place in &mut result.places {
				for &(owner, _, _) in &owners {
					if self.may_be_at_or_below(*place, owner) {
						let steps = self.place_steps(*place);
						let owner_depth = self.place_steps(owner).len();
						if matches!(steps.get(owner_depth), Some(Step::Index(_) | Step::All)) {
							let mut fresh = self.places.child(owner, Step::Index(identity));
							for &step in &steps[owner_depth + 1..] {
								fresh = self.places.child(fresh, step);
							}
							*place = fresh;
							break;
						}
					}
				}
			}
		}
		result.places.sort_unstable();
		result.places.dedup();
		result.bounds.sort_unstable();
		result.bounds.dedup();
		// an optional reference result may designate nothing; the signature
		// doesn't tell it from a reference to an optional, so both count
		result.absent = self.has_none(sig.ret).then_some(n);
		self.reference_results.insert(n, result);
	}

	/// Reference parameters keep independent roots for their declared effects,
	/// but their validity and returned owner use the declared collection path.
	pub(super) fn canonical_reference_place(&mut self, place: PlaceId) -> PlaceId {
		let mut place = if let Some(owner) = self
			.place_symbol(place)
			.and_then(|symbol| self.reference_parameters.get(&symbol).copied())
		{
			let mut owner = owner;
			for step in self.place_steps(place) {
				owner = self.places.child(owner, step);
			}
			owner
		} else {
			place
		};
		let mut current = place;
		let mut suffix = Vec::new();
		while let Some(parent) = self.places.get(current).parent {
			let step = self.places.get(current).step.expect("child step");
			if matches!(step, Step::Index(_) | Step::All)
				&& self.relation_pool_places.contains(&parent)
				&& let Some((target, _)) = self.reference_field_collection(parent)
			{
				place = self.places.child(target, step);
				for step in suffix.into_iter().rev() {
					place = self.places.child(place, step);
				}
				break;
			}
			suffix.push(step);
			current = parent;
		}
		place
	}

	/// A representative for the alias declaration's runtime type metadata.
	/// Validity and ownership always use `reference_origins` instead.
	pub(super) fn reference_place(&mut self, value: NodeId) -> Option<PlaceId> {
		let node = self.reference_operand(value);
		if !matches!(
			self.view(node),
			View::Name(_) | View::Access { .. } | View::Index { .. } | View::Call { .. }
		) || self.derived_root(node).is_some()
			|| self.conditional_place(node)
		{
			return None;
		}
		self.reference_origins(value).first().copied()
	}

	/// The `derived` value a reference operand designates, or a part of:
	/// computed when it is read, it is not a place.
	fn derived_root(&self, node: NodeId) -> Option<SymbolId> {
		let node = match self.view(node) {
			View::Call { callee, .. } => callee,
			_ => node,
		};
		self.root_symbol(node)
			.filter(|&symbol| self.a.symbols.symbol(symbol).kind == SymbolKind::Derived)
	}

	pub(super) fn ensure_builtin_reference(&mut self, value: NodeId) {
		let value = self.strip_groups(value);
		if let View::Try(inner) = self.view(value) {
			self.ensure_builtin_reference(inner);
			return;
		}
		let tree = Arc::clone(&self.tree);
		if let View::Call { callee, arguments } = syntax::view(&tree, value)
			&& !self.reference_results.contains_key(&value)
		{
			let (places, may_find_nothing) = self.returned_reference(callee, arguments);
			if !places.is_empty() {
				let source = self.facts.origins.get(self.evaluated_origin_id(callee));
				let readonly = source.readonly
					|| self.callee_receiver_type(callee).is_some_and(|ty| {
						matches!(
							self.s.types.kind(ty),
							TypeKind::Collection(CollKind::Set | CollKind::GrowingSet, ..)
						)
					});
				self.reference_results.insert(
					value,
					crate::flow::values::ValueOrigins {
						places,
						bounds: source.bounds.clone(),
						readonly,
						absent: may_find_nothing.then_some(value),
						..Default::default()
					},
				);
			}
		}
	}

	fn reference_operand(&self, value: NodeId) -> NodeId {
		let mut value = self.strip_groups(value);
		while let View::Try(inner) = self.view(value) {
			value = self.strip_groups(inner);
		}
		value
	}

	/// The place a call of a built-in returning a reference designates
	/// (advanced brief §5.3): `items.get(i)` and `map.get(key)` the element
	/// of that index or key, `find` an unknown element, `add` of a pool a
	/// fresh one. With whether the lookup may find nothing (`get`, `find`):
	/// the reference may then designate nothing.
	fn returned_reference(
		&mut self,
		callee: NodeId,
		arguments: crate::syntax::NodeList<'_>,
	) -> (Vec<PlaceId>, bool) {
		let callee = self.strip_groups(callee);
		let View::Access { target, members } = self.view(callee) else {
			return (Vec::new(), false);
		};
		let members: Vec<NodeId> = members.iter().collect();
		let Some(&member) = members.last() else {
			return (Vec::new(), false);
		};
		let Resolution::Builtin(builtin) = self.a.resolution(member) else {
			return (Vec::new(), false);
		};
		let path = crate::builtins::get(builtin).path;
		let method = path.rsplit('#').next().unwrap_or(path);
		let key = |w: &mut Self| match arguments.first() {
			Some(key) => w.reference_index_identity(key, w.callee_receiver_type(callee)),
			None => crate::flow::Identity::Unknown,
		};
		let (identity, may_find_nothing) = match method {
			"get" => (key(self), true),
			"getOrInsert" => (key(self), false),
			// an element that exists now: distinct from the ones added later
			"find" => (crate::flow::Identity::Existing(self.body.flow.time), true),
			"add" if path == "OrderedColumnar#add" => (crate::flow::Identity::Unknown, false),
			"add" if path.starts_with("Pool#") || path.starts_with("Columnar#") => {
				self.body.flow.time += 1;
				(crate::flow::Identity::Fresh(self.body.flow.time), false)
			}
			_ => return (Vec::new(), false),
		};
		// the collection: the target and the members before the method
		let places = self
			.access_places(target, &members[..members.len() - 1])
			.into_iter()
			.map(|collection| self.places.child(collection, Step::Index(identity)))
			.collect();
		(places, may_find_nothing)
	}

	/// `REF004`: `use`, `mutable use` or `reuse` (`keyword`, of `name`) of
	/// something that is not a place.
	fn report_not_a_place(&mut self, value: NodeId, keyword: &str, name: &str) {
		let text = self.tree.text(value.index()).to_string();
		let operand = self.reference_operand(value);
		let message = if let Some(root) = self.derived_root(operand) {
			let root = self
				.s
				.types
				.syms
				.resolve(self.a.symbols.symbol(root).name)
				.to_string();
			let what = if matches!(self.view(operand), View::Name(_)) {
				format!("`{text}` is a `derived` value")
			} else {
				format!("`{text}` is a part of the `derived` value `{root}`")
			};
			let fix = match keyword {
				"use" => format!("Write `let {name} = {text}` to keep its current value"),
				"mutable use" => {
					format!("Write `mutable {name} = {text}` to keep its current value")
				}
				_ => "Keep its current value in a `let` or `mutable` value instead".to_string(),
			};
			format!("`{keyword}` needs a place: {what}, computed when it is read. {fix}")
		} else {
			format!(
				"`{keyword}` needs a place: `{text}` has no place to designate. Use `let` to keep a value, or `mutable use` and `reuse` to choose between places"
			)
		};
		let diagnostic = self.diagnostic(&REF004, value, message);
		self.report(diagnostic);
	}

	/// Declares a reference: a name declared again in the same scope is a
	/// new symbol (`REF003`/`REF007` are flow checks, see
	/// [`Walker::check_declared_again`]).
	fn declare_reference(&mut self, node: NodeId, name: Name, kind: SymbolKind) -> SymbolId {
		let tree = Arc::clone(&self.tree);
		let text = tree.name(name);
		let sym = self.s.types.syms.intern(text);
		let previous = self.a.symbols.lookup_in(self.body.scope, sym);
		match previous {
			Some(previous)
				if matches!(
					self.a.symbols.symbol(previous).kind,
					SymbolKind::Use | SymbolKind::MutableUse
				) =>
			{
				let symbol = Symbol::new(sym, kind, node, syntax::name_span(name));
				let (id, _) = self.a.symbols.declare(self.body.scope, symbol);
				self.previous_reference.insert(node, previous);
				id
			}
			_ => self.declare(node, name, kind),
		}
	}

	/// `use x` again in the scope of a `use x`: allowed only when the
	/// existing one is invalidated here (`REF003`), never over a `mutable
	/// use` (`REF007`). Flow part.
	fn check_declared_again(&mut self, n: NodeId, name: Name, _symbol: SymbolId) {
		let Some(&previous) = self.previous_reference.get(&n) else {
			return;
		};
		let text = self.tree.name(name).to_string();
		if self.a.symbols.symbol(previous).kind == SymbolKind::MutableUse {
			let message = format!("`{text}` is a `mutable use`: move it with `reuse {text} = …`");
			let diagnostic = self.diagnostic(&REF007, n, message);
			self.report_flow(diagnostic);
			return;
		}
		let invalidated = self
			.body
			.flow
			.ref_state(previous)
			.and_then(|state| self.facts.refs.get(state).invalidated);
		if invalidated.is_none() && self.body.flow.reachable {
			let message = format!(
				"`{text}` is still valid: declaring it again is an error, choose another name"
			);
			let diagnostic = self.diagnostic(&REF003, n, message);
			self.report_flow(diagnostic);
		}
	}

	/// `reuse name = place`: moves a `mutable use` and makes it valid.
	pub(super) fn check_reuse(&mut self, n: NodeId, name: Name, value: NodeId) -> TypeId {
		let target = {
			let tree = Arc::clone(&self.tree);
			let sym = self.s.types.syms.intern(tree.name(name));
			self.a.symbols.lookup(self.body.scope, sym)
		};
		let expected = target
			.map(|symbol| self.a.symbols.symbol(symbol).ty)
			.filter(|ty| !ty.is_unset());
		let is_none = matches!(self.view(self.strip_groups(value)), View::None);
		let actual = self.check(value, expected);
		// what was loaded through this reference before is stale
		if let Some(symbol) = target {
			let own = self.places.symbol(symbol);
			self.assign_held(own, n, Assigns::Place);
		}
		let mut origins = self.reference_origins(value);
		let place = if is_none {
			None
		} else {
			self.reference_place(value)
				.map(|place| self.designated_payload(place, &mut origins, expected, value))
		};
		self.memo(n, |w| {
			let text = w.tree.name(name).to_string();
			let Some(symbol) = target else {
				let diagnostic = w.diagnostic(
					&crate::diagnostics::codes::values::E_DECL_1,
					n,
					format!(
						"`{text}` is not declared: declare it with `mutable use {text} = …` first"
					),
				);
				w.report(diagnostic);
				return TypeId::VOID;
			};
			w.set_resolution(n, Resolution::Local(symbol));
			if w.a.symbols.symbol(symbol).kind != SymbolKind::MutableUse {
				let message = format!(
					"only a `mutable use` can be moved with `reuse`: `{text}` is declared with `{}`",
					keyword_of(w.a.symbols.symbol(symbol).kind)
				);
				let diagnostic = w.diagnostic(&REF005, n, message);
				w.report(diagnostic);
				return TypeId::VOID;
			}
			if place.is_none() && !is_none && !w.s.types.is_recovering(actual) {
				w.report_not_a_place(value, "reuse", &text);
				return TypeId::VOID;
			}
			if let Some(expected) = expected
				&& !w.s.types.is_recovering(actual)
				&& !w.s.types.is_recovering(expected)
				&& w.s
					.types
					.assignable(actual, expected, crate::types::Mode::Exact)
					.is_err()
				&& !(is_none && w.s.types.union_members(&expected).contains(&TypeId::NONE))
			{
				let message = format!(
					"`{text}` is a `{}`: it can't designate a `{}`",
					w.display(expected),
					w.display(actual)
				);
				let diagnostic = w.diagnostic(&REF006, value, message);
				w.report(diagnostic);
			} else if !is_none
				&& expected.is_some_and(|ty| w.has_none(ty))
				&& let Some(&initial) = w.aliases.get(&symbol)
				&& let Some(from) = w.projected_place_type(initial, true)
				&& let Some(to) = place.and_then(|place| w.alias_place_type(place, value))
				&& w.has_none(from) != w.has_none(to)
			{
				let message = format!(
					"`{text}` can't switch between a place storing an optional and a reference to a non-optional value: declare a separate `use` for this place"
				);
				let diagnostic = w.diagnostic(&REF006, value, message);
				w.report(diagnostic);
			}
			TypeId::VOID
		});
		let Some(symbol) =
			target.filter(|&symbol| self.a.symbols.symbol(symbol).kind == SymbolKind::MutableUse)
		else {
			return TypeId::VOID;
		};
		// Every reachable old/new origin must have the same declared owner root.
		let current = self.symbol_places(symbol);
		let old_owners: Vec<_> = current
			.into_iter()
			.filter_map(|place| self.owner_place(place))
			.collect();
		let new_owners: Vec<_> = origins
			.iter()
			.filter_map(|&place| self.owner_place(place))
			.collect();
		if let Some((old, new)) = old_owners
			.iter()
			.flat_map(|&old| new_owners.iter().map(move |&new| (old, new)))
			.find(|&(old, new)| self.places.get(old).root != self.places.get(new).root)
		{
			let message = format!(
				"`{}` designates an element of `{}`: it can't designate an element of `{}`",
				self.tree.name(name),
				self.place_text(old),
				self.place_text(new)
			);
			let diagnostic = self.diagnostic(&REF006, value, message);
			self.report_flow(diagnostic);
		}

		if self.body.flow.reachable {
			let place = place.or_else(|| self.aliases.get(&symbol).copied());
			if let Some(place) = place {
				let designated = place;
				let origins_id = self.evaluated_origin_id(value);
				let evaluated = self.facts.origins.get(origins_id);
				// `reuse name = none`: the same owner, no element of it
				let (places, absent) = if is_none {
					(SmallVec::from_slice(&[designated]), Some(value))
				} else {
					(origins.into_iter().collect(), evaluated.absent)
				};
				let state = self.facts.refs.state(RefState {
					opaque: evaluated.opaque,
					bounds: evaluated.bounds.iter().copied().collect(),
					readonly: evaluated.readonly,
					absent,
					places: places.clone(),
					..RefState::valid(designated)
				});
				self.body.flow.set_ref_state(symbol, state);
				self.note_alias_places(symbol, &places);
				self.note_alias_places(symbol, &[designated]);
				self.bind_reference_identity(symbol, value);
				// the facts known of the old place are not the new one's
				let own = self.places.symbol(symbol);
				self.body.flow.drop_below(&self.places, own);
			}
		}
		TypeId::VOID
	}

	/// The collection or string a place is an element of: the place above
	/// its last element step (`None` for a plain alias).
	fn owner_place(&self, place: PlaceId) -> Option<PlaceId> {
		let mut current = place;
		loop {
			let entry = self.places.get(current);
			let parent = entry.parent?;
			if matches!(
				entry.step,
				Some(Step::Index(_) | Step::Range(..) | Step::All | Step::Characters)
			) {
				return Some(parent);
			}
			current = parent;
		}
	}

	/// Capturing an alias cannot extend the lifetime of what owns its place:
	/// a collection for an element, the record above it for a field. Check
	/// the same origins as returned references, including joined aliases.
	pub(super) fn check_escaping_references(&mut self, lambda: NodeId, at: NodeId) {
		let mut pending = vec![lambda];
		let mut visited = rustc_hash::FxHashSet::default();
		while let Some(lambda) = pending.pop() {
			if !visited.insert(lambda) {
				continue;
			}
			// a capture it reaches through a local function declared outside
			// it that doesn't escape (an escaping one copies where it is
			// declared) is read where it is, on JavaScript: it copies no
			// reference then (as for `CONC017`)
			let copies = |walker: &Self, symbol| {
				let through = (walker.called_captures.get(&lambda)).is_some_and(|called| {
					called.iter().any(|&(captured, function)| {
						captured == symbol && !walker.function_escapes(function)
					})
				});
				match through {
					true => !walker.is_reference_symbol(symbol),
					false => !walker.captures_reference(symbol),
				}
			};
			let captures = self
				.capture_origins
				.get(&lambda)
				.cloned()
				.unwrap_or_default();
			for super::provenance::CapturedOrigins {
				symbol,
				places: origins,
				closures,
				parameters,
			} in captures
			{
				pending.extend(closures);
				// what an escaping closure captures outlives the call (callbacks.rs)
				self.kept_parameters.extend(parameters);
				// a reference the closure copies outlives nothing
				if copies(self, symbol) {
					continue;
				}
				for place in origins {
					let place = self.canonical_reference_place(place);
					let Some(owner) = self.owner_place(place).or(self.places.get(place).parent)
					else {
						continue;
					};
					if self.place_symbol(owner).is_some_and(|root| {
						self.declared_outside_functions(root)
							&& matches!(
								self.a.symbols.symbol(root).kind,
								SymbolKind::Let | SymbolKind::Static
							)
					}) {
						continue;
					}
					if !self.reported_once.insert((at, "MEM004")) {
						continue;
					}
					let owner = self.place_text(owner);
					let name = self
						.s
						.types
						.syms
						.resolve(self.a.symbols.symbol(symbol).name);
					let closure = match &self.kept_by {
						Some(why) => format!("this closure escapes ({why}): it"),
						None => "this escaping closure".to_string(),
					};
					let diagnostic = self.diagnostic(&crate::diagnostics::codes::advanced::MEM004, at,
					format!("{closure} captures `{name}`, a reference into `{owner}`, which may not outlive the closure: capture the value's data instead, or keep `{owner}` in an owner that outlives the closure"));
					self.report(diagnostic);
				}
			}
		}
	}

	// ── using references ──────────────────────────────────────────────────

	/// A read or a write of a name: when it is a local reference, it must be
	/// valid here (`REF001`, `REF002`); a closure can't capture a `mutable
	/// use` (`REF011`). Flow part of every name.
	pub(crate) fn use_reference(&mut self, n: NodeId) {
		let Resolution::Local(symbol) = self.a.resolution(n) else {
			return;
		};
		// the last use of a local may be a move (moves.rs)
		if self.body.flow.reachable {
			self.note_name_use(n, symbol);
			// a value a pending task modifies (tasks.rs)
			self.task_read(n, symbol);
		}
		let kind = self.a.symbols.symbol(symbol).kind;
		// reactivity is single-threaded (advanced brief §11)
		if matches!(kind, SymbolKind::Reactive | SymbolKind::Derived)
			&& self.in_parallel_body()
			&& self.reported_once.insert((n, "REA007"))
		{
			let name = self
				.s
				.types
				.syms
				.resolve(self.a.symbols.symbol(symbol).name);
			let what = if kind == SymbolKind::Reactive {
				"state"
			} else {
				"derived"
			};
			let message = format!(
				"`{name}` is a {what} value: a `for parallel` body can't use it. Copy it with `let` before the loop"
			);
			let diagnostic =
				self.diagnostic(&crate::diagnostics::codes::advanced::REA007, n, message);
			self.report(diagnostic);
		}
		// a local of an enclosing function: captured (`FnInfo::captures`)
		if !matches!(
			kind,
			SymbolKind::Function
				| SymbolKind::Type
				| SymbolKind::Namespace
				| SymbolKind::TypeParameter
		) && self.is_captured(symbol)
			&& let Some(cx) = self.body.functions.last_mut()
			&& !cx.captures.contains(&symbol)
		{
			cx.captures.push(symbol);
		}
		if !self.read_checks_validity(symbol) {
			// a loop variable designating an element: only a `watch` checks it
			self.watch_reads_outer_reference(n, symbol);
			return;
		}
		// a module-level reference outside the top-level code of its file
		if self.is_module_reference(symbol) && self.read_module_reference(n, symbol)
			|| self.is_captured(symbol) && self.captured_mutable_use(n, symbol)
			|| self.watch_reads_outer_reference(n, symbol)
		{
			return;
		}
		self.check_reference_valid(n, symbol, None);
	}

	/// `REF023`: a `watch` block can't read a reference made outside it (a
	/// `use`, a loop variable designating an element) that other code can
	/// invalidate before the block runs again. Whether it is one.
	pub(super) fn watch_reads_outer_reference(&mut self, n: NodeId, symbol: SymbolId) -> bool {
		let entry = self.a.symbols.symbol(symbol);
		if !matches!(
			entry.kind,
			SymbolKind::Use | SymbolKind::LoopVariable { copy: false }
		) {
			return false;
		}
		let declared = self.span(entry.decl_node);
		let watch = self.body.functions.iter().find(|cx| {
			let span = self.span(cx.node);
			cx.reactive == Some(crate::check::reactivity::ReactiveBody::Watch)
				&& (declared.end <= span.start || declared.start >= span.end)
		});
		let Some(watch) = watch.map(|cx| cx.node) else {
			return false;
		};
		if !self.module_reference_invalidatable(symbol) {
			return false;
		}
		self.report_module_reference(n, symbol, watch);
		true
	}

	/// A member of a namespace of this file read through it (`store.first`):
	/// a module-level reference, read only by the top-level code.
	pub(super) fn use_namespace_member(&mut self, members: NodeList<'_>) {
		for member in members.iter() {
			if let Resolution::Local(symbol) = self.a.resolution(member)
				&& self.is_module_reference(symbol)
			{
				self.read_module_reference(member, symbol);
			}
		}
	}

	/// `REF011`: a closure can't capture a `mutable use`, a local one or one
	/// of the top-level code read by its lambdas. Whether it is one.
	fn captured_mutable_use(&mut self, n: NodeId, symbol: SymbolId) -> bool {
		if self.a.symbols.symbol(symbol).kind != SymbolKind::MutableUse {
			return false;
		}
		if !self.reported_once.insert((n, "REF011")) {
			return true;
		}
		let name = self
			.s
			.types
			.syms
			.resolve(self.a.symbols.symbol(symbol).name);
		let message = format!(
			"`{name}` is a `mutable use`: a closure can't capture it. Copy what you need with `let` first"
		);
		let diagnostic = self.diagnostic(&REF011, n, message);
		self.report(diagnostic);
		true
	}

	/// The captured references a local function reads are read at its calls
	/// (and where it is given to a callee): each must still be valid there.
	pub(crate) fn check_captured_references(&mut self, n: NodeId, function: NodeId) {
		// Module references are read directly, never captured. A deferred
		// top-level lambda still needs their validity at consumption.
		if self.iterator_lambdas.contains_key(&function)
			&& let Some(reads) = self.module_reference_reads.get(&function).cloned()
		{
			for (symbol, _) in reads {
				self.check_reference_valid(n, symbol, Some(function));
			}
		}
		let Some(captures) = self
			.a
			.functions
			.get(&function)
			.map(|info| info.captures.clone())
		else {
			return;
		};
		let owns_captures = self
			.a
			.functions
			.get(&function)
			.is_some_and(|info| self.a.escapes.contains(&info.lambda));
		// it reads where they are: everything when it is declared outside the
		// function calling it, else what it reaches through such a function
		let outer = self
			.a
			.functions
			.get(&function)
			.and_then(|info| info.symbol)
			.filter(|&declared| self.is_captured(declared));
		for symbol in captures {
			if self.is_captured(symbol) {
				if let Some(cx) = self.body.functions.last_mut()
					&& !cx.captures.contains(&symbol)
				{
					cx.captures.push(symbol);
				}
				for through in outer
					.into_iter()
					.chain(self.reached_through(function, symbol))
				{
					self.note_called_capture(symbol, through);
				}
			}
			// a captured task (worker's handle, resource) moved away since
			if !(owns_captures && self.is_moved_handle(self.a.symbols.symbol(symbol).ty))
				&& self.body.flow.reachable
				&& let Some(&(_, at)) = self
					.body
					.flow
					.consumed
					.iter()
					.find(|&&(other, _)| other == symbol)
				&& self.reported_once.insert((n, "MEM002"))
			{
				let name = self
					.s
					.types
					.syms
					.resolve(self.a.symbols.symbol(symbol).name)
					.to_string();
				let message = format!(
					"this call runs `{}`, which uses `{name}`, but `{name}` was consumed on line {}: a task, a worker's handle or a resource can't be used after it is moved or awaited",
					self.function_name_of(function),
					self.line_of(at)
				);
				let diagnostic =
					self.diagnostic(&crate::diagnostics::codes::advanced::MEM002, n, message);
				self.report_flow(diagnostic);
			}
			if !self.watch_reads_outer_reference(n, symbol) && self.read_checks_validity(symbol) {
				self.check_reference_valid(n, symbol, Some(function));
			}
		}
	}

	/// Whether a local function escapes (`Analysis::escapes`) so far.
	fn function_escapes(&self, function: SymbolId) -> bool {
		let declaration = self.a.symbols.symbol(function).decl_node;
		(self.a.functions.get(&declaration))
			.is_some_and(|info| self.a.escapes.contains(&info.lambda))
	}

	/// Whether a name designates a reference: a `use` or `mutable use`, a loop
	/// variable over a collection, a parameter typed `T in c`, a `when … as`
	/// binding of a place. The one predicate of the checks that ask this of a
	/// name.
	pub(crate) fn is_reference_symbol(&self, symbol: SymbolId) -> bool {
		match self.a.symbols.symbol(symbol).kind {
			SymbolKind::Use | SymbolKind::MutableUse | SymbolKind::LoopVariable { copy: false } => {
				true
			}
			SymbolKind::PatternBinding => self.aliases.contains_key(&symbol),
			_ => self.reference_parameters.contains_key(&symbol),
		}
	}

	/// Whether what outlives its creation (an escaping closure, a detached
	/// task) holds a reference when it captures `symbol`: a reference whose
	/// value is not loaded. A loaded value (a number…) is copied when it is
	/// captured.
	pub(crate) fn captures_reference(&self, symbol: SymbolId) -> bool {
		self.is_reference_symbol(symbol) && !self.is_loaded(self.a.symbols.symbol(symbol).ty)
	}

	/// Whether a write to `symbol` (or below it) writes the place it
	/// designates: a reference, except a `when … as` binding, which is
	/// immutable.
	pub(crate) fn writes_through(&self, symbol: SymbolId) -> bool {
		self.is_reference_symbol(symbol)
			&& self.a.symbols.symbol(symbol).kind != SymbolKind::PatternBinding
	}

	/// The bindings of a `when … as` arm whose subject is a place designate
	/// it, as `use` names do: the whole binding the payload of the `matched`
	/// member (replacing the subject ends it), a field binding its field. A
	/// binding of a loaded value (a number…) is a copy, on every engine.
	pub(crate) fn bind_arm_references(
		&mut self,
		binding: NodeId,
		subject: NodeId,
		matched: TypeId,
	) {
		let tree = Arc::clone(&self.tree);
		let mut bindings = crate::lower::when::arm_bindings(&tree, &self.a, binding);
		bindings.retain(|item| !self.is_loaded(self.a.symbols.symbol(item.symbol).ty));
		if bindings.is_empty() {
			return;
		}
		// Unlike `use`, a pattern can borrow the cached result of a `derived`.
		let origins = self.reference_origins(subject);
		let Some(&subject_place) = origins.first() else {
			return;
		};
		// the declared type of the place: a narrowed read is still a union's
		let declared = self
			.place_type(subject_place)
			.unwrap_or_else(|| self.type_of(subject));
		let union = matches!(
			self.s.types.kind(declared),
			TypeKind::Union(_) | TypeKind::NamedUnion(..)
		);
		for item in bindings {
			let field = item
				.field
				.map(|field| self.s.types.syms.intern(tree.name(field)));
			let mut below = |place| {
				let place = match union {
					true => self.places.child(place, Step::Payload(matched)),
					false => place,
				};
				match field {
					Some(field) => self.places.child(place, Step::Field(field)),
					None => place,
				}
			};
			let place = below(subject_place);
			let places = origins.iter().map(|&origin| below(origin)).collect();
			self.bind_reference(item.symbol, place, places, subject);
			// a binding below the subject is not the subject itself
			if union || field.is_some() {
				self.body.flow.bind_reference_alias(item.symbol, None);
			}
		}
	}

	/// Whether a read of `symbol` (direct, or by a function that captures it)
	/// checks that it is still valid: a reference, or an iterator. A loop
	/// variable is not: what would invalidate it is refused (`REF012`).
	fn read_checks_validity(&self, symbol: SymbolId) -> bool {
		let loop_variable = matches!(
			self.a.symbols.symbol(symbol).kind,
			SymbolKind::LoopVariable { .. }
		);
		self.is_reference_symbol(symbol) && !loop_variable
			|| self.iterator_locals.contains_key(&symbol)
	}

	/// The local function declared outside the current function through
	/// which `function` reaches its capture `symbol`, if any
	/// (`FnCx::called_captures`).
	pub(crate) fn reached_through(&self, function: NodeId, symbol: SymbolId) -> Option<SymbolId> {
		self.called_captures
			.get(&function)?
			.iter()
			.find(|&&(captured, through)| captured == symbol && self.is_captured(through))
			.map(|&(_, through)| through)
	}

	/// Notes that the current function reaches its capture `symbol` through
	/// the local function `through`, declared outside it. One function is
	/// kept per capture, the outermost: every function a call reaches is
	/// declared in a scope around the caller, so the outermost one stays
	/// outside every function the others are outside of.
	pub(crate) fn note_called_capture(&mut self, symbol: SymbolId, through: SymbolId) {
		let Some(cx) = self.body.functions.last() else {
			return;
		};
		let index = cx
			.called_captures
			.iter()
			.position(|&(captured, _)| captured == symbol);
		let through = match index {
			Some(index) => self.outermost(cx.called_captures[index].1, through),
			None => through,
		};
		let Some(cx) = self.body.functions.last_mut() else {
			return;
		};
		match index {
			Some(index) => cx.called_captures[index].1 = through,
			None => cx.called_captures.push((symbol, through)),
		}
	}

	/// Of two symbols declared in scopes around the same code, the one
	/// declared in the outer scope.
	fn outermost(&self, first: SymbolId, second: SymbolId) -> SymbolId {
		let outer = self.a.symbols.symbol(second).scope;
		let mut current = Some(self.a.symbols.symbol(first).scope);
		while let Some(scope) = current {
			if scope == outer {
				return second;
			}
			current = self.a.symbols.scope(scope).parent;
		}
		first
	}

	/// `REF001`/`REF002` when the reference `symbol`, read at `n` (or by the
	/// local function `through` called at `n`), is invalidated here.
	fn check_reference_valid(&mut self, n: NodeId, symbol: SymbolId, through: Option<NodeId>) {
		if !self.body.flow.reachable {
			return;
		}
		let Some(state) = self.body.flow.ref_state(symbol) else {
			return;
		};
		let current = self.facts.refs.get(state);
		// valid but flushed since: the `watch` blocks the flush point ran
		let flushed = current.invalidated.is_none();
		let Some((by, maybe)) = current
			.invalidated
			.or(current.flushed.map(|by| (by, false)))
		else {
			return;
		};
		if current.reported {
			return;
		}
		let kind = self.a.symbols.symbol(symbol).kind;
		let entry = self.a.symbols.symbol(symbol);
		let name = self.s.types.syms.resolve(entry.name).to_string();
		let line = self.line_of(by);
		// a `start do` is named by its line, not quoted whole
		let (operation, cause) = match self.view(by) {
			View::Start(operand) if matches!(self.view(operand), View::Do(_)) => (
				"start".to_string(),
				format!("the block started on line {line}"),
			),
			_ => (
				self.operation_text(by),
				format!("{} (line {line})", self.invalidation_text(by)),
			),
		};
		let fix = match kind {
			_ if self.a.moved_reads.contains(&by) => format!("use `{name}` before the move"),
			SymbolKind::MutableUse => format!("move it with `reuse {name} = …`"),
			SymbolKind::Let | SymbolKind::Mutable => {
				"an iterator reads its collection: ask for a new one with `values()`".to_string()
			}
			SymbolKind::PatternBinding => {
				format!("read `{name}` before `{operation}`, or copy what you need with `let`")
			}
			// a call initializer would run again (`people.add(…)` adds another)
			_ if self.initialized_by_call(entry.decl_node) => format!(
				"find the element again (`use {name} = ….find(…)`), or copy what you need with `let` before `{operation}`"
			),
			_ => format!(
				"declare it again with `use {name} = {}`",
				self.fix_text(entry.decl_node)
			),
		};
		let reads = match through {
			Some(function) => format!(
				"this call runs `{}`, which reads `{name}`: ",
				self.function_name_of(function)
			),
			None => String::new(),
		};
		let (code, message) = if maybe {
			(
				&REF002,
				format!("{reads}`{name}` may have been invalidated by {cause}: {fix}"),
			)
		} else {
			(
				&REF001,
				format!("{reads}`{name}` was invalidated by {cause}: {fix}"),
			)
		};
		let diagnostic = self.diagnostic(code, n, message);
		// flushed: kept if a `watch` block's effect reaches it (tasks.rs)
		let condition = flushed.then_some(Condition::Flushed(symbol, state));
		self.report_when(None, diagnostic, condition);
		// reported once: its later uses on this path are not reported again
		let current = self.facts.refs.get(state).clone();
		let quiet = self.facts.refs.state(RefState {
			reported: !flushed,
			flushed: None,
			..current
		});
		self.body.flow.set_ref_state(symbol, quiet);
	}

	/// The name of a local function (or `the function` for a lambda).
	fn function_name_of(&self, function: NodeId) -> String {
		self.a
			.functions
			.get(&function)
			.and_then(|info| info.symbol)
			.map_or_else(
				|| "the function".to_string(),
				|symbol| {
					self.s
						.types
						.syms
						.resolve(self.a.symbols.symbol(symbol).name)
						.to_string()
				},
			)
	}

	/// Whether a symbol is a local of an enclosing function, or of a block
	/// of the top-level code around the function (a capture).
	pub(crate) fn is_captured(&self, symbol: SymbolId) -> bool {
		let Some(top) = self.body.functions.last() else {
			return false;
		};
		let mut current = Some(self.a.symbols.symbol(symbol).scope);
		while let Some(scope) = current {
			if scope == top.scope {
				return false;
			}
			let data = self.a.symbols.scope(scope);
			if data.kind == crate::symbols::ScopeKind::Function
				|| self.body.functions.iter().any(|cx| cx.scope == scope)
			{
				return true;
			}
			if data.kind == crate::symbols::ScopeKind::Module {
				return self.a.symbols.is_top_level_block_local(symbol);
			}
			current = data.parent;
		}
		false
	}

	/// Whether a symbol is declared at the top level of the file (or in a
	/// block of it), outside every function.
	fn declared_outside_functions(&self, symbol: SymbolId) -> bool {
		let mut current = Some(self.a.symbols.symbol(symbol).scope);
		while let Some(scope) = current {
			let data = self.a.symbols.scope(scope);
			if data.kind == crate::symbols::ScopeKind::Function
				|| self.body.functions.iter().any(|cx| cx.scope == scope)
			{
				return false;
			}
			current = data.parent;
		}
		true
	}

	// ── module-level references ─────────────────────────────────────────

	/// Whether a symbol is a `use` or `mutable use` declared at the top level
	/// of its file, or as a member of a namespace (no function nor block on
	/// the way to the file).
	pub(super) fn is_module_reference(&self, symbol: SymbolId) -> bool {
		let entry = self.a.symbols.symbol(symbol);
		if !matches!(entry.kind, SymbolKind::Use | SymbolKind::MutableUse) {
			return false;
		}
		// a member of another file's namespace
		if self.modules.proxies.contains_key(&symbol) {
			return true;
		}
		let mut current = Some(entry.scope);
		while let Some(scope) = current {
			let data = self.a.symbols.scope(scope);
			match data.kind {
				crate::symbols::ScopeKind::Module => return true,
				crate::symbols::ScopeKind::Namespace => current = data.parent,
				_ => return false,
			}
		}
		false
	}

	/// A module-level reference that can be invalidated is read only by the
	/// top-level code of its file and the non-escaping lambdas it calls
	/// (reference-checking.md, "Module-level references"): `REF023` (`REF011`
	/// for a `mutable use`) in any other reader, once per reader and
	/// reference. A reader never sees the top-level flow's state of the
	/// reference: whether it is handled here (`true`) depends only on the
	/// declaration and on where the read is written.
	fn read_module_reference(&mut self, n: NodeId, symbol: SymbolId) -> bool {
		let Some(reader) = self.module_reference_reader() else {
			if self.body.functions.is_empty() {
				return false;
			}
			// a lambda of the top-level code can't capture a `mutable use`
			if self.captured_mutable_use(n, symbol) {
				return true;
			}
			if self.module_reference_invalidatable(symbol) {
				// a top-level lambda: refused at its escape (`snapshot_closure`)
				for cx in &self.body.functions {
					let reads = self.module_reference_reads.entry(cx.node).or_default();
					if !reads.iter().any(|&(other, _)| other == symbol) {
						reads.push((symbol, n));
					}
				}
			}
			return false;
		};
		if self.module_reference_invalidatable(symbol) {
			self.report_module_reference(n, symbol, reader);
		}
		true
	}

	/// The reader of a module-level reference read here, when it is not the
	/// top-level code (its statements and the lambdas they hold): the
	/// outermost function, method, test, `watch`, `derived` or started block.
	fn module_reference_reader(&self) -> Option<NodeId> {
		self.body
			.functions
			.iter()
			.find(|cx| {
				cx.symbol.is_some()
					|| cx.test
					|| cx.reactive.is_some()
					|| !matches!(self.view(cx.node), View::Lambda { .. })
			})
			.map(|cx| cx.node)
	}

	/// Whether something can invalidate a module-level reference: it is a
	/// `mutable use`, or its place is in memory owned by a value that is not
	/// a `let` (its path from that value crosses an owning edge). A
	/// declaration that failed (no place recorded, an unknown type) has its
	/// own error: nothing more is said about it.
	pub(super) fn module_reference_invalidatable(&mut self, symbol: SymbolId) -> bool {
		if let Some(&known) = self.module_reference_invalidatable.get(&symbol) {
			return known;
		}
		// a name alias (`use again = store.first`, `use { first } = store`):
		// the reference it names, unknown when it is another file's
		let symbol = self.named_reference(symbol);
		if self.modules.proxies.contains_key(&symbol) {
			return true;
		}
		let entry = self.a.symbols.symbol(symbol);
		if self.s.types.is_recovering(entry.ty) {
			return false;
		}
		let kind = entry.kind;
		let Some(&place) = self.aliases.get(&symbol) else {
			return false;
		};
		if kind == SymbolKind::MutableUse {
			return true;
		}
		let place = self.canonical_reference_place(place);
		let Some(root) = self.place_symbol(place) else {
			return true;
		};
		// a reference into a name alias of another reference: that one's answer
		if root != symbol && self.is_module_reference(root) {
			return self.module_reference_invalidatable(root);
		}
		if self.a.symbols.symbol(root).kind == SymbolKind::Let {
			return false;
		}
		let root_place = self.places.symbol(root);
		let effect_type = self.effect_type.take();
		let invalidatable = self.mutation_invalidates(place, root_place);
		self.effect_type = effect_type;
		// a fact of the declaration, once its place is known
		self.module_reference_invalidatable
			.insert(symbol, invalidatable);
		invalidatable
	}

	/// The reference a name alias of a namespace member designates, through
	/// aliases of aliases (`modules.rs`, `declare_alias`); itself otherwise.
	fn named_reference(&self, mut symbol: SymbolId) -> SymbolId {
		while let Some(&target) = self.modules.aliases.get(&symbol) {
			symbol = target;
		}
		symbol
	}

	/// The lambdas of the top-level code that read module-level references
	/// can't escape: `REF023` at their first read when one does.
	pub(crate) fn check_escaping_module_references(&mut self, lambda: NodeId) {
		let Some(reads) = self.module_reference_reads.get(&lambda).cloned() else {
			return;
		};
		for (symbol, n) in reads {
			self.report_module_reference(n, symbol, lambda);
		}
	}

	/// `REF023` (`REF011` for a `mutable use`): the reference `symbol`, read
	/// at `n` by `reader`, can be changed before `reader` runs.
	fn report_module_reference(&mut self, n: NodeId, symbol: SymbolId, reader: NodeId) {
		if !self.module_reference_reported.insert((reader, symbol)) {
			return;
		}
		let entry = self.a.symbols.symbol(symbol);
		let name = self.s.types.syms.resolve(entry.name).to_string();
		let (kind, ty, declaration) = (entry.kind, entry.ty, entry.decl_node);
		let mutable = kind == SymbolKind::MutableUse;
		// declared in another file: its declaration is not in this tree
		if self
			.modules
			.proxies
			.contains_key(&self.named_reference(symbol))
		{
			let (who, what, inside) = self.module_reference_reader_text(reader);
			let message = format!(
				"`{name}` is a reference declared in another file, which other code can change before {who}: {what} can't use it. Get it inside {inside}, or take it as a parameter"
			);
			let code = if mutable { &REF011 } else { &REF023 };
			let diagnostic = self.diagnostic(code, n, message);
			self.report(diagnostic);
			return;
		}
		let value = self.module_reference_value_text(declaration);
		// the collection or string it is an element of: `town.people`
		let owner = match self.aliases.get(&self.named_reference(symbol)).copied() {
			Some(place) => {
				let place = self.canonical_reference_place(place);
				self.place_text(self.owner_place(place).unwrap_or(place))
			}
			None => "its owner".to_string(),
		};
		let (who, what, inside) = self.module_reference_reader_text(reader);
		let keyword = if mutable { "mutable use" } else { "use" };
		// running a call with effects again would change something: find it
		let again = match &value {
			Some(value) => format!("`{keyword} {name} = {value}`"),
			None if matches!(kind, SymbolKind::LoopVariable { .. }) => {
				format!("walk `{owner}` with `for`")
			}
			None => format!("by finding it again with `{owner}.find(…)`"),
		};
		let fix = match what {
			"a function" => format!(
				"Take it as a parameter (`{name}: {} in {owner}`) or get it inside {inside}: {again}",
				self.display(ty)
			),
			"a `derived` value" => match &value {
				Some(value) => format!("Read `{value}` in its expression instead"),
				None => format!("Find it in its expression instead, with `{owner}.find(…)`"),
			},
			_ => format!("Get it inside {inside} instead: {again}"),
		};
		let (code, message) = if mutable {
			(
				&REF011,
				format!(
					"`{name}` is a `mutable use`, which other code can move before {who}: {what} can't use it. {fix}"
				),
			)
		} else {
			(
				&REF023,
				format!(
					"`{name}` is a reference into `{owner}`, which other code can change before {who}: {what} can't use it. {fix}"
				),
			)
		};
		let diagnostic = self.diagnostic(code, n, message);
		self.report(diagnostic);
	}

	/// The value to declare a module-level reference again with, for
	/// messages: its own, unless running it again changes something
	/// (`people.add(…)`).
	fn module_reference_value_text(&self, declaration: NodeId) -> Option<String> {
		let View::Use { value, .. } = self.view(declaration) else {
			return None;
		};
		let mut call = self.strip_groups(value);
		if let View::Try(inner) = self.view(call) {
			call = self.strip_groups(inner);
		}
		let has_effects = match self.view(call) {
			View::Call { callee, .. } => match self.s.types.kind(self.type_of(callee)) {
				TypeKind::Function(sig) => {
					self.s.types.sig(sig).effects != crate::ids::EffectSetId::EMPTY
				}
				_ => true,
			},
			_ => false,
		};
		(!has_effects).then(|| self.tree.text(value.index()).to_string())
	}

	/// How messages name the reader of a module-level reference: itself, its
	/// kind, and where the reference can be obtained instead.
	fn module_reference_reader_text(&self, reader: NodeId) -> (String, &'static str, &'static str) {
		let (who, what, inside) = self.module_reference_reader_kind(reader);
		match &self.kept_by {
			Some(why) => (format!("{who} ({why})"), what, inside),
			None => (who, what, inside),
		}
	}

	fn module_reference_reader_kind(&self, reader: NodeId) -> (String, &'static str, &'static str) {
		let cx = self.body.functions.iter().find(|cx| cx.node == reader);
		if let Some(symbol) = cx.and_then(|cx| cx.symbol) {
			let name = self
				.s
				.types
				.syms
				.resolve(self.a.symbols.symbol(symbol).name);
			return (format!("`{name}` runs"), "a function", "the function");
		}
		match cx.map(|cx| (cx.test, cx.reactive)) {
			Some((true, _)) => ("this test runs".into(), "a test", "the test"),
			Some((_, Some(crate::check::reactivity::ReactiveBody::Watch))) => (
				"this `watch` block runs".into(),
				"a `watch` block",
				"the block",
			),
			Some((_, Some(crate::check::reactivity::ReactiveBody::Derived))) => (
				"this `derived` value is computed".into(),
				"a `derived` value",
				"",
			),
			Some(_) if !matches!(self.view(reader), View::Lambda { .. }) => (
				"this started block runs".into(),
				"a started block",
				"the block",
			),
			_ => ("this function runs".into(), "a function", "the function"),
		}
	}

	/// The operation that invalidated a reference, quoted: `` `persons.push` ``,
	/// or the move of a value that gives its place up (`moved_reads`).
	fn invalidation_text(&self, by: NodeId) -> String {
		let operation = self.operation_text(by);
		if self.a.moved_reads.contains(&by) {
			format!("the move of `{operation}`")
		} else {
			format!("`{operation}`")
		}
	}

	/// The operation that invalidated a reference, for messages:
	/// `persons.push`, `people[0] = …`.
	fn operation_text(&self, by: NodeId) -> String {
		match self.view(by) {
			View::Call { callee, .. } => self.tree.text(callee.index()).to_string(),
			View::Assignment { target, .. } | View::CompoundAssignment { target, .. } => {
				format!("{} = …", self.tree.text(target.index()))
			}
			_ => self.tree.text(by.index()).to_string(),
		}
	}

	/// The lookup, or the `none` of a `reuse`, that may have left the
	/// reference `symbol` designating nothing here: `None` when it designates
	/// a place, or when a narrowing proves it (`if slot is not none`), or
	/// when it is invalidated (`REF001`/`REF002` say what to fix).
	pub(super) fn absent_designation(&mut self, symbol: SymbolId) -> Option<NodeId> {
		let state = self.facts.refs.get(self.body.flow.ref_state(symbol)?);
		if state.invalidated.is_some() {
			return None;
		}
		let origin = state.absent?;
		let current = self.current_type(symbol);
		self.has_none(current).then_some(origin)
	}

	/// `REF022`: a write through a reference that may designate nothing.
	/// `target` is the written place or the mutated argument. A write the
	/// narrowing allows proves the place present for the rest of the path
	/// (writing `none` into it keeps it). Flow part; returns whether it
	/// reported.
	pub(crate) fn report_absent_designation(&mut self, target: NodeId) -> bool {
		let Some(symbol) = self.written_reference(target) else {
			// a lookup given itself: `replace(counts, counts.get(5), 7)`
			let origin = self.evaluated_origins(target).absent;
			return origin.is_some_and(|origin| self.report_absent(target, origin, None));
		};
		let Some(state) = self.body.flow.ref_state(symbol) else {
			return false;
		};
		// an invalidated reference is `REF001`/`REF002`: its fix comes first
		let current = self.facts.refs.get(state);
		if current.absent.is_none() || current.invalidated.is_some() {
			return false;
		}
		let Some(origin) = self.absent_designation(symbol) else {
			let present = RefState {
				absent: None,
				..self.facts.refs.get(state).clone()
			};
			let present = self.facts.refs.state(present);
			self.body.flow.set_ref_state(symbol, present);
			return false;
		};
		let name = self
			.s
			.types
			.syms
			.resolve(self.a.symbols.symbol(symbol).name)
			.to_string();
		self.report_absent(target, origin, Some(name))
	}

	/// Reports `REF022` at `target`, which may designate nothing since
	/// `origin`; `name`: the reference written through, `None` for a lookup.
	fn report_absent(&mut self, target: NodeId, origin: NodeId, name: Option<String>) -> bool {
		// an optional argument already refused by its parameter's type
		if self.refused_at(target) {
			return true;
		}
		let set_to_none = matches!(self.view(self.strip_groups(origin)), View::None);
		let why = if set_to_none {
			format!("it was set to `none` on line {}", self.line_of(origin))
		} else {
			format!(
				"`{}` returns no reference {}",
				self.tree.text(origin.index()),
				self.when_nothing_found(origin)
			)
		};
		let message = match name {
			Some(name) => format!(
				"`{name}` may designate nothing ({why}): check it first: `if {name} is not none {{ … }}`"
			),
			None if set_to_none => {
				format!("the reference given here may designate nothing ({why}): check it first")
			}
			None => format!(
				"{why}: bind it and check it first: `use found = {}`, then `if found is not none {{ … }}`",
				self.tree.text(origin.index())
			),
		};
		let diagnostic = self.diagnostic(&REF022, target, message);
		self.report_flow(diagnostic);
		true
	}

	/// The reference a write starts from (`slot` in `slot.count = 1`). An
	/// assignment asks before it checks its target (so that the target is
	/// checked quietly when the write is refused): on the first walk of the
	/// statement, the name is not resolved yet, and is looked up in its scope.
	fn written_reference(&mut self, target: NodeId) -> Option<SymbolId> {
		let mut root = self.strip_groups(target);
		while let View::Access { target, .. } | View::Index { target, .. } = self.view(root) {
			root = self.strip_groups(target);
		}
		let View::Name(name) = self.view(root) else {
			return None;
		};
		let symbol = match self.a.resolution(root) {
			Resolution::Local(symbol) => symbol,
			Resolution::Unresolved => {
				let sym = self.s.types.syms.intern(self.tree.name(name));
				self.a.symbols.lookup(self.body.scope, sym)?
			}
			_ => return None,
		};
		self.writes_through(symbol).then_some(symbol)
	}

	/// When a lookup finds nothing, for the message of `REF022`.
	fn when_nothing_found(&self, lookup: NodeId) -> &'static str {
		let View::Call { callee, .. } = self.view(self.strip_groups(lookup)) else {
			return "when it finds nothing";
		};
		let callee = self.strip_groups(callee);
		let method = match self.view(callee) {
			View::Access { members, .. } => members.iter().last(),
			_ => None,
		};
		let path = match method.map(|member| self.a.resolution(member)) {
			Some(Resolution::Builtin(builtin)) => crate::builtins::get(builtin).path,
			_ => return "when it finds nothing",
		};
		let keyed = self
			.callee_receiver_type(callee)
			.is_some_and(|ty| self.map_key(ty).is_some());
		match path.rsplit('#').next() {
			Some("find") => "when no element matches",
			Some("get") if keyed => "when the key is missing",
			Some("get") => "when the index is out of bounds",
			_ => "when it finds nothing",
		}
	}

	/// The line of a node.
	pub(crate) fn line_of(&self, n: NodeId) -> usize {
		let start = self.span(n).start as usize;
		// the lines that start at or before it (a binary search: every
		// flushed read builds its message)
		(self.tree.source_map.line_starts).partition_point(|&line| line <= start)
	}

	/// Whether a `use` declaration's value is a call (through `try`).
	fn initialized_by_call(&self, declaration: NodeId) -> bool {
		let View::Use { value, .. } = self.view(declaration) else {
			return false;
		};
		let mut value = self.strip_groups(value);
		if let View::Try(inner) = self.view(value) {
			value = self.strip_groups(inner);
		}
		matches!(self.view(value), View::Call { .. })
	}

	/// The value of a `use` declaration with its index replaced by `...`
	/// when not a literal: `persons[...]`.
	fn fix_text(&self, declaration: NodeId) -> String {
		let View::Use { value, .. } = self.view(declaration) else {
			return "…".to_string();
		};
		let value = self.strip_groups(value);
		let value = match self.view(value) {
			View::Try(inner) => self.strip_groups(inner),
			_ => value,
		};
		match self.view(value) {
			View::Index { target, index }
				if !matches!(self.view(self.strip_groups(index)), View::Integer(_)) =>
			{
				format!("{}[...]", self.tree.text(target.index()))
			}
			_ => self.tree.text(value.index()).to_string(),
		}
	}

	// ── invalidation ──────────────────────────────────────────────────────

	/// Marks the references an effect on `place` invalidates (advanced
	/// brief §5.5), and drops the facts known through them.
	pub(crate) fn invalidate_references(&mut self, place: PlaceId, invalidates: bool, n: NodeId) {
		if self.body.flow.refs.is_empty() {
			return;
		}
		let raw_place = place;
		let place = self.canonical_reference_place(place);
		let refs = self.body.flow.refs.clone();
		for (symbol, state) in refs {
			let current = self.facts.refs.get(state).clone();
			if current.invalidated == Some((n, false)) {
				continue;
			}
			let designated_places: Vec<_> = current
				.places
				.iter()
				.map(|&place| self.canonical_reference_place(place))
				.collect();
			let (bounded, reached) = self.change_reaches(symbol, &current, raw_place, invalidates);
			let touched = bounded
				|| reached
				|| designated_places
					.iter()
					.any(|&designated| self.may_overlap(designated, place));
			if touched {
				// the facts read through the alias may be stale; its narrowing
				// stays when the effect is below what it designates, or changes
				// its payload only (`found.count = 1`, `found.add(1)`)
				let depth = self.place_steps(place).len();
				let payload_only = designated_places.iter().all(|&designated| {
					self.place_steps(designated).len() < depth
						|| designated == place && self.kept_narrowings.contains(&designated)
				});
				let own = self.places.symbol(symbol);
				let narrowed = payload_only
					.then(|| self.body.flow.fact(own))
					.flatten()
					.map(|fact| self.facts.fact_value(fact))
					.filter(|fact| !fact.narrowed.is_unset());
				self.body.flow.drop_below(&self.places, own);
				if let Some(narrowed) = narrowed {
					let fact = self.facts.fact(crate::flow::Fact {
						narrowed: narrowed.narrowed,
						narrowed_at: narrowed.narrowed_at,
						..crate::flow::Fact::TOP
					});
					self.body.flow.set_fact(own, fact);
				}
			}
			if !reached || current.invalidated.is_some_and(|(_, maybe)| !maybe) {
				continue;
			}
			let next = self.facts.refs.state(RefState {
				invalidated: Some((n, false)),
				reported: false,
				..current
			});
			self.body.flow.set_ref_state(symbol, next);
		}
	}

	/// A flush point `n` runs the `watch` blocks: the valid references are
	/// marked, and a read of one is a conditional `REF001`; a loop over a
	/// collection they may change is a conditional `REF012`.
	pub(crate) fn mark_flushed_references(&mut self, n: NodeId) {
		for collection in self.body.flow.iterating.clone() {
			let what = self.place_text(collection);
			let message = format!(
				"the `watch` blocks that may run here change `{what}` while the loop iterates over it: apply the change after the loop"
			);
			let diagnostic = self.diagnostic(&REF012, n, message);
			self.report_when(None, diagnostic, Some(Condition::Iterated(collection)));
		}
		for (symbol, state) in self.body.flow.refs.clone() {
			let current = self.facts.refs.get(state).clone();
			if current.invalidated.is_none() && current.flushed.is_none() {
				let next = self.facts.refs.state(RefState {
					flushed: Some(n),
					..current
				});
				self.body.flow.set_ref_state(symbol, next);
			}
		}
	}

	/// Whether a change of `raw_place` (`invalidates`: an `invalidates`
	/// effect) reaches the reference `symbol` in `current` through its
	/// bounds, and whether it invalidates it: through a bound, or below an
	/// owning edge of a place it designates (reference-checking.md).
	pub(crate) fn change_reaches(
		&mut self,
		symbol: SymbolId,
		current: &RefState,
		raw_place: PlaceId,
		invalidates: bool,
	) -> (bool, bool) {
		let place = self.canonical_reference_place(raw_place);
		let designated_places: Vec<_> = (current.places.iter())
			.map(|&place| self.canonical_reference_place(place))
			.collect();
		let link_write = !invalidates && self.reference_field_collection(raw_place).is_some();
		let bounded = !link_write
			&& current.bounds.iter().any(|bound| {
				if bound
					.formal
					.is_some_and(|formal| self.place_symbol(raw_place) == Some(formal))
				{
					return false;
				}
				let owner = self.canonical_reference_place(bound.place);
				self.may_overlap(owner, place)
					&& (invalidates
						|| self
							.effect_type
							.or_else(|| self.place_type(raw_place))
							.is_none_or(|ty| {
								self.type_reference_reaches(
									ty,
									self.a.symbols.symbol(symbol).ty,
									ReferenceReach::Owned,
								)
							}))
			});
		// A descendant bound's representative is metadata, not an exact place.
		// A formal root remains exact relative to effects through that same root.
		let precise = current.bounds.is_empty()
			|| current.bounds.iter().any(|bound| {
				bound
					.formal
					.is_some_and(|formal| self.place_symbol(raw_place) == Some(formal))
			});
		let reached = !self.effect_protected_references.contains(&symbol)
			&& (bounded
				|| precise
					&& designated_places.iter().any(|&designated| {
						let ty = self.a.symbols.symbol(symbol).ty;
						if self
							.derived_inputs(designated, ty)
							.into_iter()
							.any(|source| self.may_overlap(source, place))
						{
							return true;
						}
						if invalidates {
							self.may_be_at_or_below(designated, place)
						} else {
							self.mutation_invalidates(designated, place)
						}
					}));
		(bounded, reached)
	}

	/// Follow type projections, distinguishing owning edges from read-only
	/// set elements and map keys. Relation fields never own their targets.
	fn type_reference_reaches(
		&mut self,
		owner: TypeId,
		referent: TypeId,
		property: ReferenceReach,
	) -> bool {
		let mut pending = vec![(owner, false)];
		let mut seen = rustc_hash::FxHashSet::default();
		while let Some((ty, reached)) = pending.pop() {
			if !seen.insert((ty, reached)) {
				continue;
			}
			if reached
				&& (self.s.types.satisfies(ty, referent) || self.s.types.satisfies(referent, ty))
			{
				return true;
			}
			match self.s.types.kind(ty) {
				TypeKind::Collection(kind, item, key) => {
					let item_reached = reached
						|| property == ReferenceReach::Owned
						|| matches!(kind, CollKind::Set | CollKind::GrowingSet);
					pending.push((item, item_reached));
					if matches!(kind, CollKind::Map | CollKind::GrowingMap) {
						pending.push((key, true));
					}
				}
				TypeKind::Object(_) => pending.extend(
					self.s
						.types
						.fields_of(ty)
						.iter()
						.filter(|field| !field.flags.contains(crate::types::FieldFlags::RELATION))
						.map(|field| (field.ty, reached)),
				),
				TypeKind::Tuple(list) | TypeKind::Union(list) => {
					let reached = reached
						|| property == ReferenceReach::Owned
							&& matches!(self.s.types.kind(ty), TypeKind::Union(_));
					pending.extend(
						self.s
							.types
							.list_items(list)
							.iter()
							.map(|&item| (item, reached)),
					);
				}
				TypeKind::Rec(_) => pending.push((self.s.types.unfold(ty), reached)),
				TypeKind::NamedUnion(nominal, mask) => {
					if property == ReferenceReach::Owned
						&& matches!(self.s.types.kind(referent), TypeKind::Member(target, index) if target == nominal && self.s.types.mask_has(mask, index))
					{
						return true;
					}
					let reached = reached || property == ReferenceReach::Owned;
					for index in 0..self
						.s
						.types
						.sym_list(self.s.types.nominal(nominal).members)
						.len()
					{
						if self.s.types.mask_has(mask, index as u16) {
							pending.push((self.s.types.payload(nominal, index as u16), reached));
						}
					}
				}
				TypeKind::Member(nominal, index) => {
					pending.push((self.s.types.payload(nominal, index), reached))
				}
				TypeKind::String | TypeKind::StringLit(_) => {
					if property == ReferenceReach::Owned
						&& self.s.types.satisfies(TypeId::STRING, referent)
					{
						return true;
					}
				}
				TypeKind::Bytes => {
					if property == ReferenceReach::Owned
						&& (self.s.types.satisfies(TypeId::BYTE, referent)
							|| self.s.types.satisfies(TypeId::BYTES, referent))
					{
						return true;
					}
				}
				TypeKind::Param(_) | TypeKind::Unknown => {
					if reached || property == ReferenceReach::Owned {
						return true;
					}
				}
				TypeKind::CArray(item, _) => pending.push((item, reached)),
				_ => {}
			}
		}
		false
	}

	/// `mutates p` invalidates `r` when `r` is strictly below `p` and the
	/// route from `p` to `r` crosses an element of a collection or a string
	/// (advanced brief §5.5, `mutation_invalidates`).
	fn mutation_invalidates(&mut self, r: PlaceId, p: PlaceId) -> bool {
		if !self.may_be_at_or_below(r, p) {
			return false;
		}
		let (r_steps, p_steps) = (self.place_steps(r), self.place_steps(p));
		if r_steps.len() <= p_steps.len() {
			return false;
		}
		// the type the effect sees: the callee's declared one (`effects.rs`)
		let Some(mut ty) = self.effect_type.or_else(|| self.place_type(p)) else {
			return true;
		};
		for step in &r_steps[p_steps.len()..] {
			// below a union (or an optional) the change may replace the member
			// that held the payload (reference-checking.md, owning edges); a
			// type parameter left by the call's substitution is never flat
			if matches!(
				self.s.types.kind(ty),
				TypeKind::Union(_) | TypeKind::NamedUnion(..) | TypeKind::Param(_)
			) && !matches!(step, Step::Length | Step::Size | Step::Capacity)
			{
				return true;
			}
			match step {
				Step::Field(name) => {
					// a union member: the fields of its payload
					if let TypeKind::Member(nominal, index) = self.s.types.kind(ty) {
						ty = self.s.types.payload(nominal, index);
					}
					let field = self
						.s
						.types
						.fields_of(ty)
						.iter()
						.find(|field| field.name == *name)
						.map(|field| field.ty);
					match field {
						Some(field) => ty = field,
						None => return false,
					}
				}
				Step::Length | Step::Size | Step::Capacity => return false,
				Step::Payload(member) => ty = *member,
				_ => return !self.is_flat(ty),
			}
		}
		false
	}

	/// The declared type of a place: its root's type, then the fields and
	/// elements along its steps.
	pub(crate) fn place_type(&self, place: PlaceId) -> Option<TypeId> {
		self.projected_place_type(place, false)
	}

	fn projected_place_type(&self, place: PlaceId, narrowed: bool) -> Option<TypeId> {
		let symbol = self.place_symbol(place)?;
		let mut ty = self.a.symbols.symbol(symbol).ty;
		for step in self.place_steps(place) {
			if narrowed
				&& let &[TypeId::NONE, inner] | &[inner, TypeId::NONE] =
					self.s.types.union_members(&ty)
			{
				ty = inner;
			}
			ty = match step {
				Step::Field(name) => self
					.s
					.types
					.fields_of(ty)
					.iter()
					.find(|field| field.name == name)
					.map(|field| field.ty)?,
				Step::Length | Step::Size | Step::Capacity => TypeId::INTEGER,
				Step::Payload(member) => member,
				Step::Index(_) | Step::All | Step::Range(..) | Step::Child | Step::Characters => {
					match self.s.types.kind(ty) {
						TypeKind::Collection(CollKind::Map, value, _) => value,
						TypeKind::Collection(_, item, _) => item,
						TypeKind::Bytes => TypeId::BYTE,
						TypeKind::String => TypeId::STRING,
						_ => return None,
					}
				}
			};
		}
		Some(ty)
	}

	/// A flat value owns no memory (advanced brief §3.2): a primitive, a
	/// union of literals, an enumeration, an object of flat fields.
	pub(super) fn is_flat(&self, ty: TypeId) -> bool {
		match self.s.types.kind(ty) {
			TypeKind::Int(_)
			| TypeKind::Float(_)
			| TypeKind::FloatLit(..)
			| TypeKind::Boolean
			| TypeKind::BoolLit(_)
			| TypeKind::Percentage
			| TypeKind::Enum(..)
			| TypeKind::EnumMember(..)
			| TypeKind::None => true,
			TypeKind::Union(list) => self.s.types.list_items(list).iter().all(|&member| {
				matches!(
					self.s.types.kind(member),
					TypeKind::BoolLit(_) | TypeKind::StringLit(_) | TypeKind::None
				) || self
					.s
					.types
					.as_int(member)
					.is_some_and(|int| int.min == int.max)
			}),
			TypeKind::Object(_) => self
				.s
				.types
				.fields_of(ty)
				.iter()
				.all(|field| self.is_flat(field.ty)),
			_ => false,
		}
	}
}

/// The keyword of a declaration kind, for messages.
fn keyword_of(kind: SymbolKind) -> &'static str {
	match kind {
		SymbolKind::Let => "let",
		SymbolKind::Mutable => "mutable",
		SymbolKind::Use => "use",
		SymbolKind::Parameter { .. } | SymbolKind::SelfParameter => "a parameter",
		_ => "another declaration",
	}
}
