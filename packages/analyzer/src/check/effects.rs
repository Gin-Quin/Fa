//! Effects in the walk (advanced brief §3, types brief §4.3): places of
//! expressions, `mutates`/`invalidates` in signatures, effects of writes
//! and calls, their coverage by the declared effects, the iteration rule.
//!
//! - An expression designating a place (`player.score`, `bodies[j].vx`, a
//!   `use` alias, a `for` variable over a collection) has evaluated flow places
//!   ([`Walker::places_of`]): a root symbol and steps, an index step carrying
//!   the identity of its index (advanced brief §5.4).
//! - Every write and every call with effects goes through
//!   [`Walker::record_effect`]: the facts at and below the place go, the
//!   iteration rule is checked (`REF012`), the references it invalidates are
//!   marked (`references.rs`), and an effect on a parameter, `self` or a
//!   module-level value is accumulated in the function being walked.
//! - A named function with a block body, or with declared effects, must
//!   declare every effect it has (`EFF001`–`EFF004`); a single-expression
//!   body, a lambda, a test and the top level infer theirs. The function
//!   type carries the effects (`FnSig::effects`), substituted at each call.
//! - A lambda's effects on places it captures are effects of the code that
//!   creates it (it runs during the call it is given to); a local function's
//!   are applied at each of its calls.

use std::sync::Arc;

use ethnum::I256;
use smallvec::SmallVec;

use crate::analysis::{Argument, Callee};
use crate::builtins::effects::BuiltinEffect;
use crate::check::{FnCx, Walker};
use crate::diagnostics::Diagnostic;
use crate::diagnostics::codes::advanced::{
	EFF001, EFF002, EFF003, EFF004, EFF005, EFF007, EFF008, EFF009, EFF011, EFF014, EFF016, EFF021,
	MEM003, REF012, REF014, REF015, REF021,
};
use crate::effects::{covers_any, normalized_set, path_text, set_covers};
use crate::flow::{Identity, PlaceRoot, Step};
use crate::ids::{EffectSetId, NodeId, PathId, PlaceId, SymbolId, TypeId};
use crate::symbols::{DeclState, Resolution, ScopeKind, SymbolKind};
use crate::syntax::{self, ArithOp, View};
use crate::types::relate::Mode;
use crate::types::{
	CollKind, ConstValue, FieldFlags, Ownership, PathRoot, PathStep, TypeFlags, TypeKind,
};

/// A captured place changed by a function literal, recorded where it is
/// created (`BodyCx::value_changes`).
#[derive(Copy, Clone, Debug)]
pub struct ValueChange {
	/// The function literal.
	pub call: NodeId,
	pub place: PlaceId,
}

/// An effect of the function being walked, on a place of its flow.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct EffectEntry {
	/// The place changed.
	pub place: PlaceId,
	/// `invalidates` (elements removed or moved), else `mutates`.
	pub invalidates: bool,
	/// The write or the call.
	pub node: NodeId,
	/// The effect comes from a call (`EFF001`), not a write (`EFF003`).
	pub call: bool,
	/// What the effect may assign, wherever a call replays it: what was
	/// loaded from there before is stale (`Walker::assign_held`).
	pub assigns: Assigns,
}

/// What a function names that a call of it may use besides its arguments
/// (`Walker::function_module_uses`).
#[derive(Clone, Debug, Default)]
pub struct ModuleUses {
	/// The module-level values it uses.
	pub values: Vec<SymbolId>,
	/// The functions of this file it names.
	pub callees: Vec<NodeId>,
}

/// A check of a call into the caller's own recursion group, which needs the
/// final `Walker::module_values_used` of its callee: made when the walk of
/// the file ends (`Walker::finish_module_values`).
#[derive(Clone, Debug)]
pub enum ModuleValuesSite {
	/// `REF013`: the arguments the call changes, which a value the callee
	/// (`None`) or a function given to it (that argument) uses may designate.
	Read(Vec<(PlaceId, bool, Option<NodeId>)>, Option<NodeId>),
	/// `REF013`: what a function given to the callee (named for the
	/// message) changes, which a module-level value it uses may designate.
	Changes(String, Vec<PlaceId>),
	/// `EFF021`: the arguments, functions given with undeclared effects on
	/// their parameters among them.
	Given(Vec<Argument>),
}

/// What an effect may assign, for the references held across it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Assigns {
	/// Nothing: the place is changed in place (a built-in method).
	Nothing,
	/// The place and what is below it: a write that is not a call, a path
	/// of a callee's effects (a signature does not say more).
	Place,
	/// Only what is strictly below the place: a callee that mutates its
	/// parameter, which is never replaced (`EFF006`).
	Below,
}

/// Who the root of a place belongs to, seen from the function being walked.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
enum Owner {
	/// A local of the function: not an effect of the function.
	Local,
	/// A parameter (or `self`) of the function.
	Param,
	/// A local or parameter of an enclosing function, captured.
	Captured,
	/// A module-level value.
	Module,
	/// Code outside any function (the top level), or not a value.
	Outside,
}

/// Whether a place may be written.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub(crate) enum Writable {
	/// A `mutable` root, a parameter (its effects are declared or inferred).
	Yes,
	/// An immutable root (`let`, a `for` copy, a pattern binding…).
	No(SymbolId),
}

