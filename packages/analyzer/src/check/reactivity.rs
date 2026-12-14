//! Reactivity (advanced brief §11, `advanced/reactivity.md`): `state`
//! values and fields, `derived` values, `watch` blocks and their
//! subscriptions.
//!
//! In the walk:
//!
//! - the facts of a reactive place end where the `watch` blocks may run:
//!   at an `await` (`tasks.rs`), and at a block's declaration, by the
//!   block's own effects; a `derived` value is read-only
//!   (`REA010`) and hoisted, so that a cycle is reported as such;
//! - the value of a `derived` declaration and the body of a `watch` block
//!   are walked as closures ([`ReactiveBody`]): they copy the locals they
//!   capture (`REF021` on a write), start without the facts of what they
//!   refer to (they run again later), and can't throw (`REA002`, `REA004`);
//! - `watch { … }` used as a value is a `Subscription`, move-only:
//!   `stop()` consumes it (`MEM002` on a later use).
//!
//! After the walk, [`Walker::finish_reactivity`] computes the static "may
//! read" and "may write" sets of every function, `derived` value and
//! `watch` block, over every branch and every function they may call
//! (paths from a root, fine-grained like the runtime's sources), and from
//! them: the cycles between derived values (`REA001`), their purity
//! (`REA002`, `REQ005`), a `watch` that writes what it reads (`REA003`),
//! and the tables of the backends (`Analysis::reactive_reads`,
//! `reactive_writes`, `reactive_args`).

use std::sync::Arc;

use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;

use crate::analysis::{Argument, Callee, ReactivePlace, ReactiveRoot, ReactiveStep, WatchInfo};
use crate::builtins;
use crate::builtins::array::EffectStep;
use crate::check::effects::{Assigns, EffectEntry};
use crate::check::{BodyCx, FnCx, Walker};
use crate::diagnostics::codes::advanced::REF012;
use crate::diagnostics::codes::advanced::{MEM002, REA001, REA002, REA003, REA004, REA010, REQ005};
use crate::flow::{PlaceRoot, Step as FlowStep};
use crate::ids::{ModuleId, NodeId, PlaceId, ScopeId, Sym, SymbolId, TypeId};
use crate::lower::copies;
use crate::symbols::{Resolution, ScopeKind, SymbolKind};
use crate::syntax::{self, BindingKind, View};
use crate::types::{CollKind, FieldFlags, PathRoot, TypeFlags, TypeKind};

// The kinds of a place ([`Walker::place_kinds`]), below: a `state` or
// `derived` value or field, a module-level value, a parameter (maybe bound
// to a reactive place), a `derived` value, a value of a unique type.
pub(crate) const REACTIVE: u8 = 1;
const SHARED: u8 = 2;
const PARAMETER: u8 = 4;
const DERIVED: u8 = 8;
const UNIQUE: u8 = 16;
/// The kinds whose facts end at a flush point: the `watch` blocks may change them.
pub(crate) const FLUSHED: u8 = REACTIVE | SHARED;

/// What a closure-like reactive body is.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ReactiveBody {
	/// The value of a `derived` declaration.
	Derived,
	/// The body of a `watch` block.
	Watch,
}

