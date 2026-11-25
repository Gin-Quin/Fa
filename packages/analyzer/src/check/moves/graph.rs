//! The control flow of one body for the last uses (`moves.rs`): one event
//! per node that reads a local, defines one, stores a value or can fail;
//! edges for the sequence, the branches of `if`/`when`/`&&`/`||`/`??`, the
//! back edge of a loop, `break`/`continue`/`return`, and the failure edges
//! to the lexical `catch`. A nested function body is not part of it: a
//! lambda reads its captures where it is created, a call of a local
//! function reads them at the call. One backward pass over bit sets tells,
//! for each store, which locals a later event may still read.

use fa_parser::TypedSyntaxTree;
use rustc_hash::FxHashMap;
use smallvec::{SmallVec, smallvec};

use crate::analysis::NodeFlags;
use crate::check::Walker;
use crate::ids::{NodeId, SymbolId};
use crate::symbols::Resolution;
use crate::syntax::{self, View};

type Reads = SmallVec<[SymbolId; 2]>;

#[derive(Default)]
pub(super) struct Graph {
	events: Vec<Event>,
	/// Each store and its event, right after the value is computed.
	pub stores: Vec<(NodeId, usize)>,
	/// The locals the body declares or assigns.
	defined: Vec<SymbolId>,
	/// The bodies of the tests it declares, which have their own graphs.
	pub tests: Vec<NodeId>,
}

struct Event {
	reads: Reads,
	defines: Option<SymbolId>,
	next: SmallVec<[usize; 2]>,
}

/// Where the control goes on a failure, a `break` and a `continue`.
#[derive(Clone, Copy)]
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

/// The locals still read after each store, by symbol.
pub(super) struct Liveness {
	bits: FxHashMap<SymbolId, usize>,
	words: usize,
	live: Vec<u64>,
}

impl Graph {
	/// The graph of a body (a function body, a started block, a `watch`
	/// body, a test, the module). Event 0 is the exit.
	pub fn build(walker: &Walker<'_>, body: NodeId) -> Self {
		let mut builder = Builder {
			walker,
			tree: &walker.tree,
			graph: Self::default(),
		};
		builder.event(SmallVec::new(), None, SmallVec::new());
		let exits = Exits {
			failure: 0,
			break_to: None,
			continue_to: None,
		};
		builder.expression(body, 0, exits);
		builder.graph
	}

	/// Whether the body defines this local (its declaration is in it).
	pub fn defines(&self, symbol: SymbolId) -> bool {
		self.defined.contains(&symbol)
	}

	/// One backward pass (repeated while a back edge changes something):
	/// a local is live before an event when the event reads it, or when it
	/// is live after the event and the event doesn't define it again.
	pub fn liveness(&self, symbols: &[SymbolId]) -> Liveness {
		let bits: FxHashMap<SymbolId, usize> = symbols
			.iter()
			.enumerate()
			.map(|(bit, &symbol)| (symbol, bit))
			.collect();
		let words = symbols.len().div_ceil(64);
		let mut live = vec![0u64; self.events.len() * words];
		let mut row = vec![0u64; words];
		let mut changed = true;
		while changed {
			changed = false;
			// successors are mostly built before their predecessors
			for (index, event) in self.events.iter().enumerate() {
				self.live_after(&live, index, words, &mut row);
				if let Some(bit) = event.defines.and_then(|symbol| bits.get(&symbol)) {
					row[bit / 64] &= !(1 << (bit % 64));
				}
				for bit in event.reads.iter().filter_map(|symbol| bits.get(symbol)) {
					row[bit / 64] |= 1 << (bit % 64);
				}
				let slot = &mut live[index * words..(index + 1) * words];
				if slot != row.as_slice() {
					slot.copy_from_slice(&row);
					changed = true;
				}
			}
		}
		Liveness { bits, words, live }
	}

	/// The union of what is live before the successors of an event.
	fn live_after(&self, live: &[u64], index: usize, words: usize, row: &mut [u64]) {
		row.fill(0);
		for &next in &self.events[index].next {
			for (word, value) in row.iter_mut().zip(&live[next * words..(next + 1) * words]) {
				*word |= value;
			}
		}
	}

	/// Whether a later event may read the local after this store's event.
	pub fn read_after(&self, liveness: &Liveness, event: usize, symbol: SymbolId) -> bool {
		let Some(&bit) = liveness.bits.get(&symbol) else {
			return true;
		};
		let mut row = vec![0u64; liveness.words];
		self.live_after(&liveness.live, event, liveness.words, &mut row);
		row[bit / 64] & (1 << (bit % 64)) != 0
	}
}

impl Builder<'_, '_> {
	fn event(
		&mut self,
		reads: Reads,
		defines: Option<SymbolId>,
		next: SmallVec<[usize; 2]>,
	) -> usize {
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
		self.node_event(node, next, exits, defines, Reads::new())
	}

