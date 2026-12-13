//! Copies and moves (advanced brief §6.2): the last use of a local that is
//! a copy (`let b = a`, `x = a`, `return a`, `items.push(a)`) can move the
//! value instead, since nothing reads it afterwards.
//!
//! Last use is a control-flow property, not the last textual occurrence:
//! a store of a whole `let` or `mutable` binding (including `View::Destructuring`
//! bindings of copyable types), or of a parameter whose type the function
//! consumes (a task: its caller moved it in), whose copy copies memory or which
//! can't be copied (a task, a resource), moves it when no later event of its
//! body, on any path, reads it (`graph.rs`): a branch, a loop back edge, a
//! `return`, a failure edge to a `catch`, a call that borrows its earlier
//! arguments until it finishes. A use through a `use` alias or a `when ... as`
//! `PatternBinding`, and a call of a local function that captures the local (or
//! an alias of it), are uses of it.
//!
//! Two facts are published through `fa_analyzer::lower::copies`:
//! - `NodeFlags::MOVE` (`copies::is_move`): an exclusive logical move valid on
//!   every backend (including JavaScript). Never set on a binding in
//!   `read_later` or `shared_bindings`.
//! - `NodeFlags::STORAGE_MOVE` (`copies::is_storage_move`): an independent-
//!   storage move valid on backends where every `let`, `View::Destructuring`
//!   binding and escaping `View::Lambda` capture owns its own copy (LLVM).
//!   Never set on a unique value or a binding in `borrowing_read_later`.
//! - `Analysis::shared_bindings` (`copies::is_shared`): bindings whose
//!   JavaScript runtime object may be shared with another binding or closure
//!   (computed in O(V + E) time by worklist propagation).

mod graph;

use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::{SmallVec, smallvec};

use self::graph::Graph;
use crate::analysis::{Argument, Callee, NodeFlags, PatternBinding};
use crate::check::Walker;
use crate::diagnostics::codes::advanced::{MEM003, MEM004};
use crate::flow::Step;
use crate::ids::{NodeId, PlaceId, ScopeId, SymbolId, TypeId};
use crate::lower::copies::{
	PlaceRoot, element_view, is_mutable_root, result_inputs, root as place_root_of,
	value_place_root,
};
use crate::symbols::{Resolution, SymbolKind};
use crate::syntax::{BindingKind, NodeList, View};
use crate::types::{Ownership, TypeKind};

type PatternDefaultEntry = (SmallVec<[SymbolId; 4]>, NodeId);

