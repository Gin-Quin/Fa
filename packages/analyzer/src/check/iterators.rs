//! Iterators (types brief §5.0.6, `control-flow/loops.md`, "Element by
//! element"): `values()` of every collection and `keys()` of maps give an
//! `Iterator(T)`, lazy and element by element; its methods `filter`, `map`
//! and `firstValues(count = 1)` give iterators, `find`, `reduce`, `every`,
//! `some` and `toArray()` consume it, and so does a `for` loop.
//!
//! An iterator is a local reference into its collection: a local holding
//! one is invalidated like a `use` by a change of the collection
//! (`REF001`), a loop over one iterates the collection (`REF012`), and it
//! can't be stored in a field or a collection, returned, or captured by an
//! escaping closure (`CL030`).
//!
//! The backends lower the methods by their paths (`Iterator#filter`…) and
//! the collection methods `Array#values`, `Set#values`, `Map#values`,
//! `Map#keys`, `Pool#values`, `Columnar#values`.

use std::sync::Arc;

use crate::check::Walker;
use crate::check::copied_params::note_params;
use crate::check::objects::MemberKind;
use crate::diagnostics::codes::types::CL030;
use crate::ids::{NodeId, PlaceId, SymbolId, TypeId};
use crate::symbols::Resolution;
use crate::syntax::{self, View};
use crate::types::{IntStorage, TypeFlags, TypeKind};