impl Walker<'_> {
	// ── the walk ──────────────────────────────────────────────────────────

	/// The value of the `derived` declaration `n`: computed when it is read,
	/// in a context of its own (a closure that copies the locals it uses).
	pub(super) fn check_derived_value(
		&mut self,
		n: NodeId,
		value: NodeId,
		declared: Option<TypeId>,
	) -> TypeId {
		let parent = self.body.scope;
		let scope = self
			.a
			.symbols
			.scope_for(n, Some(parent), ScopeKind::Function);
		self.derived_declared = true;
		self.reactive_closure(n, scope, ReactiveBody::Derived, |w| {
			let ty = w.check(value, declared);
			if declared.is_none() {
				w.sink_unannotated(value, ty);
			}
			ty
		})
	}

	/// `watch { … }`: a statement, or a `Subscription` when its value is used.
	pub(super) fn check_watch(&mut self, n: NodeId, body: NodeId) -> TypeId {
		let statement = self.is_statement(n);
		let parent = self.body.scope;
		let scope = self
			.a
			.symbols
			.scope_for(body, Some(parent), ScopeKind::Function);
		let mut cleanup = None;
		self.reactive_closure(n, scope, ReactiveBody::Watch, |w| {
			let (ty, last) = w.check_block_value(body, None);
			// a last expression that is a lambda is the cleanup: stored, it escapes
			if let Some(last) = last
				&& matches!(w.view(w.strip_groups(last)), View::Lambda { .. })
			{
				cleanup = Some(w.strip_groups(last));
				w.escape(last, last);
			}
			ty
		});
		self.memo(n, |w| {
			w.a.watches.insert(
				n,
				WatchInfo {
					body,
					cleanup,
					subscription: !statement,
				},
			);
			if statement {
				TypeId::VOID
			} else {
				builtins::reactivity::subscription(&mut w.s.types)
			}
		})
	}

	/// Walks `f` as the body of a closure `node` whose locals are in `scope`:
	/// its captures are copied (`REF021` on a write), errors can't escape it.
	fn reactive_closure(
		&mut self,
		node: NodeId,
		scope: ScopeId,
		kind: ReactiveBody,
		f: impl FnOnce(&mut Self) -> TypeId,
	) -> TypeId {
		let inner = BodyCx {
			scope,
			flow: self.body.flow.fork(),
			functions: Vec::new(),
			loops: Vec::new(),
			flow_buffers: std::mem::take(&mut self.body.flow_buffers),
			requirements: std::mem::take(&mut self.body.requirements),
			handlers: Vec::new(),
			inside_loop: self.body.inside_loop || !self.body.loops.is_empty(),
			provides: self.body.provides.clone(),
			value_changes: Vec::new(),
			unevaluated: false,
			optional_arguments: self.body.optional_arguments,
		};
		let saved = std::mem::replace(&mut self.body, inner);
		// Its own loops are checked here, the caller's when the effects run.
		self.body.flow.iterating.clear();
		self.body.functions.push(FnCx {
			reactive: Some(kind),
			unsupported_at_start: self.unsupported_seen,
			..FnCx::new(node, None, TypeId::UNSET, scope)
		});
		// it runs again after later writes: only what it copies keeps its facts
		self.forget_reactive_facts(FLUSHED | UNIQUE);
		let ty = f(self);
		let cx = self.body.functions.pop();
		let inner = std::mem::replace(&mut self.body, saved);
		self.body.flow_buffers = inner.flow_buffers;
		self.body.requirements = inner.requirements;
		if let Some(cx) = &cx {
			// what a flush point may change (`finish_flushed_references`)
			if kind == ReactiveBody::Watch {
				self.watch_effects.extend_from_slice(&cx.effects);
				// a declared block runs at once, and nothing else: as a call
				for &entry in &cx.effects {
					self.record(EffectEntry {
						node,
						call: true,
						..entry
					});
				}
			}
			self.finish_captures(cx, node, None);
			// it runs before the next `await` and again later: what it reads
			// is never moved (moves.rs), the tasks it cancels may be cancelled
			self.note_read_later(&cx.captures, Some(node));
			self.apply_closure_cancels(node);
		}
		// it outlives the statement that creates it: it copies what it captures
		self.escape_closure(node, node);
		ty
	}

	/// Errors leaving a `watch` block or a `derived` value (`try`, `throw`
	/// at `n`): `REA004` / `REA002`. Whether it was one of them.
	pub(crate) fn reactive_propagate(&mut self, n: NodeId, errors: TypeId) -> bool {
		let Some(kind) = self.body.functions.last().and_then(|cx| cx.reactive) else {
			return false;
		};
		let errors = self.display(errors);
		let diagnostic = match kind {
			ReactiveBody::Watch => self.diagnostic(
				&REA004,
				n,
				format!(
					"an error can't escape a `watch` block, and this can fail with `{errors}`: handle it with `catch`"
				),
			),
			ReactiveBody::Derived => self.diagnostic(
				&REA002,
				n,
				format!(
					"a derived value must be pure, and this can fail with `{errors}`: handle it with `catch`"
				),
			),
		};
		self.report_flow(diagnostic);
		true
	}

	/// A write of `place` (`record`) of a reactive place or through a
	/// parameter changes the `derived` values.
	pub(crate) fn note_reactive_write(&mut self, place: PlaceId) {
		if self.derived_declared && self.place_kinds(place) & (REACTIVE | PARAMETER) != 0 {
			self.forget_reactive_facts(DERIVED);
		}
	}

	/// Drops the facts of the places of one of `kinds` ([`FLUSHED`] at a
	/// flush point, with [`UNIQUE`] at the start of an observer body).
	pub(crate) fn forget_reactive_facts(&mut self, kinds: u8) {
		let facts = self.body.flow.facts.iter();
		let places: Vec<PlaceId> = facts.map(|(place, _)| place).collect();
		for place in places {
			if self.place_kinds(place) & kinds != 0 {
				self.drop_place_facts(place);
			}
		}
	}

	/// The kinds of `place`, and the changes (not `DERIVED`, `UNIQUE`) of what
	/// it may designate, each place classified once (`reactive_places`).
	pub(crate) fn place_kinds(&mut self, place: PlaceId) -> u8 {
		let mut places: SmallVec<[PlaceId; 2]> = SmallVec::from_slice(&[place]);
		let (mut next, mut kinds) = (0, 0);
		while let Some(&place) = places.get(next) {
			next += 1;
			let (index, symbol) = (place.index(), self.place_symbol(place));
			self.reactive_places
				.resize(self.reactive_places.len().max(index + 1), 0);
			if self.reactive_places[index] == 0 {
				let data = symbol.map(|symbol| self.a.symbols.symbol(symbol));
				let kind = match data.map(|data| data.kind) {
					Some(SymbolKind::Reactive) => REACTIVE,
					Some(SymbolKind::Derived) => REACTIVE | DERIVED,
					Some(SymbolKind::Parameter { .. } | SymbolKind::SelfParameter) => PARAMETER,
					_ => 0,
				};
				let unique =
					UNIQUE * u8::from(data.is_some_and(|data| self.s.types.is_unique(data.ty)));
				let field = REACTIVE * u8::from(self.below_state_field(place));
				let shared = SHARED * u8::from(self.is_shared_place(place));
				self.reactive_places[index] = (kind | unique | field | shared) + 1;
			}
			kinds |= (self.reactive_places[index] - 1) & !((DERIVED | UNIQUE) * u8::from(next > 1));
			if let Some(state) = symbol.and_then(|symbol| self.body.flow.ref_state(symbol)) {
				for &target in &self.facts.refs.get(state).places {
					if !places.contains(&target) {
						places.push(target);
					}
				}
			}
		}
		kinds
	}

	/// Whether `place` is below a field declared `state`.
	fn below_state_field(&self, place: PlaceId) -> bool {
		std::iter::successors(Some(place), |&place| self.places.parent(place)).any(|place| {
			let (Some(parent), Some(FlowStep::Field(name))) =
				(self.places.parent(place), self.places.get(place).step)
			else {
				return false;
			};
			(self.place_type(parent)).is_some_and(|ty| {
				(self.s.types.fields_of(ty).iter())
					.any(|field| field.name == name && field.flags.contains(FieldFlags::REACTIVE))
			})
		})
	}

	/// `REA010` when `symbol` is a `derived` value being written. Type part.
	pub(super) fn report_derived_write(&mut self, target: NodeId, symbol: SymbolId) -> bool {
		if self.a.symbols.symbol(symbol).kind != SymbolKind::Derived {
			return false;
		}
		let name = self
			.s
			.types
			.syms
			.resolve(self.a.symbols.symbol(symbol).name)
			.to_string();
		let diagnostic = self.diagnostic(
			&REA010,
			target,
			format!(
				"`{name}` is a derived value: it is computed from the reactive values it reads, change them instead"
			),
		);
		self.report(diagnostic);
		true
	}

	// ── subscriptions ─────────────────────────────────────────────────────

	/// `subscription.stop()` consumes the local (flow part of a call).
	pub(crate) fn note_stop_call(&mut self, n: NodeId, callee: NodeId) {
		if !self.body.flow.reachable {
			return;
		}
		let View::Access { target, members } = self.view(callee) else {
			return;
		};
		let Some(member) = members.last() else {
			return;
		};
		let Resolution::Builtin(builtin) = self.a.resolution(member) else {
			return;
		};
		// `subscription.stop()`, `worker.stop()` (concurrency.rs)
		if !matches!(
			builtins::get(builtin).path,
			"Subscription#stop"
				| "Worker#stop"
				| "TcpListener#close"
				| "TcpStream#close"
				| "WorkerPool#shutdown"
		) {
			return;
		}
		let target = self.strip_groups(target);
		if let Resolution::Local(symbol) = self.a.resolution(target)
			&& !self
				.body
				.flow
				.consumed
				.iter()
				.any(|&(other, _)| other == symbol)
		{
			self.body.flow.consumed.push((symbol, n));
		}
	}

	/// A declaration or an assignment gives its symbol a new value: it is not consumed.
	pub(crate) fn reset_consumed(&mut self, symbol: SymbolId) {
		self.body
			.flow
			.consumed
			.retain(|(other, _)| *other != symbol);
	}

	/// `MEM002`: the read of a consumed local (flow part of a name).
	pub(crate) fn check_consumed(&mut self, n: NodeId) {
		if !self.body.flow.reachable {
			return;
		}
		let Resolution::Local(symbol) = self.a.resolution(n) else {
			return;
		};
		// a local a field was moved out of, used as a whole (foreign.rs)
		if !self.access_roots.contains(&n)
			&& let Some(at) = self.moved_field_of(symbol)
		{
			let name = self.tree.text(n.index()).to_string();
			let line = self.line_of(at);
			let message = format!(
				"`{}` was moved out on line {line}: assign it again before using `{name}` as a whole",
				self.tree.text(at.index())
			);
			let diagnostic = self.diagnostic(&MEM002, n, message);
			self.report_flow(diagnostic);
			return;
		}
		if self.body.flow.consumed.is_empty() {
			return;
		}
		let Some(&(_, at)) = self
			.body
			.flow
			.consumed
			.iter()
			.find(|&&(other, _)| other == symbol)
		else {
			return;
		};
		let name = self.tree.text(n.index()).to_string();
		let line = self.line_of(at);
		let worker = matches!(
			self.s.types.kind(self.a.symbols.symbol(symbol).ty),
			crate::types::TypeKind::Sync(crate::types::SyncKind::Worker, _)
		);
		let task = matches!(
			self.s.types.kind(self.a.symbols.symbol(symbol).ty),
			crate::types::TypeKind::Task(..)
		);
		let message = if task && matches!(self.view(at), View::Await(_)) {
			format!(
				"`{name}` was awaited on line {line}, which consumed it: a task gives its result once"
			)
		} else if task {
			format!(
				"`{name}` was moved on line {line}: a task can't be copied, and the moved task can't be used afterwards"
			)
		} else if self.is_iterator_local(symbol) {
			format!(
				"`{name}` was consumed on line {line}: an iterator is read once; call `values()` again, or collect it with `toArray()` first"
			)
		} else if matches!(self.view(at), View::Call { .. }) {
			format!(
				"`{name}` was stopped on line {line}, which consumed it: it can't be used afterwards"
			)
		} else if worker {
			format!(
				"`{name}` was moved on line {line}: a worker's handle can't be copied, and the moved handle can't be used afterwards"
			)
		} else if self.s.types.is_resource(self.a.symbols.symbol(symbol).ty) {
			format!(
				"`{name}` was moved on line {line}: its type has `destroy`, so it can't be copied, and the moved value can't be used afterwards"
			)
		} else {
			format!(
				"`{name}` was moved on line {line}: it holds a task, a worker's handle or a resource, so it can't be copied, and the moved value can't be used afterwards"
			)
		};
		let diagnostic = self.diagnostic(&MEM002, n, message);
		self.report_flow(diagnostic);
	}

	// ── after the walk ────────────────────────────────────────────────────

	/// The static sets and the backend tables (see the module documentation).
	pub(crate) fn finish_reactivity(&mut self) {
		let tree = Arc::clone(&self.tree);
		let root = NodeId::new(tree.root);
		// a program without reactivity needs nothing (found by the scans of
		// its files, scan.rs); a file of a program with reactivity that
		// declares none still instruments what it writes and reads of the
		// sources of objects (relation sides, `state` fields) and of its
		// parameters, which other files may give it
		let declares = self.s.source_file(self.file).scan.has_reactivity;
		if !declares && !self.s.program_has_reactivity() {
			return;
		}
		let mut pass = Pass {
			summaries: FxHashMap::default(),
			in_progress: FxHashSet::default(),
			derived: Vec::new(),
			watches: Vec::new(),
			edges: Vec::new(),
			loops: FxHashMap::default(),
		};

		// every function (their bodies are instrumented once)
		let mut functions: Vec<NodeId> = self
			.a
			.functions
			.iter()
			.filter(|(key, info)| info.declaration == Some(**key))
			.map(|(key, _)| *key)
			.collect();
		functions.sort();
		for function in functions {
			pass.summary(self, function);
		}
		// the code outside of the functions: the top level and the tests
		let View::Module { statements } = syntax::view(&tree, root) else {
			return self.finish_receivers();
		};
		let cx = VisitCx {
			function: None,
			tracked: false,
		};
		for statement in statements.iter() {
			if !matches!(self.view(statement), View::ExportFunction { .. }) {
				pass.visit(self, statement, cx, &mut Effects::default());
			}
		}
		// the derived values and the watch blocks met
		// (a derived value or a watch block may declare others)
		let (mut derived, mut watches) = (0, 0);
		while derived < pass.derived.len() || watches < pass.watches.len() {
			if derived < pass.derived.len() {
				let (declaration, value, function) = pass.derived[derived];
				self.finish_derived(&mut pass, declaration, value, function);
				derived += 1;
			} else {
				let (watch, function) = pass.watches[watches];
				self.finish_watch(&mut pass, watch, function);
				watches += 1;
			}
		}
		self.report_derived_cycles(&pass);
		self.report_derived_loop_writes(&pass);
		// a `derived` value reading what the blocks write is changed by them
		// (what a flush point may change: `finish_flushed_references`)
		let written: Vec<SymbolId> = (self.watch_effects.iter())
			.filter_map(|effect| self.place_symbol(effect.place))
			.collect();
		for &(derived, node, _) in pass.edges.iter().filter(|_| !written.is_empty()) {
			if (pass.sources(derived).iter()).any(|source| written.contains(source)) {
				self.watch_effects.push(EffectEntry {
					place: self.places.symbol(derived),
					invalidates: true,
					node,
					call: false,
					assigns: Assigns::Nothing,
				});
			}
		}
		self.finish_receivers();
	}

	/// A call giving sources: its places, and one edge per place (D24).
	fn pass_sources(
		&mut self,
		call: NodeId,
		places: Vec<Option<ReactivePlace>>,
		module: ModuleId,
		declaration: NodeId,
	) {
		for place in places.iter().flatten() {
			let from = self.place_function(place);
			self.a.reactive_passes.push((from, module, declaration));
		}
		self.a.reactive_args.insert(call, places);
	}

	/// The function of the parameter a place is rooted at.
	fn place_function(&self, place: &ReactivePlace) -> Option<NodeId> {
		match place.root {
			ReactiveRoot::Param(symbol) => self.a.param_function(symbol),
			ReactiveRoot::Element(symbol) => {
				self.place_function(self.a.reactive_elements.get(&symbol)?)
			}
			_ => None,
		}
	}

	/// The receivers (D24): the functions other files may give sources, and
	/// the least set the edges reach from them and from the `state` places;
	/// then the places of the functions that don't receive are dropped.
	fn finish_receivers(&mut self) {
		let (module, types) = (self.s.module_id(self.file), &self.s.types);
		let interface = &self.s.source_file(self.file).interface;
		let mut receivers: FxHashSet<NodeId> = (self.a.functions.iter())
			.filter(|&(&node, info)| info.declaration == Some(node))
			.filter(|&(&node, info)| {
				(info.sig).is_some_and(|sig| given_by_other_files(interface, node, types, sig))
			})
			.map(|(&node, _)| node)
			.collect();
		let receives = |receivers: &FxHashSet<NodeId>, from: Option<NodeId>| {
			from.is_none_or(|function| receivers.contains(&function))
		};
		let mut grown = true;
		while grown {
			grown = false;
			// callers were walked after their callees: an acyclic graph closes in one round
			for &(from, callee_module, callee) in self.a.reactive_passes.iter().rev() {
				if callee_module == module && receives(&receivers, from) {
					grown |= receivers.insert(callee);
				}
			}
		}
		let mut args = std::mem::take(&mut self.a.reactive_args);
		args.retain(|_, places| {
			for place in places.iter_mut() {
				place.take_if(|place| !receives(&receivers, self.place_function(place)));
			}
			places.iter().any(Option::is_some)
		});
		self.a.reactive_args = args;
		(self.a.reactive_passes).retain(|&(from, ..)| receives(&receivers, from));
		self.a.reactive_receivers = receivers;
		self.finish_elements();
	}

	/// Keeps the entries of `reactive_elements` that root a written place
	/// or an argument, and those they hang on: a loop that only reads
	/// costs nothing.
	fn finish_elements(&mut self) {
		let element = |place: &ReactivePlace| match place.root {
			ReactiveRoot::Element(symbol) => Some(symbol),
			_ => None,
		};
		let mut pending: Vec<SymbolId> = (self.a.reactive_writes.values().flatten())
			.chain(self.a.reactive_args.values().flatten().flatten())
			.filter_map(element)
			.collect();
		let mut kept = FxHashSet::default();
		while let Some(symbol) = pending.pop() {
			if kept.insert(symbol) {
				pending.extend(self.a.reactive_elements.get(&symbol).and_then(element));
			}
		}
		(self.a.reactive_elements).retain(|symbol, _| kept.contains(symbol));
	}

	/// `REF012`: a write, during a loop over a `derived` value, of what the
	/// value reads (through other `derived` values too).
	fn report_derived_loop_writes(&mut self, pass: &Pass) {
		let mut sources: Vec<SymbolId> = Vec::new();
		for (derived, written, n, call, collection) in std::mem::take(&mut self.derived_loop_writes)
		{
			// the writes of one loop are consecutive: its sources once
			if sources.first() != Some(&derived) {
				sources = pass.sources(derived);
			}
			if sources.contains(&written) {
				let this = if call {
					format!("this {}", self.call_word(n))
				} else {
					"this".into()
				};
				let (value, through) = (self.symbol_name(derived), self.symbol_name(written));
				let message = format!(
					"{this} changes `{value}` (through `{through}`, which it reads) while the loop iterates over `{collection}`: collect the changes, and apply them after the loop"
				);
				self.report(self.diagnostic(&REF012, n, message));
			}
		}
	}

	/// A `derived` value: its purity (`REA002`, `REQ005`) and what it reads.
	fn finish_derived(
		&mut self,
		pass: &mut Pass,
		declaration: NodeId,
		value: NodeId,
		function: Option<NodeId>,
	) {
		let mut effects = Effects::default();
		let cx = VisitCx {
			function,
			tracked: true,
		};
		pass.visit(self, value, cx, &mut effects);
		let span = self.span(value);
		let local = |w: &Self, symbol: SymbolId| {
			let declared = w.span(w.a.symbols.symbol(symbol).decl_node);
			span.start <= declared.start && declared.end <= span.end
		};
		let name = match self.view(declaration) {
			View::Declaration { name, .. } => name,
			_ => return,
		};
		let at = syntax::name_span(name);
		if let Some(node) = effects.requires {
			let line = self.line_of(node);
			let diagnostic = self.diagnostic_at(
				&REQ005,
				at,
				format!(
					"a derived value can't use requirements (line {line}): give the value as a `state` value instead"
				),
			);
			self.report(diagnostic);
		} else {
			// an outside effect, or a write of something it didn't declare
			let impure = effects.impure.clone().or_else(|| {
				effects
					.writes
					.iter()
					.find_map(|(path, node)| match path.root {
						SRoot::Symbol(symbol) if !local(self, symbol) => {
							let name = self.symbol_name(symbol);
							Some((*node, format!("it changes `{name}`")))
						}
						SRoot::Param(_) | SRoot::Temp | SRoot::Symbol(_) => None,
					})
			});
			if let Some((node, what)) = impure {
				let line = self.line_of(node);
				let diagnostic = self.diagnostic_at(
					&REA002,
					at,
					format!(
						"a derived value must be pure, but {what} (line {line}): put side effects in a `watch` block"
					),
				);
				self.report(diagnostic);
			} else if let Some((node, local)) =
				self.unique_mutable_local(declaration, value, &effects.reads)
			{
				let (line, name) = (self.line_of(node), self.symbol_name(local));
				let what = if self.a.symbols.symbol(local).kind == SymbolKind::Mutable {
					format!(
						"a `mutable` local that can't be copied: a reassignment of it is not a change the value follows. Declare `{name}` with `let` or `state`"
					)
				} else {
					"a `mutates` parameter that can't be copied: given a value that is not `state`, a write through it is not a change the value follows. Compute the value where it is read".to_string()
				};
				let message = format!("a derived value can't read `{name}` (line {line}), {what}");
				let diagnostic = self.diagnostic_at(&REA002, at, message);
				self.report(diagnostic);
			}
		}
		// the values it reads: its cycles (REA001), the loops over it (REF012)
		let symbol = self.a.symbols.symbol_of_decl(declaration);
		if let Some(symbol) = symbol {
			let reads: Vec<SymbolId> = effects
				.reads
				.iter()
				.filter_map(|path| match path.root {
					SRoot::Symbol(read) if self.path_is_reactive(path) => Some(read),
					SRoot::Param(read) => Some(read),
					SRoot::Symbol(_) | SRoot::Temp => None,
				})
				.collect();
			pass.edges_push(symbol, declaration, reads);
		}
	}

	/// A read in the expression `value` of a `mutable` local declared outside
	/// it, or of a `mutates` parameter, whose type is unique (the observer
	/// would refer to it).
	fn unique_mutable_local(
		&mut self,
		declaration: NodeId,
		value: NodeId,
		reads: &[SPath],
	) -> Option<(NodeId, SymbolId)> {
		let span = self.span(value);
		let mutable = |walker: &Self, symbol| {
			let data = walker.a.symbols.symbol(symbol);
			let declared = walker.span(data.decl_node);
			let local = data.kind == SymbolKind::Mutable
				&& walker.a.symbols.scope(data.scope).kind != ScopeKind::Module;
			(local || copies::is_mutated_param(&walker.a, &walker.s.types, symbol))
				&& (declared.end <= span.start || declared.start >= span.end)
		};
		// Local calls borrow their captures but must meet the same
		// copyability condition as a direct read of an ordinary local.
		for &(symbol, through) in self.called_captures.get(&declaration).into_iter().flatten() {
			if mutable(self, symbol) && self.s.types.is_unique(self.a.symbols.symbol(symbol).ty) {
				return Some((self.a.symbols.symbol(through).decl_node, symbol));
			}
		}
		// The callee's read paths distinguish its ordinary reads from
		// state fields of the same captured object.
		for path in reads {
			if let SRoot::Symbol(symbol) = path.root
				&& !self.path_is_reactive(path)
				&& mutable(self, symbol)
			{
				self.note_generic_copy(value, self.a.symbols.symbol(symbol).ty);
			}
		}
		let mut pending = vec![(value, false)];
		while let Some((n, field)) = pending.pop() {
			if let Resolution::Local(symbol) = self.a.resolution(n)
				&& mutable(self, symbol)
			{
				let ty = self.a.symbols.symbol(symbol).ty;
				if self.s.types.is_unique(ty) {
					return Some((n, symbol));
				}
				if !field {
					self.note_generic_copy(n, ty);
				}
			}
			// A state field borrows its owner. Only its target, not an
			// index expression or another read of the owner, is exempt.
			let borrowed = field
				|| self
					.a
					.reactive_reads
					.get(&n)
					.is_some_and(|place| matches!(place.root, ReactiveRoot::Field { .. }));
			let target = match self.view(n) {
				View::Access { target, .. }
				| View::OptionalAccess { target, .. }
				| View::Index { target, .. }
				| View::Group(target)
					if borrowed =>
				{
					Some(target.index())
				}
				_ => None,
			};
			self.tree.nodes[n.index()]
				.for_each_child(|child| pending.push((NodeId::new(child), target == Some(child))));
		}
		None
	}

	/// `REA001`: a cycle between derived values, reported once, on its first
	/// declaration.
	fn report_derived_cycles(&mut self, pass: &Pass) {
		let edges: FxHashMap<SymbolId, &Vec<SymbolId>> = pass
			.edges
			.iter()
			.map(|(symbol, _, reads)| (*symbol, reads))
			.collect();
		let mut reported: FxHashSet<SymbolId> = FxHashSet::default();
		let mut ordered: Vec<(NodeId, SymbolId)> = pass
			.edges
			.iter()
			.map(|(symbol, declaration, _)| (*declaration, *symbol))
			.collect();
		ordered.sort();
		for (declaration, symbol) in ordered {
			if reported.contains(&symbol) {
				continue;
			}
			// a path from `symbol` back to itself
			let Some(cycle) = find_cycle(symbol, &edges) else {
				continue;
			};
			reported.extend(cycle.iter().copied());
			let names: Vec<String> = cycle
				.iter()
				.map(|&member| format!("`{}`", self.symbol_name(member)))
				.collect();
			let message = match names.len() {
				1 => format!(
					"cyclic dependency: {} reads itself, in some branch or through a function it calls",
					names[0]
				),
				_ => format!(
					"cyclic dependency between {}: a derived value can't depend on itself, even in a branch that doesn't run",
					join_names(&names)
				),
			};
			let name = match self.view(declaration) {
				View::Declaration { name, .. } => syntax::name_span(name),
				_ => self.span(declaration),
			};
			let diagnostic = self.diagnostic_at(&REA001, name, message);
			self.report(diagnostic);
		}
	}

	/// A `watch` block: `REA003` when it may write a reactive place it may read.
	fn finish_watch(&mut self, pass: &mut Pass, watch: NodeId, function: Option<NodeId>) {
		let Some(info) = self.a.watches.get(&watch).copied() else {
			return;
		};
		let mut effects = Effects::default();
		let tracked = VisitCx {
			function,
			tracked: true,
		};
		let untracked = VisitCx {
			function,
			tracked: false,
		};
		let View::Block { statements } = self.view(info.body) else {
			return;
		};
		let statements: Vec<NodeId> = statements.iter().collect();
		for statement in statements {
			if Some(self.strip_groups(statement)) == info.cleanup {
				// the cleanup runs untracked, before the next run
				let mut ignored = Effects::default();
				pass.visit(self, statement, untracked, &mut ignored);
				continue;
			}
			pass.visit(self, statement, tracked, &mut effects);
		}
		let span = self.span(info.body);
		for (written, node) in &effects.writes {
			if !self.path_is_reactive(written) {
				continue;
			}
			// a local of the block itself
			if let SRoot::Symbol(symbol) = written.root {
				let declared = self.span(self.a.symbols.symbol(symbol).decl_node);
				if span.start <= declared.start && declared.end <= span.end {
					continue;
				}
			}
			if effects
				.reads
				.iter()
				.any(|read| self.path_is_reactive(read) && paths_overlap(written, read))
			{
				let name = self.path_text(written);
				let diagnostic = self.diagnostic(
					&REA003,
					*node,
					format!(
						"this `watch` block writes `{name}`, which it reads: it would run forever. Compute the value with `derived` instead"
					),
				);
				self.report(diagnostic);
				break;
			}
		}
	}

	/// Keep ordinary reads of generic mutable captures too, for the
	/// copyability condition of a derived value calling the function.
	fn summarize_read(&self, path: &SPath) -> bool {
		if let SRoot::Symbol(symbol) = path.root {
			let data = self.a.symbols.symbol(symbol);
			if !data.ty.is_unset()
				&& self.s.types.flags(data.ty).contains(TypeFlags::HAS_PARAM)
				&& (data.kind == SymbolKind::Mutable
					|| copies::is_mutated_param(&self.a, &self.s.types, symbol))
			{
				return true;
			}
		}
		self.path_is_reactive(path) || matches!(path.root, SRoot::Param(_))
	}

	/// Whether a static path designates a reactive place (or a derived value).
	fn path_is_reactive(&self, path: &SPath) -> bool {
		let root = match path.root {
			SRoot::Symbol(symbol) => matches!(
				self.a.symbols.symbol(symbol).kind,
				SymbolKind::Reactive | SymbolKind::Derived
			),
			SRoot::Param(_) | SRoot::Temp => false,
		};
		root || path
			.steps
			.iter()
			.any(|step| matches!(step, SStep::Field(_, true)))
	}

	/// A path as written, for messages.
	fn path_text(&self, path: &SPath) -> String {
		let mut text = match path.root {
			SRoot::Symbol(symbol) | SRoot::Param(symbol) => self.symbol_name(symbol),
			SRoot::Temp => "a value".to_string(),
		};
		for step in &path.steps {
			match step {
				SStep::Field(name, _) => {
					text.push('.');
					text.push_str(self.s.types.syms.resolve(*name));
				}
				SStep::Index(Some(index)) => text.push_str(&format!("[{index}]")),
				SStep::Index(None) => text.push_str("[…]"),
				SStep::Length => text.push_str(".length"),
				SStep::Size => text.push_str(".size"),
			}
		}
		text
	}

	/// The name of a symbol.
	pub(super) fn symbol_name(&self, symbol: SymbolId) -> String {
		self.s
			.types
			.syms
			.resolve(self.a.symbols.symbol(symbol).name)
			.to_string()
	}
}

