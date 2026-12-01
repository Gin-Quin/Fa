//! Copies and moves (advanced brief §6.2): the last use of a local that is
//! a copy (`let b = a`, `x = a`, `return a`, `items.push(a)`) can move the
//! value instead, since nothing reads it afterwards. The backends read the
//! `MOVE` flag of the read: native code skips the copy and the drop of the
//! source, JavaScript skips the copy (D15).
//!
//! Last use is a control-flow property, not the last textual occurrence:
//! a store of a whole `let` or `mutable` binding, or of a parameter whose
//! type the function consumes (a task: its caller moved it in), whose copy
//! copies memory or which can't be copied (a task, a resource), moves it when no later
//! event of its body, on any path, reads it (`graph.rs`): a branch, a loop
//! back edge, a `return`, a failure edge to a `catch`, a call that borrows
//! its earlier arguments until it finishes. A use through a `use` alias,
//! and a call of a local function that captures the local, are uses of it.
//!
//! A binding read by code that runs later is in use until the end of its
//! scope, so no read of it moves (`read_later`): what an escaping closure,
//! a local function used as a value, a started block or call, or a `watch`
//! body captures, and a module-level value read by any function body.

mod graph;

use rustc_hash::FxHashMap;
use smallvec::{SmallVec, smallvec};

use self::graph::Graph;
use crate::analysis::NodeFlags;
use crate::check::Walker;
use crate::ids::{NodeId, PlaceId, ScopeId, SymbolId, TypeId};
use crate::symbols::{Resolution, SymbolKind};
use crate::syntax::{NodeList, View};
use crate::types::TypeKind;

