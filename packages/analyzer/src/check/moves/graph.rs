//! The control flow of one body for the last uses (`moves.rs`): one event
//! per node that reads a local, defines one, stores a value or can fail;
//! edges for the sequence, the branches of `if`/`when`/`&&`/`||`/`??`, the
//! back edge of a loop, `break`/`continue`/`return`, and the failure edges
//! to the lexical `catch`. A nested function body is not part of it: a
//! lambda reads its captures where it is created, a call of a local
//! function reads them at the call. One backward pass over bit sets tells,
//! for each store, which locals a later event may still read.

use fa_parser::TypedSyntaxTree;
use smallvec::{SmallVec, smallvec};

use crate::analysis::{NodeFlags, PatternBinding};
use crate::check::Walker;
use crate::ids::{NodeId, SymbolId, TypeId};
use crate::lower::copies::{element_view, result_inputs};
use crate::symbols::{Resolution, SymbolKind};
use crate::syntax::{self, View};
use crate::types::{CollKind, TypeKind};

type Reads = SmallVec<[SymbolId; 2]>;
type Next = SmallVec<[usize; 2]>;

#[derive(Default)]
pub(super) struct Graph {
	events: Vec<Event>,
	/// Each store (or storage-only site) and its event, right after the value is computed.
	pub stores: Vec<(NodeId, usize)>,
	/// The locals the body declares or assigns, and the parameters it owns.
	pub defined: Vec<SymbolId>,
	/// The bodies of the tests it declares, which have their own graphs.
	pub tests: Vec<NodeId>,
}

struct Event {
	reads: Reads,
	defines: Option<SymbolId>,
	next: Next,
}

/// Where the control goes on a failure, a `break` and a `continue` (the
/// exit, event 0, by default).
#[derive(Clone, Copy, Default)]
struct Exits {
	failure: usize,
	break_to: Option<usize>,
	continue_to: Option<usize>,
}

struct Builder<'a, 's> {
	walker: &'a Walker<'s>,
	tree: &'a TypedSyntaxTree,
	graph: Graph,
}

/// The locals live before each event, one bit per symbol.
pub(super) struct Liveness {
	symbols: Vec<SymbolId>,
	words: usize,
	live: Vec<u64>,
}

impl Graph {
	/// The graph of a body (a function body, a started block, a `watch`
	/// body, a test, the module), with the parameters of its function
	/// defined at its entry. Event 0 is the exit.
	pub fn build(walker: &Walker<'_>, body: NodeId, parameters: &[SymbolId]) -> Self {
		let mut builder = Builder {
			walker,
			tree: &walker.tree,
			graph: Self::default(),
		};
		builder.graph.defined.extend_from_slice(parameters);
		builder.event(SmallVec::new(), None, SmallVec::new());
		builder.expression(body, 0, Exits::default());
		builder.graph
	}

	/// One backward pass (repeated while a back edge changes something):
	/// a local is live before an event when the event reads it, or when it
	/// is live after the event and the event doesn't define it again.
	/// `symbols` is sorted: a symbol's bit is its position.
	pub fn liveness(&self, symbols: Vec<SymbolId>) -> Liveness {
		let words = symbols.len().div_ceil(64);
		let position = |symbol: &SymbolId| symbols.binary_search(symbol).ok();
		let mut live = vec![0u64; self.events.len() * words];
		let mut row = vec![0u64; words];
		let mut changed = true;
		while changed {
			changed = false;
			// successors are mostly built before their predecessors
			for (index, event) in self.events.iter().enumerate() {
				row.fill(0);
				for &next in &event.next {
					for (word, value) in row.iter_mut().zip(&live[next * words..][..words]) {
						*word |= value;
					}
				}
				if let Some(bit) = event.defines.as_ref().and_then(position) {
					row[bit / 64] &= !(1 << (bit % 64));
				}
				for bit in event.reads.iter().filter_map(position) {
					row[bit / 64] |= 1 << (bit % 64);
				}
				let slot = &mut live[index * words..][..words];
				if slot != row.as_slice() {
					slot.copy_from_slice(&row);
					changed = true;
				}
			}
		}
		Liveness {
			symbols,
			words,
			live,
		}
	}