/// `a`, `a and b`, `a, b and c`.
fn join_names(names: &[String]) -> String {
	match names {
		[] => String::new(),
		[one] => one.clone(),
		[rest @ .., last] => format!("{} and {last}", rest.join(", ")),
	}
}

/// A cycle through `start` in the graph of derived values, in order.
fn find_cycle(
	start: SymbolId,
	edges: &FxHashMap<SymbolId, &Vec<SymbolId>>,
) -> Option<Vec<SymbolId>> {
	// depth-first search keeping the path
	let mut path: Vec<(SymbolId, usize)> = vec![(start, 0)];
	let mut visited: FxHashSet<SymbolId> = FxHashSet::default();
	visited.insert(start);
	while let Some(&mut (node, ref mut next)) = path.last_mut() {
		let targets = edges
			.get(&node)
			.map_or(&[][..], |targets| targets.as_slice());
		if *next >= targets.len() {
			path.pop();
			continue;
		}
		let target = targets[*next];
		*next += 1;
		if target == start {
			return Some(path.iter().map(|&(node, _)| node).collect());
		}
		if visited.insert(target) {
			path.push((target, 0));
		}
	}
	None
}

// ── static paths ──────────────────────────────────────────────────────────

/// The root of a static path.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
enum SRoot {
	/// A local or module-level value (or a derived value, read whole).
	Symbol(SymbolId),
	/// A parameter of the function being summarized.
	Param(SymbolId),
	/// A temporary (a call result): it overlaps nothing.
	Temp,
}