impl Walker<'_> {
	/// Resolves a binding during the walk to the movable owner root local(s) it
	/// designates using the active point-of-use `symbol_places` and
	/// `pattern_binding_roots` (a reference parameter, `item: Item in items`,
	/// by the owners its reference is bound to).
	pub(crate) fn owner_roots(&mut self, symbol: SymbolId) -> SmallVec<[SymbolId; 2]> {
		let mut roots: SmallVec<[SymbolId; 2]> = SmallVec::new();
		let mut visited_aliases: SmallVec<[SymbolId; 4]> = SmallVec::new();
		let mut pending: SmallVec<[SymbolId; 4]> = smallvec![symbol];
		while let Some(current) = pending.pop() {
			let kind = self.a.symbols.symbol(current).kind;
			match kind {
				SymbolKind::Use
				| SymbolKind::MutableUse
				| SymbolKind::LoopVariable { copy: false } => {
					if visited_aliases.contains(&current) {
						continue;
					}
					visited_aliases.push(current);
					for place in self.symbol_places(current) {
						if let Some(root) = self.place_symbol(place)
							&& root != current
						{
							pending.push(root);
						}
					}
				}
				SymbolKind::PatternBinding => {
					if visited_aliases.contains(&current) {
						continue;
					}
					visited_aliases.push(current);
					if let Some(subject_roots) = self.pattern_binding_roots.get(&current) {
						for &root in subject_roots {
							pending.push(root);
						}
					}
				}
				// a reference parameter (`item: Item in items`): its owners
				SymbolKind::Parameter { .. }
					if let Some(state) = self.body.flow.ref_state(current)
						&& !self.facts.refs.get(state).bounds.is_empty() =>
				{
					let owners: SmallVec<[PlaceId; 2]> = (self.facts.refs.get(state).bounds)
						.iter()
						.map(|bound| bound.place)
						.collect();
					for owner in owners {
						match self.place_symbol(owner) {
							Some(root) if root != current => pending.push(root),
							_ if !roots.contains(&current) => roots.push(current),
							_ => {}
						}
					}
				}
				_ => {
					if !roots.contains(&current) {
						roots.push(current);
					}
				}
			}
		}
		roots
	}

	/// Post-walk owner root resolution for sharing analysis, reading the
	/// monotonic `alias_all_roots` and `pattern_binding_roots` maps.
	fn historical_owner_roots(&self, symbol: SymbolId) -> SmallVec<[SymbolId; 2]> {
		let mut roots: SmallVec<[SymbolId; 2]> = SmallVec::new();
		let mut visited_aliases: SmallVec<[SymbolId; 4]> = SmallVec::new();
		let mut pending: SmallVec<[SymbolId; 4]> = smallvec![symbol];
		while let Some(current) = pending.pop() {
			let kind = self.a.symbols.symbol(current).kind;
			match kind {
				SymbolKind::Use
				| SymbolKind::MutableUse
				| SymbolKind::LoopVariable { copy: false } => {
					if visited_aliases.contains(&current) {
						continue;
					}
					visited_aliases.push(current);
					if let Some(historical) = self.alias_all_roots.get(&current) {
						for &root in historical {
							pending.push(root);
						}
					}
				}
				SymbolKind::PatternBinding => {
					if visited_aliases.contains(&current) {
						continue;
					}
					visited_aliases.push(current);
					if let Some(subject_roots) = self.pattern_binding_roots.get(&current) {
						for &root in subject_roots {
							pending.push(root);
						}
					}
				}
				_ => {
					if !roots.contains(&current) {
						roots.push(current);
					}
				}
			}
		}
		roots
	}

	/// Accumulates the point-of-use owner roots designated by a reference alias
	/// (`use`, `reuse`, `for`) so post-walk sharing analysis never loses an
	/// earlier `reuse` target.
	pub(crate) fn note_alias_places(&mut self, symbol: SymbolId, places: &[PlaceId]) {
		let mut resolved: SmallVec<[SymbolId; 2]> = SmallVec::new();
		for &place in places {
			if let Some(root) = self.place_symbol(place)
				&& root != symbol
			{
				for owner in self.owner_roots(root) {
					if owner != symbol && !resolved.contains(&owner) {
						resolved.push(owner);
					}
				}
			}
		}
		if resolved.is_empty() {
			return;
		}
		let entry = self.alias_all_roots.entry(symbol).or_default();
		for root in resolved {
			if !entry.contains(&root) {
				entry.push(root);
			}
		}
	}

	/// Records the subject's local owner roots for every `SymbolKind::PatternBinding`
	/// declared by a `when ... as` arm binding (whole name, object fields, tuple).
	pub(crate) fn note_pattern_binding_roots(&mut self, binding: NodeId, subject: NodeId) {
		let (has_root, subject_roots) = self.collect_walk_place_roots(subject);
		if !has_root || subject_roots.is_empty() {
			return;
		}
		let mut bound: SmallVec<[SymbolId; 4]> = SmallVec::new();
		let subject_places = self.places_of(subject);
		for item in crate::lower::when::arm_bindings(&self.tree, &self.a, binding) {
			bound.push(item.symbol);
			// the place it designates: the subject, or the field it reads
			let field = item
				.field
				.map(|name| Step::Field(self.s.types.syms.intern(self.tree.name(name))));
			let places: Vec<PlaceId> = (subject_places.iter())
				.map(|&place| field.map_or(place, |step| self.places.child(place, step)))
				.collect();
			if !places.is_empty() {
				self.pattern_binding_places.insert(item.symbol, places);
			}
		}
		// Tuple pattern bindings (`Shape.Segment as (a, b)`) publish `PatternInfo`:
		// each designates a part of the subject (the whole subject, here)
		if bound.is_empty() {
			self.collect_pattern_symbols(binding, &mut bound);
			if !subject_places.is_empty() {
				for &symbol in &bound {
					self.pattern_binding_places
						.insert(symbol, subject_places.clone());
				}
			}
		}
		for symbol in bound {
			let entry = self.pattern_binding_roots.entry(symbol).or_default();
			for &root in &subject_roots {
				if root != symbol && !entry.contains(&root) {
					entry.push(root);
				}
			}
		}
	}

	/// Snapshots the point-of-use owner roots captured by `lambda` (`finish_captures`).
	/// Accumulates monotonically so repeated walks never lose an earlier root.
	pub(crate) fn note_lambda_captures(&mut self, lambda: NodeId, captures: &[SymbolId]) {
		let mut resolved: SmallVec<[SymbolId; 2]> = SmallVec::new();
		for &capture in captures {
			for root in self.owner_roots(capture) {
				if !resolved.contains(&root) {
					resolved.push(root);
				}
			}
		}
		if resolved.is_empty() {
			return;
		}
		let entry = self.lambda_capture_roots.entry(lambda).or_default();
		for root in resolved {
			if !entry.contains(&root) {
				entry.push(root);
			}
		}
	}

	/// Records a use of a local at a node (a read or a write of its name, or
	/// through an alias of a place below it, or a call of a local function).
	fn note_use(&mut self, n: NodeId, symbol: SymbolId) {
		// only a local a store may move is tracked (a type not inferred yet,
		// read by a function above the declaration, may be one)
		if !self.a.symbols.symbol(symbol).ty.is_unset() && !self.may_move(symbol) {
			return;
		}
		// a module-level value is not captured: the function reads it when it runs
		if let Some(function) = self.body.functions.first()
			&& self.is_module_level(symbol)
		{
			self.pin(symbol, Some(function.node));
		}
		let reads = self.move_reads.entry(n).or_default();
		if !reads.contains(&symbol) {
			reads.push(symbol);
			if let TypeKind::Collection(_, item, _) =
				self.s.types.kind(self.a.symbols.symbol(symbol).ty)
				&& matches!(self.s.types.kind(item), TypeKind::Task(..))
			{
				self.tasks.array_uses.entry(symbol).or_default().push(n);
			}
		}
	}

	/// A value node in a copy position: the value of a `let`/`mutable`, of
	/// an assignment, of a `return`, an item stored by `push`/`add`.
	pub(crate) fn note_copy_site(&mut self, value: NodeId) {
		self.for_each_stored_result(value, true, |walker, result| {
			// a value that can't be copied is taken (foreign.rs); a worker's
			// handle is shared by a copy, and moves where `move_handles` says
			walker.consume_result(result, false);
			walker.copy_sites.insert(result);
		});
	}

	/// A concrete copyable owning operand materialized by native lowering
	/// (an unstored `??` operand): eligible for `STORAGE_MOVE` only (never
	/// logical `MOVE`, never consumes unique values, never enters `copied_params`).
	pub(crate) fn note_storage_move_site(&mut self, value: NodeId) {
		let node = self.strip_groups(value);
		if self.a.has_flags(node, NodeFlags::UNREACHABLE) {
			return;
		}
		let ty = self.a.type_of(node);
		if self.owns_memory(ty) && !self.s.types.owns_unique(ty) && !self.may_own_memory(ty) {
			self.storage_only_sites.insert(node);
		}
	}

	/// The fields and items of a literal (an object, a member of a union, an
	/// array, a tuple), once checked: each is stored like the value of a
	/// `let`, and takes what it holds that can't be copied. A later
	/// sibling that reads or writes the source is a later use (`graph.rs`).
	pub(crate) fn note_literal_stores(&mut self, items: NodeList<'_>) {
		for item in items.iter() {
			if let View::Spread(source) = self.view(item) {
				self.copy_spread(source);
			}
		}
		let values: SmallVec<[NodeId; 8]> = items
			.iter()
			.filter_map(|item| match self.view(item) {
				View::Assignment { value, .. } => value,
				View::Function { .. } | View::TypeDecl { .. } | View::Spread(_) => None,
				_ => Some(item),
			})
			.collect();
		self.note_ordered_stores(&values, ("item", "the items of a literal are stored"));
	}

	/// Values stored in the order they are written (the items of a literal,
	/// the arguments of a detached `start`): each takes what it holds that
	/// can't be copied, and a later one can't use what an earlier one took.
	/// `(value, rule)` name them in the diagnostic.
	pub(crate) fn note_ordered_stores(
		&mut self,
		values: &[NodeId],
		(value_name, rule): (&str, &str),
	) {
		for (index, &value) in values.iter().enumerate() {
			let mark = self.taken_mark();
			self.note_copy_site(value);
			let taken = self.taken_since(mark);
			if taken.is_empty() {
				continue;
			}
			for &later in &values[index + 1..] {
				if let Some(read) = self.use_of_places(later, &taken) {
					let text = self.tree.text(read.index()).to_string();
					let message = format!(
						"`{text}` is used after the {value_name} on line {} took it: {rule} in the order they are written, and its value can't be copied; use it before that {value_name}",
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

	/// After a call: a function it runs (its callee, a function given to
	/// it, a lambda written as an argument) runs inside it, after the call
	/// evaluated and took its arguments, so what it reads of a value taken in
	/// the call (an argument it consumes, `reduce`'s initial value, what an
	/// argument's evaluation took) is a read after a move (`MEM002`),
	/// whatever the positions of the arguments; so is a local it reaches
	/// through a local function it calls, by the locals they capture.
	pub(crate) fn refuse_reads_after_taking(&mut self, call: NodeId) {
		let span = self.span(call);
		let within = |walker: &Self, node: NodeId| {
			let inner = walker.span(node);
			span.start <= inner.start && inner.end <= span.end
		};
		let mut taken: SmallVec<[(PlaceId, NodeId); 2]> = (self.body.flow.moved_fields.iter())
			.filter(|&&(_, node)| within(self, node))
			.copied()
			.collect();
		for index in 0..self.body.flow.consumed.len() {
			let (symbol, node) = self.body.flow.consumed[index];
			if within(self, node) {
				taken.push((self.places.symbol(symbol), node));
			}
		}
		let (false, Some(info), View::Call { callee, .. }) = (
			taken.is_empty() || !self.body.flow.reachable,
			self.a.calls.get(&call).cloned(),
			self.view(call),
		) else {
			return;
		};
		let mut functions = self.called_closures(callee, &info);
		for argument in &info.arguments {
			let values = match argument {
				Argument::Given(value) => std::slice::from_ref(value),
				Argument::Variadic(values) => values.as_slice(),
				_ => &[],
			};
			let lambdas = (values.iter().map(|&value| self.strip_groups(value)))
				.filter(|&value| matches!(self.view(value), View::Lambda { .. }));
			functions.extend(lambdas.collect::<SmallVec<[NodeId; 2]>>());
		}
		for (place, value) in taken {
			for &function in &functions {
				// the callee evaluates only the defaults its call doesn't give
				let arguments = match info.callee {
					Callee::Function(declaration) if declaration == function => &info.arguments[..],
					Callee::Value if self.strip_groups(callee) == function => &info.arguments[..],
					_ => &[],
				};
				let read = self.read_when_run(function, place, arguments).or_else(|| {
					let reached = self.called_captures.get(&function)?;
					reached.iter().find_map(|&(symbol, _)| {
						let captured = self.places.symbol_place(symbol)?;
						self.places
							.is_at_or_below(place, captured)
							.then_some(function)
					})
				});
				let Some(read) = read else {
					continue;
				};
				if !self.reported_once.insert((call, "MEM002")) {
					return;
				}
				let text = match read == function {
					true => "a local function it calls".to_string(),
					false => format!("`{}`", self.tree.text(read.index())),
				};
				let message = format!(
					"{text} reads `{}`, which this call took: a function the call runs (a lambda given to it, a local function) runs after the call took its arguments, and that value can't be copied; read what you need before the call (`let`), or give the call another value",
					self.tree.text(value.index())
				);
				let diagnostic =
					self.diagnostic(&crate::diagnostics::codes::advanced::MEM002, read, message);
				self.report_flow(diagnostic);
				return;
			}
		}
	}

	/// The first read of `place` (as [`Self::use_of_places`]) in what a run
	/// of `function` (a lambda or a local function's declaration) executes:
	/// its body, the defaults of the parameters `arguments` doesn't give
	/// (every default when they are unknown), and a local function declared
	/// in it only once that code names it; never what the checker found
	/// unreachable (`UNREACHABLE`).
	fn read_when_run(
		&mut self,
		function: NodeId,
		place: PlaceId,
		arguments: &[Argument],
	) -> Option<NodeId> {
		let lambda = match self.view(function) {
			View::Function { value, .. } => value,
			_ => function,
		};
		let View::Lambda { signature, body } = self.view(lambda) else {
			return self.use_of_places(function, &[place]);
		};
		let known = arguments.len() == signature.parameters.len();
		let mut pending: SmallVec<[NodeId; 8]> = smallvec![body];
		for (index, parameter) in signature.parameters.iter().enumerate() {
			if !(known && matches!(arguments[index], Argument::Given(_) | Argument::Receiver(_))) {
				pending.push(parameter);
			}
		}
		let tree = std::sync::Arc::clone(&self.tree);
		let mut declared: SmallVec<[NodeId; 2]> = SmallVec::new();
		let mut named: SmallVec<[SymbolId; 4]> = SmallVec::new();
		loop {
			while let Some(node) = pending.pop() {
				if self.a.has_flags(node, NodeFlags::UNREACHABLE) {
					continue;
				}
				match self.view(node) {
					View::Function { .. } => declared.push(node),
					View::Name(_) | View::Access { .. } | View::OptionalAccess { .. } => {
						if let Resolution::Local(symbol) = self.a.resolution(node) {
							named.push(symbol);
						}
						match self.designates_places(node, &[place]) {
							Some(true) => return Some(node),
							Some(false) => {}
							None => pending.extend(crate::syntax::children(&tree, node)),
						}
					}
					_ => pending.extend(crate::syntax::children(&tree, node)),
				}
			}
			let index = declared.iter().position(|&declaration| {
				let View::Function { value, .. } = self.view(declaration) else {
					return false;
				};
				(self.a.functions.get(&value))
					.and_then(|info| info.symbol)
					.is_some_and(|symbol| named.contains(&symbol))
			})?;
			if let View::Function { value, .. } = self.view(declared.swap_remove(index)) {
				pending.push(value);
			}
		}
	}

	/// Where [`Self::taken_since`] starts: what the flow has taken so far.
	pub(crate) fn taken_mark(&self) -> (usize, usize) {
		(
			self.body.flow.consumed.len(),
			self.body.flow.moved_fields.len(),
		)
	}

	/// The places taken since `mark`: the fields moved out, and the values
	/// consumed whole.
	pub(crate) fn taken_since(
		&mut self,
		(consumed, fields): (usize, usize),
	) -> SmallVec<[PlaceId; 2]> {
		let mut taken: SmallVec<[PlaceId; 2]> = (self.body.flow.moved_fields[fields..].iter())
			.map(|&(place, _)| place)
			.collect();
		for index in consumed..self.body.flow.consumed.len() {
			taken.push(self.places.symbol(self.body.flow.consumed[index].0));
		}
		taken
	}

	/// `...source` in a literal copies what its source holds (its items, its
	/// fields), as `copy source` does: `MEM003` for a value that can't be
	/// copied, and a generic body copies its type parameters.
	pub(crate) fn copy_spread(&mut self, source: NodeId) {
		let ty = self.a.type_of(source);
		// a collection gives its items; an object the public data fields the
		// spread brings (spreads.rs), never its private fields nor its `destroy`
		let copied: SmallVec<[TypeId; 4]> = match self.iteration_item(ty) {
			Some(item) => smallvec![item],
			None => (self.spread_source_fields(ty).iter())
				.map(|field| field.ty)
				.collect(),
		};
		let mut unique = false;
		for ty in copied {
			unique |= self.copies_unique(source, ty);
		}
		if !unique || !self.body.flow.reachable {
			return;
		}
		let text = self.tree.text(source.index()).to_string();
		let message = format!(
			"`...{text}` copies what `{text}` holds, which owns a Task or a resource and can't be copied: move the whole value instead (`let other = {text}`), or take out what you need (a field, `{text}.pop()`, `{text}.take(…)`)"
		);
		let diagnostic = self.diagnostic(
			&crate::diagnostics::codes::advanced::MEM003,
			source,
			message,
		);
		self.report_flow(diagnostic);
	}

	/// A built-in that copies values held by its
	/// source (`builtins::effects::copies_items`: `Array.from`, `filter`,
	/// `sort`, …) copies them, as `copy` does: `MEM003` for items that can't
	/// be copied, and a generic body copies its type parameters.
	pub(crate) fn copy_built_items(&mut self, call: NodeId, ty: TypeId) {
		let Some(crate::analysis::Callee::Builtin(builtin)) =
			self.a.calls.get(&call).map(|info| info.callee)
		else {
			return;
		};
		let path = crate::builtins::get(builtin).path;
		// `toArray` and `find` take the items a `map` makes: they are not copied
		if matches!(path, "Iterator#toArray" | "Iterator#find")
			&& let View::Call { callee, .. } = self.view(call)
			&& let Some(receiver) = self.callee_receiver_node(callee)
			&& crate::lower::copies::made_by_map(&self.tree, &self.a, receiver)
		{
			return;
		}
		if !crate::builtins::effects::copies_items(path)
			|| !self.copies_unique(call, ty)
			|| !self.body.flow.reachable
		{
			return;
		}
		let text = self.tree.text(call.index()).to_string();
		let way_out = if path.starts_with("Pointer#") {
			"borrow the value through `pointer.value` instead"
		} else if path == "Iterator#find" {
			"read the item where it is (a `for` loop over the collection, with `break`), or take it out (`pop`, `take`)"
		} else if path == "Iterator#toArray" {
			"map the items (`.map(…)` owns what its callback returns), or take them out (`pop`, `take`)"
		} else {
			"move the whole collection instead, change it in place (`deleteWhere`, `sortInPlace`, `reverseInPlace`), or take the items out (`pop`, `take`)"
		};
		let message = format!(
			"`{text}` copies values held by its source, which own a Task or a resource and can't be copied: {way_out}"
		);
		let diagnostic =
			self.diagnostic(&crate::diagnostics::codes::advanced::MEM003, call, message);
		self.report_flow(diagnostic);
	}

	/// The first node of `node` that uses one of `places`, a part of one or
	/// a whole holding one (a local function, what it captures); a field
	/// access designating another place is not.
	pub(crate) fn use_of_places(&mut self, node: NodeId, places: &[PlaceId]) -> Option<NodeId> {
		if self.captures_places(node, places) {
			return Some(node);
		}
		match self.designates_places(node, places) {
			Some(true) => Some(node),
			Some(false) => None,
			None => {
				let tree = std::sync::Arc::clone(&self.tree);
				crate::syntax::children(&tree, node)
					.find_map(|child| self.use_of_places(child, places))
			}
		}
	}

	/// Whether `node`, a name or a field access designating storage, uses
	/// one of `places` (a part of one or a whole holding one); `None` when it
	/// designates none: its children tell.
	fn designates_places(&mut self, node: NodeId, places: &[PlaceId]) -> Option<bool> {
		if !matches!(
			self.view(node),
			View::Name(_) | View::Access { .. } | View::OptionalAccess { .. }
		) {
			return None;
		}
		let designated = self.places_of(node);
		let overlaps = designated.iter().any(|&place| {
			places.iter().any(|&taken| {
				self.places.is_at_or_below(place, taken) || self.places.is_at_or_below(taken, place)
			})
		});
		(overlaps || !designated.is_empty()).then_some(overlaps)
	}

	/// Whether `node` names a local function capturing one of `places` or
	/// what holds one (it reads them when it runs).
	fn captures_places(&mut self, node: NodeId, places: &[PlaceId]) -> bool {
		let Some(symbol) = self.read_local(node) else {
			return false;
		};
		if self.a.symbols.symbol(symbol).kind != SymbolKind::Function {
			return false;
		}
		let Some(info) =
			(self.direct_function(symbol)).and_then(|function| self.a.functions.get(&function))
		else {
			return false;
		};
		for capture in info.captures.clone() {
			for root in self.owner_roots(capture) {
				let place = self.places.symbol(root);
				if places
					.iter()
					.any(|&taken| self.places.is_at_or_below(taken, place))
				{
					return true;
				}
			}
		}
		false
	}

	/// Only retained fields cross a resource boundary. An omitted resource
	/// drops whole and an unchanged one can move with the record.
	fn narrows_resource(&self, source: TypeId, target: TypeId) -> Result<bool, &'static str> {
		let types = &self.s.types;
		if source == target
			|| !matches!(
				types.kind(types.unfold(source)),
				TypeKind::Object(_) | TypeKind::Union(_)
			)
			|| !types.contains_resource(source)
		{
			return Ok(false);
		}
		let mut pending: SmallVec<[_; 4]> = smallvec![(source, target)];
		let mut seen = FxHashSet::default();
		while let Some((from, to)) = pending.pop() {
			if !seen.insert((from, to)) {
				continue;
			}
			let kept = types.union_members(&to);
			for &variant in types.union_members(&from) {
				let item = types.unfold(variant);
				if kept.iter().any(|&other| types.unfold(other) == item) {
					continue;
				}
				if variant != item
					&& [from, to].into_iter().any(|ty| {
						types.union_members(&ty).len() > 1 + usize::from(self.has_none(ty))
					})
					&& types.contains_resource(item)
				{
					return Err(
						"cannot narrow a recursive resource inside a union with other values. Use an optional recursive field instead",
					);
				}
				if types.is_resource(item) {
					return Ok(true);
				}
				let fields = types.fields_of(item);
				if fields.is_empty() {
					continue;
				}
				let member = if kept.len() == 1 {
					to
				} else {
					types
						.fitting_member(item, to, self.s.module_id(self.file))
						.unwrap_or(to)
				};
				for field in types.fields_of(member) {
					let name = types.syms.resolve(field.name);
					if let Ok(index) =
						fields.binary_search_by(|other| types.syms.resolve(other.name).cmp(name))
						&& field.ty != fields[index].ty
					{
						pending.push((fields[index].ty, field.ty));
					}
				}
			}
		}
		Ok(false)
	}

	/// A resource cannot surrender fields needed by its destructor. A
	/// projection of ordinary data reads the source without consuming it.
	fn projects_resource(&mut self, node: NodeId) -> bool {
		let Some(target) = self.a.coercion(node) else {
			return false;
		};
		let types = &self.s.types;
		let source = self.a.type_of(node);
		match self.narrows_resource(source, target) {
			Ok(false) => return false,
			Ok(true) => {}
			Err(message) => {
				self.report_flow(self.diagnostic(&MEM003, node, message));
				return true;
			}
		}
		let members = types.union_members(&source);
		for &item in members {
			let member = types
				.fitting_member(item, target, self.s.module_id(self.file))
				.unwrap_or(target);
			let error = match types.ownership(member) {
				Ownership::Unique => self.diagnostic(
					&MEM003,
					node,
					"a resource needs its fields for `destroy`: borrow the value or move the whole resource",
				),
				Ownership::Structure | Ownership::Dependent => self.diagnostic(
					&MEM004,
					node,
					"a resource needs its fields for `destroy`: write `copy` to keep independent data",
				),
				_ => continue,
			};
			self.report_flow(error);
			return true;
		}
		self.set_flag(node, NodeFlags::RESOURCE_PROJECTION);
		true
	}

	/// Visits the values a stored value may result in, each stored as if
	/// written in its place: the results of a conditional, a block or a loop
	/// (`result_inputs`), at any depth, except what the checker found
	/// unreachable (`UNREACHABLE`, on a group as on its value); itself for
	/// any other value.
	pub(crate) fn for_each_stored_result(
		&mut self,
		value: NodeId,
		storing: bool,
		mut visit: impl FnMut(&mut Self, NodeId),
	) {
		let mut pending: SmallVec<[NodeId; 4]> = smallvec![value];
		while let Some(node) = pending.pop() {
			if self.a.has_flags(node, NodeFlags::UNREACHABLE)
				|| storing && self.projects_resource(node)
			{
				continue;
			}
			match result_inputs(&self.tree, &self.a, node) {
				Some(inputs) => pending.extend(inputs),
				None => visit(self, node),
			}
		}
	}

	/// The use of a name node: a local itself, or the owner root(s) an alias
	/// (`use`, `for`, `when ... as`) or local function designates.
	pub(crate) fn note_name_use(&mut self, n: NodeId, symbol: SymbolId) {
		let kind = self.a.symbols.symbol(symbol).kind;
		match kind {
			SymbolKind::Let | SymbolKind::Mutable | SymbolKind::Parameter { .. } => {
				self.note_use(n, symbol)
			}
			SymbolKind::Use
			| SymbolKind::MutableUse
			| SymbolKind::LoopVariable { copy: false }
			| SymbolKind::PatternBinding => {
				for root in self.owner_roots(symbol) {
					if root != symbol {
						// a read through the alias is not a copy of the root
						self.note_use(n, root);
					}
				}
			}
			SymbolKind::Function => {
				// a local function reads what it captures (and their alias roots) when it runs
				if let Some(declaration) = self.direct_function(symbol)
					&& let Some(info) = self.a.functions.get(&declaration)
				{
					// used as a value: it may run at any later point
					let value = self.callee_name_node != Some(n);
					let captures = info.captures.clone();
					if value {
						self.apply_closure_cancels(declaration);
					}
					for capture in captures {
						for root in self.owner_roots(capture) {
							self.note_use(n, root);
							if value {
								self.pin(root, None);
							}
						}
					}
				}
			}
			_ => {}
		}
	}

	/// What later-running code that borrows storage captures (a started block
	/// or call, a `watch` body, a `derived` value, a non-lambda closure):
	/// pinned (`Walker::pin`; `reader` as there).
	pub(crate) fn note_read_later(&mut self, captures: &[SymbolId], reader: Option<NodeId>) {
		for &capture in captures {
			for root in self.owner_roots(capture) {
				self.pin(root, reader);
			}
		}
	}

	/// Pins `root` in both `borrowing_read_later` and `read_later`: code that
	/// runs later borrows its storage, so no store moves it. A value that
	/// can't be copied can't move while `reader` may still read it
	/// (`Walker::refuse_moving_read`): a `watch` block or a `derived` value, or a
	/// function reading a module-level value. `None` when the flow follows
	/// that code: a started task (`Walker::task_write` until it is awaited),
	/// a function used as a value (`Walker::check_captured_references` at
	/// each of its calls, a snapshot when it escapes).
	fn pin(&mut self, root: SymbolId, reader: Option<NodeId>) {
		let readers = self.borrowing_read_later.entry(root).or_default();
		if let Some(reader) = reader
			&& !readers.contains(&reader)
		{
			readers.push(reader);
		}
		self.read_later.insert(root);
	}

	/// What an escaping `View::Lambda` captures: pinned in `read_later`
	/// (preserving logical `MOVE` and JavaScript sharing), but NOT added to
	/// `borrowing_read_later` because native lowering copies escaping lambda
	/// captures into a heap environment at lambda creation (`closures.rs`).
	pub(crate) fn note_escaped_lambda_captures(&mut self, captures: &[SymbolId]) {
		for &capture in captures {
			for root in self.owner_roots(capture) {
				self.read_later.insert(root);
			}
		}
	}

	/// Records an immutable `let` declaration of an owning type for JS sharing analysis.
	pub(crate) fn note_let_binding(&mut self, symbol: SymbolId, value: NodeId) {
		if self.may_move(symbol) {
			self.let_bindings.push((symbol, value));
		}
	}

	/// Records a `let`/`mutable` destructuring declaration for JS sharing analysis.
	pub(crate) fn note_destructuring_binding(
		&mut self,
		kind: BindingKind,
		pattern: NodeId,
		value: NodeId,
	) {
		if matches!(kind, BindingKind::Let | BindingKind::Mutable) {
			self.destructuring_bindings.push((kind, pattern, value));
		}
	}

	/// Records a thrown expression for JS sharing analysis (`throw` does not copy on JS).
	pub(crate) fn note_thrown_value(&mut self, value: NodeId) {
		self.thrown_values.push(value);
	}

	/// At the end of the walk: compute liveness per body, propagate JS
	/// `shared_bindings` in O(V + E) time, and publish `NodeFlags::MOVE` and
	/// `NodeFlags::STORAGE_MOVE`.
	pub(crate) fn finish_moves(&mut self) {
		self.refuse_pinned_moves();
		let (mut bodies, parameters) = self.move_bodies();
		let mut candidates: Vec<(NodeId, SymbolId, bool)> = Vec::new();
		let mut live_free_copy_sites: FxHashSet<NodeId> = FxHashSet::default();
		while let Some(body) = bodies.pop() {
			let owned = parameters.get(&body).map_or(&[][..], Vec::as_slice);
			let graph = Graph::build(self, body, owned);
			bodies.extend(graph.tests.iter().copied());
			let sources: Vec<(NodeId, usize, SymbolId, bool)> = graph
				.stores
				.iter()
				.filter_map(|&(value, event)| {
					let symbol = self.candidate_move_source(value)?;
					let storage_only = !self.copy_sites.contains(&value);
					graph
						.defined
						.contains(&symbol)
						.then_some((value, event, symbol, storage_only))
				})
				.collect();
			if sources.is_empty() {
				continue;
			}
			let mut symbols: Vec<SymbolId> = sources.iter().map(|source| source.2).collect();
			symbols.sort_unstable();
			symbols.dedup();
			let liveness = graph.liveness(symbols);
			for (value, event, symbol, storage_only) in sources {
				if !graph.read_after(&liveness, event, symbol) {
					candidates.push((value, symbol, storage_only));
					if !storage_only && !self.read_later.contains(&symbol) {
						live_free_copy_sites.insert(value);
					}
				}
			}
		}

		let shared = self.compute_shared_bindings(&live_free_copy_sites);
		for (value, symbol, storage_only) in candidates {
			let ty = self.a.symbols.symbol(symbol).ty;
			let unique = self.s.types.owns_unique(ty);
			if !storage_only && !self.read_later.contains(&symbol) && !shared.contains(&symbol) {
				self.set_flag(value, NodeFlags::MOVE);
			}
			if !unique
				&& !self.borrowing_read_later.contains_key(&symbol)
				&& (!storage_only || !self.may_own_memory(ty))
			{
				self.set_flag(value, NodeFlags::STORAGE_MOVE);
			}
		}
		self.a.shared_bindings = shared;
	}

	/// Strictly O(V + E) worklist computation of `Analysis::shared_bindings`:
	/// every local whose JavaScript runtime object may be shared with another
	/// binding or closure.
	fn compute_shared_bindings(
		&self,
		live_free_copy_sites: &FxHashSet<NodeId>,
	) -> FxHashSet<SymbolId> {
		let mut shared: FxHashSet<SymbolId> = FxHashSet::default();
		let mut worklist: Vec<SymbolId> = Vec::new();
		let mut dependents: FxHashMap<SymbolId, SmallVec<[SymbolId; 2]>> = FxHashMap::default();
		let mark =
			|symbol: SymbolId, shared: &mut FxHashSet<SymbolId>, worklist: &mut Vec<SymbolId>| {
				if shared.insert(symbol) {
					worklist.push(symbol);
				}
			};

		// 1. Seeds: all `read_later` bindings (already owner-root normalized)
		//    and any local roots of thrown values (`throw` does not copy in JS).
		for &symbol in &self.read_later {
			mark(symbol, &mut shared, &mut worklist);
		}
		for &value in &self.thrown_values {
			let (_, roots) = self.collect_historical_place_roots(value);
			for root in roots {
				mark(root, &mut shared, &mut worklist);
			}
		}

		// 2. Single pass over recorded immutable `let` declarations.
		for &(dst, rhs) in &self.let_bindings {
			self.record_sharing_rhs(
				&[dst],
				rhs,
				live_free_copy_sites,
				&mut dependents,
				&mut shared,
				&mut worklist,
			);
		}

		// 3. Single pass over recorded `View::Destructuring` declarations.
		for &(kind, pattern, rhs) in &self.destructuring_bindings {
			let mut all_bound: SmallVec<[SymbolId; 4]> = SmallVec::new();
			let mut defaults: SmallVec<[PatternDefaultEntry; 2]> = SmallVec::new();
			self.collect_pattern_sharing(pattern, &mut all_bound, &mut defaults);
			if kind == BindingKind::Let {
				// `let pattern = rhs`: JS `copy` is `transfer(rhs, false) == Copy`.
				// If RHS is not copied and reads any place (RHS itself is never
				// moved by destructuring), every bound symbol and RHS root shares.
				if !self.js_copies_for_let(rhs) {
					let (has_root, rhs_roots) = self.collect_historical_place_roots(rhs);
					if has_root {
						for &symbol in &all_bound {
							mark(symbol, &mut shared, &mut worklist);
						}
						for root in rhs_roots {
							mark(root, &mut shared, &mut worklist);
						}
					}
				}
				// Pattern defaults on `let` destructuring (both leaf and nested):
				// propagate sharing to every symbol bound under that element.
				for (bound_syms, default_node) in defaults {
					if !bound_syms.is_empty() {
						self.record_sharing_rhs(
							&bound_syms,
							default_node,
							live_free_copy_sites,
							&mut dependents,
							&mut shared,
							&mut worklist,
						);
					}
				}
			}
		}

		// 4. O(V + E) worklist propagation: every node and edge visited at most once.
		while let Some(symbol) = worklist.pop() {
			if let Some(next) = dependents.get(&symbol) {
				for &dependent in next {
					if shared.insert(dependent) {
						worklist.push(dependent);
					}
				}
			}
		}
		shared
	}

	/// Whether JavaScript's `copy_into(rhs, false)` copies the entire value of
	/// `rhs` (so an immutable `let` binding from `rhs` does NOT share it).
	fn js_copies_for_let(&self, rhs: NodeId) -> bool {
		let mut borrowed = rhs;
		while let View::Try(inner) | View::Group(inner) = self.view(borrowed) {
			borrowed = inner;
		}
		if matches!(self.view(borrowed), View::Call { .. })
			&& self.a.has_flags(borrowed, NodeFlags::PLACE)
		{
			return true;
		}
		value_place_root(&self.tree, &self.a, rhs)
			.is_some_and(|root| is_mutable_root(&self.a, root))
	}

	/// Records sharing seeds or directed exclusive-transfer edges from `rhs`
	/// into `destinations` for an immutable binding (`let` or `let` pattern default).
	fn record_sharing_rhs(
		&self,
		destinations: &[SymbolId],
		rhs: NodeId,
		live_free_copy_sites: &FxHashSet<NodeId>,
		dependents: &mut FxHashMap<SymbolId, SmallVec<[SymbolId; 2]>>,
		shared: &mut FxHashSet<SymbolId>,
		worklist: &mut Vec<SymbolId>,
	) {
		let stripped = self.strip_groups(rhs);
		// A direct whole-local read that is a live-free copy site transfers
		// exclusively unless the source itself turns out to be shared (even if
		// the source is `mutable`: JS moves it when MOVE is set).
		if matches!(self.view(stripped), View::Name(_))
			&& let Resolution::Local(src) = self.a.resolution(stripped)
			&& live_free_copy_sites.contains(&stripped)
		{
			let entry = dependents.entry(src).or_default();
			for &dst in destinations {
				if dst != src && !entry.contains(&dst) {
					entry.push(dst);
				}
			}
			return;
		}
		// Otherwise, if JS copies the whole RHS for `let` (mutable root or PLACE call),
		// nothing is shared.
		if self.js_copies_for_let(rhs) {
			return;
		}
		// Walk all reachable leaves through `result_inputs`.
		let mut pending: SmallVec<[NodeId; 4]> = smallvec![rhs];
		while let Some(node) = pending.pop() {
			if self.a.has_flags(node, NodeFlags::UNREACHABLE) {
				continue;
			}
			if let Some(inputs) = result_inputs(&self.tree, &self.a, node) {
				pending.extend(inputs);
				continue;
			}
			let leaf = self.strip_groups(node);
			if matches!(self.view(leaf), View::Name(_))
				&& let Resolution::Local(src) = self.a.resolution(leaf)
				&& live_free_copy_sites.contains(&leaf)
			{
				let entry = dependents.entry(src).or_default();
				for &dst in destinations {
					if dst != src && !entry.contains(&dst) {
						entry.push(dst);
					}
				}
				continue;
			}
			let (has_root, local_roots) = self.collect_historical_place_roots(leaf);
			if has_root {
				for &dst in destinations {
					if shared.insert(dst) {
						worklist.push(dst);
					}
				}
				for root in local_roots {
					if shared.insert(root) {
						worklist.push(root);
					}
				}
			}
		}
	}

	/// Collects raw place symbols (local and external) under `node` without alias expansion.
	fn raw_place_symbols(&self, node: NodeId) -> (bool, SmallVec<[SymbolId; 2]>) {
		let mut has_any = false;
		let mut locals: SmallVec<[SymbolId; 2]> = SmallVec::new();
		let mut pending: SmallVec<[NodeId; 4]> = smallvec![node];
		while let Some(current) = pending.pop() {
			if self.a.has_flags(current, NodeFlags::UNREACHABLE) {
				continue;
			}
			if let Some(inputs) = result_inputs(&self.tree, &self.a, current) {
				pending.extend(inputs);
				continue;
			}
			match self.view(current) {
				View::Access { target, .. }
				| View::Index { target, .. }
				| View::OptionalAccess { target, .. } => pending.push(target),
				View::Call { .. } => {
					if let Some((target, _)) = element_view(&self.tree, &self.a, current) {
						pending.push(target);
					}
				}
				_ => match place_root_of(&self.tree, &self.a, current) {
					Some(PlaceRoot::Local(symbol)) => {
						has_any = true;
						if !locals.contains(&symbol) {
							locals.push(symbol);
						}
					}
					Some(PlaceRoot::Module(_)) => {
						has_any = true;
					}
					None => {}
				},
			}
		}
		(has_any, locals)
	}

	/// Point-of-use place root collection (during the walk).
	fn collect_walk_place_roots(&mut self, node: NodeId) -> (bool, SmallVec<[SymbolId; 2]>) {
		let (has_any, locals) = self.raw_place_symbols(node);
		let mut roots: SmallVec<[SymbolId; 2]> = SmallVec::new();
		for symbol in locals {
			for root in self.owner_roots(symbol) {
				if !roots.contains(&root) {
					roots.push(root);
				}
			}
		}
		(has_any, roots)
	}

	/// Post-walk place root collection (using monotonic `alias_all_roots`).
	fn collect_historical_place_roots(&self, node: NodeId) -> (bool, SmallVec<[SymbolId; 2]>) {
		let (has_any, locals) = self.raw_place_symbols(node);
		let mut roots: SmallVec<[SymbolId; 2]> = SmallVec::new();
		for symbol in locals {
			for root in self.historical_owner_roots(symbol) {
				if !roots.contains(&root) {
					roots.push(root);
				}
			}
		}
		(has_any, roots)
	}

	/// Collects all symbols bound by a `PatternInfo` subtree.
	pub(super) fn collect_pattern_symbols(
		&self,
		pattern: NodeId,
		out: &mut SmallVec<[SymbolId; 4]>,
	) {
		let Some(info) = self.a.pattern(pattern) else {
			return;
		};
		for element in &info.elements {
			match element.binding {
				PatternBinding::Symbol(symbol) => out.push(symbol),
				PatternBinding::Nested(nested) => self.collect_pattern_symbols(nested, out),
				PatternBinding::None => {}
			}
		}
		if let Some((symbol, _)) = info.rest {
			out.push(symbol);
		}
	}

	/// Collects all symbols bound by `pattern` and every `(bound_symbols_under_element, default)`
	/// pair (covering both leaf and nested defaults).
	fn collect_pattern_sharing(
		&self,
		pattern: NodeId,
		all_bound: &mut SmallVec<[SymbolId; 4]>,
		defaults: &mut SmallVec<[PatternDefaultEntry; 2]>,
	) {
		let Some(info) = self.a.pattern(pattern) else {
			return;
		};
		for element in &info.elements {
			match element.binding {
				PatternBinding::Symbol(symbol) => {
					all_bound.push(symbol);
					if let Some(default) = element.default {
						defaults.push((smallvec![symbol], default));
					}
				}
				PatternBinding::Nested(nested) => {
					let start = all_bound.len();
					self.collect_pattern_sharing(nested, all_bound, defaults);
					if let Some(default) = element.default {
						let nested_syms: SmallVec<[SymbolId; 4]> =
							all_bound[start..].iter().copied().collect();
						defaults.push((nested_syms, default));
					}
				}
				PatternBinding::None => {}
			}
		}
		if let Some((symbol, _)) = info.rest {
			all_bound.push(symbol);
		}
	}

	/// The bodies that have their own control flow: the module, each
	/// function that declares a local a store or storage-move site may move,
	/// each parameter default, started block and `watch` body (the tests come
	/// with the graph that declares them); and the parameters a store may move,
	/// by the body of their function.
	fn move_bodies(&self) -> (Vec<NodeId>, FxHashMap<NodeId, Vec<SymbolId>>) {
		let mut bodies = vec![NodeId::new(self.tree.root)];
		let functions: FxHashMap<ScopeId, NodeId> = self
			.a
			.functions
			.values()
			.map(|info| (info.scope, info.body))
			.collect();
		let mut parameters: FxHashMap<NodeId, Vec<SymbolId>> = FxHashMap::default();
		for &value in self.copy_sites.iter().chain(&self.storage_only_sites) {
			let Some(symbol) = self.candidate_move_source(value) else {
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
			// the bindings of a consumed parameter's pattern are owned like it (E3f)
			for param in &info.params {
				if let View::DestructuredParameter { pattern, .. } = self.view(param.node)
					&& self.may_move(param.symbol)
				{
					let mut bound = SmallVec::new();
					self.collect_pattern_symbols(pattern, &mut bound);
					let owned = |symbol: &SymbolId| {
						matches!(self.a.symbols.symbol(*symbol).kind, SymbolKind::Let)
					};
					parameters
						.entry(info.body)
						.or_default()
						.extend(bound.into_iter().filter(owned));
				}
			}
		}
		bodies.extend(self.a.starts.values().filter_map(|info| info.block));
		bodies.extend(self.a.watches.values().map(|info| info.body));
		bodies.sort_unstable();
		bodies.dedup();
		(bodies, parameters)
	}

	/// The binding a stored name reads whole, when it may be moved (`may_move`)
	/// and is not pinned by a borrowing later reader (`borrowing_read_later`).
	fn candidate_move_source(&self, value: NodeId) -> Option<SymbolId> {
		if !matches!(self.view(value), View::Name(_)) {
			return None;
		}
		let Resolution::Local(symbol) = self.a.resolution(value) else {
			return None;
		};
		(self.may_move(symbol) && !self.borrowing_read_later.contains_key(&symbol))
			.then_some(symbol)
	}

	/// Whether a store may move a binding: its function owns it (a `let`, a
	/// `mutable`, or a parameter the function consumes,
	/// `Symbol::is_consumed_parameter`: its caller moved it in), and its
	/// type's copy copies memory, or it can't be copied at all
	/// (`TypeStore::owns_unique`: the move is the only way the value leaves),
	/// or it owns a type parameter's value, which may be either.
	pub(super) fn may_move(&self, symbol: SymbolId) -> bool {
		let data = self.a.symbols.symbol(symbol);
		let owned = match data.kind {
			SymbolKind::Let | SymbolKind::Mutable => true,
			SymbolKind::Parameter { .. } => data.is_consumed_parameter(&self.s.types),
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
	/// string, `Bytes`, a recursive value, an object, tuple or union holding
	/// one): a move saves that.
	pub(super) fn owns_memory(&self, ty: TypeId) -> bool {
		match self.s.types.kind(ty) {
			// a string literal type holds a string (`let s: "+" | "-" = c`)
			TypeKind::Collection(..)
			| TypeKind::String
			| TypeKind::StringLit(_)
			| TypeKind::Bytes
			| TypeKind::Rec(_)
			| TypeKind::Tuple(_) => true,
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