	/// Whether a later event may read the local after this store's event.
	pub fn read_after(&self, liveness: &Liveness, event: usize, symbol: SymbolId) -> bool {
		let Ok(bit) = liveness.symbols.binary_search(&symbol) else {
			return true;
		};
		let (word, mask) = (bit / 64, 1 << (bit % 64));
		let live = |next: &usize| liveness.live[next * liveness.words + word] & mask != 0;
		self.events[event].next.iter().any(live)
	}
}

impl Builder<'_, '_> {
	fn event(&mut self, reads: Reads, defines: Option<SymbolId>, next: Next) -> usize {
		self.graph.defined.extend(defines);
		self.graph.events.push(Event {
			reads,
			defines,
			next,
		});
		self.graph.events.len() - 1
	}

	/// The values in evaluation order, before `next`.
	fn sequence<Values>(&mut self, values: Values, next: usize, exits: Exits) -> usize
	where
		Values: IntoIterator<Item = NodeId>,
		Values::IntoIter: DoubleEndedIterator,
	{
		values
			.into_iter()
			.rev()
			.fold(next, |next, value| self.expression(value, next, exits))
	}

	/// The event of the node itself, after its children: its definition,
	/// its failure edge.
	fn end(&mut self, node: NodeId, next: usize, exits: Exits, defines: Option<SymbolId>) -> usize {
		// any node the analyzer marks as able to fail, whatever its kind
		let fails =
			(self.walker.a.flags_of(node)).intersects(NodeFlags::CAN_FAIL | NodeFlags::SINK_CHECK);
		if defines.is_none() && !fails {
			return next;
		}
		let mut successors = smallvec![next];
		if fails {
			successors.push(exits.failure);
		}
		self.event(Reads::new(), defines, successors)
	}

	/// A name: the locals it reads, then the store of its value (a local
	/// is read and stored only through a name).
	fn name(&mut self, node: NodeId, next: usize, exits: Exits) -> usize {
		let walker = self.walker;
		let mut tail = next;
		if walker.copy_sites.contains(&node) || walker.storage_only_sites.contains(&node) {
			tail = self.event(SmallVec::new(), None, smallvec![tail]);
			self.graph.stores.push((node, tail));
		}
		let tail = self.end(node, tail, exits, None);
		let reads: Reads = walker
			.move_reads
			.get(&node)
			.into_iter()
			.flatten()
			.copied()
			.collect();
		match reads.is_empty() {
			true => tail,
			false => self.event(reads, None, smallvec![tail]),
		}
	}

	/// Whether a type is a scalar value loaded directly into a register
	/// (never holds a heap pointer or borrowed view across sibling arguments).
	fn is_loaded_scalar(&self, ty: TypeId) -> bool {
		match self.walker.s.types.kind(ty) {
			TypeKind::Int(..)
			| TypeKind::Float(..)
			| TypeKind::FloatLit(..)
			| TypeKind::Boolean
			| TypeKind::BoolLit(_)
			| TypeKind::Enum(..)
			| TypeKind::EnumMember(..)
			| TypeKind::None
			| TypeKind::Void => true,
			TypeKind::Union(list) => self.walker.s.types.list_items(list).iter().all(|&member| {
				matches!(
					self.walker.s.types.kind(member),
					TypeKind::Int(..)
						| TypeKind::Float(..)
						| TypeKind::FloatLit(..)
						| TypeKind::Boolean
						| TypeKind::BoolLit(_)
						| TypeKind::Enum(..)
						| TypeKind::EnumMember(..)
				)
			}),
			_ => false,
		}
	}