/// A step of a static path.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
enum SStep {
	/// A field, and whether it is `state`.
	Field(Sym, bool),
	/// An element: its index when it is a literal.
	Index(Option<i128>),
	/// `.length`.
	Length,
	/// `.size`.
	Size,
}

/// A path a code may read or write.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct SPath {
	root: SRoot,
	steps: SmallVec<[SStep; 4]>,
}

/// Whether two paths may designate overlapping places: one is a prefix of
/// the other, step by step (two literal indices that differ, two fields,
/// a length and an element are distinct).
fn paths_overlap(a: &SPath, b: &SPath) -> bool {
	if a.root != b.root || a.root == SRoot::Temp {
		return false;
	}
	for (x, y) in a.steps.iter().zip(&b.steps) {
		let distinct = match (x, y) {
			(SStep::Field(a, _), SStep::Field(b, _)) => a != b,
			(SStep::Index(Some(a)), SStep::Index(Some(b))) => a != b,
			(SStep::Index(_), SStep::Index(_)) => false,
			(SStep::Length, SStep::Length) | (SStep::Size, SStep::Size) => false,
			_ => true,
		};
		if distinct {
			return false;
		}
	}
	true
}

/// What a code may do, for reactivity.
#[derive(Clone, Debug, Default)]
struct Effects {
	/// The paths it may read (reactive, parameters, generic mutable captures).
	reads: Vec<SPath>,
	/// The paths it may write, with the write.
	writes: Vec<(SPath, NodeId)>,
	/// The first outside effect it may have (`console`, a module-level
	/// `mutable` read), for `REA002`.
	impure: Option<(NodeId, String)>,
	/// The first use of a requirement (`REQ005`).
	requires: Option<NodeId>,
}

impl Effects {
	fn read(&mut self, path: SPath) {
		if !self.reads.contains(&path) {
			self.reads.push(path);
		}
	}

	fn write(&mut self, path: SPath, node: NodeId) {
		if !self.writes.iter().any(|(other, _)| *other == path) {
			self.writes.push((path, node));
		}
	}

	fn impure(&mut self, node: NodeId, what: impl Into<String>) {
		if self.impure.is_none() {
			self.impure = Some((node, what.into()));
		}
	}
}

/// The summary of a function: its effects outside of its locals.
#[derive(Clone, Debug, Default)]
struct Summary {
	effects: Effects,
	/// Its parameters, in `FnInfo::params` order.
	params: Vec<SymbolId>,
}

/// Where a node is visited.
#[derive(Copy, Clone, Debug)]
struct VisitCx {
	/// The function whose parameters are [`ReactiveRoot::Param`] roots.
	function: Option<NodeId>,
	/// The code may run while a derived value or a watch block is computed:
	/// its reads are tracked.
	tracked: bool,
}

/// A place expression, followed from its root.
#[derive(Clone, Debug)]
struct Chain {
	/// The static path.
	path: SPath,
	/// The innermost reactive root and the steps below it.
	place: Option<ReactivePlace>,
	/// The outer reactive roots (a reactive field of a reactive value): a
	/// write notifies them too.
	outer: Vec<ReactivePlace>,
	/// The nodes evaluated along the way: indices, a temporary target.
	values: Vec<NodeId>,
}