impl Walker<'_> {
	/// The members of an `Iterator(item)`.
	pub(super) fn iterator_member(
		&mut self,
		member: NodeId,
		receiver: TypeId,
		item: TypeId,
		text: &str,
	) -> Option<(TypeId, MemberKind)> {
		let iterator = self.s.types.iterator(item);
		let predicate = self.callback_with(&[item], TypeId::BOOLEAN, 0);
		let ty = match text {
			"filter" => self.method_with_callbacks(&[predicate], iterator),
			"map" => {
				let result = self.builtin_param("Iterator.map", "Result", TypeId::UNKNOWN);
				let transform = self.callback_with(&[item], result, 0);
				let mapped = self.s.types.iterator(result);
				self.method_with_callbacks(&[transform], mapped)
			}
			"find" => {
				let found = self.s.types.optional(item);
				self.method_with_callbacks(&[predicate], found)
			}
			"every" | "some" => self.method_with_callbacks(&[predicate], TypeId::BOOLEAN),
			"reduce" => self.reduce_method("Iterator.reduce", &[item], 0),
			"firstValues" => {
				let natural = {
					let storage = IntStorage::Default;
					self.s
						.types
						.int_range(ethnum::I256::ZERO, storage.range().hi, storage)
				};
				self.method(&[natural], iterator)
			}
			"toArray" => {
				let array = self.s.types.array(item);
				self.method(&[], array)
			}
			_ => {
				self.no_member(member, receiver, text);
				return None;
			}
		};
		let builtin = crate::builtins::by_path(&format!("Iterator#{text}"))?;
		self.set_resolution(member, Resolution::Builtin(builtin));
		Some((ty, MemberKind::Builtin))
	}

	/// The read of a local: `MEM002` when it was consumed (`check_consumed`),
	/// and a local naming an iterator is used up by its read (decided by the
	/// lead, 2026-12-09, `control-flow/loops.md`). Assigned as a whole, a
	/// local naming an iterator is written, not read; a local of an
	/// enclosing function is not this body's.
	pub(crate) fn check_consumed_read(&mut self, n: NodeId) {
		let Resolution::Local(symbol) = self.a.resolution(n) else {
			return;
		};
		let iterator = self.is_iterator_local(symbol);
		if iterator
			&& self.parent(n).is_some_and(
				|parent| matches!(self.view(parent), View::Assignment { target, .. } if target == n),
			) {
			return;
		}
		self.check_consumed(n);
		if !self.body.flow.reachable
			|| !iterator
			|| self.is_outer_value(symbol)
			|| (self.body.flow.consumed.iter()).any(|&(other, _)| other == symbol)
		{
			return;
		}
		self.body.flow.consumed.push((symbol, n));
	}

	/// Whether a local holds an iterator.
	pub(crate) fn is_iterator_local(&self, symbol: SymbolId) -> bool {
		let ty = self.a.symbols.symbol(symbol).ty;
		matches!(self.s.types.kind(ty), TypeKind::Iterator(..))
	}

	/// `values()` (and `keys()` of a map): `() => Iterator(item)`.
	pub(super) fn values_method(&mut self, item: TypeId) -> TypeId {
		let iterator = self.s.types.iterator(item);
		self.method(&[], iterator)
	}

	/// The collection an iterator expression reads, and whether its items
	/// are still the collection's elements (no `map` in the chain):
	/// `people.values().filter(…)` reads `people`. `None` when unknown.
	pub(crate) fn iterator_source(&mut self, n: NodeId) -> Option<(Vec<PlaceId>, bool)> {
		let n = self.strip_groups(n);
		let tree = Arc::clone(&self.tree);
		match syntax::view(&tree, n) {
			View::Name(_) => {
				let Resolution::Local(symbol) = self.a.resolution(n) else {
					return None;
				};
				self.iterator_locals.get(&symbol).cloned()
			}
			View::Call { callee, .. } => {
				let callee = self.strip_groups(callee);
				let View::Access { target, members } = syntax::view(&tree, callee) else {
					return None;
				};
				let member = members.last()?;
				let Resolution::Builtin(builtin) = self.a.resolution(member) else {
					return None;
				};
				let path = crate::builtins::get(builtin).path;
				let (owner, method) = path.split_once('#')?;
				// the target of the last member
				let receiver = if members.len() == 1 {
					target
				} else {
					return None;
				};
				match (owner, method) {
					("Iterator", "filter" | "firstValues") => self.iterator_source(receiver),
					("Iterator", "map") => self
						.iterator_source(receiver)
						.map(|(place, _)| (place, false)),
					(_, "values" | "keys") => {
						Some((self.evaluated_origins(receiver).places.clone(), true))
					}
					_ => None,
				}
			}
			_ => None,
		}
	}

	/// Whether the values of an iterator are those a `map` of its chain
	/// makes, through `filter`, `firstValues` and the locals naming a chain
	/// (a local that can be reassigned may hold another chain: not known).
	/// The JavaScript generator reads the chain the same way
	/// (`made_items_drop`).
	pub(crate) fn made_by_map(&self, n: NodeId) -> bool {
		let n = self.strip_groups(n);
		match self.view(n) {
			View::Name(_) => {
				let Resolution::Local(symbol) = self.a.resolution(n) else {
					return false;
				};
				if crate::lower::copies::is_reassignable(&self.a, symbol) {
					return false;
				}
				let declaration = self.a.symbols.symbol(symbol).decl_node;
				match self.view(declaration) {
					View::Declaration {
						value: Some(value), ..
					} => self.made_by_map(value),
					_ => false,
				}
			}
			View::Call { callee, .. } => {
				let Some(receiver) = self.callee_receiver_node(callee) else {
					return false;
				};
				match self.a.calls.get(&n).map(|info| info.callee) {
					Some(crate::analysis::Callee::Builtin(builtin)) => {
						match crate::builtins::get(builtin).path {
							"Iterator#map" => true,
							"Iterator#filter" | "Iterator#firstValues" => {
								self.made_by_map(receiver)
							}
							_ => false,
						}
					}
					_ => false,
				}
			}
			_ => false,
		}
	}

	/// `CL030`: an iterator stored in a field or a collection, returned, or
	/// captured by an escaping closure. Type part.
	fn report_stored_iterator(&mut self, n: NodeId, how: &str) {
		if !self.reported_once.insert((n, CL030.id)) {
			return;
		}
		let message = format!(
			"an iterator reads its collection while it runs: it can't be {how}. Consume it where it is written, ex: `.toArray()`"
		);
		let diagnostic = self.diagnostic(&CL030, n, message);
		self.report(diagnostic);
	}

	/// `CL030` for a written type that stores an iterator: a collection of
	/// iterators, an object field, a return type.
	pub(super) fn check_stored_iterator_type(&mut self, n: NodeId, ty: TypeId, how: &str) {
		if self.s.types.flags(ty).contains(TypeFlags::HAS_UNKNOWN) {
			return;
		}
		if self.s.types.contains_iterator(ty) {
			self.report_stored_iterator(n, how);
		}
	}

	/// `CL030` for a value stored outside the function walked (in a
	/// parameter, a module-level value, a local of the code around it), by
	/// its inferred type: the frame it was made in ends first.
	pub(crate) fn check_iterator_stored(&mut self, value: NodeId, places: &[PlaceId]) {
		if (places.iter())
			.filter_map(|&place| self.place_symbol(place))
			.any(|root| !self.is_function_local(root))
		{
			let ty = self.a.type_of(value);
			self.iterator_leaves_frame(value, ty, "stored outside the function it is made in");
		}
	}

	/// A value of type `ty` leaves the frame of the function walked (stored
	/// outside it, or captured by a closure that escapes): `CL030` if it
	/// holds an iterator; in a generic body, the type parameters it holds
	/// leave the frame of each instance (`framed_params`, copied_params.rs).
	pub(crate) fn iterator_leaves_frame(&mut self, n: NodeId, ty: TypeId, how: &str) {
		self.check_stored_iterator_type(n, ty, how);
		if self.s.types.flags(ty).contains(TypeFlags::HAS_PARAM) {
			let line = self.line_of(n) as u32;
			note_params(&mut self.framed_params, self.s.types.held_params(ty), line);
		}
	}

	/// Declares a local holding an iterator: a reference into its
	/// collection, invalidated by a change of it (like a `use`).
	pub(crate) fn declare_iterator_local(&mut self, symbol: crate::ids::SymbolId, value: NodeId) {
		if !matches!(
			self.s.types.kind(self.a.symbols.symbol(symbol).ty),
			TypeKind::Iterator(..)
		) {
			return;
		}
		let Some((collection, elements)) = self.iterator_source(value) else {
			return;
		};
		self.iterator_locals
			.insert(symbol, (collection.clone(), elements));
		if self.body.flow.reachable {
			let places = collection
				.into_iter()
				.map(|collection| {
					self.places.child(
						collection,
						crate::flow::Step::Index(crate::flow::Identity::Unknown),
					)
				})
				.collect();
			let state = self.facts.refs.state(crate::flow::refs::RefState {
				places,
				opaque: false,
				bounds: Default::default(),
				readonly: false,
				absent: None,
				invalidated: None,
				reported: false,
			});
			self.body.flow.set_ref_state(symbol, state);
			self.body.flow.bind_reference_alias(symbol, None);
		}
	}
}