	/// The locals whose places the outer call's `callee` and `arguments`
	/// designate until the call finishes: a stored value is transferred, not
	/// borrowed. The outer `callee` is always borrowed (its receiver lives
	/// until the call completes); non-`PLACE` scalar accesses/indexes and
	/// scalar-returning non-`element_view` nested calls have already loaded
	/// their register value and hold no borrow.
	fn borrowed_call(&self, callee: NodeId, arguments: &[NodeId]) -> Reads {
		let walker = self.walker;
		let mut reads = Reads::new();
		// (node, is_outer_callee)
		let mut pending: Vec<(NodeId, bool)> = Vec::with_capacity(arguments.len() + 1);
		pending.push((callee, true));
		for &argument in arguments {
			pending.push((argument, false));
		}
		while let Some((node, is_callee)) = pending.pop() {
			let node = walker.strip_groups(node);
			if walker.copy_sites.contains(&node) || walker.storage_only_sites.contains(&node) {
				continue;
			}
			if let Some(inputs) = result_inputs(&walker.tree, &walker.a, node) {
				pending.extend(inputs.into_iter().map(|input| (input, is_callee)));
				continue;
			}
			match walker.view(node) {
				View::Spread(inner) => pending.push((inner, is_callee)),
				View::Access { target, .. }
				| View::OptionalAccess { target, .. }
				| View::Index { target, .. } => {
					if !is_callee
						&& !walker.a.has_flags(node, NodeFlags::PLACE)
						&& self.is_loaded_scalar(walker.a.type_of(node))
					{
						continue;
					}
					pending.push((target, is_callee));
				}
				View::Call { callee: inner, .. } => {
					if !is_callee
						&& !walker.a.has_flags(node, NodeFlags::PLACE)
						&& element_view(&walker.tree, &walker.a, node).is_none()
						&& self.is_loaded_scalar(walker.a.type_of(node))
					{
						continue;
					}
					pending.push((inner, is_callee));
				}
				View::Lambda { .. } => reads.extend(self.captures(node)),
				_ => reads.extend(walker.move_reads.get(&node).into_iter().flatten().copied()),
			}
		}
		reads
	}

	/// `growing = []`: the collection keeps its memory for the next items
	/// (`growing-collections.md`), so the old value is read, not replaced.
	fn resets(&self, target: NodeId, value: Option<NodeId>) -> bool {
		let walker = self.walker;
		let empty = value.is_some_and(|value| {
			matches!(walker.view(walker.strip_groups(value)), View::Array { items } if items.is_empty())
		});
		empty
			&& matches!(
				walker.s.types.kind(walker.a.type_of(target)),
				TypeKind::Collection(
					CollKind::GrowingArray
						| CollKind::GrowingSet
						| CollKind::GrowingMap
						| CollKind::GrowingPool
						| CollKind::GrowingColumnar,
					..
				)
			)
	}

	/// What a lambda captures (point-of-use owner roots recorded at `finish_captures`),
	/// read where the lambda is created.
	fn captures(&self, lambda: NodeId) -> Reads {
		match self.walker.lambda_capture_roots.get(&lambda) {
			Some(roots) => roots.iter().copied().collect(),
			None => Reads::new(),
		}
	}

	/// Defines the copyable `Let`/`Mutable` bindings of a `View::Destructuring`
	/// pattern in evaluation order (after any conditional default and after
	/// the pattern's own failure check).
	fn destructuring_pattern(&mut self, pattern: NodeId, next: usize, exits: Exits) -> usize {
		let Some(info) = self.walker.a.pattern(pattern) else {
			return self.expression(pattern, next, exits);
		};
		// Built backwards from `next`: rest is bound last, then elements in reverse,
		// then the pattern's own failure edge (`INDEX_CHECK`).
		let mut current = next;
		if let Some((symbol, _)) = info.rest {
			current = self.define_pattern_symbol(symbol, current);
		}
		for element in info.elements.iter().rev() {
			current = match element.binding {
				PatternBinding::Symbol(symbol) => self.define_pattern_symbol(symbol, current),
				PatternBinding::Nested(nested) => {
					self.destructuring_pattern(nested, current, exits)
				}
				PatternBinding::None => current,
			};
			if let Some(default) = element.default {
				let default_entry = self.expression(default, current, exits);
				current = if element.absent {
					default_entry
				} else {
					// conditional default: may run or be skipped when present
					self.event(SmallVec::new(), None, smallvec![default_entry, current])
				};
			}
		}
		self.end(pattern, current, exits, None)
	}