/// The state of the pass.
struct Pass {
	summaries: FxHashMap<NodeId, Summary>,
	in_progress: FxHashSet<NodeId>,
	/// The derived declarations met, with their value and the function
	/// they are declared in.
	derived: Vec<(NodeId, NodeId, Option<NodeId>)>,
	/// The watch blocks met, with the function they are declared in.
	watches: Vec<(NodeId, Option<NodeId>)>,
	/// The values each derived value reads (`derived`, `state` values, parameters):
	/// `(symbol, declaration, reads)`.
	edges: Vec<(SymbolId, NodeId, Vec<SymbolId>)>,
	/// The function declaring each loop variable of `reactive_elements`:
	/// the only one that reaches it as an element.
	loops: FxHashMap<SymbolId, Option<NodeId>>,
}

impl Pass {
	/// `derived` and what it reads, through other `derived` values too.
	fn sources(&self, derived: SymbolId) -> Vec<SymbolId> {
		let mut sources = vec![derived];
		let mut next = 0;
		while let Some(&source) = sources.get(next) {
			next += 1;
			let edge = self.edges.iter().find(|edge| edge.0 == source);
			for &read in edge.into_iter().flat_map(|edge| &edge.2) {
				if !sources.contains(&read) {
					sources.push(read);
				}
			}
		}
		sources
	}

	fn edges_push(&mut self, symbol: SymbolId, declaration: NodeId, reads: Vec<SymbolId>) {
		self.edges.push((symbol, declaration, reads));
	}