	/// A name: the locals it reads, then the store of its value (a local
	/// is read and stored only through a name).
	fn name(&mut self, node: NodeId, next: usize, exits: Exits) -> usize {
		let mut tail = next;
		if self.walker.copy_sites.contains(&node) {
			tail = self.event(SmallVec::new(), None, smallvec![tail]);
			self.graph.stores.push((node, tail));
		}
		let reads = self
			.walker
			.move_reads
			.get(&node)
			.map_or_else(SmallVec::new, |reads| reads.iter().copied().collect());
		self.node_event(node, tail, exits, None, reads)
	}

	fn node_event(
		&mut self,
		node: NodeId,
		next: usize,
		exits: Exits,
		defines: Option<SymbolId>,
		reads: Reads,
	) -> usize {
		let flags = self.walker.a.flags_of(node);
		let fails = flags.contains(NodeFlags::SINK_CHECK)
			|| flags.contains(NodeFlags::CAN_FAIL)
				&& matches!(
					syntax::view(self.tree, node),
					View::Call { .. }
						| View::Index { .. }
						| View::Arithmetic { .. }
						| View::Negate(_)
						| View::Await(_)
						| View::Assert(_)
						| View::Copy(_)
				);
		if reads.is_empty() && defines.is_none() && !fails {
			return next;
		}
		let mut successors = smallvec![next];
		if fails {
			successors.push(exits.failure);
		}
		self.event(reads, defines, successors)
	}

	/// The locals whose places these values designate (a name, an alias,
	/// a field or an item of one, a branch's result, a receiver, what a
	/// lambda captures): a stored value is transferred, not borrowed.
	fn borrowed(&self, values: impl IntoIterator<Item = NodeId>) -> Reads {
		let walker = self.walker;
		let mut reads = Reads::new();
		let mut pending: Vec<NodeId> = values.into_iter().collect();
		while let Some(node) = pending.pop() {
			let node = walker.strip_groups(node);
			if walker.copy_sites.contains(&node) {
				continue;
			}
			if let Some(inputs) = crate::lower::copies::result_inputs(&walker.tree, node) {
				pending.extend(inputs);
				continue;
			}
			match walker.view(node) {
				View::Access { target, .. }
				| View::OptionalAccess { target, .. }
				| View::Index { target, .. } => pending.push(target),
				View::Call { callee, .. } => pending.push(callee),
				View::Lambda { .. } => {
					let captures = walker.a.functions.get(&node).map(|info| &info.captures);
					reads.extend(captures.into_iter().flatten().copied());
				}
				_ => reads.extend(walker.move_reads.get(&node).into_iter().flatten().copied()),
			}
		}
		reads
	}

	/// A loop: `head` is where `continue` and the back edge go; `enter`
	/// builds the condition or the iterable before the head's choice.
	fn repeat(
		&mut self,
		body: NodeId,
		next: usize,
		exits: Exits,
		condition: Option<NodeId>,
	) -> usize {
		let head = self.event(SmallVec::new(), None, SmallVec::new());
		let inner = Exits {
			break_to: Some(next),
			continue_to: Some(head),
			..exits
		};
		let body = self.expression(body, head, inner);
		let choice = self.event(SmallVec::new(), None, smallvec![body, next]);
		let start = condition.map_or(choice, |condition| {
			self.expression(condition, choice, exits)
		});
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
				let captures: Reads = self
					.walker
					.a
					.functions
					.get(&node)
					.map_or_else(SmallVec::new, |info| {
						info.captures.iter().copied().collect()
					});
				let tail = self.end(node, next, exits, None);
				self.event(captures, None, smallvec![tail])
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
				let branches = match self.walker.view(condition) {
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
			View::While { condition, body } => self.repeat(body, next, exits, Some(condition)),
			View::WhileLet { value, body, .. } => self.repeat(body, next, exits, Some(value)),
			View::Loop(body) => {
				let head = self.event(SmallVec::new(), None, SmallVec::new());
				let inner = Exits {
					break_to: Some(next),
					continue_to: Some(head),
					..exits
				};
				let body = self.expression(body, head, inner);
				self.graph.events[head].next.push(body);
				head
			}
			View::For { iterable, body, .. } => {
				let head = self.repeat(body, next, exits, None);
				self.expression(iterable, head, exits)
			}
			View::Declaration { value, .. } => {
				let defines = self.walker.a.symbols.symbol_of_decl(node);
				let end = self.end(node, next, exits, defines);
				value.map_or(end, |value| self.expression(value, end, exits))
			}
			View::Assignment { target, value, .. } => {
				let target = self.walker.strip_groups(target);
				let defines = match (self.walker.view(target), self.walker.a.resolution(target)) {
					(View::Name(_), Resolution::Local(symbol)) => Some(symbol),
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
				let borrowed = self.borrowed(arguments.iter().copied().chain([callee]));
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