	/// Emits a definition event for a copyable `Let`/`Mutable` pattern binding.
	fn define_pattern_symbol(&mut self, symbol: SymbolId, next: usize) -> usize {
		let data = self.walker.a.symbols.symbol(symbol);
		if matches!(data.kind, SymbolKind::Let | SymbolKind::Mutable)
			&& !self.walker.s.types.owns_unique(data.ty)
			&& self.walker.may_move(symbol)
		{
			self.event(Reads::new(), Some(symbol), smallvec![next])
		} else {
			next
		}
	}

	/// A loop: `head` is where `continue` and the back edge go, then the
	/// condition, then the choice to run the steps again (the pattern of
	/// the iteration, which may fail, then the body) or to leave.
	fn repeat(
		&mut self,
		steps: [Option<NodeId>; 2],
		next: usize,
		exits: Exits,
		test: Option<NodeId>,
	) -> usize {
		let head = self.event(SmallVec::new(), None, SmallVec::new());
		let inner = Exits {
			break_to: Some(next),
			continue_to: Some(head),
			..exits
		};
		let body = self.sequence(steps.into_iter().flatten(), head, inner);
		let choice = self.event(SmallVec::new(), None, smallvec![body, next]);
		let start = test.map_or(choice, |test| self.expression(test, choice, exits));
		self.graph.events[head].next.push(start);
		head
	}