	/// The summary of a function (by its declaration node): its body is
	/// visited once (and instrumented), with its parameters as roots.
	fn summary(&mut self, w: &mut Walker<'_>, function: NodeId) -> Summary {
		if let Some(summary) = self.summaries.get(&function) {
			return summary.clone();
		}
		let Some(info) = w.a.function(function).cloned() else {
			return Summary::default();
		};
		if !self.in_progress.insert(function) {
			// recursion: what is known so far
			return Summary {
				params: info.params.iter().map(|param| param.symbol).collect(),
				..Summary::default()
			};
		}
		let cx = VisitCx {
			function: Some(function),
			tracked: true,
		};
		let mut effects = Effects::default();
		for param in &info.params {
			if let Some(default) = param.default {
				self.visit(w, default, cx, &mut effects);
			}
		}
		self.visit(w, info.body, cx, &mut effects);
		// what stays inside: its own locals
		let span = w.span(info.lambda);
		let outside = |w: &Walker<'_>, path: &SPath| match path.root {
			SRoot::Symbol(symbol) => {
				let declared = w.span(w.a.symbols.symbol(symbol).decl_node);
				!(span.start <= declared.start && declared.end <= span.end)
			}
			SRoot::Param(_) => true,
			SRoot::Temp => false,
		};
		effects.reads.retain(|path| outside(w, path));
		effects.writes.retain(|(path, _)| outside(w, path));
		self.in_progress.remove(&function);
		let summary = Summary {
			effects,
			params: info.params.iter().map(|param| param.symbol).collect(),
		};
		self.summaries.insert(function, summary.clone());
		summary
	}

	/// Visits a node: its reads and writes go to `effects`, and to the
	/// tables of the backends.
	fn visit(&mut self, w: &mut Walker<'_>, n: NodeId, cx: VisitCx, effects: &mut Effects) {
		let tree = Arc::clone(&w.tree);
		match syntax::view(&tree, n) {
			View::Name(_) | View::Access { .. } | View::Index { .. } | View::Group(_) => {
				if let Some(chain) = self.chain(w, n, cx) {
					self.read(w, n, &chain, cx, effects);
					for value in chain.values.clone() {
						self.visit(w, value, cx, effects);
					}
					return;
				}
				// a name of a function used as a value: what it may do
				if let View::Name(_) = syntax::view(&tree, n)
					&& let Resolution::Local(symbol) = w.a.resolution(n)
					&& let Some(declaration) = w.direct_function(symbol)
				{
					let summary = self.summary(w, declaration);
					merge_outside(effects, &summary.effects);
					return;
				}
				if let View::Name(_) = syntax::view(&tree, n)
					&& let Resolution::Builtin(builtin) = w.a.resolution(n)
					&& let Some(what) = builtins::std_library::impurity(builtins::get(builtin).path)
				{
					effects.impure(n, format!("it uses {what}"));
				}
			}
			View::Call { callee, .. } => return self.call(w, n, callee, cx, effects),
			View::Assignment {
				target,
				value: Some(value),
				..
			} => {
				self.visit(w, value, cx, effects);
				self.write_target(w, n, target, cx, effects, false);
				return;
			}
			View::CompoundAssignment { target, value, .. } => {
				self.visit(w, value, cx, effects);
				self.write_target(w, n, target, cx, effects, true);
				return;
			}
			View::Declaration {
				kind: BindingKind::Derived,
				value,
				..
			} => {
				// computed in a context of its own
				if let Some(value) = value
					&& !self
						.derived
						.iter()
						.any(|&(declaration, ..)| declaration == n)
				{
					self.derived.push((n, value, cx.function));
				}
				return;
			}
			View::Watch(_) => {
				// it runs at once, in a context of its own
				effects.impure(n, "it declares a `watch` block");
				if !self.watches.iter().any(|&(watch, _)| watch == n) {
					self.watches.push((n, cx.function));
				}
				return;
			}
			View::For {
				pattern: Some(pattern),
				iterable,
				..
			} => self.loop_element(w, pattern, iterable, cx),
			// a local function: visited where it is called
			View::Function { .. } | View::TypeDecl { .. } => return,
			View::Provide { .. } => effects.impure(n, "it provides a requirement"),
			_ => {}
		}
		for child in syntax::children(&tree, n) {
			self.visit(w, child, cx, effects);
		}
	}

	/// A read of the place expression `n`.
	fn read(
		&mut self,
		w: &mut Walker<'_>,
		n: NodeId,
		chain: &Chain,
		cx: VisitCx,
		effects: &mut Effects,
	) {
		if let SRoot::Symbol(symbol) = chain.path.root {
			let data = w.a.symbols.symbol(symbol);
			let module = matches!(
				w.a.symbols.scope(data.scope).kind,
				ScopeKind::Module | ScopeKind::Namespace
			);
			match data.kind {
				// a reactive field of a module-level object is a reactive place
				SymbolKind::Mutable if module && !w.path_is_reactive(&chain.path) => {
					let name = w.symbol_name(symbol);
					effects.impure(n, format!("it reads the module-level mutable `{name}`"));
				}
				SymbolKind::Requirement { .. } if effects.requires.is_none() => {
					effects.requires = Some(n);
				}
				_ => {}
			}
		}
		if w.summarize_read(&chain.path) {
			effects.read(chain.path.clone());
		}
		// a reference to an element: what made it read it already
		if cx.tracked
			&& let Some(place) = &chain.place
			&& !matches!(place.root, ReactiveRoot::Element(_))
		{
			w.a.reactive_reads.insert(n, place.clone());
		}
	}

	/// The write of an assignment target (`compound`: read too).
	fn write_target(
		&mut self,
		w: &mut Walker<'_>,
		n: NodeId,
		target: NodeId,
		cx: VisitCx,
		effects: &mut Effects,
		compound: bool,
	) {
		let Some(chain) = self.chain(w, target, cx) else {
			self.visit(w, target, cx, effects);
			return;
		};
		for value in chain.values.clone() {
			self.visit(w, value, cx, effects);
		}
		if compound {
			self.read(w, target, &chain, cx, effects);
		}
		self.write(w, n, &chain, effects);
	}

	/// A write of the place of `chain` by node `n`.
	fn write(&mut self, w: &mut Walker<'_>, n: NodeId, chain: &Chain, effects: &mut Effects) {
		// the other sides of a relation write or removal (§8.6)
		self.implied_relation_writes(w, n, chain, effects);
		effects.write(chain.path.clone(), n);
		let mut places: Vec<ReactivePlace> = chain.outer.clone();
		places.extend(chain.place.clone());
		if !places.is_empty() {
			let entry = w.a.reactive_writes.entry(n).or_default();
			for place in places {
				if !entry.contains(&place) {
					entry.push(place);
				}
			}
		}
	}

	/// The implied writes of a relation write or of a removal from a related
	/// collection (`n` in `relation_writes` or `relation_unlinks`, the write
	/// of `chain`): the other sides they change, as static paths (a `watch`
	/// that writes `ana.bestFriend` and reads `bao.bestFriendOf` writes what
	/// it reads); when the elements are reactive, the update notifies the
	/// sides it changes on the other elements (`relation_notifies`).
	fn implied_relation_writes(
		&mut self,
		w: &mut Walker<'_>,
		n: NodeId,
		chain: &Chain,
		effects: &mut Effects,
	) {
		let writes = w.a.relation_writes.contains_key(&n);
		if !writes && !w.a.relation_unlinks.contains_key(&n) {
			return;
		}
		let reactive = reactive_sides(w, &chain.path) || w.path_is_reactive(&chain.path);
		if reactive {
			w.a.relation_notifies.insert(n);
		}
		// the flow place of what is written: `holder.side`, or the collection
		let implied = match (writes, w.view(n)) {
			(true, View::Assignment { target, .. }) => match w.view(w.strip_groups(target)) {
				View::Access {
					target: holder,
					members,
				} if members.len() == 1 => {
					let field = members
						.first()
						.map(|member| w.s.types.syms.intern(w.tree.text(member.index())));
					field
						.map(|field| {
							w.places_of(holder)
								.into_iter()
								.flat_map(|place| w.implied_write(place, field))
								.collect()
						})
						.unwrap_or_default()
				}
				_ => Vec::new(),
			},
			(true, View::Call { callee, .. }) => match w.view(w.strip_groups(callee)) {
				// `holder.side.add(t)`
				View::Access {
					target: holder,
					members,
				} if members.len() == 2 => {
					let field = members
						.first()
						.map(|member| w.s.types.syms.intern(w.tree.text(member.index())));
					field
						.map(|field| {
							w.places_of(holder)
								.into_iter()
								.flat_map(|place| w.implied_write(place, field))
								.collect()
						})
						.unwrap_or_default()
				}
				_ => Vec::new(),
			},
			(false, View::Call { callee, .. }) => w
				.callee_receiver_places(callee)
				.into_iter()
				.flat_map(|collection| w.implied_delete(collection))
				.collect(),
			_ => Vec::new(),
		};
		for place in implied {
			if let Some(path) = w.flow_path(place) {
				let path = mark_sides_reactive(w, path, reactive);
				effects.write(path, n);
			}
		}
	}

	/// A call: its callee's effects, with the arguments' places substituted.
	fn call(
		&mut self,
		w: &mut Walker<'_>,
		n: NodeId,
		callee: NodeId,
		cx: VisitCx,
		effects: &mut Effects,
	) {
		let Some(info) = w.a.call(n).cloned() else {
			for child in syntax::children(&Arc::clone(&w.tree), n) {
				self.visit(w, child, cx, effects);
			}
			return;
		};
		match info.callee {
			Callee::Builtin(builtin) => {
				let path = builtins::get(builtin).path;
				if let Some(what) = builtins::std_library::impurity(path) {
					effects.impure(n, format!("it uses {what}"));
				}
				if path == "Subscription#stop" {
					effects.impure(n, "it stops a `watch` block");
				}
				// a method: the receiver is read, or written by its effects
				let tree = Arc::clone(&w.tree);
				if path.contains('#')
					&& let View::Access { target, members } = syntax::view(&tree, callee)
					&& !members.is_empty()
				{
					let receiver = self.chain_members(w, callee, target, members.len() - 1, cx);
					match receiver {
						Some(chain) => {
							for value in chain.values.clone() {
								self.visit(w, value, cx, effects);
							}
							let operation = builtins::get(builtin).name();
							let receiver_ty = match members.len() {
								1 => w.type_of(w.strip_groups(target)),
								count => members
									.get(count - 2)
									.map_or(TypeId::UNKNOWN, |member| w.type_of(member)),
							};
							let written = self.builtin_writes(
								w,
								callee,
								&chain,
								receiver_ty,
								operation,
								&info.arguments,
							);
							// a read of the receiver as a whole: tracked on the callee
							if written.is_empty() {
								self.read(w, callee, &chain, cx, effects);
							}
							for written in written {
								self.write(w, n, &written, effects);
							}
						}
						None => self.visit(w, target, cx, effects),
					}
				} else if !matches!(w.view(callee), View::Name(_)) {
					self.visit(w, callee, cx, effects);
				}
				self.visit_arguments(w, &info.arguments, cx, effects);
			}
			Callee::Function(declaration) => {
				let summary = self.summary(w, declaration);
				merge_outside(effects, &summary.effects);
				let requires = match w.a.function(declaration).and_then(|function| function.sig) {
					Some(sig) => {
						let list = w.s.types.sig(sig).requires;
						!w.s.types.requirements(list).is_empty()
					}
					None => false,
				};
				if requires && effects.requires.is_none() {
					effects.requires = Some(n);
				}
				// a method's callee: its receiver is an argument
				if !matches!(w.view(callee), View::Name(_) | View::Access { .. }) {
					self.visit(w, callee, cx, effects);
				}
				let mut places: Vec<Option<ReactivePlace>> = Vec::new();
				for (index, argument) in info.arguments.iter().enumerate() {
					let param = summary.params.get(index).copied();
					let passed = param.is_some_and(|param| !is_copied(w, param));
					// a variadic parameter: one place per value given
					let given = match argument {
						Argument::Variadic(values) if passed => variadic_values(w, values),
						_ => SmallVec::from_buf([(argument.clone(), false)]),
					};
					for (argument, item) in given {
						let Some(chain) = self.argument_chain(w, &argument, passed, cx) else {
							places.push(None);
							match argument {
								Argument::Given(value) => self.visit(w, value, cx, effects),
								Argument::Variadic(values) => {
									for value in values {
										self.visit(w, value, cx, effects);
									}
								}
								Argument::Receiver(access) => {
									if let View::Access { target, .. } = w.view(access) {
										self.visit(w, target, cx, effects);
									}
								}
								Argument::Default | Argument::Missing => {}
							}
							continue;
						};
						for value in chain.values.clone() {
							self.visit(w, value, cx, effects);
						}
						if let Some(param) = param {
							param_effects(
								w,
								n,
								&summary.effects,
								param,
								&chain.path,
								item,
								effects,
							);
						}
						places.push(chain.place);
					}
				}
				if places.iter().any(Option::is_some) {
					let module = w.s.module_id(w.file);
					w.pass_sources(n, places, module, declaration);
				}
			}
			Callee::Value | Callee::Conversion(_) | Callee::Member(_) => {
				self.visit(w, callee, cx, effects);
				self.visit_arguments(w, &info.arguments, cx, effects);
				if let Some((places, module, declaration)) =
					self.external_places(w, callee, &info.arguments, cx)
				{
					w.pass_sources(n, places, module, declaration);
				}
			}
		}
	}

	/// A call of a function of another file: the place of each
	/// argument given to a parameter its type says it `mutates` (the receiver
	/// first). Its module exports the instance receiving them (D24).
	fn external_places(
		&mut self,
		w: &mut Walker<'_>,
		callee: NodeId,
		arguments: &[Argument],
		cx: VisitCx,
	) -> Option<(Vec<Option<ReactivePlace>>, ModuleId, NodeId)> {
		let named = match w.view(callee) {
			View::Access { members, .. } => members.last()?,
			_ => callee,
		};
		let (module, declaration) = w.s.external_node(w.a.resolution(named))?;
		let TypeKind::Function(sig) = w.s.types.kind(w.type_of(callee)) else {
			return None;
		};
		if !given_by_other_files(w.s.interface(module)?, declaration, &w.s.types, sig) {
			return None;
		}
		let sig = w.s.types.sig(sig);
		let mut places = Vec::with_capacity(arguments.len());
		for (index, argument) in arguments.iter().enumerate() {
			let passed = w.s.types.param_mutated(sig, index);
			let given = match argument {
				Argument::Variadic(values) if passed => variadic_values(w, values),
				_ => SmallVec::from_buf([(argument.clone(), false)]),
			};
			for (argument, _) in given {
				let chain = self.argument_chain(w, &argument, passed, cx);
				places.push(chain.and_then(|chain| chain.place));
			}
		}
		(places.iter().any(Option::is_some)).then_some((places, module, declaration))
	}

	/// The arguments of a call, read as values.
	fn visit_arguments(
		&mut self,
		w: &mut Walker<'_>,
		arguments: &[Argument],
		cx: VisitCx,
		effects: &mut Effects,
	) {
		for argument in arguments {
			match argument {
				Argument::Given(value) => self.visit(w, *value, cx, effects),
				Argument::Variadic(values) => {
					for &value in values {
						self.visit(w, value, cx, effects);
					}
				}
				Argument::Receiver(_) | Argument::Default | Argument::Missing => {}
			}
		}
	}

	/// The chain of an argument (or receiver) given to a parameter that
	/// receives its place (`passed`, not `is_copied`): `None` otherwise.
	fn argument_chain(
		&mut self,
		w: &mut Walker<'_>,
		argument: &Argument,
		passed: bool,
		cx: VisitCx,
	) -> Option<Chain> {
		let chain = match argument {
			_ if !passed => return None,
			Argument::Given(value) => self.chain(w, *value, cx)?,
			Argument::Receiver(access) => match w.view(*access) {
				View::Access { target, members } if !members.is_empty() => {
					self.chain_members(w, *access, target, members.len() - 1, cx)?
				}
				_ => return None,
			},
			_ => return None,
		};
		// a derived value is passed as its value
		match chain.path.root {
			SRoot::Symbol(symbol) if w.a.symbols.symbol(symbol).kind == SymbolKind::Derived => None,
			_ => Some(chain),
		}
	}

	/// The writes of a built-in method of a collection on its receiver.
	fn builtin_writes(
		&mut self,
		w: &mut Walker<'_>,
		callee: NodeId,
		receiver: &Chain,
		ty: TypeId,
		operation: &str,
		arguments: &[Argument],
	) -> Vec<Chain> {
		let TypeKind::Collection(kind, _, _) = w.s.types.kind(w.s.types.unfold(ty)) else {
			return Vec::new();
		};
		// `reserve` changes the room of the collection, not its value
		if operation == "reserve" {
			return Vec::new();
		}
		let effects = builtins::array::effects(kind, operation);
		let first = arguments.iter().find_map(|argument| match argument {
			Argument::Given(value) => Some(*value),
			_ => None,
		});
		let extended = |step: Option<(SStep, ReactiveStep)>| {
			let mut chain = receiver.clone();
			if let Some((step, reactive)) = step {
				chain.path.steps.push(step);
				if let Some(place) = &mut chain.place {
					place.steps.push(reactive);
				}
			}
			chain
		};
		let mut chains = Vec::new();
		for effect in effects {
			let step = match effect.step {
				// adding at the end changes the length (and the whole value)
				EffectStep::Whole if matches!(operation, "push" | "add") => {
					if matches!(
						kind,
						crate::types::CollKind::Array | crate::types::CollKind::GrowingArray
					) {
						Some((SStep::Length, ReactiveStep::Length))
					} else {
						Some((SStep::Size, ReactiveStep::Size))
					}
				}
				EffectStep::Whole
				| EffectStep::ElementsFrom
				| EffectStep::Last
				| EffectStep::Argument => None,
				EffectStep::Element => first.map(|index| element_steps(w, ty, index)),
				EffectStep::Size => Some((SStep::Size, ReactiveStep::Size)),
				EffectStep::Length => Some((SStep::Length, ReactiveStep::Length)),
				EffectStep::Capacity => continue,
			};
			chains.push(extended(step));
		}
		// the element an addition creates, which a read that failed depends on
		let created = match (operation, first) {
			("getOrInsert", Some(key)) => {
				(SStep::Index(literal_index(w, key)), ReactiveStep::Item(key))
			}
			("push", _) => (SStep::Index(None), ReactiveStep::Last(callee)),
			("add", _) if kind == crate::types::CollKind::OrderedColumnar => {
				(SStep::Index(None), ReactiveStep::Last(callee))
			}
			_ => return chains,
		};
		chains.push(extended(Some(created)));
		chains
	}

	/// The chain of a place expression; `None` for a value that is not a
	/// place rooted at a value (a call result whose field is read is one: a
	/// temporary root).
	fn chain(&mut self, w: &mut Walker<'_>, n: NodeId, cx: VisitCx) -> Option<Chain> {
		let n = w.strip_groups(n);
		match w.view(n) {
			View::Name(_) => {
				let Resolution::Local(symbol) = w.a.resolution(n) else {
					return None;
				};
				let data = w.a.symbols.symbol(symbol);
				if matches!(
					data.kind,
					SymbolKind::Function
						| SymbolKind::Type
						| SymbolKind::TypeParameter
						| SymbolKind::Namespace
						| SymbolKind::Test
						| SymbolKind::NameAlias
				) {
					return None;
				}
				// a `use` alias or a `for` variable: the place it designates,
				// reactive when its owner is
				if w.is_reference_symbol(symbol)
					&& let [alias] = w.evaluated_origins(n).places.as_slice()
					&& let Some(mut path) = w.flow_path(*alias)
				{
					if let SRoot::Symbol(owner) = path.root {
						path.root = root_of(w, owner, cx);
					}
					if let Some(chain) = self.declared_chain(w, symbol, &path, cx) {
						return Some(chain);
					}
					let place = (self.designated_place(w, &path, cx))
						.or_else(|| self.element_place(symbol, cx));
					return Some(Chain {
						path,
						place,
						outer: Vec::new(),
						values: Vec::new(),
					});
				}
				let place = self.root_place(w, symbol, cx);
				Some(Chain {
					path: SPath {
						root: root_of(w, symbol, cx),
						steps: SmallVec::new(),
					},
					place,
					outer: Vec::new(),
					values: Vec::new(),
				})
			}
			View::Access { target, members } => self.chain_members(w, n, target, members.len(), cx),
			View::Index { target, index } => {
				let mut chain = self
					.chain(w, target, cx)
					.unwrap_or_else(|| temporary(target));
				chain.values.push(index);
				if w.type_of(w.strip_groups(index)) == TypeId::RANGE {
					// a slice reads the whole value
					return Some(chain);
				}
				let (step, reactive) = element_steps(w, w.type_of(target), index);
				chain.path.steps.push(step);
				if let Some(place) = &mut chain.place {
					place.steps.push(reactive);
				}
				Some(chain)
			}
			_ => None,
		}
	}

	/// The reactive place of the local `symbol` named as a root: a `state`
	/// value, or a parameter that may receive a reactive place.
	fn root_place(&self, w: &Walker<'_>, symbol: SymbolId, cx: VisitCx) -> Option<ReactivePlace> {
		let root = match w.a.symbols.symbol(symbol).kind {
			SymbolKind::Reactive => ReactiveRoot::Value(symbol),
			SymbolKind::Parameter { .. } | SymbolKind::SelfParameter
				if cx
					.function
					.is_some_and(|function| sees_param(w, function, symbol))
					&& !is_copied(w, symbol) =>
			{
				ReactiveRoot::Param(symbol)
			}
			_ => return None,
		};
		Some(ReactivePlace {
			root,
			steps: Vec::new(),
		})
	}

	/// The reactive place of the static path a reference designates: its
	/// root's, followed by its steps. `None` below an element: its index
	/// was evaluated when the reference was made, and can't be evaluated
	/// again (a loop variable has a source of its own: `element_place`).
	fn designated_place(&self, w: &Walker<'_>, path: &SPath, cx: VisitCx) -> Option<ReactivePlace> {
		let (SRoot::Symbol(symbol) | SRoot::Param(symbol)) = path.root else {
			return None;
		};
		let mut place = self.root_place(w, symbol, cx)?;
		for step in &path.steps {
			place.steps.push(match *step {
				SStep::Field(name, _) => ReactiveStep::Field(name),
				SStep::Length => ReactiveStep::Length,
				SStep::Size => ReactiveStep::Size,
				SStep::Index(_) => return None,
			});
		}
		Some(place)
	}

	/// A `for` over a place of type `Array` or `GrowingArray` (not a slice)
	/// with a name pattern: its variable is an element with its own source
	/// in this function (`ReactiveRoot::Element`).
	fn loop_element(&mut self, w: &mut Walker<'_>, pattern: NodeId, iterable: NodeId, cx: VisitCx) {
		let iterable = w.strip_groups(iterable);
		let array = matches!(
			w.s.types.kind(w.type_of(iterable)),
			TypeKind::Collection(CollKind::Array | CollKind::GrowingArray, ..)
		);
		let slice = matches!(w.view(iterable), View::Index { index, .. }
			if w.type_of(w.strip_groups(index)) == TypeId::RANGE);
		if !array || slice || !matches!(w.view(pattern), View::Name(_)) {
			return;
		}
		if let Some(symbol) = w.a.symbols.symbol_of_decl(pattern)
			&& let Some(place) = self.chain(w, iterable, cx).and_then(|chain| chain.place)
		{
			self.loops.insert(symbol, cx.function);
			w.a.reactive_elements.insert(symbol, place);
		}
	}

	/// The place of a loop variable of `reactive_elements`, from the
	/// function declaring its loop.
	fn element_place(&self, symbol: SymbolId, cx: VisitCx) -> Option<ReactivePlace> {
		(self.loops.get(&symbol) == Some(&cx.function)).then(|| ReactivePlace {
			root: ReactiveRoot::Element(symbol),
			steps: Vec::new(),
		})
	}

	/// The chain of the value of the `use` declaring `symbol`, when it
	/// designates `path` (no `reuse` moved it) without an index: its
	/// `state` fields are reactive roots (their sources belong to their
	/// objects, which the engines reach again from this value). Not when the
	/// value starts at a `mutable use`: evaluated again, it may designate
	/// another object since
	/// (`design/tasks/Notify writes through rebindable reactive aliases.md`).
	fn declared_chain(
		&mut self,
		w: &mut Walker<'_>,
		symbol: SymbolId,
		path: &SPath,
		cx: VisitCx,
	) -> Option<Chain> {
		let View::Use { value, .. } = w.view(w.a.symbols.symbol(symbol).decl_node) else {
			return None;
		};
		let mut root = w.strip_groups(value);
		while let View::Access { target, .. } = w.view(root) {
			root = w.strip_groups(target);
		}
		if let Resolution::Local(owner) = w.a.resolution(root)
			&& w.a.symbols.symbol(owner).kind == SymbolKind::MutableUse
		{
			return None;
		}
		let chain = self.chain(w, value, cx)?;
		let same = |(a, b): (&SStep, &SStep)| match (*a, *b) {
			(SStep::Field(a, _), SStep::Field(b, _)) => a == b,
			(SStep::Index(_), _) | (_, SStep::Index(_)) => false,
			(a, b) => a == b,
		};
		(chain.values.is_empty()
			&& chain.path.root == path.root
			&& chain.path.steps.len() == path.steps.len()
			&& chain.path.steps.iter().zip(&path.steps).all(same))
		.then_some(chain)
	}

	/// The chain of `target` followed by the first `count` members of the
	/// `Access` node `access`.
	fn chain_members(
		&mut self,
		w: &mut Walker<'_>,
		access: NodeId,
		target: NodeId,
		count: usize,
		cx: VisitCx,
	) -> Option<Chain> {
		let tree = Arc::clone(&w.tree);
		let View::Access { members, .. } = syntax::view(&tree, access) else {
			return None;
		};
		let mut chain = match self.chain(w, target, cx) {
			Some(chain) => chain,
			// a value with fields: a temporary root
			None => {
				if count == 0 || !matches!(w.a.resolution(members.first()?), Resolution::Field(..))
				{
					return None;
				}
				temporary(target)
			}
		};
		let all: Vec<NodeId> = members.iter().collect();
		for (index, member) in members.iter().take(count).enumerate() {
			match w.a.resolution(member) {
				Resolution::Field(shape, field) => {
					let entry = w.s.types.shape_fields(shape).get(field as usize).copied()?;
					// a relation side of an element below a reactive place (or
					// of a parameter's): a source of its object, like a
					// `state` field, which the writes of the other side
					// notify (relation_notifies)
					let owner = match index {
						0 => w.type_of(w.strip_groups(target)),
						_ => w.type_of(all[index - 1]),
					};
					let side = w.is_relation_side(
						owner,
						w.s.types.syms.resolve(entry.name).to_string().as_str(),
					);
					let reactive = entry.flags.contains(FieldFlags::REACTIVE)
						|| (side && reactive_sides(w, &chain.path));
					chain.path.steps.push(SStep::Field(entry.name, reactive));
					if reactive {
						if let Some(outer) = chain.place.take() {
							let mut outer = outer;
							outer.steps.push(ReactiveStep::Field(entry.name));
							chain.outer.push(outer);
						}
						chain.place = Some(ReactivePlace {
							root: ReactiveRoot::Field {
								access,
								member: index as u16,
							},
							steps: Vec::new(),
						});
					} else if let Some(place) = &mut chain.place {
						place.steps.push(ReactiveStep::Field(entry.name));
					}
					for outer in &mut chain.outer {
						if !reactive {
							outer.steps.push(ReactiveStep::Field(entry.name));
						}
					}
				}
				Resolution::Builtin(builtin) => {
					let path = builtins::get(builtin).path;
					let (step, reactive) = if path.ends_with("#length") {
						(SStep::Length, ReactiveStep::Length)
					} else if path.ends_with("#size") {
						(SStep::Size, ReactiveStep::Size)
					} else if matches!(
						builtins::get(builtin).kind,
						builtins::BuiltinKind::Property(_)
					) {
						let name = w.s.types.syms.intern(builtins::get(builtin).name());
						(SStep::Field(name, false), ReactiveStep::Field(name))
					} else {
						return None;
					};
					chain.path.steps.push(step);
					if let Some(place) = &mut chain.place {
						place.steps.push(reactive);
					}
					for outer in &mut chain.outer {
						outer.steps.push(reactive);
					}
				}
				_ => return None,
			}
		}
		Some(chain)
	}
}