impl Walker<'_> {
	/// Records a use of a local at a node (a read or a write of its name, or
	/// through an alias of a place below it, or a call of a local function).
	fn note_use(&mut self, n: NodeId, symbol: SymbolId) {
		// only a local a store may move is tracked (a type not inferred yet,
		// read by a function above the declaration, may be one)
		if !self.a.symbols.symbol(symbol).ty.is_unset() && !self.may_move(symbol) {
			return;
		}
		// a module-level value is not captured: the function reads it when it runs
		if !self.body.functions.is_empty() && self.is_module_level(symbol) {
			self.read_later.insert(symbol);
		}
		let reads = self.move_reads.entry(n).or_default();
		if !reads.contains(&symbol) {
			reads.push(symbol);
		}
	}

	/// A value node in a copy position: the value of a `let`/`mutable`, of
	/// an assignment, of a `return`, an item stored by `push`/`add`.
	pub(crate) fn note_copy_site(&mut self, value: NodeId) {
		self.for_each_stored_result(value, |walker, result| {
			// a value that can't be copied is taken (foreign.rs); a worker's
			// handle is shared by a copy, and moves where `move_handles` says
			walker.consume_result(result, false);
			walker.copy_sites.insert(result);
		});
	}

	/// The fields and items of a literal (an object, a member of a union, an
	/// array, a tuple), once checked: each is stored like the value of a
	/// `let`, and takes what it holds that can't be copied. A later
	/// sibling that reads or writes the source is a later use (`graph.rs`).
	pub(crate) fn note_literal_stores(&mut self, items: NodeList<'_>) {
		let values: SmallVec<[NodeId; 8]> = items
			.iter()
			.filter_map(|item| match self.view(item) {
				View::Assignment { value, .. } => value,
				View::Function { .. } | View::TypeDecl { .. } | View::Spread(_) => None,
				_ => Some(item),
			})
			.collect();
		for (index, &value) in values.iter().enumerate() {
			let consumed = self.body.flow.consumed.len();
			let fields = self.body.flow.moved_fields.len();
			self.note_copy_site(value);
			// the items are stored in the order they are written: a later
			// one can't use what this one took
			let mut taken: SmallVec<[PlaceId; 2]> = (self.body.flow.moved_fields[fields..].iter())
				.map(|&(place, _)| place)
				.collect();
			for index in consumed..self.body.flow.consumed.len() {
				let symbol = self.body.flow.consumed[index].0;
				taken.push(self.places.symbol(symbol));
			}
			if taken.is_empty() {
				continue;
			}
			for &later in &values[index + 1..] {
				if let Some(read) = self.use_of_places(later, &taken) {
					let text = self.tree.text(read.index()).to_string();
					let message = format!(
						"`{text}` is used after the item on line {} took it: the items of a literal are stored in the order they are written, and its value can't be copied; use it before that item",
						self.line_of(value)
					);
					let diagnostic = self.diagnostic(
						&crate::diagnostics::codes::advanced::MEM002,
						read,
						message,
					);
					self.report_flow(diagnostic);
				}
			}
		}
	}

	/// The first node of `node` that uses one of `places`, a part of one or
	/// a whole holding one; a field access designating another place is not.
	fn use_of_places(&mut self, node: NodeId, places: &[PlaceId]) -> Option<NodeId> {
		if matches!(
			self.view(node),
			View::Name(_) | View::Access { .. } | View::OptionalAccess { .. }
		) {
			let designated = self.places_of(node);
			let overlaps = designated.iter().any(|&place| {
				places.iter().any(|&taken| {
					self.places.is_at_or_below(place, taken)
						|| self.places.is_at_or_below(taken, place)
				})
			});
			if overlaps {
				return Some(node);
			}
			if !designated.is_empty() {
				return None;
			}
		}
		let tree = std::sync::Arc::clone(&self.tree);
		crate::syntax::children(&tree, node).find_map(|child| self.use_of_places(child, places))
	}

	/// Visits the values a stored value may result in, each stored as if
	/// written in its place: the results of a conditional, a block or a loop
	/// (`result_inputs`), at any depth, except what the checker found
	/// unreachable (`UNREACHABLE`, on a group as on its value); itself for
	/// any other value.
	pub(crate) fn for_each_stored_result(
		&mut self,
		value: NodeId,
		mut visit: impl FnMut(&mut Self, NodeId),
	) {
		let mut pending: SmallVec<[NodeId; 4]> = smallvec![value];
		while let Some(node) = pending.pop() {
			if self.a.has_flags(node, NodeFlags::UNREACHABLE) {
				continue;
			}
			match crate::lower::copies::result_inputs(&self.tree, &self.a, node) {
				Some(inputs) => pending.extend(inputs),
				None => visit(self, node),
			}
		}
	}

	/// The use of a name node: a local itself, or the place an alias designates.
	pub(crate) fn note_name_use(&mut self, n: NodeId, symbol: SymbolId) {
		let kind = self.a.symbols.symbol(symbol).kind;
		match kind {
			SymbolKind::Let | SymbolKind::Mutable | SymbolKind::Parameter { .. } => {
				self.note_use(n, symbol)
			}
			SymbolKind::Use | SymbolKind::MutableUse | SymbolKind::LoopVariable { copy: false } => {
				// every place it may designate here (a `reuse` on one branch only)
				let places = self.symbol_places(symbol);
				for place in places {
					if let Some(root) = self.place_symbol(place)
						&& root != symbol
					{
						// a read through the alias is not a copy of the root
						self.note_use(n, root);
					}
				}
			}
			SymbolKind::Function => {
				// a local function reads what it captures when it runs
				if let Some(declaration) = self.direct_function(symbol)
					&& let Some(info) = self.a.functions.get(&declaration)
				{
					// used as a value: it may run at any later point
					let value = self.callee_name_node != Some(n);
					for capture in info.captures.clone() {
						self.note_use(n, capture);
						if value {
							self.read_later.insert(capture);
						}
					}
				}
			}
			_ => {}
		}
	}

	/// What a closure that runs later captures (an escaping lambda, a started
	/// block, a `watch` body): read when it runs, never moved.
	pub(crate) fn note_read_later(&mut self, captures: &[SymbolId]) {
		self.read_later.extend(captures.iter().copied());
	}

	/// At the end of the walk: the `MOVE` flag on each store of a whole
	/// local that no later event of its body reads.
	pub(crate) fn finish_moves(&mut self) {
		let (mut bodies, parameters) = self.move_bodies();
		while let Some(body) = bodies.pop() {
			let owned = parameters.get(&body).map_or(&[][..], Vec::as_slice);
			let graph = Graph::build(self, body, owned);
			bodies.extend(graph.tests.iter().copied());
			let sources: Vec<(NodeId, usize, SymbolId)> = graph
				.stores
				.iter()
				.filter_map(|&(value, event)| {
					let symbol = self.move_source(value)?;
					graph
						.defined
						.contains(&symbol)
						.then_some((value, event, symbol))
				})
				.collect();
			if sources.is_empty() {
				continue;
			}
			let mut symbols: Vec<SymbolId> = sources.iter().map(|source| source.2).collect();
			symbols.sort_unstable();
			symbols.dedup();
			let liveness = graph.liveness(symbols);
			for (value, event, symbol) in sources {
				if !graph.read_after(&liveness, event, symbol) {
					self.set_flag(value, NodeFlags::MOVE);
				}
			}
		}
	}

	/// The bodies that have their own control flow: the module, each
	/// function that declares a local a store may move, each parameter
	/// default, started block and `watch` body (the tests come with the
	/// graph that declares them); and the parameters a store may move, by
	/// the body of their function.
	fn move_bodies(&self) -> (Vec<NodeId>, FxHashMap<NodeId, Vec<SymbolId>>) {
		let mut bodies = vec![NodeId::new(self.tree.root)];
		let functions: FxHashMap<ScopeId, NodeId> = self
			.a
			.functions
			.values()
			.map(|info| (info.scope, info.body))
			.collect();
		let mut parameters: FxHashMap<NodeId, Vec<SymbolId>> = FxHashMap::default();
		for &value in &self.copy_sites {
			let Some(symbol) = self.move_source(value) else {
				continue;
			};
			// the innermost function whose scope holds the declaration
			let data = self.a.symbols.symbol(symbol);
			let mut scope = Some(data.scope);
			while let Some(current) = scope {
				if let Some(&body) = functions.get(&current) {
					bodies.push(body);
					if matches!(data.kind, SymbolKind::Parameter { .. }) {
						parameters.entry(body).or_default().push(symbol);
					}
					break;
				}
				scope = self.a.symbols.scope(current).parent;
			}
		}
		for info in self.a.functions.values() {
			bodies.extend(info.params.iter().filter_map(|param| param.default));
		}
		bodies.extend(self.a.starts.values().filter_map(|info| info.block));
		bodies.extend(self.a.watches.values().map(|info| info.body));
		bodies.sort_unstable();
		bodies.dedup();
		(bodies, parameters)
	}

	/// The binding a stored name reads whole, when it may be moved
	/// (`may_move`): not read later.
	fn move_source(&self, value: NodeId) -> Option<SymbolId> {
		if !matches!(self.view(value), View::Name(_)) {
			return None;
		}
		let Resolution::Local(symbol) = self.a.resolution(value) else {
			return None;
		};
		(self.may_move(symbol) && !self.read_later.contains(&symbol)).then_some(symbol)
	}

	/// Whether a store may move a binding: its function owns it (a `let`, a
	/// `mutable`, or a parameter whose type the function consumes,
	/// `TypeStore::consumes_parameter`: its caller moved it in), and its
	/// type's copy copies memory, or it can't be copied at all
	/// (`TypeStore::owns_unique`: the move is the only way the value leaves),
	/// or it owns a type parameter's value, which may be either.
	fn may_move(&self, symbol: SymbolId) -> bool {
		let data = self.a.symbols.symbol(symbol);
		let owned = match data.kind {
			SymbolKind::Let | SymbolKind::Mutable => true,
			SymbolKind::Parameter { .. } => self.s.types.consumes_parameter(data.ty),
			_ => false,
		};
		owned
			&& (self.owns_memory(data.ty)
				|| self.s.types.owns_unique(data.ty)
				|| self.may_own_memory(data.ty))
	}

	/// Whether a type owns a type parameter's value, which may own memory
	/// or be unique: the worst case of every instantiation.
	fn may_own_memory(&self, ty: TypeId) -> bool {
		self.s
			.types
			.flags(ty)
			.contains(crate::types::TypeFlags::HAS_PARAM)
			&& self.s.types.ownership(ty) == crate::types::Ownership::Dependent
	}

	/// Whether copying a value of this type copies memory (a collection, a
	/// string, an object or a union holding one): a move saves that.
	fn owns_memory(&self, ty: TypeId) -> bool {
		match self.s.types.kind(ty) {
			// a string literal type holds a string (`let s: "+" | "-" = c`); a
			// node of a recursive type holds its children
			TypeKind::Collection(..)
			| TypeKind::String
			| TypeKind::StringLit(_)
			| TypeKind::Tuple(_)
			| TypeKind::Rec(_) => true,
			// an object: a JavaScript object, or fields that may own memory
			TypeKind::Object(_) => true,
			TypeKind::Union(list) => self
				.s
				.types
				.list_items(list)
				.iter()
				.any(|&member| self.owns_memory(member)),
			TypeKind::NamedUnion(..) | TypeKind::Member(..) => true,
			_ => false,
		}
	}
}