impl Walker<'_> {
	// ── places ────────────────────────────────────────────────────────────

	/// Every place the expression may designate in the current flow state.
	/// Consumers of effects and ownership must inspect the complete set.
	pub(crate) fn places_of(&mut self, n: NodeId) -> Vec<PlaceId> {
		let n = self.strip_groups(n);
		let tree = Arc::clone(&self.tree);
		match syntax::view(&tree, n) {
			View::Try(inner) | View::Spread(inner) => self.places_of(inner),
			View::Call { .. } => self
				.reference_results
				.get(&n)
				.map(|value| value.places.clone())
				.unwrap_or_default(),
			View::Name(_) => match self.a.resolution(n) {
				Resolution::Local(symbol) => self.symbol_places(symbol),
				_ => Vec::new(),
			},
			View::Access { target, members } | View::OptionalAccess { target, members } => {
				self.access_places(target, &members.iter().collect::<Vec<_>>())
			}
			View::Index { target, index } => {
				let places = self.places_of(target);
				let step = if self.type_of(self.strip_groups(index)) == TypeId::RANGE {
					Step::All
				} else {
					Step::Index(self.reference_index_identity(index, Some(self.type_of(target))))
				};
				places
					.into_iter()
					.map(|place| self.places.child(place, step))
					.collect()
			}
			_ => self.evaluated_origins(n).places.clone(),
		}
	}
	pub(crate) fn access_places(&mut self, target: NodeId, members: &[NodeId]) -> Vec<PlaceId> {
		let mut members = members.iter().copied();
		let mut places = self.places_of(target);
		while places.is_empty() {
			let Some(member) = members.next() else {
				return places;
			};
			let Resolution::Local(symbol) = self.a.resolution(member) else {
				return places;
			};
			if !self.is_namespace(symbol) {
				places = self.symbol_places(symbol);
				break;
			}
		}
		for member in members {
			places = places
				.into_iter()
				.filter_map(|place| {
					let place = self.reference_field_target(place);
					self.member_step(place, member)
				})
				.collect();
		}
		places
	}

	/// A singleton proof for numeric facts and narrowing only.
	pub(crate) fn place_of(&mut self, node: NodeId) -> Option<PlaceId> {
		let places = self.places_of(node);
		if let [place] = places.as_slice() {
			Some(*place)
		} else {
			None
		}
	}

	pub(crate) fn symbol_places(&mut self, symbol: SymbolId) -> Vec<PlaceId> {
		if let Some(state) = self.body.flow.ref_state(symbol) {
			return self.facts.refs.get(state).places.to_vec();
		}
		// Fixed iteration aliases and captures have a single entry place.
		if let Some(&place) = self.aliases.get(&symbol) {
			return vec![place];
		}
		match self.a.symbols.symbol(symbol).kind {
			SymbolKind::Function
			| SymbolKind::Type
			| SymbolKind::TypeParameter
			| SymbolKind::Namespace
			| SymbolKind::Test
			| SymbolKind::NameAlias => Vec::new(),
			_ => vec![self.places.symbol(symbol)],
		}
	}

	pub(crate) fn symbol_target(&mut self, symbol: SymbolId) -> Option<PlaceId> {
		let places = self.symbol_places(symbol);
		if let [place] = places.as_slice() {
			Some(*place)
		} else {
			None
		}
	}

	/// The place of a member of `place`: a field, `.length`, `.size`.
	pub(crate) fn member_step(&mut self, place: PlaceId, member: NodeId) -> Option<PlaceId> {
		let View::Name(name) = self.view(member) else {
			return None;
		};
		let text = self.tree.name(name).to_string();
		let step = match self.a.resolution(member) {
			Resolution::Field(..) => Step::Field(self.s.types.syms.intern(&text)),
			_ if self.common_union_fields.contains(&member) => {
				Step::Field(self.s.types.syms.intern(&text))
			}
			Resolution::Builtin(builtin) => {
				let path = crate::builtins::get(builtin).path;
				if path.ends_with("#length") {
					Step::Length
				} else if path.ends_with("#size") {
					Step::Size
				} else if path.ends_with("#capacity") {
					Step::Capacity
				} else if path.starts_with("Range#") || path == "Guard#value" {
					Step::Field(self.s.types.syms.intern(&text))
				} else {
					return None;
				}
			}
			_ => return None,
		};
		Some(self.places.child(place, step))
	}

	/// The identity of an index (advanced brief §5.4): its exact value, an
	/// immutable binding plus an offset, `c.length` plus an offset, else a
	/// snapshot of its interval.
	pub(crate) fn identity_of(&mut self, index: NodeId) -> Identity {
		let index = self.strip_groups(index);
		// a string or boolean key of a map
		if matches!(self.view(index), View::String(_) | View::Boolean(_))
			&& let Some(key) = self.key_constant(index)
		{
			return Identity::Key(key);
		}
		let set = self.value_set(index);
		if let Some(value) = set.as_ref().and_then(|set| set.as_exact())
			&& let Ok(value) = i64::try_from(value)
		{
			return Identity::Exact(value);
		}
		if let Some(identity) = self.symbolic_identity(index) {
			return identity;
		}
		match set {
			Some(set) if set.hull != crate::types::Interval::full() => {
				Identity::Interval(self.facts.interval(set.hull))
			}
			_ => Identity::Unknown,
		}
	}

	/// References save the evaluated sequence index. A negative value is not
	/// numerically distinct from its normalized positive position; map keys keep
	/// their raw value. Length-based indices retain an interval snapshot.
	pub(super) fn reference_index_identity(
		&mut self,
		index: NodeId,
		container: Option<TypeId>,
	) -> Identity {
		let identity = self.identity_of(index);
		self.normalize_reference_index(identity, container)
	}

	fn normalize_reference_index(
		&mut self,
		identity: Identity,
		container: Option<TypeId>,
	) -> Identity {
		if container.is_some_and(|ty| {
			matches!(
				self.s.types.kind(ty),
				TypeKind::Collection(CollKind::Map | CollKind::GrowingMap, ..)
			)
		}) {
			return identity;
		}
		match identity {
			Identity::Exact(value) if value < 0 => Identity::FromEnd(value),
			Identity::Symbol(symbol, offset)
				if self
					.identity_interval(identity)
					.is_none_or(|range| range.lo < I256::ZERO) =>
			{
				Identity::NormalizedSymbol(symbol, offset)
			}
			Identity::Interval(id) if self.facts.interval_value(id).lo < I256::ZERO => {
				Identity::Unknown
			}
			Identity::LengthOf(place, offset)
				if self
					.identity_interval(identity)
					.is_some_and(|range| range.lo >= I256::ZERO) =>
			{
				Identity::LengthSnapshot(place, offset, self.body.flow.track_reference_epoch(place))
			}
			Identity::LengthOf(..) => Identity::Unknown,
			other => other,
		}
	}

	/// `i`, `i + 1`, `c.length - 1` (an immutable `i`).
	fn symbolic_identity(&mut self, index: NodeId) -> Option<Identity> {
		let tree = Arc::clone(&self.tree);
		let (base, offset) = match syntax::view(&tree, index) {
			View::Arithmetic {
				op: op @ (ArithOp::Add | ArithOp::Subtract),
				operands,
			} if operands.len() == 2 => {
				let (left, right) = (operands.first()?, operands.iter().nth(1)?);
				let View::Integer(value) = syntax::view(&tree, self.strip_groups(right)) else {
					return None;
				};
				let value = i32::try_from(value).ok()?;
				(left, if op == ArithOp::Add { value } else { -value })
			}
			_ => (index, 0),
		};
		if let Some(collection) = self.length_access(base) {
			let place = self.symbol_target(collection)?;
			return Some(Identity::LengthOf(place, offset));
		}
		let symbol = self.read_local(base)?;
		matches!(
			self.a.symbols.symbol(symbol).kind,
			SymbolKind::Let
				| SymbolKind::Parameter { .. }
				| SymbolKind::LoopVariable { copy: true }
		)
		.then_some(Identity::Symbol(symbol, offset))
	}

	/// The root symbol of a place.
	pub(crate) fn place_symbol(&self, place: PlaceId) -> Option<SymbolId> {
		match self.places.get(place).root {
			PlaceRoot::Symbol(symbol) => Some(symbol),
			_ => None,
		}
	}

	/// The steps of a place, from its root.
	pub(crate) fn place_steps(&self, place: PlaceId) -> Vec<Step> {
		let mut steps = Vec::new();
		let mut current = place;
		loop {
			let entry = self.places.get(current);
			match (entry.parent, entry.step) {
				(Some(parent), Some(step)) => {
					steps.push(step);
					current = parent;
				}
				_ => break,
			}
		}
		steps.reverse();
		steps
	}

	/// Prints a place for messages: `bodies[j].vx`, `scores[..]`.
	pub(crate) fn place_text(&self, place: PlaceId) -> String {
		let mut text = self.place_symbol(place).map_or_else(
			|| "this value".to_string(),
			|symbol| {
				let name = self.a.symbols.symbol(symbol).name;
				self.s.types.syms.resolve(name).to_string()
			},
		);
		for step in self.place_steps(place) {
			match step {
				Step::Field(name) => {
					text.push('.');
					text.push_str(self.s.types.syms.resolve(name));
				}
				Step::Index(Identity::Exact(value)) => text.push_str(&format!("[{value}]")),
				Step::Index(Identity::Symbol(symbol, offset)) => {
					let name = self.a.symbols.symbol(symbol).name;
					let name = self.s.types.syms.resolve(name);
					match offset {
						0 => text.push_str(&format!("[{name}]")),
						k if k > 0 => text.push_str(&format!("[{name} + {k}]")),
						k => text.push_str(&format!("[{name} - {}]", -k)),
					}
				}
				Step::Index(_) | Step::All | Step::Range(..) | Step::Child => text.push_str("[..]"),
				Step::Length => text.push_str(".length"),
				Step::Size => text.push_str(".size"),
				Step::Capacity => text.push_str(".capacity"),
				Step::Payload(_) | Step::Characters => {}
			}
		}
		text
	}

	/// Whether a place may be written: its root is `mutable` or a parameter.
	pub(crate) fn place_writable(&self, place: PlaceId) -> Writable {
		let Some(symbol) = self.place_symbol(place) else {
			return Writable::Yes;
		};
		let entry = self.a.symbols.symbol(symbol);
		if self.readonly_place(place) {
			return Writable::No(symbol);
		}
		if self.s.types.is_recovering(entry.ty) {
			return Writable::Yes;
		}
		match entry.kind {
			SymbolKind::Mutable
			| SymbolKind::Reactive
			| SymbolKind::Parameter { .. }
			| SymbolKind::SelfParameter
			| SymbolKind::Requirement { .. }
			| SymbolKind::Use
			| SymbolKind::MutableUse
			| SymbolKind::LoopVariable { copy: false } => Writable::Yes,
			_ => Writable::No(symbol),
		}
	}

	pub(super) fn readonly_place(&self, mut place: PlaceId) -> bool {
		// Inspect the complete projection before following a formal's owner. A
		// dependent object parameter may itself contain a set field.
		for _ in 0..=self.reference_parameters.len() {
			while let Some(parent) = self.places.parent(place) {
				if matches!(
					self.places.get(place).step,
					Some(Step::Index(_) | Step::All)
				) && self.place_type(parent).is_some_and(|ty| {
					matches!(
						self.s.types.kind(ty),
						TypeKind::Collection(CollKind::Set | CollKind::GrowingSet, ..)
					)
				}) {
					return true;
				}
				place = parent;
			}
			let Some(owner) = self
				.place_symbol(place)
				.and_then(|symbol| self.reference_parameters.get(&symbol))
			else {
				return false;
			};
			place = *owner;
		}
		true
	}

	// ── owners ────────────────────────────────────────────────────────────

	/// Who a symbol belongs to, seen from the innermost function.
	fn owner_of(&self, symbol: SymbolId) -> Owner {
		let Some(top) = self.body.functions.last() else {
			return Owner::Outside;
		};
		let entry = self.a.symbols.symbol(symbol);
		let is_param = matches!(
			entry.kind,
			SymbolKind::Parameter { .. }
				| SymbolKind::SelfParameter
				| SymbolKind::Requirement { .. }
		);
		let mut current = Some(entry.scope);
		while let Some(scope) = current {
			if scope == top.scope {
				return if is_param { Owner::Param } else { Owner::Local };
			}
			let data = self.a.symbols.scope(scope);
			// a local of an enclosing function (its body may be walked alone: A11)
			if data.kind == ScopeKind::Function
				|| self.body.functions.iter().any(|cx| cx.scope == scope)
			{
				return Owner::Captured;
			}
			// a value of another file (its proxy) is a module-level value too:
			// its writes are effects, declared and seen by the callers
			if matches!(
				data.kind,
				ScopeKind::Module | ScopeKind::Namespace | ScopeKind::Imports
			) {
				return if matches!(
					entry.kind,
					SymbolKind::Let | SymbolKind::Mutable | SymbolKind::Reactive
				) {
					Owner::Module
				} else {
					Owner::Outside
				};
			}
			current = data.parent;
		}
		Owner::Outside
	}

	/// Whether the innermost function is a lambda or a local function: its
	/// effects on captured places belong to the code around it.
	fn in_closure(&self) -> bool {
		let depth = self.body.functions.len();
		depth > 1
			|| self
				.body
				.functions
				.last()
				.is_some_and(|cx| cx.symbol.is_none() && !cx.test)
	}

	// ── recording effects ─────────────────────────────────────────────────

	/// A write of `place` (an assignment, a compound assignment, `.=`).
	pub(crate) fn write_effect(&mut self, target: NodeId, n: NodeId) {
		if !self.body.flow.reachable || self.report_absent_designation(target) {
			return;
		}
		self.note_reference_write(target, n);
		let bounds = self.evaluated_origins(target).bounds.clone();
		for bound in bounds {
			if bound.formal.is_none() {
				self.record_bounded_effect(
					bound.place,
					Some(self.type_of(target)),
					target,
					n,
					false,
				);
			}
		}
		for place in self.places_of(target) {
			self.record_effect(place, false, n, false);
			// `map[key] = value` may add the key: `mutates self[key], self.size`
			// (`op=` and `.=` read the entry first: they never add one)
			if matches!(self.view(n), View::Assignment { .. })
				&& let View::Index { target: map, .. } = self.view(self.strip_groups(target))
				&& self.map_key(self.type_of(self.strip_groups(map))).is_some()
				&& let Some(parent) = self.places.parent(place)
			{
				let size = self.places.child(parent, Step::Size);
				self.record_effect(size, false, n, false);
			}
		}
	}

	fn protect_reference_argument(&mut self, argument: NodeId) -> Vec<SymbolId> {
		let protected = self
			.root_symbol(argument)
			.filter(|&symbol| self.body.flow.ref_state(symbol).is_some())
			.map(|symbol| self.body.flow.reference_equivalents(symbol))
			.unwrap_or_default();
		std::mem::replace(&mut self.effect_protected_references, protected)
	}

	fn record_bounded_effect(
		&mut self,
		owner: PlaceId,
		ty: Option<TypeId>,
		argument: NodeId,
		n: NodeId,
		call: bool,
	) {
		let protected = self.protect_reference_argument(argument);
		let effect_type = std::mem::replace(&mut self.effect_type, ty);
		self.record_effect(owner, false, n, call);
		self.effect_type = effect_type;
		self.effect_protected_references = protected;
	}

	/// An effect on `place` at node `n` (advanced brief §5.7 steps 6–8):
	/// facts, iteration rule, references, accumulation and coverage.
	pub(crate) fn record_effect(
		&mut self,
		place: PlaceId,
		invalidates: bool,
		n: NodeId,
		call: bool,
	) {
		let assigns = if call {
			Assigns::Nothing
		} else {
			Assigns::Place
		};
		self.record(EffectEntry {
			place,
			invalidates,
			node: n,
			call,
			assigns,
		});
	}

	/// [`Walker::record_effect`] of an entry: `assigns` is kept when the
	/// effect of a closure is replayed where it runs.
	pub(crate) fn record(&mut self, entry: EffectEntry) {
		let EffectEntry {
			place,
			invalidates,
			node: n,
			call,
			assigns,
		} = entry;
		if !self.body.flow.reachable {
			return;
		}
		self.assign_held(place, n, assigns);
		// in a parallel body: only the iteration's own places (concurrency.rs)
		self.check_parallel_write(place, n, call);
		// a place a pending task uses, or one a started task changes (tasks.rs)
		self.task_write(place, n);
		let symbol = self.place_symbol(place);
		let owner = symbol.map_or(Owner::Outside, |symbol| self.owner_of(symbol));
		// a write of a whole local: its new facts are the assignment's (numbers.rs)
		let whole = self.places.parent(place).is_none();
		if call || !whole {
			self.drop_place_facts(place);
		}
		// the `watch` blocks that read it become pending (reactivity.rs)
		self.note_reactive_write(place);
		// A closure starts without the caller's loops. Its own loops
		// must also protect captured collections.
		self.note_replaced_elements(place);
		self.check_iteration(place, invalidates, n, call);
		self.invalidate_references(place, invalidates, n);
		self.advance_reference_epochs(place, invalidates, n);
		if matches!(owner, Owner::Local | Owner::Outside) {
			return;
		}
		// a write of what it captures, or of the storage of a captured reference
		let captured = symbol.filter(|&symbol| self.is_captured(symbol));
		let Some(top) = self.body.functions.last_mut() else {
			return;
		};
		if !top.effects.contains(&entry) {
			top.effects.push(entry);
		}
		if let Some(symbol) = captured {
			top.captured_writes.push((symbol, n));
		}
		if owner == Owner::Param
			&& let Some(symbol) = symbol
		{
			self.check_variadic_array(symbol, place, n, assigns == Assigns::Place || invalidates);
		}
		if matches!(owner, Owner::Param | Owner::Module) {
			self.check_coverage(entry);
		}
	}

	/// `EFF016`: through a variadic parameter only the items change (each is
	/// the caller's argument), not its array: its length, its order, an item.
	fn check_variadic_array(&mut self, symbol: SymbolId, place: PlaceId, n: NodeId, item: bool) {
		let entry = self.a.symbols.symbol(symbol);
		let SymbolKind::Parameter { index, .. } = entry.kind else {
			return;
		};
		let info = (self.body.functions.last()).and_then(|cx| self.a.functions.get(&cx.node));
		let parameter = info.and_then(|info| info.params.get(usize::from(index)));
		let steps = match parameter {
			Some(parameter) if parameter.variadic => self.place_steps(place),
			_ => return,
		};
		if steps.len() < 2 && (item || !matches!(steps[..], [Step::Index(_)])) {
			let name = self.s.types.syms.resolve(entry.name);
			let message = format!(
				"`{name}` is a variadic parameter: only what its items hold can change, not the array (its length, its order, an item replaced); take an `Array` parameter to change the array"
			);
			let diagnostic = self.diagnostic(&EFF016, n, message);
			self.report_flow(diagnostic);
		}
	}

	/// The move of a value out of `place` at `n` (`Walker::consume_result`):
	/// the steps of [`Walker::record`] that an operation that invalidates
	/// takes on storage its function owns: a pending task that uses it
	/// (`REF013`), the iteration rule (`REF012`), the references into it
	/// (`REF001`). Nothing is accumulated: the caller of a function that
	/// consumes a parameter gave the value up.
	pub(crate) fn record_move(&mut self, place: PlaceId, n: NodeId) {
		self.task_write(place, n);
		self.check_iteration(place, true, n, false);
		self.invalidate_references(place, true, n);
	}

	/// An implied effect of a relation write or delete, `mutates C[..].r`
	/// (advanced brief §8.6, `relations.rs`): the facts go and the iteration
	/// rule applies, but relation sides are flat (no local reference points
	/// into them) and the effect is covered by the declared one it comes
	/// from, so it invalidates nothing and isn't accumulated.
	pub(crate) fn record_implied_effect(&mut self, place: PlaceId, n: NodeId, cause: &str) {
		if !self.body.flow.reachable {
			return;
		}
		self.check_parallel_write(place, n, true);
		self.drop_place_facts(place);
		let owner = self
			.place_symbol(place)
			.map_or(Owner::Outside, |symbol| self.owner_of(symbol));
		if matches!(owner, Owner::Captured) || (owner == Owner::Module && self.in_closure()) {
			return;
		}
		let iterating = self.body.flow.iterating.clone();
		for collection in iterating {
			if !self.may_be_at_or_below(collection, place) {
				continue;
			}
			let message = format!(
				"{cause} also changes `{}` (the other side of the relation), while the loop iterates over `{}`: collect the changes, and apply them after the loop",
				self.place_text(place),
				self.place_text(collection)
			);
			let diagnostic = self.diagnostic(&REF012, n, message);
			self.report_flow(diagnostic);
			return;
		}
	}

	/// The facts a change of `place` makes stale: at and below it, the
	/// length of the collection whose `.length`/`.size` it is, the
	/// relations `i < c.length` to a collection at or below it.
	pub(crate) fn drop_place_facts(&mut self, place: PlaceId) {
		let entry = self.places.get(place);
		let target = match (entry.step, entry.parent) {
			(Some(Step::Length | Step::Size), Some(parent)) => parent,
			_ => place,
		};
		// a payload changed in place: the place is still present, still the
		// same member (the narrowing contract, analysis.rs `NARROWED`)
		let narrowed = self
			.kept_narrowings
			.contains(&target)
			.then(|| self.body.flow.fact(target))
			.flatten()
			.map(|fact| self.facts.fact_value(fact))
			.filter(|fact| !fact.narrowed.is_unset());
		self.body.flow.mutate(&self.places, target);
		if let Some(narrowed) = narrowed {
			let fact = crate::flow::Fact {
				narrowed: narrowed.narrowed,
				narrowed_at: narrowed.narrowed_at,
				..crate::flow::Fact::TOP
			};
			let id = self.facts.fact(fact);
			self.body.flow.set_fact(target, id);
		}
		if self.growing_only {
			return;
		}
		let related: Vec<(PlaceId, crate::flow::Fact)> = self
			.body
			.flow
			.facts
			.iter()
			.map(|(place, fact)| (place, self.facts.fact_value(fact)))
			.filter(|(_, fact)| {
				fact.below
					.is_some_and(|(collection, _)| self.places.is_at_or_below(collection, target))
			})
			.collect();
		for (place, mut fact) in related {
			fact.below = None;
			let id = self.facts.fact(fact);
			self.body.flow.set_fact(place, id);
		}
	}

	fn advance_reference_epochs(&mut self, place: PlaceId, invalidates: bool, node: NodeId) {
		if self.body.flow.reference_epochs.is_empty() {
			return;
		}
		let entry = self.places.get(place);
		let changed = match entry.step {
			Some(Step::Length | Step::Size) => entry.parent,
			Some(Step::Capacity) => None,
			Some(Step::Index(_) | Step::Range(..)) if invalidates => entry.parent,
			_ if invalidates
				|| self
					.effect_type
					.or_else(|| self.place_type(place))
					.is_none_or(|ty| !self.is_flat(ty)) =>
			{
				Some(place)
			}
			_ => None,
		};
		let Some(changed) = changed else {
			return;
		};
		let changed = self.canonical_reference_place(changed);
		let epochs = self.body.flow.reference_epochs.clone();
		for (index, &(place, epoch)) in epochs.iter().enumerate() {
			let normalized = self.canonical_reference_place(place);
			if self.may_be_at_or_below(normalized, changed) {
				self.body.flow.reference_epochs[index].1 = if epoch == 0 {
					node.0.saturating_add(1)
				} else {
					u32::MAX
				};
			}
		}
	}

	/// The effect path of a place for the innermost function: its root is a
	/// parameter, `self` or a module-level value.
	pub(super) fn effect_path(&mut self, place: PlaceId) -> Option<PathId> {
		let symbol = self.place_symbol(place)?;
		let entry = self.a.symbols.symbol(symbol);
		let root = match entry.kind {
			SymbolKind::SelfParameter => PathRoot::SelfParam,
			SymbolKind::Parameter { index, .. } => PathRoot::Param(index),
			SymbolKind::Requirement { index } => PathRoot::Requirement(index),
			SymbolKind::Let | SymbolKind::Mutable | SymbolKind::Reactive => {
				PathRoot::ModuleValue(self.module_key(symbol))
			}
			_ => return None,
		};
		let mut steps = Vec::new();
		for step in self.place_steps(place) {
			steps.push(match step {
				Step::Field(name) => PathStep::Field(name),
				Step::Length => PathStep::Length,
				Step::Size => PathStep::Size,
				Step::Capacity => PathStep::Capacity,
				Step::Index(Identity::Exact(value) | Identity::FromEnd(value)) => {
					PathStep::IndexConst(self.s.types.constant(ConstValue::Int(I256::from(value))))
				}
				Step::Index(Identity::Symbol(index, 0) | Identity::NormalizedSymbol(index, 0)) => {
					match self.a.symbols.symbol(index).kind {
						SymbolKind::Parameter { index, .. } => PathStep::IndexParam(index),
						_ => PathStep::All,
					}
				}
				Step::Index(Identity::Key(key))
					if !matches!(self.s.types.const_value(key), ConstValue::Binding(_)) =>
				{
					PathStep::IndexConst(key)
				}
				Step::Payload(_) | Step::Characters => continue,
				Step::Index(_) | Step::Range(..) | Step::All | Step::Child => PathStep::All,
			});
		}
		Some(self.s.types.path(root, &steps))
	}

	/// The identity of a module-level value in effect paths.
	pub(crate) fn module_key(&mut self, symbol: SymbolId) -> crate::ids::DeclKey {
		// the export of another file: its own key (a function of this file
		// may change it, `mutates people`)
		let key = match self.modules.proxies.contains_key(&symbol)
			|| self.modules.aliases.contains_key(&symbol)
		{
			true => self
				.external_value_key(symbol)
				.unwrap_or_else(|| self.symbol_key(symbol)),
			false => self.symbol_key(symbol),
		};
		self.module_values.insert(key, symbol);
		key
	}

	/// The name of a parameter of the innermost function, for messages.
	fn effect_param_name(&self, index: u16) -> Option<String> {
		// the parameters' scope: the function's, or the current one while
		// its signature is being read
		let scope = self
			.body
			.functions
			.last()
			.map_or(self.body.scope, |cx| cx.scope);
		let mut current = Some(scope);
		while let Some(scope) = current {
			let data = self.a.symbols.scope(scope);
			for &symbol in &data.symbols {
				let entry = self.a.symbols.symbol(symbol);
				let found = match entry.kind {
					SymbolKind::Parameter { index: i, .. } => i == index,
					SymbolKind::Requirement { index: i } => {
						i.checked_add(crate::effects::REQUIREMENT_NAMES) == Some(index)
					}
					_ => false,
				};
				if found {
					return Some(self.s.types.syms.resolve(entry.name).to_string());
				}
			}
			if data.kind == ScopeKind::Function {
				return None;
			}
			current = data.parent;
		}
		None
	}

	/// Callers can't name a value private to another file. Its effects
	/// still travel through wrappers, even those with explicit effects.
	fn private_effect(&self, path: PathId) -> bool {
		let PathRoot::ModuleValue(key) = self.s.types.path_data(path).0.root else {
			return false;
		};
		let module = self.s.types.decl_key_data(key).module;
		module != self.s.module_id(self.file)
			&& self.s.interface(module).is_some_and(|interface| {
				!interface
					.export
					.iter()
					.chain(interface.members.values())
					.any(|export| export.key == key)
			})
	}

	/// `EFF001`–`EFF004`: an effect of a function that must declare its
	/// effects and doesn't cover this one.
	fn check_coverage(&mut self, entry: EffectEntry) {
		let Some(declared) = self.body.functions.last().and_then(|cx| cx.coverage) else {
			return;
		};
		let Some(path) = self.effect_path(entry.place) else {
			return;
		};
		if set_covers(&self.s.types, declared, path, entry.invalidates) || self.private_effect(path)
		{
			return;
		}
		let canonical = self.canonical_reference_place(entry.place);
		if let Some(path) = self.effect_path(canonical)
			&& set_covers(&self.s.types, declared, path, entry.invalidates)
		{
			return;
		}
		let text = path_text(&self.s.types, path, &|index| self.effect_param_name(index));
		let root = {
			let (data, _) = self.s.types.path_data(path);
			data.root
		};
		let (mutates, invalidated) = self.s.types.effects(declared);
		let same_root: Vec<PathId> = mutates
			.iter()
			.chain(invalidated)
			.copied()
			.filter(|&declared| self.s.types.path_data(declared).0.root == root)
			.collect();
		let function = self.function_label();
		let root_text = {
			let base = self.s.types.path(root, &[]);
			path_text(&self.s.types, base, &|index| self.effect_param_name(index))
		};
		let (code, message) = if entry.invalidates {
			(
				&EFF002,
				format!(
					"{function} invalidates `{text}`, but its signature doesn't say so: add `invalidates {text}` (or `mutates {root_text}`)"
				),
			)
		} else if let Some(&first) = same_root.first() {
			let declared_text =
				path_text(&self.s.types, first, &|index| self.effect_param_name(index));
			(
				&EFF004,
				format!(
					"only `{declared_text}` is declared as mutated, but {function} also changes `{text}`: declare `mutates {text}`"
				),
			)
		} else if entry.call {
			let what = self.call_word(entry.node);
			(
				&EFF001,
				format!(
					"this {what} mutates `{text}`, but the signature of {function} doesn't say so: add `mutates {root_text}`"
				),
			)
		} else {
			(
				&EFF003,
				format!(
					"`{root_text}` is not declared as mutated: add `mutates {root_text}` to the signature of {function}"
				),
			)
		};
		let diagnostic = self.diagnostic(code, entry.node, message);
		self.report_flow(diagnostic);
		if let Some(cx) = self.body.functions.last_mut() {
			cx.uncovered = true;
		}
	}

	/// "call", or "`watch` block" at a declaration (its effects are a call's).
	pub(crate) fn call_word(&self, n: NodeId) -> &'static str {
		match self.view(n) {
			View::Watch(_) => "`watch` block",
			_ => "call",
		}
	}

	/// "`name`" or "this function", for messages.
	fn function_label(&self) -> String {
		self.body
			.functions
			.last()
			.and_then(|cx| cx.symbol)
			.map_or_else(
				|| "this function".to_string(),
				|symbol| {
					let name = self.a.symbols.symbol(symbol).name;
					format!("`{}`", self.s.types.syms.resolve(name))
				},
			)
	}

	// ── the iteration rule ────────────────────────────────────────────────

	/// `REF012` (advanced brief §5.8): an effect on a collection being
	/// iterated, or above it, or on its length; writing its elements is fine.
	fn check_iteration(&mut self, place: PlaceId, invalidates: bool, n: NodeId, call: bool) {
		if self.body.flow.iterating.is_empty() {
			return;
		}
		let iterating = self.body.flow.iterating.clone();
		for &collection in &iterating {
			if !self.iteration_breaks(collection, place, invalidates) {
				continue;
			}
			let what = self.place_text(collection);
			let message = if call {
				format!(
					"this {} changes `{}` while the loop iterates over `{what}`: collect the changes, and apply them after the loop",
					self.call_word(n),
					self.place_text(place)
				)
			} else if self.a.moved_reads.contains(&n) {
				format!(
					"`{what}` can't be moved while the loop iterates over it: move it after the loop"
				)
			} else {
				format!(
					"`{what}` can't be replaced while the loop iterates over it: change its elements, or apply the change after the loop"
				)
			};
			let diagnostic = self.diagnostic(&REF012, n, message);
			self.report_flow(diagnostic);
			return;
		}
		// a change of what a `derived` value reads changes it: what it reads
		// is known after the walk (`finish_reactivity`)
		for collection in iterating {
			if let Some(derived) = self.place_symbol(collection)
				&& self.a.symbols.symbol(derived).kind == SymbolKind::Derived
				&& let Some(written) = self.place_symbol(place)
			{
				let write = (derived, written, n, call, self.place_text(collection));
				if !self.derived_loop_writes.contains(&write) {
					self.derived_loop_writes.push(write);
				}
			}
		}
	}

	/// The iterated collections an element of which `place` may be, as a
	/// whole (`values[index] = …`): their loops are `REPLACES_ELEMENTS`.
	fn note_replaced_elements(&mut self, place: PlaceId) {
		for index in 0..self.body.flow.iterating.len() {
			let collection = self.body.flow.iterating[index];
			if !self.replaced_elements.contains(&collection)
				&& self.place_steps(place).len() == self.place_steps(collection).len() + 1
				&& self.may_be_at_or_below(place, collection)
			{
				self.replaced_elements.push(collection);
			}
		}
	}

	/// Whether a change of `place` (`invalidates`) breaks an iteration of `collection`.
	pub(crate) fn iteration_breaks(
		&self,
		collection: PlaceId,
		place: PlaceId,
		invalidates: bool,
	) -> bool {
		let entry = self.places.get(place);
		match (entry.step, entry.parent) {
			(Some(Step::Length | Step::Size | Step::Capacity), Some(parent)) => {
				self.may_be_at_or_below(collection, parent)
					&& self.may_be_at_or_below(parent, collection)
			}
			// an element of the collection, or the collection or above
			_ if invalidates => self.may_overlap(place, collection),
			_ => self.may_be_at_or_below(collection, place),
		}
	}

	// ── distinctness (advanced brief §5.4) ───────────────────────────────

	/// May `r` designate `p` or a place below it?
	pub(crate) fn may_be_at_or_below(&self, r: PlaceId, p: PlaceId) -> bool {
		if self.places.get(r).root != self.places.get(p).root {
			return false;
		}
		let (r_steps, p_steps) = (self.place_steps(r), self.place_steps(p));
		if r_steps.len() < p_steps.len() {
			return false;
		}
		!r_steps
			.iter()
			.zip(&p_steps)
			.any(|(a, b)| self.steps_distinct(*a, *b))
	}

	/// May two places overlap (one at or below the other)?
	pub(crate) fn may_overlap(&self, a: PlaceId, b: PlaceId) -> bool {
		if self.places.get(a).root != self.places.get(b).root {
			return false;
		}
		let (a_steps, b_steps) = (self.place_steps(a), self.place_steps(b));
		!a_steps
			.iter()
			.zip(&b_steps)
			.any(|(x, y)| self.steps_distinct(*x, *y))
	}

	/// Whether two steps from the same place are proven to lead to different places.
	pub(super) fn steps_distinct(&self, a: Step, b: Step) -> bool {
		match (a, b) {
			(Step::Field(x), Step::Field(y)) => x != y,
			(Step::Field(_), _) | (_, Step::Field(_)) => true,
			(Step::Capacity, Step::Capacity) => false,
			(Step::Capacity, _) | (_, Step::Capacity) => true,
			(Step::Length | Step::Size, Step::Length | Step::Size) => false,
			(Step::Length | Step::Size, _) | (_, Step::Length | Step::Size) => true,
			(Step::Index(x), Step::Index(y)) => self.identities_distinct(x, y),
			(Step::Index(x), Step::Range(start, end, inclusive))
			| (Step::Range(start, end, inclusive), Step::Index(x)) => {
				self.outside_range(x, start, end, inclusive)
			}
			_ => false,
		}
	}

	/// Whether two index identities are proven different.
	fn identities_distinct(&self, a: Identity, b: Identity) -> bool {
		match (a, b) {
			(Identity::Symbol(x, i), Identity::Symbol(y, j)) if x == y => i != j,
			(Identity::LengthOf(x, i), Identity::LengthOf(y, j)) if x == y => i != j,
			(Identity::LengthSnapshot(x, i, a), Identity::LengthSnapshot(y, j, b))
				if x == y && a == b && a != u32::MAX =>
			{
				i != j
			}
			(Identity::LengthSnapshot(x, i, epoch), Identity::LengthOf(y, j))
			| (Identity::LengthOf(y, j), Identity::LengthSnapshot(x, i, epoch))
				if x == y && epoch != u32::MAX && epoch == self.body.flow.reference_epoch(x) =>
			{
				i != j
			}
			(Identity::Fresh(x), Identity::Fresh(y)) => x != y,
			(Identity::Key(x), Identity::Key(y)) => x != y,
			(Identity::Existing(before), Identity::Fresh(after))
			| (Identity::Fresh(after), Identity::Existing(before)) => after > before,
			_ => match (self.identity_interval(a), self.identity_interval(b)) {
				(Some(x), Some(y)) => x.is_disjoint(y),
				_ => false,
			},
		}
	}

	/// Whether an index is proven out of `[start..end)` (or `..=`).
	fn outside_range(
		&self,
		index: Identity,
		start: Identity,
		end: Identity,
		inclusive: bool,
	) -> bool {
		if let (Identity::Symbol(x, a), Identity::Symbol(y, b)) = (index, start)
			&& x == y
			&& a < b
		{
			return true;
		}
		if let (Identity::Symbol(x, a), Identity::Symbol(y, b)) = (index, end)
			&& x == y
			&& (a > b || (a == b && !inclusive))
		{
			return true;
		}
		let Some(value) = self.identity_interval(index) else {
			return false;
		};
		let below = self
			.identity_interval(start)
			.is_some_and(|start| value.hi < start.lo);
		let above = self.identity_interval(end).is_some_and(|end| {
			if inclusive {
				value.lo > end.hi
			} else {
				value.lo >= end.hi
			}
		});
		below || above
	}

	/// The values an identity may take here.
	fn identity_interval(&self, identity: Identity) -> Option<crate::types::Interval> {
		let offset = |interval: crate::types::Interval, k: i32| {
			crate::types::Interval::new(interval.lo + I256::from(k), interval.hi + I256::from(k))
		};
		match identity {
			Identity::Exact(value) => Some(crate::types::Interval::exact(I256::from(value))),
			Identity::Interval(id) => Some(self.facts.interval_value(id)),
			Identity::Symbol(symbol, k) => {
				let fact = self
					.places
					.symbol_place(symbol)
					.and_then(|place| self.body.flow.fact(place))
					.or_else(|| self.visible_binding(symbol));
				let int = fact.map_or(crate::ids::IntervalSetId::NONE, |fact| {
					self.facts.fact_value(fact).int
				});
				if int == crate::ids::IntervalSetId::NONE {
					let ty = self.a.symbols.symbol(symbol).ty;
					return self.s.types.interval_of(ty).map(|range| offset(range, k));
				}
				Some(offset(self.facts.interval_set_value(int).hull, k))
			}
			Identity::LengthSnapshot(place, offset, epoch) => {
				if epoch != u32::MAX && epoch == self.body.flow.reference_epoch(place) {
					self.identity_interval(Identity::LengthOf(place, offset))
				} else {
					None
				}
			}
			Identity::LengthOf(place, k) => {
				let fact = self.body.flow.fact(place).or_else(|| {
					self.place_symbol(place)
						.and_then(|symbol| self.visible_binding(symbol))
				})?;
				let length = self.facts.fact_value(fact).length;
				(length != crate::ids::IntervalId::NONE)
					.then(|| offset(self.facts.interval_value(length), k))
			}
			Identity::Fresh(_)
			| Identity::Existing(_)
			| Identity::Key(_)
			| Identity::Unknown
			| Identity::FromEnd(_)
			| Identity::NormalizedSymbol(..) => None,
		}
	}

	// ── signatures ────────────────────────────────────────────────────────

	/// The `mutates` and `invalidates` paths written in a signature
	/// (advanced brief §3.3): `EFF008` for an unknown root, field or index,
	/// `EFF005` for a whole primitive parameter, `EFF009` for `invalidates`
	/// of a whole value. Type part: once per function.
	pub(crate) fn declared_effects(
		&mut self,
		lambda: NodeId,
		mutates: &[NodeId],
		invalidates: &[NodeId],
	) -> EffectSetId {
		if let Some(&set) = self.declared_effect_sets.get(&lambda) {
			return set;
		}
		let mut mutated = Vec::new();
		let mut invalidated = Vec::new();
		for (paths, kind) in [(mutates, false), (invalidates, true)] {
			for &node in paths {
				let Some((path, ty)) = self.signature_path(node) else {
					continue;
				};
				let reference_parameter = self.declared_reference_parameter(path);
				let (data, steps) = self.s.types.path_data(path);
				if reference_parameter.is_none()
					&& steps.is_empty()
					&& !kind
					&& !matches!(data.root, PathRoot::ModuleValue(_))
					&& self.s.types.is_primitive(ty)
				{
					let text =
						path_text(&self.s.types, path, &|index| self.effect_param_name(index));
					let diagnostic = self.diagnostic(
						&EFF005,
						node,
						format!(
							"`{text}` is a `{}`: a primitive value can't be mutated, return the new value instead",
							self.display(ty)
						),
					);
					self.report(diagnostic);
					if let View::Name(_) = self.view(self.strip_groups(node))
						&& let Resolution::Local(symbol) =
							self.a.resolution(self.strip_groups(node))
					{
						self.refused_write_roots.insert(symbol);
					}
					continue;
				}
				let names_element = steps.iter().any(|step| {
					matches!(
						step,
						PathStep::All
							| PathStep::IndexConst(_)
							| PathStep::IndexParam(_)
							| PathStep::IndexFrom(_)
							| PathStep::Last
					)
				});
				if kind
					&& !names_element
					&& reference_parameter.is_none()
					&& !matches!(self.s.types.kind(ty), TypeKind::Ref(..))
					&& !self.s.types.is_recovering(ty)
				{
					let text =
						path_text(&self.s.types, path, &|index| self.effect_param_name(index));
					let base = self.s.types.path(data.root, &[]);
					let root =
						path_text(&self.s.types, base, &|index| self.effect_param_name(index));
					let diagnostic = self.diagnostic(
						&EFF009,
						node,
						format!(
							"`invalidates` names elements (`{text}[index]`, `{text}[..]`): a change of `{text}` itself is `mutates {root}`"
						),
					);
					self.report(diagnostic);
					continue;
				}
				if kind {
					if let Some(symbol) = reference_parameter
						&& let View::Assignment {
							annotation: Some(annotation),
							..
						} = self.view(self.a.symbols.symbol(symbol).decl_node)
						&& let Some((owner, _)) = self
							.reference_annotation(annotation)
							.and_then(|owner| self.signature_path(owner))
					{
						mutated.push(self.extend_path(owner, PathStep::Size));
					}
					invalidated.push(path);
				} else {
					mutated.push(path);
				}
			}
		}
		let set = normalized_set(&mut self.s.types, &mutated, &invalidated);
		self.declared_effect_sets.insert(lambda, set);
		set
	}

	/// `: `addBonus` mutates `player`, but the function type doesn't declare
	/// it` when a function isn't accepted for a function type because of an
	/// effect (a function type's display has no effects).
	pub(super) fn missing_effect_hint(
		&mut self,
		n: NodeId,
		actual: TypeId,
		target: TypeId,
	) -> String {
		let function = match self.view(self.strip_groups(n)) {
			View::Access { members, .. } => {
				match members.last().map(|member| self.a.resolution(member)) {
					Some(Resolution::Local(function)) => Some(function),
					_ => None,
				}
			}
			_ => None,
		};
		let (function, names) = match (self.view(self.strip_groups(n)), function) {
			(View::Name(name), _) => (
				format!("`{}`", self.tree.name(name)),
				self.value_parameter_names(n, 0).unwrap_or_default(),
			),
			// `tool.change` without its receiver, `Tool.change` with it
			(_, Some(function)) => {
				let skipped = usize::from(self.method_value(n, actual).is_some());
				let name = self.a.symbols.symbol(function).name;
				let name = self.s.types.syms.resolve(name).to_string();
				(
					format!("`{name}`"),
					self.function_parameter_names(function, skipped),
				)
			}
			_ => (
				"this function".to_string(),
				self.parameter_names_of(self.strip_groups(n), 0),
			),
		};
		self.effect_hint(&function, &names, actual, target)
	}

	/// The hint of [`Walker::missing_effect_hint`] for a function described
	/// by `function`, whose parameters are named `names`.
	pub(super) fn effect_hint(
		&self,
		function: &str,
		names: &[Option<String>],
		actual: TypeId,
		target: TypeId,
	) -> String {
		let (TypeKind::Function(actual), TypeKind::Function(target)) =
			(self.s.types.kind(actual), self.s.types.kind(target))
		else {
			return String::new();
		};
		let (actual, target) = (self.s.types.sig(actual), self.s.types.sig(target));
		self.effects_hint(function, names, actual.effects, target.effects)
	}

	/// The hint of [`Walker::effect_hint`] for the effects of a function and
	/// those of a function type.
	fn effects_hint(
		&self,
		function: &str,
		names: &[Option<String>],
		actual: EffectSetId,
		target: EffectSetId,
	) -> String {
		let Some((path, invalidates)) = self.s.types.uncovered_effect(actual, target) else {
			return String::new();
		};
		let text = path_text(&self.s.types, path, &|index| {
			names.get(index as usize).cloned().flatten()
		});
		let effect = if invalidates {
			"invalidates"
		} else {
			"mutates"
		};
		format!(": {function} {effect} `{text}`, but the function type doesn't declare it")
	}

	/// `E-TYPE-1`: a stored lambda is called later, from anywhere: its
	/// function type must declare every effect of its body, as a named
	/// function's ("Functions as parameters" in defining-functions.md).
	pub(crate) fn check_stored_lambda_effects(&mut self, lambda: NodeId) {
		let Some(&(inferred, declared)) = self.a.lambda_effects.get(&lambda) else {
			return;
		};
		// one that writes what it copies is refused already (`REF021`)
		if self.s.types.uncovered_effect(inferred, declared).is_none()
			|| self.closure_writes.contains_key(&lambda)
			|| !self.reported_once.insert((lambda, "stored lambda effects"))
		{
			return;
		}
		let names = self.parameter_names_of(lambda, 0);
		let hint = self.effects_hint("this function", &names, inferred, declared);
		let why = (self.kept_by.as_ref()).map_or(String::new(), |why| format!(" ({why})"));
		let ty = self.display(self.type_of(lambda));
		let message = format!(
			"this function is stored{why}, so its type `{ty}` must declare its effects{hint}"
		);
		let diagnostic = self.diagnostic(
			&crate::diagnostics::codes::values::E_TYPE_1,
			lambda,
			message,
		);
		self.report(diagnostic);
	}

	/// A path of a signature and the declared type it designates.
	pub(super) fn signature_path(&mut self, node: NodeId) -> Option<(PathId, TypeId)> {
		let tree = Arc::clone(&self.tree);
		match syntax::view(&tree, node) {
			View::Group(inner) => self.signature_path(inner),
			View::Name(name) => {
				let text = tree.name(name).to_string();
				let sym = self.s.types.syms.intern(&text);
				let found = self.a.symbols.lookup(self.body.scope, sym);
				let root = found.and_then(|symbol| {
					let entry = self.a.symbols.symbol(symbol);
					let ty = entry.ty;
					match entry.kind {
						SymbolKind::SelfParameter => Some((PathRoot::SelfParam, ty)),
						SymbolKind::Parameter { index, .. } => Some((PathRoot::Param(index), ty)),
						SymbolKind::Requirement { index } => {
							Some((PathRoot::Requirement(index), ty))
						}
						SymbolKind::Let | SymbolKind::Mutable | SymbolKind::Reactive
							if matches!(
								self.a.symbols.scope(entry.scope).kind,
								ScopeKind::Module | ScopeKind::Namespace
							) =>
						{
							Some((PathRoot::ModuleValue(self.module_key(symbol)), ty))
						}
						// the export of another file (`export mutable`)
						SymbolKind::Let | SymbolKind::Mutable
							if self.a.symbols.scope(entry.scope).kind == ScopeKind::Imports =>
						{
							let ty = self.proxy_type(symbol, node).unwrap_or(TypeId::UNKNOWN);
							Some((PathRoot::ModuleValue(self.module_key(symbol)), ty))
						}
						_ => None,
					}
				});
				let Some((root, ty)) = root else {
					let diagnostic = self.diagnostic(
						&EFF008,
						node,
						format!(
							"`{text}` is not a parameter, `self` or a module-level value: an effect path starts at one of them"
						),
					);
					self.report(diagnostic);
					return None;
				};
				if let Some(symbol) = found {
					self.set_resolution(node, Resolution::Local(symbol));
					self.set_type(node, ty);
				}
				Some((self.s.types.path(root, &[]), ty))
			}
			View::Access { target, members } => {
				let all: Vec<NodeId> = members.iter().collect();
				// a value of another file reached through namespaces
				// (`mutates library.people`): rooted at its key
				let (mut path, mut ty, rest) = match self.namespace_target(target) {
					Some(_) => {
						self.check_module_access(node, target, members);
						let found = all
							.iter()
							.enumerate()
							.find_map(|(index, &member)| match self.a.resolution(member) {
								Resolution::Local(symbol) if !self.is_namespace(symbol) => {
									Some((index, symbol))
								}
								_ => None,
							});
						let Some((index, symbol)) = found.filter(|&(_, symbol)| {
							matches!(
								self.a.symbols.symbol(symbol).kind,
								SymbolKind::Let | SymbolKind::Mutable | SymbolKind::Reactive
							)
						}) else {
							let text = tree.text(node.index()).to_string();
							let diagnostic = self.diagnostic(
								&EFF008,
								node,
								format!(
									"`{text}` is not a parameter, `self` or a module-level value: an effect path starts at one of them"
								),
							);
							self.report(diagnostic);
							return None;
						};
						let ty = self.proxy_type(symbol, node).unwrap_or(TypeId::UNKNOWN);
						let root = PathRoot::ModuleValue(self.module_key(symbol));
						(self.s.types.path(root, &[]), ty, all[index + 1..].to_vec())
					}
					None => {
						let (path, ty) = self.signature_path(target)?;
						(path, ty, all.clone())
					}
				};
				for member in rest {
					let View::Name(name) = syntax::view(&tree, member) else {
						return None;
					};
					let text = tree.name(name).to_string();
					let (step, next) = match (text.as_str(), self.s.types.kind(ty)) {
						("length", TypeKind::String | TypeKind::Bytes) => {
							(PathStep::Length, TypeId::INTEGER)
						}
						("length" | "size", TypeKind::Collection(kind, ..)) => {
							// `length` on the collections with positions, `size`
							// on the others (a set, a map, a pool, a columnar);
							// the other one is reported, and read as the right one
							let positioned = matches!(
								kind,
								CollKind::Array
									| CollKind::InlineArray
									| CollKind::GrowingArray
									| CollKind::OrderedColumnar
							);
							let (has, step) = if positioned {
								("length", PathStep::Length)
							} else {
								("size", PathStep::Size)
							};
							if text != has {
								let owner = path_text(&self.s.types, path, &|index| {
									self.effect_param_name(index)
								});
								let diagnostic = self.diagnostic(
									&EFF008,
									member,
									format!(
										"a `{}` has a `{has}`, not a `{text}`: write `{owner}.{has}`",
										kind.name()
									),
								);
								self.report(diagnostic);
							}
							(step, TypeId::INTEGER)
						}
						("capacity", TypeKind::Collection(..) | TypeKind::String) => {
							(PathStep::Capacity, TypeId::INTEGER)
						}
						// a type not known here (already reported): the step as written
						("length", _) if self.s.types.is_recovering(ty) => {
							(PathStep::Length, TypeId::INTEGER)
						}
						("size", _) if self.s.types.is_recovering(ty) => {
							(PathStep::Size, TypeId::INTEGER)
						}
						(_, _) if self.s.types.is_recovering(ty) => (
							PathStep::Field(self.s.types.syms.intern(&text)),
							TypeId::UNKNOWN,
						),
						_ => {
							let sym = self.s.types.syms.intern(&text);
							let field = self
								.s
								.types
								.fields_of(ty)
								.iter()
								.find(|field| field.name == sym)
								.map(|field| field.ty);
							match field {
								// a reverse side changes only through its direct side
								Some(_) if self.is_reverse_side(ty, &text) => {
									let diagnostic = self.diagnostic(
										&EFF014,
										member,
										format!(
											"`{text}` is a reverse relation side: it changes only through its direct side, whose write implies it. Declare the direct side instead"
										),
									);
									self.report(diagnostic);
									return None;
								}
								Some(field) => (PathStep::Field(sym), field),
								None => {
									if !self.s.types.is_recovering(ty) {
										let owner = path_text(&self.s.types, path, &|index| {
											self.effect_param_name(index)
										});
										let diagnostic = self.diagnostic(
											&EFF008,
											member,
											format!(
												"`{owner}` has no field `{text}` (a `{}`)",
												self.display(ty)
											),
										);
										self.report(diagnostic);
									}
									return None;
								}
							}
						}
					};
					path = self.extend_path(path, step);
					ty = next;
				}
				Some((path, ty))
			}
			View::Index { target, index } => {
				let (path, ty) = self.signature_path(target)?;
				let item = match self.s.types.kind(ty) {
					TypeKind::Collection(kind, item, key) => {
						if kind == CollKind::Map {
							let _ = key;
						}
						item
					}
					TypeKind::String => TypeId::STRING,
					TypeKind::Bytes => TypeId::BYTE,
					_ => {
						if !self.s.types.is_recovering(ty) {
							let diagnostic = self.diagnostic(
								&EFF008,
								node,
								format!(
									"a `{}` has no elements: `[…]` in an effect path names elements of a collection",
									self.display(ty)
								),
							);
							self.report(diagnostic);
						}
						return None;
					}
				};
				let step = match syntax::view(&tree, self.strip_groups(index)) {
					View::Integer(value) => {
						PathStep::IndexConst(self.s.types.constant(ConstValue::Int(value)))
					}
					View::Name(name) => {
						let sym = self.s.types.syms.intern(tree.name(name));
						match self
							.a
							.symbols
							.lookup(self.body.scope, sym)
							.map(|symbol| self.a.symbols.symbol(symbol).kind)
						{
							Some(SymbolKind::Parameter { index, .. }) => {
								PathStep::IndexParam(index)
							}
							_ => PathStep::All,
						}
					}
					_ => PathStep::All,
				};
				Some((self.extend_path(path, step), item))
			}
			_ => {
				let diagnostic = self.diagnostic(
					&EFF008,
					node,
					"an effect path is a parameter, `self` or a module-level value, then fields and elements, ex: `mutates player.score`",
				);
				self.report(diagnostic);
				None
			}
		}
	}

	fn extend_path(&mut self, path: PathId, step: PathStep) -> PathId {
		let (data, steps) = self.s.types.path_data(path);
		let mut steps = steps.to_vec();
		steps.push(step);
		self.s.types.path(data.root, &steps)
	}

	// ── the end of a function ─────────────────────────────────────────────

	/// The effects of a function whose body was just walked: the declared
	/// ones, else the inferred ones (its parameters' and module-level
	/// values'). `EFF011` for a declared path the body never uses. A
	/// lambda's effects on captured places become effects of the code around
	/// it; a local function's are kept for its calls.
	pub(crate) fn finish_effects(&mut self, cx: &FnCx, declaration: Option<NodeId>) -> EffectSetId {
		// the effects as paths of this function
		let saved = std::mem::take(&mut self.body.functions);
		self.body.functions.push(cx.clone());
		let mut own: Vec<(PathId, bool)> = Vec::new();
		let mut coverage_own = Vec::new();
		let mut captured: Vec<EffectEntry> = Vec::new();
		for entry in &cx.effects {
			let canonical = self.canonical_reference_place(entry.place);
			if let Some(path) = self.effect_path(canonical) {
				coverage_own.push((path, entry.invalidates));
			}
			let Some(symbol) = self.place_symbol(entry.place) else {
				continue;
			};
			match self.owner_of(symbol) {
				Owner::Param => {
					if let Some(path) = self.effect_path(entry.place) {
						own.push((path, entry.invalidates));
					}
				}
				// a lambda's happen where it is created too, and are checked
				// against its type if it is stored (`check_stored_lambda`)
				Owner::Module => {
					if let Some(path) = self.effect_path(entry.place) {
						own.push((path, entry.invalidates));
					}
					if cx.symbol.is_none() {
						captured.push(*entry);
					}
				}
				Owner::Captured => captured.push(*entry),
				Owner::Local | Owner::Outside => {}
			}
		}
		let set = match cx.declared {
			Some(declared) => {
				// EFF011: a declared path nothing in the body changes
				if cx.coverage.is_some() && !cx.uncovered && self.body_complete(cx) {
					let unused: Vec<(PathId, bool)> = std::iter::once(declared)
						.chain(cx.extra_effect_contract)
						.flat_map(|contract| self.s.types.effect_paths(contract))
						.filter(|&(path, invalidates)| {
							!covers_any(&self.s.types, path, invalidates, &own)
								&& !covers_any(&self.s.types, path, invalidates, &coverage_own)
						})
						.collect();
					for (path, invalidates) in unused {
						let text =
							path_text(&self.s.types, path, &|index| self.effect_param_name(index));
						let keyword = if invalidates {
							"invalidates"
						} else {
							"mutates"
						};
						let at = cx.signature_node.unwrap_or(cx.node);
						if !self.reported_once.insert((at, "EFF011")) {
							continue;
						}
						let diagnostic = self.diagnostic(
							&EFF011,
							at,
							format!(
								"`{keyword} {text}` is declared, but {} never changes it: remove it",
								self.function_label()
							),
						);
						self.report(diagnostic);
					}
				}
				own.retain(|&(path, _)| self.private_effect(path));
				if own.is_empty() {
					declared
				} else {
					own.extend(self.s.types.effect_paths(declared));
					self.inferred_effects(&own)
				}
			}
			None => self.inferred_effects(&own),
		};
		self.body.functions = saved;
		match declaration {
			// a local function: its captured effects happen at its calls
			Some(declaration) if !captured.is_empty() => {
				self.closure_effects.insert(declaration, captured);
			}
			Some(_) => {}
			// a lambda: they happen where it is created (it runs in the call it
			// is given to), replayed by `check_lambda` in the enclosing context
			None => {
				self.closure_effects.insert(cx.node, captured);
			}
		}
		set
	}

	fn inferred_effects(&mut self, own: &[(PathId, bool)]) -> EffectSetId {
		let mutates: Vec<PathId> = own.iter().filter(|e| !e.1).map(|e| e.0).collect();
		let invalidates: Vec<PathId> = own.iter().filter(|e| e.1).map(|e| e.0).collect();
		normalized_set(&mut self.s.types, &mutates, &invalidates)
	}

	/// Whether no unsupported construct was met in a body (`EFF011` needs all of it).
	fn body_complete(&self, cx: &FnCx) -> bool {
		cx.unsupported_at_start == self.unsupported_seen
	}

	// ── calls ─────────────────────────────────────────────────────────────

	/// The effects of a call (advanced brief §5.7): the callee's effects with
	/// its parameters replaced by the arguments' places (a temporary
	/// argument drops the effect), `EFF007` for an immutable argument of a
	/// mutated parameter, then [`Walker::record_effect`]. A local function's
	/// effects on the places it captures happen at its calls, and when it is
	/// given to a callee.
	pub(crate) fn apply_call_effects(
		&mut self,
		n: NodeId,
		callee: NodeId,
		mut sig_effects: EffectSetId,
	) {
		if !self.body.flow.reachable {
			return;
		}
		if self.reject_slice_structural_method(callee) {
			return;
		}
		let Some(info) = self.a.calls.get(&n).cloned() else {
			return;
		};
		// a function of a cycle: its last walk's effects, not its name's (`check_named_function`)
		if let Callee::Function(declaration) = info.callee
			&& let Some(symbol) = self.a.symbols.symbol_of_decl(declaration)
		{
			if self.a.symbols.symbol(symbol).state == DeclState::Pending {
				self.symbol_type(symbol, callee);
			}
			let ty = self.a.symbols.symbol(symbol).ty;
			sig_effects = self.signature_of(ty).map_or(sig_effects, |sig| sig.effects);
		}
		let receiver = self.callee_access(callee).map(|(target, _)| target);
		let name = self.callee_name(callee);
		// the local functions it calls or is given: the references they
		// capture are read here
		let adapter = Self::iterator_adapter(info.callee);
		let closures = if adapter {
			Vec::new()
		} else {
			self.called_closures(callee, &info)
		};
		// a built-in consumes what it owns (`builtins::effects::owns_argument`)
		// before its callback runs: `reduce`'s initial value too
		if let Callee::Builtin(_) = info.callee {
			for (position, argument) in info.arguments.iter().enumerate() {
				if let Argument::Given(value) = argument
					&& info.owns(position)
				{
					self.note_copy_site(*value);
				}
			}
		}
		// a local function called while its body is walked (directly, or from
		// a lambda or a function inside it): its effects are known after it
		for &function in &closures {
			if self.walking_functions.contains(&function) {
				self.recursive_closures.insert(function);
				if info.callee == Callee::Function(function) {
					(self.cycle_effects.entry(function)).or_insert(Some(sig_effects));
				}
				// another function of its cycle: its effects may grow (no `EFF011`)
				if let Some(cx) = self.body.functions.last_mut() {
					cx.uncovered |= self.walking_functions.last() != Some(&function);
				}
			}
		}
		for &function in &closures {
			self.check_captured_references(n, function);
		}
		// the places the call changes, with the argument each one comes from
		let mut bound_protections: rustc_hash::FxHashMap<(PlaceId, NodeId), bool> =
			rustc_hash::FxHashMap::default();
		let mut changed: Vec<(PlaceId, bool, Option<NodeId>)> = Vec::new();
		// what each changed place may assign (`Assigns`)
		let mut assigned: Vec<(PlaceId, Assigns)> = Vec::new();
		let mut builtin_effects: Vec<BuiltinEffect> = Vec::new();
		let mut receiver_places = Vec::new();
		// the places changed in place, never replaced: they keep their narrowing
		let mut kept: Vec<PlaceId> = Vec::new();
		match info.callee {
			Callee::Builtin(builtin) => {
				let path = crate::builtins::get(builtin).path;
				// a growing collection shares the paths of its counterpart:
				// the receiver's kind decides (`GrowingArray.push` moves nothing)
				let receiver_kind =
					self.callee_receiver_type(callee)
						.and_then(|ty| match self.s.types.kind(ty) {
							crate::types::TypeKind::Collection(kind, ..) => Some(kind),
							_ => None,
						});
				builtin_effects = match receiver_kind {
					Some(kind) => {
						let method = path.rsplit('#').next().unwrap_or(path);
						crate::builtins::effects::effects_of_kind(kind, method)
					}
					None => crate::builtins::effects::effects_of(path),
				};
				if let Some(receiver) = receiver.filter(|_| !builtin_effects.is_empty()) {
					let method = path.rsplit('#').next().unwrap_or(path).to_string();
					// a conditional receiver changes no place of the caller
					let lost = self.lost_temporary(receiver, &method, false);
					for base in self
						.callee_receiver_places(callee)
						.into_iter()
						.filter(|_| !lost)
					{
						// links and unlinks of relations (relations.rs)
						self.check_relation_call(n, path, callee, &info.arguments);
						// `pool.delete(element)`: an element of this very pool (REF020)
						if matches!(
							path,
							"Pool#delete" | "Pool#take" | "Columnar#delete" | "Columnar#take"
						) && let Some(Argument::Given(element)) = info.arguments.first()
						{
							self.check_element_of(callee, *element, &method);
						}
						if self.check_mutable_argument(base, receiver, &method, Some(callee)) {
							receiver_places.push(base);
							changed.push((base, false, Some(receiver)));
						}
					}
				}
				// `stream.read(buffer)` mutates its argument (std_library.rs)
				if path == "TcpStream#read"
					&& let Some(Argument::Given(buffer)) = info.arguments.first()
				{
					for place in self.places_of(*buffer) {
						if self.check_mutable_argument(place, *buffer, "read", None) {
							changed.push((place, false, Some(*buffer)));
						}
					}
				}
				// a conversion's result may take its source's memory (moves.rs)
				if crate::builtins::effects::takes_source(path) {
					let source = match info.arguments.first() {
						_ if path.contains('#') => receiver,
						Some(Argument::Given(value)) => Some(*value),
						_ => None,
					};
					if let Some(source) = source {
						self.note_copy_site(source);
					}
				}
				// a lambda's changes of its items, the receiver's (`lambda_argument_effects`)
				let mut arguments = info.arguments.clone();
				arguments.extend(receiver.map(|_| Argument::Receiver(callee)));
				for (path, invalidates) in self.lambda_argument_effects(&arguments, &[]) {
					let call = (n, name.as_str());
					for (place, base, argument) in
						self.substitute_effect_places(path, &arguments, receiver, call)
					{
						if self.check_mutable_argument(base, argument, &name, Some(callee)) {
							changed.push((place, invalidates, Some(argument)));
						}
					}
				}
				// a value stored into a collection (its closures escape where the
				// built-in keeps its argument: `ParamSig::callback`)
				if crate::builtins::effects::stores_arguments(path) {
					let receivers = self.callee_receiver_places(callee);
					for argument in &info.arguments {
						if let Argument::Given(value) = argument {
							// what a task stored borrows outlives the receiver (tasks.rs)
							self.task_stored(*value, &receivers);
							self.check_iterator_stored(*value, &receivers);
						}
					}
				}
			}
			Callee::Function(_) | Callee::Value => {
				let mut paths = self.s.types.effect_paths(sig_effects);
				let declared = paths.len();
				// the module-level values the callee may pass a lambda argument
				let lambda_given = info.arguments.iter().any(|argument| {
					matches!(argument, Argument::Given(value)
						if self.a.lambda_effects.contains_key(&self.strip_groups(*value)))
				});
				let used = match info.callee {
					_ if !lambda_given => Vec::new(),
					Callee::Function(declaration) => match self.module_values_used(declaration) {
						Some(used) => used.to_vec(),
						None => {
							let site = ModuleValuesSite::Given(info.arguments.clone());
							self.defer_module_values_check(n, &name, declaration, site);
							Vec::new()
						}
					},
					_ => self.external_module_values(callee),
				};
				paths.extend(self.lambda_argument_effects(&info.arguments, &used));
				// the declared type of each path, in the callee
				let mut callee_params: Vec<TypeId> = match info.callee {
					Callee::Function(declaration) => self
						.a
						.functions
						.get(&declaration)
						.map(|function| {
							function
								.params
								.iter()
								.map(|param| self.a.symbols.symbol(param.symbol).ty)
								.collect()
						})
						.unwrap_or_default(),
					_ => match self.s.types.kind(self.type_of(callee)) {
						TypeKind::Function(sig) => self
							.s
							.types
							.params(self.s.types.sig(sig).params)
							.iter()
							.map(|param| param.ty)
							.collect(),
						_ => Vec::new(),
					},
				};
				// a method of another file: its type leaves `self` out (calls.rs)
				if info.callee == Callee::Value
					&& let Some(Argument::Receiver(_)) = info.arguments.first()
					&& let Some(ty) = self.callee_receiver_type(callee)
				{
					callee_params.insert(0, ty);
				}
				// the call's type arguments (`replace<Point?>(cell, none)`); a list
				// shorter than the parameters is in inference order: not read
				let site = self.a.generic_application_site(&self.tree, n);
				if let Some(list) = self.a.instantiation(site) {
					let params = self.callee_generics(callee, info.callee);
					let types = self.s.types.list_items(list);
					if let Some(offset) = types.len().checked_sub(params.len()) {
						let types = types[offset..].to_vec();
						let bindings = crate::types::Bindings {
							params,
							types,
							..Default::default()
						};
						for param in &mut callee_params {
							*param = self.s.types.substitute(*param, &bindings);
						}
					}
				}
				// a variadic parameter's paths, seen from each value given
				for (argument, param) in info.arguments.iter().zip(&mut callee_params) {
					if let Argument::Variadic(_) = argument {
						*param = self.array_item(*param);
					}
				}
				let mut path_types: Vec<Option<TypeId>> = Vec::new();
				let mut value_paths: Vec<PathId> = Vec::new();
				for &(path, _) in &paths {
					let value_path =
						(self.variadic_value_path(path, &info.arguments)).unwrap_or(path);
					path_types.push(self.path_type(value_path, &callee_params));
					value_paths.push(value_path);
				}
				let mut refused: Vec<PlaceId> = Vec::new();
				let mut checked: Vec<PlaceId> = Vec::new();
				for (position, (path, invalidates)) in paths.into_iter().enumerate() {
					let mut places =
						self.substitute_effect_places(path, &info.arguments, receiver, (n, &name));
					// a lambda's change of a temporary is seen by the lambda; each
					// argument (each variadic item) is judged alone, and one whose
					// change is lost changes no place of the caller
					if position < declared {
						let lost = self.temporary_mutated(path, &info.arguments, &name);
						places.retain(|(_, _, argument)| !lost.contains(argument));
					}
					for (place, base, argument) in places {
						if self
							.evaluated_origins(argument)
							.bounds
							.iter()
							.any(|bound| bound.formal.is_none() && bound.place == place)
						{
							let keeps_root = !invalidates
								|| !self.s.types.path_data(value_paths[position]).1.is_empty();
							bound_protections
								.entry((place, argument))
								.and_modify(|old| *old &= keeps_root)
								.or_insert(keeps_root);
						}
						// a parameter of the payload's type changes the payload only:
						// a parameter is never replaced (`EFF006`); one typed
						// `Array?` or a union may stand for the optional itself
						let parameter = matches!(
							self.s.types.path_data(path).0.root,
							PathRoot::Param(_) | PathRoot::SelfParam
						);
						if parameter
							&& path_types[position].is_some_and(|ty| !self.is_union_like(ty))
						{
							kept.push(base);
						}
						if let Some(mut ty) = path_types[position] {
							if self.s.types.flags(ty).contains(TypeFlags::HAS_PARAM) {
								// the receiver of `a.b.method()` is `a.b`, not `a`
								let given = (receiver == Some(argument))
									.then(|| self.callee_receiver_type(callee))
									.flatten()
									.unwrap_or_else(|| self.type_of(argument));
								let path = value_paths[position];
								ty = self.type_arguments_given(ty, path, &callee_params, given);
							}
							self.effect_types.insert(place, ty);
						}
						if refused.contains(&base) {
							continue;
						}
						if !checked.contains(&base) {
							checked.push(base);
							let method = receiver.is_some_and(|receiver| {
								self.strip_groups(receiver) == self.strip_groups(argument)
							});
							// a C function's immutable argument is `FFI010` (foreign.rs)
							let foreign = self.a.extern_calls.contains_key(&n);
							// a lost change is reported once, and still counts for the caller
							let lost = parameter && self.lost_by_detached_start(n, argument, &name);
							if !lost
								&& (foreign && self.place_writable(base) != Writable::Yes
									|| !foreign
										&& !self.check_mutable_argument(
											base,
											argument,
											&name,
											method.then_some(callee),
										)) {
								refused.push(base);
								continue;
							}
						}
						// a `readonly` field the callee writes (structural.rs)
						if let Some(declared) = path_types[position] {
							self.check_readonly_written(
								argument,
								value_paths[position],
								declared,
								&name,
							);
						}
						// a collection that owner fields point into (relations.rs)
						let (data, steps) = self.s.types.path_data(value_paths[position]);
						// a callee may assign what it mutates, and any place below
						// it; a parameter itself is never replaced (`EFF006`)
						let bare =
							steps.is_empty() && !matches!(data.root, PathRoot::ModuleValue(_));
						let assigns = if bare { Assigns::Below } else { Assigns::Place };
						if matches!(data.root, PathRoot::Param(_))
							&& !steps.iter().any(|step| {
								matches!(step, PathStep::Field(_) | PathStep::Private(_))
							}) {
							self.check_owned_collection_alias(argument);
						}
						assigned.push((place, assigns));
						changed.push((place, invalidates, Some(argument)));
					}
				}
			}
			_ => {}
		}
		for argument in changed.iter().filter_map(|entry| entry.2) {
			self.note_reference_write(argument, n);
		}
		// Check a local callee's writes to captures against its arguments too.
		// Replay them only once, with their original assignment details below.
		let signature_changes = changed.len();
		changed.extend(
			self.captured_changes(info.callee)
				.map(|(place, invalidates)| (place, invalidates, None)),
		);
		// the alias rule (advanced brief §5.9): a changed place can't overlap
		// another argument, and neither can one a function argument changes
		if !changed.is_empty() || self.has_function_argument(&info) {
			// `pool.delete(element)` designates an element of the pool: that's its job
			let element_argument = matches!(
				info.callee,
				Callee::Builtin(builtin) if matches!(
					crate::builtins::get(builtin).path,
					"Pool#delete" | "Pool#take" | "Columnar#delete" | "Columnar#take"
				)
			);
			let arguments: Vec<Argument> = if element_argument {
				info.arguments.iter().skip(1).cloned().collect()
			} else {
				info.arguments.clone()
			};
			self.check_aliasing(
				n,
				(&name, info.callee, callee),
				&changed,
				&arguments,
				receiver,
			);
			let declaration = match info.callee {
				Callee::Function(declaration) => Some(declaration),
				Callee::Value => Some(callee),
				_ => None,
			};
			if let Some(declaration) = declaration {
				let arguments = (&arguments[..], None);
				self.check_module_read_aliasing(n, &name, declaration, &changed, arguments, None);
			}
		}
		changed.truncate(signature_changes);
		// the relation sides the changes also write (relations.rs, §8.6, D47)
		let implied = if receiver_places.is_empty() {
			self.implied_by_changes(&changed)
		} else {
			Vec::new()
		};
		if !implied.is_empty() {
			let used: Vec<NodeId> = info
				.arguments
				.iter()
				.flat_map(|argument| match argument {
					Argument::Given(node) => vec![*node],
					Argument::Variadic(nodes) => nodes.clone(),
					Argument::Receiver(_) => receiver.into_iter().collect(),
					_ => Vec::new(),
				})
				.collect();
			self.check_implied_aliasing(n, &name, &implied, &used);
		}
		// the effects
		self.kept_narrowings = kept;
		if !receiver_places.is_empty() {
			let bounds = self.evaluated_origins(callee).bounds.clone();
			for &effect in &builtin_effects {
				let receiver_ty = self.callee_receiver_type(callee);
				let ty = match effect {
					BuiltinEffect::MutatesSize
					| BuiltinEffect::MutatesLength
					| BuiltinEffect::MutatesCapacity => Some(TypeId::INTEGER),
					BuiltinEffect::MutatesKey(_) => {
						receiver_ty.and_then(|ty| match self.s.types.kind(ty) {
							TypeKind::Collection(_, item, _) => Some(item),
							_ => None,
						})
					}
					_ => receiver_ty,
				};
				for bound in &bounds {
					if bound.formal.is_none() {
						self.record_bounded_effect(bound.place, ty, callee, n, true);
					}
				}
			}
			for base in receiver_places {
				self.kept_narrowings.push(base);
				let length = self.place_length(base);
				// `push` and `insert` only add elements: `i < c.length` holds
				self.growing_only = matches!(
					info.callee,
					Callee::Builtin(builtin) if matches!(
						crate::builtins::get(builtin).path,
						"Array#push" | "Array#insert" | "OrderedColumnar#add"
					)
				);
				for &effect in &builtin_effects {
					self.builtin_effect(effect, base, &info.arguments, n);
				}
				self.growing_only = false;
				if let (Callee::Builtin(builtin), Some(length)) = (info.callee, length) {
					let path = crate::builtins::get(builtin).path;
					self.track_length(base, path, length);
				}
			}
		} else {
			for (place, invalidates, argument) in changed {
				let previous = argument
					.filter(|&argument| bound_protections.get(&(place, argument)) == Some(&true))
					.map(|argument| self.protect_reference_argument(argument));
				self.effect_type = self.effect_types.get(&place).copied();
				let assigns = assigned
					.iter()
					.find(|entry| entry.0 == place)
					.map_or(Assigns::Nothing, |entry| entry.1);
				self.record(EffectEntry {
					place,
					invalidates,
					node: n,
					call: true,
					assigns,
				});
				self.effect_type = None;
				if let Some(previous) = previous {
					self.effect_protected_references = previous;
				}
			}
			let cause = format!("`{name}`");
			for place in implied {
				self.record_implied_effect(place, n, &cause);
			}
		}
		self.kept_narrowings.clear();
		self.effect_types.clear();
		// Consuming the chain runs its callbacks while iterating the source.
		let consumer = !adapter && Self::iterator_method(info.callee);
		let depth = self.body.flow.iterating.len();
		if consumer && let Some((source, _)) = receiver.and_then(|node| self.iterator_source(node))
		{
			self.body.flow.iterating.extend(source);
		}
		for &declaration in &closures {
			self.apply_closure_effects(declaration, n);
		}
		if consumer {
			self.body.flow.iterating.truncate(depth);
			// A callback may read its captures after any other callback ran.
			for declaration in closures {
				self.check_captured_references(n, declaration);
			}
		}
	}

	/// The effects of the lambdas given to a call on their own parameters,
	/// as paths of the callee ("Functions as parameters": they become effects
	/// of the call): on every argument accepted as the parameter, the same
	/// path; on one that may hold a value accepted as it, the whole argument.
	/// Those its function type declares are effects of the callee's calls.
	/// The module-level values the callee uses (`used`) may be passed too.
	fn lambda_argument_effects(
		&mut self,
		arguments: &[Argument],
		used: &[SymbolId],
	) -> Vec<(PathId, bool)> {
		// each value the callee may pass: its root, its type, and whether
		// it is an item of the parameter (a variadic one's)
		let mut types: Vec<(PathRoot, TypeId, bool)> = Vec::new();
		for (position, argument) in (0..).zip(arguments) {
			let root = PathRoot::Param(position);
			match argument {
				Argument::Given(node) => types.push((root, self.type_of(*node), false)),
				Argument::Receiver(callee) => {
					types.extend((self.callee_receiver_type(*callee)).map(|ty| (root, ty, false)))
				}
				Argument::Variadic(values) => types.extend(
					values
						.iter()
						.map(|&value| (root, self.argument_item_type(value), true)),
				),
				_ => {}
			}
		}
		for &symbol in used {
			let root = PathRoot::ModuleValue(self.module_key(symbol));
			types.push((root, self.a.symbols.symbol(symbol).ty, false));
		}
		let mut paths = Vec::new();
		for argument in arguments {
			let Argument::Given(value) = argument else {
				continue;
			};
			let lambda = self.strip_groups(*value);
			let (Some(&(inferred, declared)), Some(function)) =
				(self.a.lambda_effects.get(&lambda), self.a.function(lambda))
			else {
				continue;
			};
			let params: Vec<TypeId> = (function.params.iter())
				.map(|param| self.a.symbols.symbol(param.symbol).ty)
				.collect();
			for (path, invalidates) in self.s.types.effect_paths(inferred) {
				// what its type declares, the callee's calls of it have
				if set_covers(&self.s.types, declared, path, invalidates) {
					continue;
				}
				let (data, steps) = self.s.types.path_data(path);
				let steps = steps.to_vec();
				let PathRoot::Param(index) = data.root else {
					continue;
				};
				let Some(&param) = params.get(index as usize) else {
					continue;
				};
				for &(root, ty, item) in &types {
					// the argument itself first, then what it holds
					let mut parts = Vec::new();
					self.s.types.holds(ty, TypeFlags::empty(), &mut |part| {
						parts.push(part);
						false
					});
					// the same path unless a value it holds may be the one passed
					let recursive = self.s.types.flags(ty).contains(TypeFlags::RECURSIVE);
					let types = &mut self.s.types;
					let mut accepts = |part| types.assignable(part, param, Mode::Read).is_ok();
					let itself = accepts(ty);
					let mut holds = itself && recursive || parts.into_iter().skip(1).any(accepts);
					// a variadic value the parameter may hold (the callee's array)
					if item && !itself && !holds {
						let mut inner = Vec::new();
						types.holds(param, TypeFlags::empty(), &mut |part| {
							inner.push(part);
							false
						});
						holds = (inner.into_iter().skip(1))
							.any(|part| types.assignable(ty, part, Mode::Read).is_ok());
					}
					let mut steps = match (itself, holds) {
						(true, false) => steps.clone(),
						(_, true) => Vec::new(),
						(false, false) => continue,
					};
					if item {
						steps.insert(0, PathStep::All);
					}
					paths.push((self.s.types.path(root, &steps), invalidates));
				}
			}
		}
		// the values of a variadic argument share their parameter's paths
		paths.sort_unstable();
		paths.dedup();
		paths
	}

	/// A callee's path on its variadic parameter as the path of each value
	/// given (`all[..].other` is the value's `other`, `all` the whole value),
	/// `None` for the array's own length (it is the callee's); any other
	/// path unchanged.
	fn variadic_value_path(&mut self, path: PathId, arguments: &[Argument]) -> Option<PathId> {
		let (data, steps) = self.s.types.path_data(path);
		match data.root {
			PathRoot::Param(index)
				if matches!(arguments.get(index as usize), Some(Argument::Variadic(_))) =>
			{
				if let Some(PathStep::Length | PathStep::Size | PathStep::Capacity) = steps.first()
				{
					return None;
				}
				let steps = steps.get(1..).unwrap_or_default().to_vec();
				Some(self.s.types.path(data.root, &steps))
			}
			_ => Some(path),
		}
	}

	/// The effects of a closure (a local function by declaration, a
	/// `start do` block) on the places it captures and on module-level
	/// values, and the tasks it may cancel, where it runs: at `n`.
	pub(crate) fn apply_closure_effects(&mut self, closure: NodeId, n: NodeId) {
		let lambda = (self.a.functions.get(&closure)).map_or(closure, |info| info.lambda);
		self.replay_reference_writes(lambda, Some(n));
		self.apply_closure_cancels(closure);
		if let Some(entries) = self.closure_effects.get(&closure).cloned() {
			for entry in entries {
				self.record(EffectEntry {
					node: n,
					call: true,
					..entry
				});
			}
		}
	}

	/// The writes of a function walked in a body of its own (`lambda`)
	/// through references, where it runs (`at`, a call) or is created: through
	/// a reference the function being walked captures, or made from one, they
	/// write its copy too, whatever storage the place's root is.
	pub(crate) fn replay_reference_writes(&mut self, lambda: NodeId, at: Option<NodeId>) {
		let Some(writes) = self.closure_writes.get(&lambda) else {
			return;
		};
		let replayed: Vec<(SymbolId, NodeId)> = writes
			.iter()
			.filter_map(|&(symbol, write)| {
				Some((self.captured_origin(symbol)?, at.unwrap_or(write)))
			})
			.collect();
		if let Some(cx) = self.body.functions.last_mut() {
			cx.captured_writes.extend(replayed);
		}
	}

	/// The captured places the function literal `lambda` changes, recorded
	/// where it is created (`literal_changes`).
	pub(crate) fn record_closure_changes(&mut self, lambda: NodeId) {
		let places = self
			.closure_effects
			.get(&lambda)
			.into_iter()
			.flatten()
			.map(|entry| ValueChange {
				call: lambda,
				place: entry.place,
			});
		self.body.value_changes.extend(places);
	}

	/// The local functions a call (its callee `callee`) runs or is given,
	/// by declaration.
	pub(crate) fn called_closures(
		&self,
		callee: NodeId,
		info: &crate::analysis::CallInfo,
	) -> Vec<NodeId> {
		let mut closures = Vec::new();
		let iterator = Self::iterator_method(info.callee);
		if iterator && let Some((receiver, _)) = self.callee_access(callee) {
			closures.extend(self.iterator_callbacks(receiver));
		}
		if let Callee::Function(declaration) = info.callee {
			closures.push(declaration);
		}
		let given = info.arguments.iter().filter_map(|argument| match argument {
			Argument::Given(value)
				if iterator
					|| !matches!(self.view(self.strip_groups(*value)), View::Lambda { .. }) =>
			{
				Some(*value)
			}
			_ => None,
		});
		for value in std::iter::once(callee).chain(given) {
			closures.extend(
				self.evaluated_origins(value)
					.closures
					.iter()
					.filter_map(|origin| match origin.callable {
						crate::flow::values::CallableOrigin::Deferred(callback) => Some(callback),
						other => other.local(),
					})
					.map(|lambda| {
						self.a
							.functions
							.get(&lambda)
							.and_then(|info| info.declaration)
							.unwrap_or(lambda)
					}),
			);
		}
		closures.sort_unstable();
		closures.dedup();
		closures
	}

	/// `REF013` (advanced brief §5.9): the call changes a place that another
	/// of its arguments may designate (`numbers.push(numbers[0])`,
	/// `swap(team, team)`). Reading a length or a size is never an overlap.
	fn check_aliasing(
		&mut self,
		n: NodeId,
		(callee, kind, callee_node): (&str, Callee, NodeId),
		changed: &[(PlaceId, bool, Option<NodeId>)],
		arguments: &[Argument],
		receiver: Option<NodeId>,
	) {
		let mut used: Vec<NodeId> = Vec::new();
		for argument in arguments {
			match argument {
				Argument::Given(node) => used.push(*node),
				Argument::Variadic(nodes) => used.extend(nodes.iter().copied()),
				Argument::Receiver(_) => used.extend(receiver),
				_ => {}
			}
		}
		// what the callee uses besides its arguments, once a function given
		// to it changes something
		let mut callee_uses: Option<(Vec<PlaceId>, Vec<NodeId>)> = None;
		let runs_given = self.runs_given(kind, callee_node, receiver);
		for &argument in &used {
			let mut lambda = self.strip_groups(argument);
			let named = matches!(self.view(lambda), View::Name(_));
			// the captured places it changes: a literal's are recorded where
			// it is created (`check_lambda`), a local function's by declaration
			let mut changes: Vec<PlaceId> = Vec::new();
			if let View::Lambda { .. } = self.view(lambda) {
				changes = self.literal_changes(n, lambda);
			}
			// a local function given by name
			if let View::Name(_) = self.view(lambda)
				&& let Resolution::Local(symbol) = self.a.resolution(lambda)
				&& let Some(function) = self.direct_function(symbol)
				&& let Some(info) = self.a.functions.get(&function)
			{
				lambda = info.lambda;
				// Like a literal, a named callback can read its borrowed
				// captures after the callee writes, including a cached result
				// whose input changed.
				if !changed.is_empty() {
					for capture in info.captures.clone() {
						let Some(state) = self.body.flow.ref_state(capture) else {
							continue;
						};
						let current = self.facts.refs.get(state).clone();
						if changed.iter().any(|&(place, invalidates, _)| {
							self.change_reaches(capture, &current, place, invalidates).1
						}) {
							let name = self.symbol_name(capture);
							let function = self.tree.text(argument.index());
							let message = format!(
								"`{callee}` may invalidate `{name}` before `{function}` reads it: copy what the function needs first with `let`"
							);
							let diagnostic = self.diagnostic(
								&crate::diagnostics::codes::advanced::REF013,
								n,
								message,
							);
							self.report_flow(diagnostic);
							return;
						}
					}
				}
				changes = self
					.closure_effects
					.get(&function)
					.into_iter()
					.flatten()
					.map(|entry| entry.place)
					.collect();
			}
			// the code the call runs reaches what the call changes through
			// an argument only through the parameter: what the function given
			// uses can't overlap it (what the expression of a function value
			// names); the receiver is an argument
			let call = (arguments, receiver);
			if !matches!(self.view(lambda), View::Lambda { .. })
				&& !(runs_given && self.holds_function(self.type_of(argument)))
			{
				continue;
			}
			// what it changes can't overlap what the callee uses: the other
			// arguments, the places the call changes, what the callee captures
			// and the module-level values it uses
			if !changes.is_empty() {
				let (uses, open) = match &callee_uses {
					Some(uses) => uses.clone(),
					None => {
						let uses = self.callee_uses(n, kind, callee_node, changed);
						callee_uses = Some(uses.clone());
						uses
					}
				};
				let mut others: Vec<(PlaceId, String)> = Vec::new();
				// the receiver of a method, given or not as an argument
				let receiver = receiver.filter(|receiver| !used.contains(receiver));
				for other in used
					.iter()
					.copied()
					.chain(receiver)
					.filter(|&other| other != argument)
				{
					let text = self.tree.text(other.index()).to_string();
					others.extend(
						self.argument_places(other)
							.into_iter()
							.map(|place| (place, text.clone())),
					);
				}
				for place in uses {
					others.push((place, self.place_text(place)));
				}
				let function = if named {
					format!("`{}`", self.tree.text(argument.index()))
				} else {
					"the function written here".to_string()
				};
				if let Some(diagnostic) =
					self.given_function_overlap(n, callee, &function, &changes, &others)
				{
					self.report_flow(diagnostic);
					return;
				}
				// the module-level values of a callee in this recursion group
				for declaration in open {
					let site = ModuleValuesSite::Changes(function.clone(), changes.clone());
					self.defer_module_values_check(n, callee, declaration, site);
				}
			}
			self.check_module_read_aliasing(n, callee, argument, changed, call, Some(argument));
		}
		for &(place, _, from) in changed {
			for &argument in &used {
				if Some(self.strip_groups(argument)) == from.map(|from| self.strip_groups(from)) {
					continue;
				}
				for other in self.argument_places(argument) {
					if matches!(
						self.places.get(other).step,
						Some(Step::Length | Step::Size | Step::Capacity)
					) || !self.may_overlap(place, other)
					{
						continue;
					}
					if self.declared_reference_overlap(n, from, argument) {
						continue;
					}
					let changed_text = self.place_text(place);
					let argument_text = self.tree.text(argument.index()).to_string();
					let message = if other != place && self.may_be_at_or_below(other, place) {
						format!(
							"`{callee}` changes `{changed_text}`, and its argument `{argument_text}` is inside it: copy it first with `let`"
						)
					} else {
						format!(
							"`{callee}` changes `{changed_text}`, which its argument `{argument_text}` may also designate: pass different values, or copy one first with `let`"
						)
					};
					let diagnostic =
						self.diagnostic(&crate::diagnostics::codes::advanced::REF013, n, message);
					self.report_flow(diagnostic);
					return;
				}
			}
		}
	}

	/// A borrowed part of a `derived` value depends on every input to its
	/// cached result. A loaded scalar keeps no borrow.
	pub(super) fn derived_inputs(&mut self, place: PlaceId, ty: TypeId) -> SmallVec<[PlaceId; 2]> {
		let mut inputs = SmallVec::new();
		if let Some(symbol) = self.place_symbol(place)
			&& let root = self.a.symbols.symbol(symbol)
			&& root.kind == SymbolKind::Derived
			&& !self.is_loaded(ty)
			&& let Some(read) = self.module_values_used(root.decl_node)
		{
			for &source in read.iter() {
				// Ordinary mutable locals are copied at declaration. An object
				// with reactive fields can still supply a live source.
				let data = self.a.symbols.symbol(source);
				let types = &self.s.types;
				if data.kind == SymbolKind::Mutable
					&& !types.holds(data.ty, TypeFlags::empty(), &mut |part| {
						types.fields_of(part).iter().any(|field| {
							field
								.flags
								.intersects(FieldFlags::REACTIVE | FieldFlags::RELATION)
						})
					}) {
					continue;
				}
				inputs.extend(self.symbol_places(source));
			}
		}
		inputs
	}

	/// An argument designates its places and the inputs it borrows.
	fn argument_places(&mut self, argument: NodeId) -> Vec<PlaceId> {
		let mut places = self.places_of(argument);
		for index in 0..places.len() {
			places.extend(self.derived_inputs(places[index], self.type_of(argument)));
		}
		places
	}

	/// `REF013` for a function given to `callee` that changes what the callee
	/// also uses (`others`, with their text).
	fn given_function_overlap(
		&self,
		n: NodeId,
		callee: &str,
		function: &str,
		changes: &[PlaceId],
		others: &[(PlaceId, String)],
	) -> Option<Diagnostic> {
		let (change, other) = changes.iter().find_map(|&change| {
			(others.iter())
				.find(|(place, _)| self.may_overlap(change, *place))
				.map(|(_, text)| (change, text))
		})?;
		let changed_text = self.place_text(change);
		let message = format!(
			"{function}, given to `{callee}`, changes `{changed_text}`, and `{callee}` also uses `{other}`: change `{changed_text}` after the call instead"
		);
		Some(self.diagnostic(&crate::diagnostics::codes::advanced::REF013, n, message))
	}

	/// `REF013` for an argument that a callee of this file changes, while
	/// the callee also reads a module-level value it may designate
	/// (reference-checking.md, "Arguments that alias").
	fn check_module_read_aliasing(
		&mut self,
		n: NodeId,
		callee: &str,
		declaration: NodeId,
		changed: &[(PlaceId, bool, Option<NodeId>)],
		arguments: (&[Argument], Option<NodeId>),
		given: Option<NodeId>,
	) {
		let Some(changed) = self.changed_arguments(changed, arguments) else {
			return;
		};
		// A generic call receives known methods, alongside its arguments.
		let (external, methods) = match given {
			None if !self.a.instantiated_methods.is_empty() => self.method_uses(n),
			_ => Default::default(),
		};
		if let Some(diagnostic) = self.read_aliasing(n, callee, &changed, &external, given) {
			self.report_flow(diagnostic);
			return;
		}
		for declaration in std::iter::once(declaration).chain(methods) {
			let Some(read) = self.module_values_used(declaration) else {
				let site = ModuleValuesSite::Read(changed.clone(), given);
				self.defer_module_values_check(n, callee, declaration, site);
				continue;
			};
			if let Some(diagnostic) = self.read_aliasing(n, callee, &changed, &read, given) {
				self.report_flow(diagnostic);
				return;
			}
		}
	}

	fn method_uses(&mut self, call: NodeId) -> (Vec<SymbolId>, Vec<NodeId>) {
		let site = self.a.generic_application_site(&self.tree, call);
		self.module_uses_of(self.method_resolutions(site))
	}

	fn method_resolutions(&self, node: NodeId) -> Vec<Resolution> {
		self.selected_methods(node)
			.into_iter()
			.map(|key| match self.modules.keyed.get(&key) {
				Some(&symbol) => Resolution::Local(symbol),
				None => Resolution::External(key),
			})
			.collect()
	}

	/// The module-level `mutable`, `state` and lent `let` values, and local `state`
	/// values it captures (a `derived` value: those it reads), the function
	/// at `declaration` uses, directly or through its callees (a fact of the
	/// file's interface), once final: `None` while a function it reaches is
	/// still analyzed (a call into the caller's own recursion group), whose
	/// names are not all resolved yet; that one is kept as a mark, valid
	/// while it is analyzed.
	pub(crate) fn module_values_used(&mut self, declaration: NodeId) -> Option<Arc<[SymbolId]>> {
		if let Some(values) = self.module_values_final.get(&declaration) {
			return Some(Arc::clone(values));
		}
		let analyzing = |w: &Self, &(level, symbol): &(usize, SymbolId)| {
			!w.module_values_ended && w.decl_stack.get(level) == Some(&symbol)
		};
		if (self.module_values_open.get(&declaration)).is_some_and(|mark| analyzing(self, mark)) {
			return None;
		}
		// a function value held by a `let` or made by a call copied the
		// locals it captures, and what it reaches did: only the module-level
		// values count from there (`held`, along each path)
		let call = matches!(self.view(self.strip_groups(declaration)), View::Call { .. });
		let mut values = Vec::new();
		let mut seen = rustc_hash::FxHashSet::from_iter([(declaration, call)]);
		let mut work = vec![(declaration, call)];
		while let Some((function, held)) = work.pop() {
			let held = held
				|| matches!(self.view(function), View::Declaration { kind, .. }
					if kind == syntax::BindingKind::Let);
			let keep = |w: &Self, value: SymbolId| {
				!held || w.is_module_level(value) || w.holds_function(w.a.symbols.symbol(value).ty)
			};
			if let Some(reached) = self.module_values_final.get(&function) {
				values.extend(reached.iter().copied().filter(|&value| keep(self, value)));
				continue;
			}
			let symbol = self.a.symbols.symbol_of_decl(function);
			let done =
				symbol.is_some_and(|symbol| self.a.symbols.symbol(symbol).state == DeclState::Done);
			if let Some(symbol) = symbol.filter(|_| !done && !self.module_values_ended) {
				// a function never analyzed has no position: never final
				let level = (self.decl_stack.iter()).position(|&entry| entry == symbol);
				self.module_values_open
					.insert(declaration, (level.unwrap_or(usize::MAX), symbol));
				return None;
			}
			self.function_module_uses(function);
			let uses = &self.module_uses[&function];
			values.extend(
				uses.values
					.iter()
					.copied()
					.filter(|&value| keep(self, value)),
			);
			work.extend(
				(uses.callees.iter())
					.map(|&callee| (callee, held))
					.filter(|&entry| seen.insert(entry)),
			);
		}
		// a local value only when its scope encloses the declaration (a capture)
		let span = self.span(declaration);
		values.retain(|&value| {
			let scope = self.a.symbols.symbol(value).scope;
			let owner = self.span(self.a.symbols.scope(scope).owner);
			self.is_module_level(value)
				|| (owner != span && owner.start <= span.start && span.end <= owner.end)
		});
		values.sort_unstable();
		values.dedup();
		let values: Arc<[SymbolId]> = values.into();
		self.module_values_final
			.insert(declaration, Arc::clone(&values));
		Some(values)
	}

	/// What the function declared at `function` names, its nested functions
	/// included (`Walker::module_uses`), from a walk of its tree: the
	/// module-level values (those another file's functions it
	/// calls use, from their interface), and the functions of this file it
	/// calls. Kept once it is analyzed.
	fn function_module_uses(&mut self, function: NodeId) {
		if self.module_uses.contains_key(&function) {
			return;
		}
		let mut resolutions = Vec::new();
		let mut lent = Vec::new();
		let mut stack = vec![function];
		while let Some(node) = stack.pop() {
			stack.extend(syntax::children(&self.tree, node));
			if !self
				.a
				.has_flags(node, crate::analysis::NodeFlags::TYPE_EXPR)
			{
				resolutions.push(self.a.resolution(node));
				if self.a.instantiated_methods.contains_key(&node) {
					resolutions.extend(self.method_resolutions(node));
				}
				if let Some(call) = self.a.calls.get(&node)
					&& let View::Call { callee, .. } = self.view(node)
					&& matches!(call.callee, Callee::Value | Callee::Function(_))
					&& (self.runs_given(call.callee, callee, None)
						|| match call.callee {
							Callee::Function(declaration) => {
								self.a.functions.get(&declaration).is_some_and(|info| {
									info.captures.iter().any(|&capture| {
										self.holds_function(self.a.symbols.symbol(capture).ty)
									})
								})
							}
							_ => !self.direct_reference_callee(callee),
						}) {
					self.lent_module_values(&self.a.calls[&node].arguments, &mut lent);
				}
			}
		}
		let (mut values, callees) = self.module_uses_of(resolutions);
		values.extend(lent);
		self.module_uses
			.insert(function, ModuleUses { values, callees });
	}

	/// A borrowed callback can receive a module `let` passed on by the
	/// callee or a helper. Reading the value alone doesn't lend it.
	fn lent_module_values(&self, arguments: &[Argument], lent: &mut Vec<SymbolId>) {
		for argument in arguments {
			let receiver;
			let nodes = match argument {
				Argument::Given(node) => std::slice::from_ref(node),
				Argument::Receiver(callee) => {
					receiver = self.callee_access(*callee).map(|(target, _)| target);
					receiver.as_slice()
				}
				Argument::Variadic(nodes) => nodes.as_slice(),
				_ => continue,
			};
			for &value in nodes {
				if self.is_loaded(self.type_of(value))
					|| matches!(self.view(self.strip_groups(value)), View::Copy(_))
				{
					continue;
				}
				for &place in &self.evaluated_origins(value).places {
					if let Some(symbol) = self.place_symbol(place)
						&& self.a.symbols.symbol(symbol).kind == SymbolKind::Let
						&& self.is_module_level(symbol)
					{
						lent.push(symbol);
					}
				}
			}
		}
	}

	/// Checks the calls into a recursion group with the final sets, once
	/// every function of the file is analyzed (`ModuleValuesSite`).
	pub(crate) fn finish_module_values(&mut self) {
		self.module_values_ended = true;
		for ((call, _, _), (callee, declaration, site)) in
			std::mem::take(&mut self.module_obligations)
		{
			let used = self.module_values_used(declaration).unwrap_or_default();
			let diagnostic = match site {
				ModuleValuesSite::Read(changed, given) => {
					self.read_aliasing(call, &callee, &changed, &used, given)
				}
				ModuleValuesSite::Changes(function, changes) => {
					let places: Vec<PlaceId> = used
						.iter()
						.flat_map(|&value| self.symbol_places(value))
						.collect();
					let uses: Vec<(PlaceId, String)> = places
						.into_iter()
						.map(|place| (place, self.place_text(place)))
						.collect();
					self.given_function_overlap(call, &callee, &function, &changes, &uses)
				}
				ModuleValuesSite::Given(arguments) => {
					self.recursive_given_effects(call, &callee, &arguments, &used)
				}
			};
			// what the call already broke there is reported once
			let reported = |old: &Diagnostic, new: &Diagnostic| {
				std::ptr::eq(old.code, new.code) && old.location == new.location
			};
			if let Some(diagnostic) = diagnostic
				&& !self.output.iter().any(|old| reported(old, &diagnostic))
			{
				self.report(diagnostic);
			}
		}
	}

	/// Records a check for when the walk of the file ends: one per call
	/// and kind of check, from the last walk of the call (a loop body is
	/// walked again with its joined state); none from a quiet walk.
	fn defer_module_values_check(
		&mut self,
		call: NodeId,
		callee: &str,
		declaration: NodeId,
		site: ModuleValuesSite,
	) {
		if self.quiet == 0 {
			let key = (call, std::mem::discriminant(&site), declaration);
			(self.module_obligations).insert(key, (callee.to_string(), declaration, site));
		}
	}

	/// `EFF021`: a function given to a call into a recursion group that uses
	/// a module-level value the function may receive and change, which its
	/// type doesn't declare (decided by Fable, 2026-12-09).
	fn recursive_given_effects(
		&mut self,
		call: NodeId,
		callee: &str,
		arguments: &[Argument],
		used: &[SymbolId],
	) -> Option<Diagnostic> {
		for argument in arguments {
			let paths = self.lambda_argument_effects(std::slice::from_ref(argument), used);
			let reached =
				paths
					.iter()
					.find_map(|&(path, _)| match self.s.types.path_data(path).0.root {
						PathRoot::ModuleValue(key) => self.module_values.get(&key).copied(),
						_ => None,
					});
			let (Some(value), Argument::Given(given)) = (reached, argument) else {
				continue;
			};
			let lambda = self.strip_groups(*given);
			let name = self
				.s
				.types
				.syms
				.resolve(self.a.symbols.symbol(value).name)
				.to_string();
			let example = self.lambda_changes_text(lambda);
			let message = format!(
				"`{callee}` is recursive and uses `{name}`, which the function given to it may change: declare what that function changes in its type, ex: `mutates {example}`"
			);
			return Some(self.diagnostic(&EFF021, call, message));
		}
		None
	}

	/// What a function literal changes of its parameters, for a message:
	/// `lists.other`.
	fn lambda_changes_text(&self, lambda: NodeId) -> String {
		let names: Vec<String> = (self.a.function(lambda).into_iter())
			.flat_map(|function| &function.params)
			.map(|param| {
				self.s
					.types
					.syms
					.resolve(self.a.symbols.symbol(param.symbol).name)
					.to_string()
			})
			.collect();
		let Some(&(inferred, _)) = self.a.lambda_effects.get(&lambda) else {
			return String::new();
		};
		let paths = self.s.types.effect_paths(inferred).into_iter();
		let name = |index: u16| names.get(index as usize).cloned();
		let texts: Vec<String> = paths
			.map(|(path, _)| path_text(&self.s.types, path, &name))
			.collect();
		texts.join(", ")
	}

	/// The module-level values and the functions of this file
	/// these resolutions name (a function of another file: the values its
	/// interface says it uses).
	fn module_uses_of(&mut self, resolutions: Vec<Resolution>) -> (Vec<SymbolId>, Vec<NodeId>) {
		let (mut values, mut callees) = (Vec::new(), Vec::new());
		let mut external: Vec<crate::ids::DeclKey> = Vec::new();
		for resolution in resolutions {
			match resolution {
				Resolution::Local(symbol) => {
					let data = self.a.symbols.symbol(symbol);
					// a local that can designate changed storage counts like a
					// `mutable` value; a `derived` value, or a `let` function value,
					// is read through what it reads: its declaration is walked
					let kind = match data.kind {
						SymbolKind::Derived | SymbolKind::Function => SymbolKind::Function,
						SymbolKind::Let if self.holds_function(data.ty) => SymbolKind::Function,
						SymbolKind::Reactive
						| SymbolKind::Mutable
						| SymbolKind::Use
						| SymbolKind::MutableUse
						| SymbolKind::Parameter { .. }
						| SymbolKind::SelfParameter
						| SymbolKind::LoopVariable { .. }
						| SymbolKind::PatternBinding => SymbolKind::Mutable,
						_ => continue,
					};
					let decl_node = data.decl_node;
					let other_file = self.proxy_decl(symbol).and_then(|(module, decl)| {
						let declared = self.s.interface(module)?.declared.get(&decl)?;
						Some((declared.kind, declared.values_used.clone()))
					});
					match other_file {
						Some((SymbolKind::Mutable | SymbolKind::Reactive, _)) => {
							values.push(symbol)
						}
						Some((SymbolKind::Function, keys)) => external.extend(keys),
						Some(_) => {}
						// a local too: what a local function or `derived` value
						// reads from outside (`module_values_used`)
						None if kind == SymbolKind::Mutable => values.push(symbol),
						None if kind == SymbolKind::Function => callees.push(decl_node),
						None => {}
					}
				}
				Resolution::External(key) => {
					let module = self.s.types.decl_key_data(key).module;
					let found = self.s.interface(module).and_then(|interface| {
						let declared = interface.declared.get(&interface.keys.get(&key)?.node)?;
						match declared.kind {
							SymbolKind::Let if self.holds_function(declared.value_type) => {
								Some(vec![key])
							}
							SymbolKind::Mutable | SymbolKind::Reactive => Some(vec![key]),
							SymbolKind::Function => Some(declared.values_used.clone()),
							_ => None,
						}
					});
					external.extend(found.into_iter().flatten());
				}
				_ => {}
			}
		}
		for key in external {
			let value = match self.module_values.get(&key) {
				Some(&symbol) => Some(symbol),
				None => self.module_value_proxy(key),
			};
			values.extend(value);
		}
		(values, callees)
	}

	/// What a callee uses besides its arguments: the places the call changes,
	/// what a local callee captures, and the module-level values it uses
	/// (through the interface for a function of another file).
	/// The declaration of a callee whose module-level values aren't final
	/// yet comes back too (`module_values_used`).
	fn callee_uses(
		&mut self,
		call: NodeId,
		kind: Callee,
		callee: NodeId,
		changed: &[(PlaceId, bool, Option<NodeId>)],
	) -> (Vec<PlaceId>, Vec<NodeId>) {
		let mut places: Vec<PlaceId> = changed.iter().map(|&(place, _, _)| place).collect();
		let (mut symbols, mut declarations) = self.method_uses(call);
		match kind {
			Callee::Function(declaration) => {
				declarations.push(declaration);
				if let Some(info) = self.a.functions.get(&declaration) {
					symbols.extend(info.captures.iter().copied());
				}
			}
			Callee::Value => symbols.extend(self.external_module_values(callee)),
			_ => {}
		}
		declarations.retain(|&declaration| {
			let Some(used) = self.module_values_used(declaration) else {
				return true;
			};
			symbols.extend_from_slice(&used);
			false
		});
		for symbol in symbols {
			places.extend(self.symbol_places(symbol));
		}
		(places, declarations)
	}

	/// The captured places a function literal given to the call `n` changes,
	/// recorded where it was created (`check_lambda`). The literal is an
	/// argument of `n`, so its entries are in the suffix of `value_changes`
	/// recorded inside the span of `n`, which ends at the first entry outside.
	fn literal_changes(&self, n: NodeId, lambda: NodeId) -> Vec<PlaceId> {
		let span = self.span(n);
		self.body
			.value_changes
			.iter()
			.rev()
			.take_while(|change| {
				let call = self.span(change.call);
				call.start >= span.start && call.end <= span.end
			})
			.filter(|change| change.call == lambda)
			.map(|change| change.place)
			.collect()
	}

	/// Whether a call is given a function.
	fn has_function_argument(&self, info: &crate::analysis::CallInfo) -> bool {
		info.arguments.iter().any(|argument| {
			matches!(argument, Argument::Given(value)
				if matches!(self.s.types.kind(self.type_of(*value)), TypeKind::Function(_)))
		})
	}

	/// The changes of a call to its parameters' arguments and its receiver,
	/// not to its module values (`None`: none). A method's change of a
	/// module-level value comes from its receiver too: kept only below it.
	fn changed_arguments(
		&mut self,
		changed: &[(PlaceId, bool, Option<NodeId>)],
		(arguments, receiver): (&[Argument], Option<NodeId>),
	) -> Option<Vec<(PlaceId, bool, Option<NodeId>)>> {
		let given: Vec<NodeId> = arguments
			.iter()
			.flat_map(|argument| match argument {
				Argument::Given(node) => std::slice::from_ref(node),
				Argument::Variadic(nodes) => nodes,
				_ => &[],
			})
			.copied()
			.collect();
		let receiver_places = receiver.map(|node| self.places_of(node));
		let changed: Vec<(PlaceId, bool, Option<NodeId>)> = changed
			.iter()
			.copied()
			.filter(|&(place, _, from)| {
				from.is_some_and(|from| given.contains(&from))
					|| (from.is_some() && from == receiver)
						&& (receiver_places.iter().flatten())
							.any(|&below| self.may_overlap(place, below))
			})
			.collect();
		(!changed.is_empty()).then_some(changed)
	}

	/// The module-level values a function of another file uses,
	/// from its file's interface.
	fn external_module_values(&mut self, callee: NodeId) -> Vec<SymbolId> {
		let symbol = match self.view(self.strip_groups(callee)) {
			View::Name(_) => self.a.resolution(self.strip_groups(callee)),
			View::Access { members, .. } => members
				.last()
				.map_or(Resolution::Unresolved, |member| self.a.resolution(member)),
			_ => Resolution::Unresolved,
		};
		let Resolution::Local(symbol) = symbol else {
			return Vec::new();
		};
		let Some((module, decl)) = self.proxy_decl(symbol) else {
			return Vec::new();
		};
		let Some(uses) = self
			.s
			.interface(module)
			.and_then(|interface| interface.declared.get(&decl))
			.map(|declared| declared.values_used.clone())
		else {
			return Vec::new();
		};
		let mut read: Vec<SymbolId> = Vec::new();
		for key in uses {
			let value = match self.module_values.get(&key) {
				Some(&symbol) => Some(symbol),
				None => self.module_value_proxy(key),
			};
			if let Some(value) = value
				&& !read.contains(&value)
			{
				read.push(value);
			}
		}
		read
	}

	/// `REF013` when a changed argument may overlap a module-level value
	/// the callee reads.
	fn read_aliasing(
		&mut self,
		n: NodeId,
		callee: &str,
		changed: &[(PlaceId, bool, Option<NodeId>)],
		read: &[SymbolId],
		given: Option<NodeId>,
	) -> Option<Diagnostic> {
		for &symbol in read {
			// unknown code (a value holding a function) uses any place not proved local
			let unknown = self.holds_function(self.a.symbols.symbol(symbol).ty);
			let module_places = self.symbol_places(symbol);
			for &(place, _, from) in changed {
				// the argument checked is the changed one: only as unknown code
				let overlaps = from != given
					&& (module_places.iter())
						.any(|&module_place| self.may_overlap(place, module_place));
				if !overlaps && (!unknown || self.proved_local(place)) {
					continue;
				}
				let name = self
					.s
					.types
					.syms
					.resolve(self.a.symbols.symbol(symbol).name)
					.to_string();
				let changed = self.place_text(place);
				let message = if !overlaps {
					format!(
						"`{callee}` changes `{changed}` while it may run a function held by `{name}`, which could use `{changed}`: change a copy, then assign it back after the call"
					)
				} else if given.is_some() {
					format!(
						"`{callee}` changes `{changed}`, and the function given to it uses `{name}` too: copy what the function needs first with `let`, or let `{callee}` pass it to the function"
					)
				} else {
					format!(
						"`{callee}` changes `{changed}`, and also reads `{name}`, which it may designate: pass a copy, or let `{callee}` use `{name}` directly"
					)
				};
				return Some(self.diagnostic(
					&crate::diagnostics::codes::advanced::REF013,
					n,
					message,
				));
			}
		}
		None
	}

	/// Whether a value of `ty` may hold a function (a type parameter: by its constraint).
	pub(crate) fn holds_function(&self, ty: TypeId) -> bool {
		let (types, all) = (&self.s.types, TypeFlags::empty());
		let mut code = |part| matches!(types.kind(part), TypeKind::Function(_));
		types.holds(ty, all, &mut |part| match types.kind(part) {
			TypeKind::Param(param) => types.holds(types.param_constraint(param), all, &mut code),
			_ => code(part),
		})
	}

	/// Whether a callee declares a parameter holding a function, a method's
	/// `self` too (a built-in: a callback).
	fn runs_given(&self, kind: Callee, callee: NodeId, receiver: Option<NodeId>) -> bool {
		let builtin = matches!(kind, Callee::Builtin(_));
		if !builtin && receiver.is_some_and(|receiver| self.holds_function(self.type_of(receiver)))
		{
			return true;
		}
		let TypeKind::Function(sig) = self.s.types.kind(self.type_of(callee)) else {
			return false;
		};
		let params = self.s.types.params(self.s.types.sig(sig).params);
		(params.iter()).any(|param| param.callback || !builtin && self.holds_function(param.ty))
	}

	/// Whether a place's root is a temporary, or a function's value or parameter, not a `use`.
	fn proved_local(&self, place: PlaceId) -> bool {
		match self.places.get(place).root {
			PlaceRoot::Symbol(symbol) => match self.a.symbols.symbol(symbol).kind {
				SymbolKind::Use | SymbolKind::MutableUse => false,
				_ => !self.is_module_level(symbol),
			},
			root => matches!(root, PlaceRoot::Temporary(_)),
		}
	}

	/// Whether a symbol is declared outside every function of the file.
	pub(crate) fn is_module_level(&self, symbol: SymbolId) -> bool {
		let mut current = Some(self.a.symbols.symbol(symbol).scope);
		while let Some(scope) = current {
			let data = self.a.symbols.scope(scope);
			if data.kind == ScopeKind::Function {
				return false;
			}
			current = data.parent;
		}
		true
	}

	/// The local a place expression starts from: `hero` in `hero.power`.
	pub(crate) fn root_symbol(&self, n: NodeId) -> Option<SymbolId> {
		let mut n = self.strip_groups(n);
		loop {
			match self.view(n) {
				View::Name(_) => {
					return match self.a.resolution(n) {
						Resolution::Local(symbol) => Some(symbol),
						_ => None,
					};
				}
				View::Access { target, .. } | View::Index { target, .. } => {
					n = self.strip_groups(target);
				}
				_ => return None,
			}
		}
	}

	/// The name of a callee for messages: `push`, `addBonus`.
	fn callee_name(&self, callee: NodeId) -> String {
		match self.callee_access(callee) {
			Some((_, members)) => members
				.last()
				.map(|member| self.tree.text(member.index()).to_string())
				.unwrap_or_default(),
			None => self
				.tree
				.text(self.strip_groups(callee).index())
				.to_string(),
		}
	}

	/// A callee's effect path with its root replaced by the argument's place:
	/// the place, the argument's place, and the argument node.
	pub(super) fn substitute_places(
		&mut self,
		path: PathId,
		arguments: &[Argument],
		receiver: Option<NodeId>,
		call: (NodeId, &str),
	) -> Vec<(PlaceId, PlaceId, NodeId)> {
		let (data, steps) = self.s.types.path_data(path);
		let mut steps = steps.to_vec();
		let receiver_target = arguments.iter().find_map(|argument| match argument {
			Argument::Receiver(callee) => self.callee_access(*callee).map(|(target, _)| target),
			_ => None,
		});
		let argument_node = |index: usize| -> Option<NodeId> {
			match arguments.get(index)? {
				Argument::Given(node) => Some(*node),
				Argument::Receiver(_) => receiver_target,
				_ => None,
			}
		};
		let with = |places: Vec<PlaceId>, node| places.into_iter().map(move |place| (place, node));
		let bases: Vec<(PlaceId, NodeId)> = match data.root {
			PathRoot::Param(index) => match arguments.get(index as usize) {
				// the array the callee receives is its own: its items are the
				// values given, a spread's the items of its collection
				Some(Argument::Variadic(values)) => {
					let Some(value_path) = self.variadic_value_path(path, arguments) else {
						return Vec::new();
					};
					steps = self.s.types.path_data(value_path).1.to_vec();
					let mut bases = Vec::new();
					for &value in values {
						match self.view(value) {
							View::Spread(source) => {
								let items = Step::Index(Identity::Unknown);
								for place in self.evaluated_origins(source).places.clone() {
									bases.push((self.places.child(place, items), value));
								}
							}
							_ => bases
								.extend(with(self.evaluated_origins(value).places.clone(), value)),
						}
					}
					// the array changed whole changes no value that can't change
					if steps.is_empty() {
						bases.retain(|&(base, _)| {
							!(self.place_type(base)).is_some_and(|ty| self.s.types.is_primitive(ty))
						});
					}
					bases
				}
				Some(Argument::Receiver(callee)) => {
					let Some(node) = argument_node(index as usize) else {
						return Vec::new();
					};
					with(self.callee_receiver_places(*callee), node).collect()
				}
				Some(Argument::Given(node)) => {
					with(self.evaluated_origins(*node).places.clone(), *node).collect()
				}
				_ => return Vec::new(),
			},
			PathRoot::SelfParam => {
				let Some(node) = argument_node(0).or(receiver) else {
					return Vec::new();
				};
				// `a.b.method()`: the receiver is `a.b`, not `a`
				let places = match arguments.first() {
					Some(Argument::Receiver(callee)) => self.callee_receiver_places(*callee),
					_ => self.evaluated_origins(node).places.clone(),
				};
				with(places, node).collect()
			}
			PathRoot::ModuleValue(key) => {
				let symbol = match self.module_values.get(&key) {
					Some(&symbol) => symbol,
					// a value of another file this one doesn't name: a proxy of it
					None => match self.module_value_proxy(key) {
						Some(symbol) => symbol,
						None => return Vec::new(),
					},
				};
				with(self.symbol_places(symbol), receiver.unwrap_or(call.0)).collect()
			}
			PathRoot::Requirement(index) => {
				let provider = self.call_providers.get(index as usize).copied().flatten();
				let places = self.mutated_requirement_places(call.0, call.1, provider);
				with(places, call.0).collect()
			}
		};
		bases
			.into_iter()
			.map(|(base, node)| {
				let mut place = base;
				for &step in &steps {
					let step = match step {
						PathStep::Field(name) | PathStep::Private(name) => Step::Field(name),
						PathStep::Length => Step::Length,
						PathStep::Size => Step::Size,
						PathStep::Capacity => Step::Capacity,
						PathStep::All => Step::Index(Identity::Unknown),
						PathStep::IndexConst(value) => match self.s.types.const_value(value) {
							ConstValue::Int(value) => Step::Index(
								i64::try_from(value).map_or(Identity::Unknown, Identity::Exact),
							),
							ConstValue::String(_) | ConstValue::Bool(_) => {
								Step::Index(Identity::Key(value))
							}
							_ => Step::Index(Identity::Unknown),
						},
						PathStep::IndexParam(index) => match argument_node(index as usize) {
							Some(node) => Step::Index(self.identity_of(node)),
							None => Step::Index(Identity::Unknown),
						},
						PathStep::IndexFrom(index) => {
							let start = argument_node(index as usize)
								.map_or(Identity::Unknown, |node| self.identity_of(node));
							Step::Range(start, Identity::Unknown, false)
						}
						PathStep::Last => Step::Index(Identity::LengthOf(place, -1)),
					};
					let step = match step {
						Step::Index(identity) => Step::Index(
							self.normalize_reference_index(identity, self.place_type(place)),
						),
						other => other,
					};
					place = self.places.child(place, step);
				}
				(place, base, node)
			})
			.collect()
	}

	/// Effects through an opaque result can reach any descendant of its
	/// owner. Formal dependent parameters retain their distinct narrow roots.
	fn substitute_effect_places(
		&mut self,
		path: PathId,
		arguments: &[Argument],
		receiver: Option<NodeId>,
		call: (NodeId, &str),
	) -> Vec<(PlaceId, PlaceId, NodeId)> {
		let mut places = self.substitute_places(path, arguments, receiver, call);
		for (_, base, argument) in places.clone() {
			for bound in &self.evaluated_origins(argument).bounds {
				if bound.formal.is_none() {
					places.push((bound.place, base, argument));
				}
			}
		}
		places.sort_unstable();
		places.dedup();
		places
	}

	/// A local function's writes to captures, outside its signature.
	pub(crate) fn captured_changes(&self, callee: Callee) -> impl Iterator<Item = (PlaceId, bool)> {
		let effects = match callee {
			Callee::Function(declaration) => self.closure_effects.get(&declaration),
			_ => None,
		};
		effects
			.into_iter()
			.flatten()
			.map(|entry| (entry.place, entry.invalidates))
	}

	/// The places a call of a function of the program changes by its own
	/// effects (`mutates`, `invalidates`), with whether it invalidates them:
	/// a lambda argument may run after them, so its entry facts drop them
	/// (`functions.rs`). Arguments not checked yet have no place: skipped.
	pub(crate) fn callee_effect_places(
		&mut self,
		n: NodeId,
		callee: NodeId,
		effects: EffectSetId,
		arguments: &[Argument],
	) -> Vec<(PlaceId, bool, NodeId)> {
		let paths = self.s.types.effect_paths(effects);
		if paths.is_empty() {
			return Vec::new();
		}
		let receiver = self.callee_access(callee).map(|(target, _)| target);
		let name = self.callee_name(callee);
		paths
			.into_iter()
			.flat_map(|(path, invalidates)| {
				self.substitute_effect_places(path, arguments, receiver, (n, &name))
					.into_iter()
					.map(move |(place, _, _)| (place, invalidates, n))
			})
			.collect()
	}

	/// `EF012`: a literal (an object, an array, a set or a map, or a spread
	/// of one into a variadic parameter) given to a parameter the callee
	/// mutates, or a literal or a place a conditional, a block or a loop
	/// results in (the call's own value, a receiver too): the mutation would
	/// be lost (defining-functions.md, "Mutating parameters"). A call's fresh
	/// result is not judged. Returns the arguments refused.
	fn temporary_mutated(
		&mut self,
		path: PathId,
		arguments: &[Argument],
		callee: &str,
	) -> Vec<NodeId> {
		let receiver = arguments.iter().find_map(|argument| match argument {
			Argument::Receiver(callee) => self.callee_access(*callee).map(|(target, _)| target),
			_ => None,
		});
		// each item of a variadic parameter as a plain argument
		let items = match self.s.types.path_data(path).0.root {
			PathRoot::Param(index) => match arguments.get(index as usize) {
				Some(Argument::Given(argument)) => vec![*argument],
				Some(Argument::Variadic(items)) => items.clone(),
				Some(Argument::Receiver(_)) => receiver.into_iter().collect(),
				_ => Vec::new(),
			},
			PathRoot::SelfParam => receiver.into_iter().collect(),
			_ => Vec::new(),
		};
		(items.into_iter())
			.filter(|&item| self.lost_temporary(item, callee, Some(item) != receiver))
			.collect()
	}

	/// A projection or a returned reference writes through its owner. Follow
	/// the result's declared path, even if the owner isn't the first argument.
	fn storage_root(&self, mut node: NodeId) -> NodeId {
		loop {
			node = self.strip_groups(node);
			node = match self.view(node) {
				View::Access { target, .. }
				| View::OptionalAccess { target, .. }
				| View::Index { target, .. }
				| View::Try(target) => target,
				View::Call { callee, .. } if self.reference_results.contains_key(&node) => {
					let Some(call) = self.a.calls.get(&node) else {
						break;
					};
					if matches!(call.callee, Callee::Builtin(_)) {
						node = callee;
						continue;
					}
					let Some(path) = self
						.signature_of(self.type_of(callee))
						.and_then(|sig| sig.reference)
					else {
						break;
					};
					let index = match self.s.types.path_data(path).0.root {
						PathRoot::Param(index) => index as usize,
						PathRoot::SelfParam => 0,
						_ => break,
					};
					match call.arguments.get(index) {
						Some(Argument::Given(value)) => *value,
						Some(Argument::Receiver(receiver)) => *receiver,
						_ => break,
					}
				}
				_ => break,
			};
		}
		node
	}

	pub(super) fn conditional_place(&self, node: NodeId) -> bool {
		crate::lower::copies::is_value_form(&self.tree, &self.a, self.storage_root(node))
	}

	/// Whether `item` given to a parameter `callee` mutates is a temporary
	/// (`EF012` reported on each result refused); a literal is judged only
	/// when `literal` (a literal receiver isn't).
	fn lost_temporary(&mut self, item: NodeId, callee: &str, literal: bool) -> bool {
		let mut argument = self.strip_groups(item);
		if let View::Spread(operand) = self.view(argument) {
			argument = self.strip_groups(operand);
		}
		let root = self.storage_root(argument);
		let (temporaries, conditional) = match self.value_argument_results(root) {
			Some(results) => (results, true),
			None if literal => (vec![root], false),
			None => return false,
		};
		let mut lost = false;
		for temporary in temporaries {
			let literal = matches!(
				self.view(temporary),
				View::Object { .. } | View::TypedObject { .. } | View::Array { .. }
			);
			// a place result (a call returning a reference included)
			let places = self.places_of(temporary);
			if !(literal && places.is_empty() || conditional && !places.is_empty()) {
				continue;
			}
			lost = true;
			// one diagnostic per result: the place's copy isn't reported too
			// (`MEM003`, foreign.rs), nor this after it (a receiver's)
			if !self.reported_once.insert((temporary, MEM003.id)) {
				continue;
			}
			let way = if conditional {
				format!(
					"call `{callee}` in each branch, or choose the place with `mutable use` and `reuse`"
				)
			} else {
				"store it in a `mutable` first".to_string()
			};
			let message = format!(
				"`{callee}` mutates this value, but it is a temporary: the mutation would be lost ({way})"
			);
			let diagnostic =
				self.diagnostic(&crate::diagnostics::codes::types::EF012, temporary, message);
			self.report_flow(diagnostic);
		}
		lost
	}

	/// The results of an argument not written as a place (a conditional, a
	/// block, a loop, `do`: a value the call owns, never lent), at any depth;
	/// `None` for any other argument (a `try` of a place is the place).
	pub(crate) fn value_argument_results(&mut self, argument: NodeId) -> Option<Vec<NodeId>> {
		if !crate::lower::copies::is_value_form(&self.tree, &self.a, argument) {
			return None;
		}
		let mut results = Vec::new();
		let argument = self.strip_groups(argument);
		self.for_each_stored_result(argument, false, |_, result| results.push(result));
		Some(results)
	}

	/// `REF021`: a detached `start` copies a place, losing changes (a unique value moves).
	fn lost_by_detached_start(&mut self, call: NodeId, argument: NodeId, callee: &str) -> bool {
		if !self.statement.is_some_and(|statement| {
			matches!(self.view(statement), View::Start(operand) if self.strip_groups(operand) == call)
		}) || self.reference_argument(call).is_some() // `CONC017` alone
			|| matches!(self.view(self.strip_groups(argument)), View::Copy(_))
			|| matches!(
				self.s.types.ownership(self.type_of(argument)),
				Ownership::Unique | Ownership::SharedHandle | Ownership::Unresolved
			) {
			return false;
		}
		let text = self.tree.text(argument.index());
		let message = format!(
			"`{callee}` changes `{text}`, but a detached task takes a copy of it: the change would be lost. Keep the task and await it, or give the task its own value (`copy {text}`)"
		);
		self.report_flow(self.diagnostic(&REF021, argument, message));
		true
	}

	/// `EFF007`: a mutated argument must be a writable place. Returns whether
	/// it is. `method`: the callee whose receiver `node` is; a receiver of
	/// `?.` may designate nothing (the call doesn't run then).
	fn check_mutable_argument(
		&mut self,
		base: PlaceId,
		node: NodeId,
		callee: &str,
		method: Option<NodeId>,
	) -> bool {
		if !method.is_some_and(|callee| self.is_optional_chain(callee))
			&& self.report_absent_designation(node)
		{
			return false;
		}
		// a set element or a map key is read-only (`CL031`, collections.rs)
		if let Some(symbol) = self.root_symbol(node)
			&& (self.readonly_elements.contains(&symbol)
				|| self.readonly_place(base)
				|| self.evaluated_origins(node).readonly)
		{
			let name = self
				.s
				.types
				.syms
				.resolve(self.a.symbols.symbol(symbol).name)
				.to_string();
			let message = format!(
				"`{callee}` changes `{}`, but `{name}` is a key or an element of a set: it can't be modified; delete it and add the new value",
				self.place_text(base)
			);
			let diagnostic =
				self.diagnostic(&crate::diagnostics::codes::values::E_DECL_3, node, message);
			self.report_flow(diagnostic);
			return false;
		}
		let Writable::No(symbol) = self.place_writable(base) else {
			return true;
		};
		let name = self
			.s
			.types
			.syms
			.resolve(self.a.symbols.symbol(symbol).name)
			.to_string();
		let kind = self.a.symbols.symbol(symbol).kind;
		let how = match kind {
			SymbolKind::Let => "declared with `let`: declare it with `mutable`",
			SymbolKind::LoopVariable { .. } => "a copy made by the loop",
			_ => "immutable",
		};
		let message = if method.is_some() {
			format!(
				"`{callee}` changes `{}`, but `{name}` is {how}",
				self.place_text(base)
			)
		} else {
			format!("`{callee}` mutates its argument, but `{name}` is {how}")
		};
		let diagnostic = self.diagnostic(&EFF007, node, message);
		self.report_flow(diagnostic);
		false
	}

	/// One effect of a built-in method on its receiver's place.
	fn builtin_effect(
		&mut self,
		effect: BuiltinEffect,
		base: PlaceId,
		arguments: &[Argument],
		n: NodeId,
	) {
		let argument = |index: u8| -> Option<NodeId> {
			arguments
				.iter()
				.filter_map(|argument| match argument {
					Argument::Given(node) => Some(*node),
					_ => None,
				})
				.nth(index as usize)
		};
		match effect {
			BuiltinEffect::MutatesSelf => self.record_effect(base, false, n, true),
			BuiltinEffect::MutatesSize => {
				let size = self.places.child(base, Step::Size);
				self.record_effect(size, false, n, true);
			}
			BuiltinEffect::MutatesLength => {
				let length = self.places.child(base, Step::Length);
				self.record_effect(length, false, n, true);
			}
			BuiltinEffect::MutatesCapacity => {
				let capacity = self.places.child(base, Step::Capacity);
				self.record_effect(capacity, false, n, true);
			}
			BuiltinEffect::InvalidatesLast => {
				let last = self
					.places
					.child(base, Step::Index(Identity::LengthOf(base, -1)));
				self.record_effect(last, true, n, true);
				let length = self.places.child(base, Step::Length);
				self.record_effect(length, false, n, true);
			}
			BuiltinEffect::InvalidatesFrom(index) => {
				let start =
					argument(index).map_or(Identity::Unknown, |node| self.identity_of(node));
				let from = self
					.places
					.child(base, Step::Range(start, Identity::Unknown, false));
				self.record_effect(from, true, n, true);
				let length = self.places.child(base, Step::Length);
				self.record_effect(length, false, n, true);
			}
			BuiltinEffect::InvalidatesKey(index) | BuiltinEffect::MutatesKey(index) => {
				let key = argument(index).map_or(Identity::Unknown, |node| self.identity_of(node));
				let element = self.places.child(base, Step::Index(key));
				let invalidates = matches!(effect, BuiltinEffect::InvalidatesKey(_));
				self.record_effect(element, invalidates, n, true);
				let size = self.places.child(base, Step::Size);
				self.record_effect(size, false, n, true);
			}
			BuiltinEffect::InvalidatesArgument(index) => {
				// `pool.delete(element)`: the references that may designate
				// the element (its place, from the reference given)
				let mut elements = argument(index)
					.map(|node| self.places_of(node))
					.unwrap_or_default();
				if elements.is_empty() {
					elements.push(self.places.child(base, Step::Index(Identity::Unknown)));
				}
				for element in elements {
					self.record_effect(element, true, n, true);
				}
				let size = self.places.child(base, Step::Size);
				self.record_effect(size, false, n, true);
			}
		}
	}

	// ── aliases ───────────────────────────────────────────────────────────

	/// Whether the place an alias designates may be written.
	pub(crate) fn alias_writable(&self, symbol: SymbolId) -> bool {
		// a set element or a map key is read-only (`CL031`, collections.rs)
		if self.readonly_elements.contains(&symbol) {
			return false;
		}
		if self.s.types.is_recovering(self.a.symbols.symbol(symbol).ty) {
			return true;
		}
		if let Some(state) = self.body.flow.ref_state(symbol) {
			let state = self.facts.refs.get(state);
			let places = &state.places;
			return !state.readonly
				&& !places.is_empty()
				&& places
					.iter()
					.all(|&place| self.place_writable(place) == Writable::Yes);
		}
		match self.aliases.get(&symbol) {
			Some(&place) => self.place_writable(place) == Writable::Yes,
			None => false,
		}
	}

	/// `REF015` / `REF014`: a write through an alias of an immutable place.
	/// Type part. Returns whether it reported.
	pub(crate) fn report_read_only_alias(
		&mut self,
		target: NodeId,
		symbol: SymbolId,
		below: bool,
	) -> bool {
		if !self.writes_through(symbol) {
			return false;
		}
		let entry = self.a.symbols.symbol(symbol);
		let name = self.s.types.syms.resolve(entry.name).to_string();
		let loop_variable = matches!(entry.kind, SymbolKind::LoopVariable { .. });
		let designated = self
			.body
			.flow
			.ref_state(symbol)
			.and_then(|state| {
				self.facts
					.refs
					.get(state)
					.places
					.iter()
					.copied()
					.find(|&place| self.place_writable(place) != Writable::Yes)
			})
			.or_else(|| self.aliases.get(&symbol).copied());
		let (code, message) = match designated {
			Some(place) => {
				let text = self.place_text(place);
				let root = self
					.place_symbol(place)
					.map(|root| {
						self.s
							.types
							.syms
							.resolve(self.a.symbols.symbol(root).name)
							.to_string()
					})
					.unwrap_or_else(|| text.clone());
				if loop_variable {
					// values brief T-LOOP-43: a write of an immutable binding
					let code = if below {
						&crate::diagnostics::codes::values::E_DECL_4
					} else {
						&crate::diagnostics::codes::values::E_DECL_3
					};
					(
						code,
						format!(
							"`{name}` is an element of `{root}`, which is immutable: declare `{root}` with `mutable` to change its elements"
						),
					)
				} else {
					(
						&REF015,
						format!(
							"`{name}` designates `{text}`, and `{root}` is immutable: the alias is read-only"
						),
					)
				}
			}
			None => (
				&REF014,
				format!("`{name}` is an element of a temporary collection: it can't be written"),
			),
		};
		let diagnostic = self.diagnostic(code, target, message);
		self.report(diagnostic);
		true
	}

	// ── closures ──────────────────────────────────────────────────────────

	/// Records what a closure captures (`FnInfo::captures`), passes on to the
	/// enclosing function what it captures in turn, and keeps the captured
	/// locals it writes (`REF021` if it escapes).
	pub(crate) fn finish_captures(
		&mut self,
		cx: &FnCx,
		lambda: NodeId,
		declaration: Option<NodeId>,
	) {
		for key in [Some(lambda), declaration].into_iter().flatten() {
			if let Some(info) = self.a.functions.get_mut(&key) {
				info.captures = cx.captures.clone();
			}
			if !cx.called_captures.is_empty() {
				self.called_captures.insert(key, cx.called_captures.clone());
			}
			if !cx.cancels.is_empty() {
				self.closure_cancels.insert(key, cx.cancels.clone());
			}
		}
		self.note_lambda_captures(lambda, &cx.captures);
		self.capture_in_enclosing_function(lambda, &cx.captures);
		if !cx.captured_writes.is_empty() {
			self.closure_writes
				.insert(lambda, cx.captured_writes.clone());
		}
	}

	/// A write at `n` of `target` (assigned, or mutated by a call) through a
	/// captured reference, or a reference made from one: `REF021` names the
	/// captured one (`record` notes the write with the root of its place,
	/// the collection, after this).
	fn note_reference_write(&mut self, target: NodeId, n: NodeId) {
		if let Some(captured) = self
			.root_symbol(target)
			.and_then(|root| self.captured_origin(root))
			&& let Some(cx) = self.body.functions.last_mut()
		{
			cx.captured_writes.push((captured, n));
		}
	}

	/// The captured reference whose copy `symbol` may designate in the
	/// function being walked: itself, or the one it was made from (what
	/// outlives its creation holds a copy, never a reference: decided by
	/// Fable, 2026-12-02).
	pub(crate) fn captured_origin(&self, symbol: SymbolId) -> Option<SymbolId> {
		if self.writes_through(symbol) && self.is_captured(symbol) {
			return Some(symbol);
		}
		self.body.flow.copied_reference(symbol)
	}

	/// What a nested function captures that is a local of the code around
	/// the enclosing function: a capture of the enclosing function too.
	pub(crate) fn capture_in_enclosing_function(&mut self, lambda: NodeId, captures: &[SymbolId]) {
		for &symbol in captures {
			if !self.is_captured(symbol) {
				continue;
			}
			if let Some(parent) = self.body.functions.last_mut()
				&& !parent.captures.contains(&symbol)
			{
				parent.captures.push(symbol);
			}
			// A callback is walked in its own body. Once the enclosing body
			// is restored, keep the path through any function outside it too.
			if let Some(through) = self.reached_through(lambda, symbol) {
				self.note_called_capture(symbol, through);
			}
		}
	}

	/// A closure that escapes (stored, returned): it copies what it
	/// captures, so it can't write any of it (`REF021`). `value` is a lambda,
	/// or the name of a local function; `at` where it escapes.
	pub(crate) fn escape(&mut self, value: NodeId, at: NodeId) {
		let origins = self.evaluated_origin_id(value);
		// data read from a parameter keeps nothing (callbacks.rs)
		if self.carries_closure(self.type_of(value)) {
			Self::keep_parameters_of(&mut self.kept_parameters, self.facts.origins.get(origins));
		}
		self.escape_closures(origins, at);
	}

	fn local_closures(&self, origins: u32) -> smallvec::SmallVec<[NodeId; 2]> {
		self.facts
			.origins
			.get(origins)
			.closures
			.iter()
			.filter_map(|closure| closure.callable.local())
			.collect()
	}

	/// The closures among `origins` escape; the parameters among them stay
	/// with the function: a value stored in its own locals.
	pub(crate) fn escape_closures(&mut self, origins: u32, at: NodeId) {
		for lambda in self.local_closures(origins) {
			self.escape_closure(lambda, at);
		}
	}

	/// Stored closures snapshot their captures. Check borrowed lifetimes at
	/// the eventual escape, after replacements of local fields or items.
	pub(crate) fn store_closures(&mut self, value: NodeId, at: NodeId) {
		for lambda in self.local_closures(self.evaluated_origin_id(value)) {
			self.snapshot_closure(lambda, at);
		}
	}

	/// A closure (a lambda node, or a `watch` node or `derived` declaration,
	/// which copy their captures too) that escapes: `REF021` on its writes
	/// of what it captures.
	pub(crate) fn escape_closure(&mut self, lambda: NodeId, at: NodeId) {
		self.check_escaping_references(lambda, at);
		self.snapshot_closure(lambda, at);
	}

	pub(crate) fn snapshot_closure(&mut self, lambda: NodeId, at: NodeId) {
		self.a.escapes.insert(lambda);
		self.check_escaping_module_references(lambda);
		let captured: Vec<SymbolId> = self
			.a
			.functions
			.get(&lambda)
			.map(|info| info.captures.clone())
			.unwrap_or_default();
		let closure = matches!(self.view(lambda), View::Lambda { .. });
		if closure {
			self.note_escaped_lambda_captures(&captured);
		} else {
			self.note_read_later(&captured, None);
		}
		for symbol in captured {
			// the closure holds its own copy (copied_params.rs), never of a
			// unique value, which a closure called again would give twice
			// (decisions.md, "Parameters/captures"; decided by Fable,
			// 2026-12-02): it doesn't move in
			let ty = self.a.symbols.symbol(symbol).ty;
			self.note_generic_copy(lambda, ty);
			self.iterator_leaves_frame(lambda, ty, "captured by a closure that escapes");
			if closure && self.s.types.is_unique(ty) {
				if self.reported_once.insert((lambda, "MEM003")) {
					let name = self
						.s
						.types
						.syms
						.resolve(self.a.symbols.symbol(symbol).name);
					let message = format!(
						"this escaping closure captures `{name}`, a unique value (a task, a resource, or a value owning one): a closure that escapes can't own it, even at its last use. Pass the value to it as an argument, or keep the closure nonescaping"
					);
					let diagnostic =
						self.diagnostic(&crate::diagnostics::codes::advanced::MEM003, at, message);
					self.report(diagnostic);
				}
				continue;
			}
			// what a `watch`, `derived` or started block captures moves in
			if !self.is_moved_handle(ty) {
				continue;
			}
			if self.body.flow.reachable
				&& !self
					.body
					.flow
					.consumed
					.iter()
					.any(|&(other, _)| other == symbol)
			{
				self.body.flow.consumed.push((symbol, at));
			}
		}
		// requirements are not captured (requirements.rs)
		self.check_stored_lambda(lambda);
		let Some(writes) = self.closure_writes.get(&lambda).cloned() else {
			return;
		};
		let line = {
			let start = self.span(at).start as usize;
			self.tree.source[..start.min(self.tree.source.len())]
				.matches('\n')
				.count()
				+ 1
		};
		// a `watch` block refers to the reactive values it reads, it copies
		// the others (advanced/reactivity.md)
		let watch = matches!(self.view(lambda), View::Watch(_));
		for (symbol, write) in writes {
			if watch && self.a.symbols.symbol(symbol).kind == SymbolKind::Reactive
				|| !self.reported_once.insert((write, "REF021"))
			{
				continue;
			}
			let name = self
				.s
				.types
				.syms
				.resolve(self.a.symbols.symbol(symbol).name)
				.to_string();
			let why = match &self.kept_by {
				Some(why) => format!("line {line}: {why}"),
				None => format!("line {line}"),
			};
			let message = format!(
				"`{name}` is captured by copy, since the closure escapes ({why}): the write would be lost. Return the new value, or keep the state in a field"
			);
			let diagnostic =
				self.diagnostic(&crate::diagnostics::codes::advanced::REF021, write, message);
			self.report(diagnostic);
		}
	}

	// ── lengths ───────────────────────────────────────────────────────────

	/// The length fact of a local collection's place, when known.
	fn place_length(&mut self, place: PlaceId) -> Option<crate::types::Interval> {
		if self.places.parent(place).is_some() {
			return None;
		}
		let symbol = self.place_symbol(place)?;
		self.length_of(symbol)
	}

	/// The length of an array after one of its methods changed it: one more
	/// after `push`/`insert`, one less after `pop` (at least 0), `delete` and
	/// `take` (which fail on an empty array), 0 after `clear`.
	fn track_length(&mut self, place: PlaceId, path: &str, before: crate::types::Interval) {
		let one = I256::ONE;
		let capacity = self.place_symbol(place).and_then(|symbol| {
			self.s
				.types
				.inline_array(self.a.symbols.symbol(symbol).ty)
				.map(|(_, capacity)| I256::from(capacity))
		});
		if path == "Array#push" && capacity.is_some_and(|capacity| before.lo >= capacity) {
			return;
		}
		let after = match path {
			"Array#push" | "Array#insert" | "OrderedColumnar#add" => {
				let hi = capacity.map_or(before.hi, |capacity| {
					before.hi.min((capacity - one).max(I256::ZERO))
				});
				crate::types::Interval::new(before.lo + one, hi.saturating_add(one))
			}
			"Array#pop" | "OrderedColumnar#pop" => crate::types::Interval::new(
				(before.lo - one).max(I256::ZERO),
				(before.hi - one).max(I256::ZERO),
			),
			"Array#delete" | "Array#take" | "OrderedColumnar#delete" | "OrderedColumnar#take"
				if before.hi >= one =>
			{
				crate::types::Interval::new((before.lo - one).max(I256::ZERO), before.hi - one)
			}
			"Array#clear" | "OrderedColumnar#clear" => crate::types::Interval::exact(I256::ZERO),
			_ => return,
		};
		let mut fact = self
			.body
			.flow
			.fact(place)
			.map_or(crate::flow::Fact::TOP, |fact| self.facts.fact_value(fact));
		fact.length = self.facts.interval(after);
		let id = self.facts.fact(fact);
		self.body.flow.set_fact(place, id);
	}

	/// `ty`, the type of `path` in the callee, with the call's type arguments
	/// that the argument's type (`given`, narrowed) gives the parameter of
	/// its root (reference-checking.md: the owning edges of a generic callee).
	fn type_arguments_given(
		&mut self,
		ty: TypeId,
		path: PathId,
		params: &[TypeId],
		given: TypeId,
	) -> TypeId {
		let declared = match self.s.types.path_data(path).0.root {
			PathRoot::Param(index) => params.get(index as usize),
			PathRoot::SelfParam => params.first(),
			_ => None,
		};
		let Some(&declared) = declared else {
			return ty;
		};
		let mut bindings = crate::types::Bindings::new(&self.free_params(declared));
		let mut candidates = crate::types::Candidates::default();
		(self.s.types).unify(declared, given, &bindings, &mut candidates);
		self.resolve_candidates(&mut bindings, &candidates, &mut Vec::new());
		self.s.types.substitute(ty, &bindings)
	}

	/// The declared type a callee's effect path designates: its parameter's
	/// type, then the fields and elements of its steps (`None`: not known,
	/// the caller's types are used).
	fn path_type(&self, path: PathId, params: &[TypeId]) -> Option<TypeId> {
		let (data, steps) = self.s.types.path_data(path);
		let mut ty = match data.root {
			PathRoot::Param(index) => *params.get(index as usize)?,
			PathRoot::SelfParam => *params.first()?,
			_ => return None,
		};
		for step in steps {
			ty = match *step {
				PathStep::Field(name) | PathStep::Private(name) => self
					.s
					.types
					.fields_of(ty)
					.iter()
					.find(|field| field.name == name)
					.map(|field| field.ty)?,
				PathStep::Length | PathStep::Size | PathStep::Capacity => TypeId::INTEGER,
				PathStep::All
				| PathStep::IndexConst(_)
				| PathStep::IndexParam(_)
				| PathStep::IndexFrom(_)
				| PathStep::Last => match self.s.types.kind(ty) {
					TypeKind::Collection(_, item, _) => item,
					TypeKind::String => TypeId::STRING,
					TypeKind::Bytes => TypeId::BYTE,
					_ => return None,
				},
			};
		}
		(!self.s.types.is_recovering(ty)).then_some(ty)
	}
}