/// A chain rooted at a temporary value (evaluated once).
fn temporary(target: NodeId) -> Chain {
	Chain {
		path: SPath {
			root: SRoot::Temp,
			steps: SmallVec::new(),
		},
		place: None,
		outer: Vec::new(),
		values: vec![target],
	}
}

/// The values given to a variadic parameter, as arguments: each value, an
/// item of the parameter (`true`), or a spread's array, the parameter whole.
fn variadic_values(w: &Walker<'_>, values: &[NodeId]) -> SmallVec<[(Argument, bool); 1]> {
	(values.iter())
		.map(|&value| match w.view(value) {
			View::Spread(array) => (Argument::Given(array), false),
			_ => (Argument::Given(value), true),
		})
		.collect()
}

/// The callee's reads and writes of the parameter `param`, on the argument's
/// path; an `item` of a variadic parameter takes the paths below one index
/// step of the parameter, and its reads of the parameter whole.
fn param_effects(
	w: &Walker<'_>,
	call: NodeId,
	callee: &Effects,
	param: SymbolId,
	argument: &SPath,
	item: bool,
	effects: &mut Effects,
) {
	let below = |path: &SPath| match (path.steps.first(), item) {
		_ if path.root != SRoot::Param(param) => None,
		(None, _) | (_, false) => Some(append(argument, &path.steps)),
		(Some(SStep::Index(_)), true) => Some(append(argument, &path.steps[1..])),
		_ => None,
	};
	for path in callee.reads.iter().filter_map(below) {
		if w.summarize_read(&path) {
			effects.read(path);
		}
	}
	for path in callee
		.writes
		.iter()
		.filter_map(|(written, _)| below(written))
	{
		effects.write(path, call);
	}
}