	fn expression(&mut self, node: NodeId, next: usize, exits: Exits) -> usize {
		let skipped = NodeFlags::TYPE_EXPR | NodeFlags::UNREACHABLE;
		if self.walker.a.flags_of(node).intersects(skipped) {
			return next;
		}
		let tree = self.tree;
		match syntax::view(tree, node) {
			View::TypeDecl { .. } | View::ExportType { .. } => next,
			View::Test { body, .. } => {
				self.graph.tests.push(body);
				next
			}
			View::Function { value, .. } | View::ExportFunction { value, .. } => {
				let defines = self.walker.a.symbols.symbol_of_decl(node);
				let tail = self.end(node, next, exits, defines);
				self.expression(value, tail, exits)
			}
			View::Lambda { .. } => {
				// a callback reads what it captures while the call runs
				let tail = self.end(node, next, exits, None);
				self.event(self.captures(node), None, smallvec![tail])
			}
			View::Watch(_) => self.end(node, next, exits, None),
			View::Start(inner) if matches!(self.walker.view(inner), View::Do(_)) => {
				self.end(node, next, exits, None)
			}
			View::Module { statements } | View::Block { statements } => {
				let tail = self.end(node, next, exits, None);
				self.sequence(statements.iter(), tail, exits)
			}
			View::If {
				condition,
				then_body,
				else_body,
				..
			} => {
				let tail = self.end(node, next, exits, None);
				let then_entry = self.expression(then_body, tail, exits);
				let else_entry = else_body.map_or(tail, |body| self.expression(body, tail, exits));
				let branches: Next = match self.walker.view(condition) {
					View::Boolean(true) => smallvec![then_entry],
					View::Boolean(false) => smallvec![else_entry],
					_ => smallvec![then_entry, else_entry],
				};
				let choice = self.event(SmallVec::new(), None, branches);
				self.expression(condition, choice, exits)
			}
			View::When { subject, arms } => {
				let tail = self.end(node, next, exits, None);
				let mut branches: SmallVec<[usize; 2]> = arms
					.iter()
					.map(|arm| {
						self.sequence(arm.pattern.into_iter().chain([arm.value]), tail, exits)
					})
					.collect();
				if branches.is_empty() {
					branches.push(tail);
				}
				let choice = self.event(SmallVec::new(), None, branches);
				self.expression(subject, choice, exits)
			}
			View::Logic { operands, .. } | View::Fallback { operands } => {
				// each operand may decide the result and skip the next ones
				let tail = self.end(node, next, exits, None);
				operands.iter().rev().fold(tail, |next, operand| {
					let choice = self.event(SmallVec::new(), None, smallvec![next, tail]);
					self.expression(operand, choice, exits)
				})
			}
			View::Catch {
				expression,
				handler,
				..
			} => {
				let tail = self.end(node, next, exits, None);
				let failure = self.expression(handler, tail, exits);
				self.expression(expression, tail, Exits { failure, ..exits })
			}
			View::Return(value) => value.map_or(0, |value| self.expression(value, 0, exits)),
			View::Throw(value) => self.expression(value, exits.failure, exits),
			View::Break(value) => {
				let target = exits.break_to.unwrap_or(0);
				value.map_or(target, |value| self.expression(value, target, exits))
			}
			View::Continue => exits.continue_to.unwrap_or(0),
			View::While { condition, body } => {
				self.repeat([None, Some(body)], next, exits, Some(condition))
			}
			View::WhileLet {
				pattern,
				value,
				body,
			} => self.repeat([Some(pattern), Some(body)], next, exits, Some(value)),
			// a `loop` leaves by `break`: its edge out is only conservative
			View::Loop(body) => self.repeat([None, Some(body)], next, exits, None),
			View::For {
				pattern,
				iterable,
				body,
				..
			} => {
				let head = self.repeat([pattern, Some(body)], next, exits, None);
				self.expression(iterable, head, exits)
			}
			// the pattern is matched after the value, may fail, and defines its bindings
			View::Destructuring { pattern, value, .. } => {
				let end = self.end(node, next, exits, None);
				let pattern = self.destructuring_pattern(pattern, end, exits);
				self.expression(value, pattern, exits)
			}
			View::Declaration { value, .. } => {
				let defines = self.walker.a.symbols.symbol_of_decl(node);
				let end = self.end(node, next, exits, defines);
				value.map_or(end, |value| self.expression(value, end, exits))
			}
			View::Assignment { target, value, .. } => {
				// a whole `let`/`mutable` is replaced; a write through a `use`
				// alias is a use of the place it designates
				let target = self.walker.strip_groups(target);
				let defines = match (self.walker.view(target), self.walker.a.resolution(target)) {
					(View::Name(_), Resolution::Local(symbol)) => Some(symbol).filter(|&symbol| {
						let kind = self.walker.a.symbols.symbol(symbol).kind;
						matches!(kind, SymbolKind::Let | SymbolKind::Mutable)
							&& !self.resets(target, value)
					}),
					_ => None,
				};
				let end = self.end(node, next, exits, defines);
				let value = value.map_or(end, |value| self.expression(value, end, exits));
				// a name assigned is written, not read
				if defines.is_some() {
					value
				} else {
					self.expression(target, value, exits)
				}
			}
			View::Object { items } | View::TypedObject { members: items, .. } => {
				let tail = self.end(node, next, exits, None);
				let values = items
					.iter()
					.filter_map(|item| match syntax::view(tree, item) {
						View::Assignment { value, .. } => value,
						View::Function { .. } | View::TypeDecl { .. } => None,
						_ => Some(item),
					});
				self.sequence(values, tail, exits)
			}
			View::Call { callee, arguments } => {
				let arguments: SmallVec<[NodeId; 4]> = arguments
					.iter()
					.filter_map(|argument| match syntax::view(tree, argument) {
						View::Assignment { value, .. } => value,
						_ => Some(argument),
					})
					.collect();
				let end = self.end(node, next, exits, None);
				// the places given to the call stay borrowed until it finishes
				let borrowed = self.borrowed_call(callee, &arguments);
				let finish = self.event(borrowed, None, smallvec![end]);
				let arguments = self.sequence(arguments, finish, exits);
				self.expression(callee, arguments, exits)
			}
			View::Name(_) => self.name(node, next, exits),
			_ => {
				let end = self.end(node, next, exits, None);
				let children: SmallVec<[NodeId; 6]> = syntax::children(tree, node).collect();
				self.sequence(children, end, exits)
			}
		}
	}
}