/// `path` followed by `steps`.
fn append(path: &SPath, steps: &[SStep]) -> SPath {
	let mut path = path.clone();
	path.steps.extend(steps.iter().copied());
	path
}

/// Adds what a callee does outside of its parameters to `effects`.
fn merge_outside(effects: &mut Effects, callee: &Effects) {
	for read in &callee.reads {
		if !matches!(read.root, SRoot::Param(_)) {
			effects.read(read.clone());
		}
	}
	for (written, node) in &callee.writes {
		if !matches!(written.root, SRoot::Param(_)) {
			effects.write(written.clone(), *node);
		}
	}
	if effects.impure.is_none() {
		effects.impure.clone_from(&callee.impure);
	}
	if effects.requires.is_none() {
		effects.requires = callee.requires;
	}
}

/// The root of a static path named by the local `symbol`: a parameter of
/// the function being walked is its caller's argument.
fn root_of(w: &Walker<'_>, symbol: SymbolId, cx: VisitCx) -> SRoot {
	match w.a.symbols.symbol(symbol).kind {
		SymbolKind::Parameter { .. } | SymbolKind::SelfParameter
			if cx
				.function
				.is_some_and(|function| w.a.param_function(symbol) == Some(function)) =>
		{
			SRoot::Param(symbol)
		}
		_ => SRoot::Symbol(symbol),
	}
}

/// Whether a parameter receives a copy: its type is flat and it isn't
/// declared `mutates` (which receives the place).
fn is_copied(w: &Walker<'_>, symbol: SymbolId) -> bool {
	let ty = w.a.symbols.symbol(symbol).ty;
	ty.is_unset()
		|| (w.s.types.flags(ty).contains(TypeFlags::FLAT)
			&& !copies::is_mutated_param(&w.a, &w.s.types, symbol))
}

/// Whether the parameter `symbol` is seen from `function`: its own, or one
/// of a function around it that it borrows (a local function that doesn't
/// escape, `FnInfo::captures`).
fn sees_param(w: &Walker<'_>, function: NodeId, symbol: SymbolId) -> bool {
	w.a.param_function(symbol) == Some(function)
		|| w.a.function(function).is_some_and(|info| {
			!w.a.escapes.contains(&info.lambda) && info.captures.contains(&symbol)
		})
}

/// Whether the relation sides below a path are sources: the path is
/// rooted at a reactive value, below a reactive field, or at a parameter (a
/// function's, a callback's: `people.find((person) => person.bestFriend …)`),
/// whose reads of the sides are tracked wherever it runs.
fn reactive_sides(w: &Walker<'_>, path: &SPath) -> bool {
	match path.root {
		SRoot::Param(_) => true,
		SRoot::Symbol(symbol)
			if matches!(
				w.a.symbols.symbol(symbol).kind,
				SymbolKind::Parameter { .. } | SymbolKind::SelfParameter
			) =>
		{
			true
		}
		_ => w.path_is_reactive(path),
	}
}

/// A path of an implied write, its last field (a relation side) marked as a
/// source when the write is reactive.
fn mark_sides_reactive(w: &Walker<'_>, path: SPath, reactive: bool) -> SPath {
	let mut path = path;
	if reactive
		&& !w.path_is_reactive(&path)
		&& let Some(SStep::Field(name, _)) = path.steps.last().copied()
	{
		path.steps.pop();
		path.steps.push(SStep::Field(name, true));
	}
	path
}

/// The steps of the element at `index` of a value of type `ty`: an array's
/// position counted from the end designates its end, any element
/// statically; a map's negative key is a key.
fn element_steps(w: &Walker<'_>, ty: TypeId, index: NodeId) -> (SStep, ReactiveStep) {
	let literal = literal_index(w, index);
	match w.s.types.kind(w.s.types.unfold(ty)) {
		TypeKind::Collection(
			CollKind::Array
			| CollKind::InlineArray
			| CollKind::GrowingArray
			| CollKind::OrderedColumnar,
			..,
		) => (
			SStep::Index(literal.filter(|position| *position >= 0)),
			ReactiveStep::Position(index),
		),
		_ => (SStep::Index(literal), ReactiveStep::Index(index)),
	}
}

/// The value of an index node when it is an integer literal.
fn literal_index(w: &Walker<'_>, index: NodeId) -> Option<i128> {
	let ty = w.type_of(w.strip_groups(index));
	let int = w.s.types.as_int(ty)?;
	(int.min == int.max)
		.then(|| i128::try_from(int.min).ok())
		.flatten()
}

impl Walker<'_> {
	/// The static path of a flow place (a `use` alias, a `for` variable).
	fn flow_path(&self, place: crate::ids::PlaceId) -> Option<SPath> {
		let mut steps: SmallVec<[SStep; 4]> = SmallVec::new();
		let mut current = place;
		loop {
			let entry = self.places.get(current);
			let Some(parent) = entry.parent else {
				let root = match entry.root {
					PlaceRoot::Symbol(symbol) => SRoot::Symbol(symbol),
					PlaceRoot::ModuleValue(key) => SRoot::Symbol(*self.module_values.get(&key)?),
					PlaceRoot::Temporary(_) => SRoot::Temp,
				};
				steps.reverse();
				return Some(SPath { root, steps });
			};
			let step = match entry.step? {
				FlowStep::Field(name) => SStep::Field(name, false),
				FlowStep::Index(_) | FlowStep::All | FlowStep::Range(..) => SStep::Index(None),
				FlowStep::Length => SStep::Length,
				FlowStep::Size => SStep::Size,
				// the room of a collection is not a reactive source
				FlowStep::Capacity => return None,
				_ => SStep::Index(None),
			};
			steps.push(step);
			current = parent;
		}
	}
}

/// Whether calls of other files may give a function sources (D24): they may
/// call it (its file's interface lists its parameters) and it `mutates` a
/// parameter. Asked by the callers (`external_places`)
/// and for the receivers (`finish_receivers`).
fn given_by_other_files(
	interface: &crate::modules::Interface,
	declaration: NodeId,
	types: &crate::types::TypeStore,
	sig: crate::ids::SigId,
) -> bool {
	let sig = types.sig(sig);
	// a method's `sig.params` leaves out `self`, which the paths count
	let parameter = |&path: &crate::ids::PathId| {
		matches!(
			types.path_data(path).0.root,
			PathRoot::Param(_) | PathRoot::SelfParam
		)
	};
	interface.parameters.contains_key(&declaration)
		&& types.effects(sig.effects).0.iter().any(parameter)
}
