//! Reactivity (advanced brief §11, `advanced/reactivity.md`): `state`,
//! `derived` and `watch` over the runtime's sources and observers
//! (`fa_runtime.c`, "reactivity"), as the JavaScript backend does over
//! `runtime/reactive.js`.
//!
//! Values stay plain; only the places the analysis lists are instrumented
//! (`Analysis::reactive_reads`, `reactive_writes`, `reactive_args`,
//! `watches`).
//!
//! - A `state` value has a source (`FaSource *`) in a slot of its own: a
//!   global at the top level of the module, an alloca in a function. A
//!   `state` field has a source kept by the runtime per object address.
//! - A read is preceded by `fa_track(source)`; a write is followed by
//!   `fa_notify(source)` (for a flat value, only when the value changed; a
//!   new map key also notifies the size).
//! - `derived` and `watch` bodies are functions of the observer, run by the
//!   runtime: they read the locals around them through an environment
//!   holding pointers to them, or copies of the `mutable` ones, made when the
//!   observer is declared. A derived value keeps its value in a block of
//!   the observer; reading it is `fa_derived_read`.
//! - `fa_reactive_flush()` runs the pending watch blocks before each wait
//!   (tasks.rs) and when the entry code, a test or a task ends.
//! - A `watch` outside the top level of the module is disposed at the end of
//!   its block (a cleanup of the block); `subscription.stop()` disposes it.
//! - A function given reactive places (D24) is one function: its callers set
//!   the sources of the arguments that have one (`fa_argument_source_set`)
//!   right before the call, and it takes them as it starts
//!   (`fa_argument_source_get` clears the slot): a slot is null outside a
//!   call, so a caller that gives no source leaves its callee null ones.
//! - A scope frees the `state` sources, derived values and statement
//!   `watch` blocks it made where it ends (`Cleanup::Release`,
//!   `fa_reactive_drop`), a call's list source its statement; the module's
//!   live until the end of the program (`fa_reactive_release`).

use fa_analyzer::analysis::{Argument, ReactivePlace, ReactiveRoot, ReactiveStep};
use fa_analyzer::ids::{NodeId, SigId, SymbolId};
use fa_analyzer::lower::copies::is_mutated_param;
use fa_analyzer::symbols::{Resolution, SymbolKind};
use fa_analyzer::syntax::View;
use fa_analyzer::types::{CollKind, TypeKind};
use inkwell::IntPredicate;
use inkwell::module::Linkage;
use inkwell::types::{BasicType, BasicTypeEnum};
use inkwell::values::{BasicValue, FunctionValue, IntValue, PointerValue};
use rustc_hash::FxHashMap;

use crate::error::Error;
use crate::lower::references::WriteBack;
use crate::lower::values::{IntRepr, Repr, Val};
use crate::lower::{Lowering, Slot};

/// How a derived value or a watch block sees a local declared around it.
#[derive(Copy, Clone)]
enum Capture {
	/// Its address (`captured_address`).
	Reference(SymbolId, Repr),
	/// A local function's borrowed environment. Calls read its captures
	/// even if the observer also holds its own copies of those locals.
	Function(SymbolId, Repr),
	/// A copy of its value made when the observer is declared (a `mutable`
	/// local that can be copied: later writes don't reach the observer).
	Copy(SymbolId, Repr),
	/// A pointer to the slot holding the source of a parameter given a
	/// reactive place.
	Param(SymbolId),
	/// A `mutates` parameter of a function that may receive a reactive
	/// place: the address of the place when it has a source, else of a copy
	/// made when the observer is declared, held after it (`either_type`).
	Either(SymbolId, Repr),
}

impl<'ctx> Lowering<'_, 'ctx> {
	/// Whether a program uses reactivity: its sources and observers are
	/// released at its end.
	pub(crate) fn program_uses_reactivity(&self) -> bool {
		let uses =
			|analysis: &fa_analyzer::analysis::Analysis| {
				!analysis.watches.is_empty()
					|| !analysis.reactive_writes.is_empty()
					|| !analysis.reactive_reads.is_empty()
					|| analysis.symbols.symbols().iter().any(|symbol| {
						matches!(symbol.kind, SymbolKind::Reactive | SymbolKind::Derived)
					})
			};
		uses(self.analysis) || self.other_files.values().any(|state| uses(state.analysis))
	}

	/// A call of a reactivity function of the runtime returning a pointer.
	fn reactive_call(
		&self,
		name: &str,
		arguments: &[inkwell::values::BasicMetadataValueEnum<'ctx>],
	) -> Result<PointerValue<'ctx>, Error> {
		Ok(self
			.call_value(self.runtime.function(name)?, arguments)?
			.into_pointer_value())
	}

	// ── sources ─────────────────────────────────────────────────────────

	/// The slot holding the source of a `state` value: a global at the top
	/// level, created on first use; in a function, the second field of the
	/// value's cell (`state_cell`), bound with its slot.
	fn source_slot(&mut self, symbol: SymbolId) -> Result<PointerValue<'ctx>, Error> {
		if let Some(&slot) = self.reactive_sources.get(&symbol) {
			return Ok(slot);
		}
		let data = self.analysis.symbols.symbol(symbol);
		if self.owner_of_scope(data.scope).is_some() {
			// the cell of a local of this function, made on first use
			let declaration = data.decl_node;
			self.slot_of(symbol, declaration)?;
			return self.reactive_sources.get(&symbol).copied().ok_or_else(|| {
				self.unsupported(
					declaration.index(),
					"a `state` value seen without its source",
				)
			});
		}
		let global = self
			.module
			.add_global(self.pointer_type(), None, "fa.source");
		global.set_linkage(Linkage::Internal);
		global.set_initializer(&self.pointer_type().const_null());
		let slot = global.as_pointer_value();
		self.reactive_sources.insert(symbol, slot);
		Ok(slot)
	}

	/// The `state` values and the objects of the `state` fields whose sources
	/// node `n` tracks or notifies, named or designated by a reference: a
	/// function containing `n` captures them.
	pub(crate) fn reactive_values_at(&self, n: NodeId) -> Vec<SymbolId> {
		let reads = self.analysis.reactive_reads.get(&n).into_iter();
		let writes = self.analysis.reactive_writes.get(&n).into_iter().flatten();
		reads
			.chain(writes)
			.filter_map(|place| self.root_symbol(place))
			.collect()
	}

	/// The local holding the source of a place: a `state` value, or the
	/// root of the object of a `state` field (`counter` for
	/// `counter.inner.count`, also when `use count = counter.inner.count`
	/// designates it).
	fn root_symbol(&self, place: &ReactivePlace) -> Option<SymbolId> {
		let mut current = match place.root {
			ReactiveRoot::Value(symbol) => return Some(symbol),
			ReactiveRoot::Param(_) | ReactiveRoot::Element(_) => return None,
			ReactiveRoot::Field { access, .. } => access,
		};
		loop {
			match self.view(current) {
				View::Access { target, .. }
				| View::OptionalAccess { target, .. }
				| View::Index { target, .. } => current = target,
				View::Group(inner) => current = inner,
				_ => break,
			}
		}
		match self.analysis.resolution(current) {
			Resolution::Local(symbol) => Some(symbol),
			_ => None,
		}
	}

	/// The type of the cell of a local `state` value: its value, then its
	/// source.
	fn state_cell_type(&self, repr: Repr) -> inkwell::types::StructType<'ctx> {
		self.context
			.struct_type(&[self.llvm_type(repr), self.pointer_type().into()], false)
	}

	/// The slot of a local `state` value, in a cell holding its source after
	/// it: the address of the value, which a borrowed environment, a kept
	/// `start do` and an observer capture, designates its source too.
	pub(crate) fn state_cell(&mut self, symbol: SymbolId, repr: Repr) -> Result<Slot<'ctx>, Error> {
		let pointer = self.alloca_type(self.state_cell_type(repr).into(), "state")?;
		// its source's address, next to it in the entry block
		let builder = self.context.create_builder();
		let alloca = pointer.as_instruction_value().expect("an alloca");
		match alloca.get_next_instruction() {
			Some(next) => builder.position_before(&next),
			None => builder.position_at_end(alloca.get_parent().expect("a block")),
		}
		let source = builder.build_struct_gep(self.state_cell_type(repr), pointer, 1, "source")?;
		self.reactive_sources.insert(symbol, source);
		Ok(Slot { pointer, repr })
	}

	/// The slot of a copy of a captured local (an escaping function value's,
	/// a detached task's): a `state` value's is a cell too, with no source,
	/// so that a capture of its address designates a source.
	pub(crate) fn captured_copy_slot(
		&mut self,
		symbol: SymbolId,
		repr: Repr,
	) -> Result<Slot<'ctx>, Error> {
		if !self.is_state(symbol) {
			return self.alloca(repr, "captured");
		}
		let slot = self.state_cell(symbol, repr)?;
		let source = self.reactive_sources[&symbol];
		self.builder
			.build_store(source, self.pointer_type().const_null())?;
		Ok(slot)
	}

	/// The address a borrowed environment, a kept `start do` or an observer
	/// captures of a local: its slot, or its derived value's observer slot.
	pub(crate) fn captured_address(
		&mut self,
		symbol: SymbolId,
		node: NodeId,
	) -> Result<PointerValue<'ctx>, Error> {
		if self.is_derived(symbol) {
			return self.derived_slot(symbol);
		}
		Ok(self.slot_of(symbol, node)?.pointer)
	}

	/// Binds a captured address (`captured_address`) in the function being
	/// lowered: a `state` value's source with it. Returns the slot it
	/// replaces.
	pub(crate) fn bind_captured_address(
		&mut self,
		symbol: SymbolId,
		pointer: PointerValue<'ctx>,
		repr: Repr,
	) -> Result<Option<Slot<'ctx>>, Error> {
		if self.is_derived(symbol) {
			self.derived_nodes.insert(symbol, pointer);
			return Ok(None);
		}
		if self.is_state(symbol) {
			let source =
				self.builder
					.build_struct_gep(self.state_cell_type(repr), pointer, 1, "source")?;
			self.reactive_sources.insert(symbol, source);
		}
		Ok(self.slots.insert(symbol, Slot { pointer, repr }))
	}

	/// `state x = value`: a mutable value and its new source.
	pub(crate) fn reactive_declaration(
		&mut self,
		node: NodeId,
		value: Option<NodeId>,
	) -> Result<Val<'ctx>, Error> {
		let result = self.declaration(node, value)?;
		if result.repr == Repr::Never {
			return Ok(result);
		}
		let Some(symbol) = self.analysis.symbols.symbol_of_decl(node) else {
			return Ok(result);
		};
		// a new source at each declaration (a loop declares a new value)
		let slot = self.source_slot(symbol)?;
		let source = self.reactive_call("fa_source_new", &[])?;
		self.builder.build_store(slot, source)?;
		self.release_at_scope_end(node, source);
		Ok(result)
	}

	/// Frees a source or an observer made by `node` at the end of its scope
	/// (a module-level one lives as long as the program).
	fn release_at_scope_end(&self, node: NodeId, made: PointerValue<'ctx>) {
		if !self.is_module_statement(node) {
			let release = super::ownership::Cleanup::Release(made, false);
			self.cleanups.borrow_mut().push(release);
		}
	}

	/// The source of a reactive place, `None` when it isn't reactive here
	/// (a parameter given a plain value is a null source at run time) or
	/// can't be designated without evaluating code again: an index with
	/// effects is not followed (its container's source is coarser, still
	/// correct). An object's source is made outside an observer only when
	/// `given` (to a parameter or a loop's element: an observer may read it
	/// later); a read or a write there needs none.
	fn place_source(
		&mut self,
		place: &ReactivePlace,
		given: bool,
	) -> Result<Option<PointerValue<'ctx>>, Error> {
		let i64 = self.context.i64_type();
		let mut source = match place.root {
			ReactiveRoot::Value(symbol) => {
				let slot = self.source_slot(symbol)?;
				self.builder
					.build_load(self.pointer_type(), slot, "")?
					.into_pointer_value()
			}
			ReactiveRoot::Param(symbol) | ReactiveRoot::Element(symbol) => {
				match self.held_source_slot(symbol)? {
					Some(slot) => self
						.builder
						.build_load(self.pointer_type(), slot, "")?
						.into_pointer_value(),
					None => return self.missing_element_source(place.root),
				}
			}
			ReactiveRoot::Field { access, member } => {
				let (View::Access { target, members } | View::OptionalAccess { target, members }) =
					self.view(access)
				else {
					return Ok(None);
				};
				let members: Vec<NodeId> = members.iter().collect();
				let Some(&field) = members.get(member as usize) else {
					return Ok(None);
				};
				if !self.is_place(target) {
					return Ok(None);
				}
				let slot = self.place(target)?;
				let slot = self.place_members(
					slot,
					self.type_of(target),
					members[..member as usize].iter().copied(),
				)?;
				let index = match (self.analysis.resolution(field), slot.repr) {
					(Resolution::Field(..), Repr::Object(object)) => {
						self.concrete_field_index(object, field)?
					}
					(Resolution::Field(_, index), _) => u32::from(index),
					_ => 0,
				};
				// a `state` field or a relation side (by its offset, as the
				// runtime notifies it): a child of its object's source, which
				// the object holds in its hidden last field
				let (Repr::Object(ty) | Repr::Row(ty)) = slot.repr else {
					return Ok(None);
				};
				let Some(last) = self.source_field(ty) else {
					return Ok(None);
				};
				let side = self
					.types()
					.fields_of(ty)
					.get(index as usize)
					.and_then(|field| self.side_source_key(ty, field.name));
				let place = match slot.repr {
					Repr::Row(_) => {
						self.row_field(&self.builder, slot.pointer, ty, last as usize)?
					}
					_ => self.builder.build_struct_gep(
						self.object_type(ty),
						slot.pointer,
						last,
						"",
					)?,
				};
				let given = self.context.i32_type().const_int(u64::from(given), false);
				let object =
					self.reactive_call("fa_object_source", &[place.into(), given.into()])?;
				let (kind, key) = side.map_or((1, u64::from(index)), |offset| (4, offset));
				self.reactive_call(
					"fa_source_child",
					&[
						object.into(),
						i64.const_int(kind, false).into(),
						i64.const_int(key, false).into(),
					],
				)?
			}
		};
		for step in &place.steps {
			let (kind, key) = match *step {
				ReactiveStep::Field(name) => (1, i64.const_int(name.index() as u64, false)),
				ReactiveStep::Index(index)
				| ReactiveStep::Position(index)
				| ReactiveStep::Item(index) => match self.pure_key(index)? {
					// a position: the element, or the end when it is negative
					Some(key) if matches!(step, ReactiveStep::Position(_)) => (3, key),
					Some(key) => (2, key),
					None => break,
				},
				ReactiveStep::Length | ReactiveStep::Size => (0, i64.const_zero()),
				ReactiveStep::Last(callee) => match self.last_position(callee)? {
					Some(position) => (2, position),
					None => break,
				},
			};
			// an element an addition may have created: found, never created
			source = match step {
				ReactiveStep::Item(_) | ReactiveStep::Last(_) => {
					self.reactive_call("fa_source_item", &[source.into(), key.into()])?
				}
				_ => self.reactive_call(
					"fa_source_child",
					&[source.into(), i64.const_int(kind, false).into(), key.into()],
				)?,
			};
		}
		Ok(Some(source))
	}

	/// Before a loop whose variable is an element with a source of its own
	/// (`Analysis::reactive_elements`): its collection's source, evaluated
	/// once, and the slot of the round's position (`counter`).
	pub(crate) fn bind_element_source(
		&mut self,
		variable: Option<SymbolId>,
		counter: PointerValue<'ctx>,
	) -> Result<(), Error> {
		let elements = &self.analysis.reactive_elements;
		let Some((symbol, entry)) = variable.and_then(|symbol| elements.get_key_value(&symbol))
		else {
			return Ok(());
		};
		if let Some(source) = self.place_source(entry, true)? {
			self.element_sources.insert(*symbol, (source, counter));
		}
		Ok(())
	}

	/// A root without a source here: an element whose collection has one
	/// is a loop form that doesn't bind it (`bind_element_source`).
	fn missing_element_source(
		&mut self,
		root: ReactiveRoot,
	) -> Result<Option<PointerValue<'ctx>>, Error> {
		if let ReactiveRoot::Element(symbol) = root
			&& let Some(entry) = self.analysis.reactive_elements.get(&symbol).cloned()
			&& self.place_source(&entry, true)?.is_some()
		{
			let at = self.analysis.symbols.symbol(symbol).decl_node;
			let message = "a loop variable over a reactive collection without its source";
			return Err(self.unsupported(at.index(), message));
		}
		Ok(None)
	}

	/// The position of the last element of the array a `push` (`callee`,
	/// an access) was called on, after it, when the array is a place.
	fn last_position(&mut self, callee: NodeId) -> Result<Option<IntValue<'ctx>>, Error> {
		let View::Access { target, members } = self.view(callee) else {
			return Ok(None);
		};
		if !self.is_place(target) {
			return Ok(None);
		}
		let slot = self.place(target)?;
		let receiver = members.iter().take(members.len() - 1);
		let slot = self.place_members(slot, self.type_of(target), receiver)?;
		let array = self.load(slot)?;
		let length = match array.repr {
			Repr::Array(_) => self.array_length(array)?.int(),
			Repr::Growing(_) => {
				let pointer = array.value.expect("an array").into_pointer_value();
				self.growing_length(&self.builder, pointer)?
			}
			_ => return Ok(None),
		};
		let one = self.context.i64_type().const_int(1, false);
		Ok(Some(self.builder.build_int_sub(length, one, "")?))
	}

	/// The key of an element or an entry, when evaluating it again is pure
	/// (a literal or a local): an integer, or the hash of a key.
	fn pure_key(&mut self, node: NodeId) -> Result<Option<IntValue<'ctx>>, Error> {
		let mut inner = node;
		while let View::Group(group) = self.view(inner) {
			inner = group;
		}
		let pure = match self.view(inner) {
			View::Integer(_) | View::String(_) | View::Boolean(_) => true,
			View::Name(_) => matches!(self.analysis.resolution(inner), Resolution::Local(_)),
			_ => false,
		};
		if !pure {
			return Ok(None);
		}
		self.untracked += 1;
		let value = self.expr(node);
		self.untracked -= 1;
		let value = value?;
		let i64 = self.context.i64_type();
		Ok(match value.repr {
			Repr::Int(int) => Some(self.int_to(value.int(), int, IntRepr::I64)?),
			Repr::Bool | Repr::Enum(_) => {
				Some(self.builder.build_int_z_extend(value.int(), i64, "")?)
			}
			Repr::Str => Some(self.hash_of(value)?),
			_ => None,
		})
	}

	/// `fa_track` of the source a read node reads, before it is read.
	pub(crate) fn track_read(&mut self, node: NodeId) -> Result<(), Error> {
		if self.untracked > 0 {
			return Ok(());
		}
		let read = match self.view(node) {
			// a built-in method reading its receiver: tracked on the callee
			View::Call { callee, .. } if !self.analysis.reactive_reads.contains_key(&node) => {
				callee
			}
			_ => node,
		};
		let Some(place) = self.analysis.reactive_reads.get(&read).cloned() else {
			return Ok(());
		};
		if let Some(source) = self.place_source(&place, false)? {
			self.call_runtime("fa_track", &[source.into()])?;
		}
		Ok(())
	}

	/// Notifies the sources a call wrote.
	pub(crate) fn notify_call(&mut self, node: NodeId) -> Result<(), Error> {
		if self.untracked > 0 || self.terminated_block() {
			return Ok(());
		}
		let Some(places) = self.analysis.reactive_writes.get(&node).cloned() else {
			return Ok(());
		};
		for place in &places {
			if let Some(source) = self.place_source(place, false)? {
				self.call_runtime("fa_notify", &[source.into()])?;
			}
		}
		Ok(())
	}

	/// Whether the current block already ended.
	fn terminated_block(&self) -> bool {
		self.builder
			.get_insert_block()
			.is_some_and(|block| block.get_terminator().is_some())
	}

	/// An assignment or a compound assignment (`node`, to `target`) writing
	/// reactive places: the previous value of a flat place, the write
	/// (`write`), then the notifications (only on a change of a flat value;
	/// a map entry with a new key also changes the size).
	pub(crate) fn reactive_write(
		&mut self,
		node: NodeId,
		target: NodeId,
		write: impl FnOnce(&mut Self) -> Result<Val<'ctx>, Error>,
	) -> Result<Val<'ctx>, Error> {
		let places = match self.analysis.reactive_writes.get(&node) {
			Some(places) if self.untracked == 0 => places.clone(),
			_ => return write(self),
		};
		let mut inner = target;
		while let View::Group(group) = self.view(inner) {
			inner = group;
		}
		let flat = matches!(
			self.node_repr(inner),
			Ok(Repr::Int(_)
				| Repr::Bool
				| Repr::F64
				| Repr::F32
				| Repr::Percentage
				| Repr::Str
				| Repr::Enum(_))
		) && self.is_place(inner)
			&& !matches!(self.view(inner), View::Index { .. });
		// a map entry: its size before
		let mut size = None;
		if let View::Index {
			target: container, ..
		} = self.view(inner)
			&& matches!(
				self.types().kind(self.type_of(container)),
				TypeKind::Collection(CollKind::Map | CollKind::GrowingMap, ..)
			)
			&& self.is_place(container)
			&& let Some(place) = places
				.iter()
				.find(|place| matches!(place.steps.last(), Some(ReactiveStep::Index(_))))
		{
			let mut place = place.clone();
			place.steps.pop();
			place.steps.push(ReactiveStep::Size);
			let slot = self.place(container)?;
			let map = self.load(slot)?;
			let before = self.table_size(map)?.int();
			size = Some((slot, before, place));
		}
		let previous = if flat {
			let slot = self.place(inner)?;
			let value = self.load(slot)?;
			// a string keeps its bytes for the comparison
			let value = self.emit_copy(value)?;
			Some((slot, value))
		} else {
			None
		};
		let result = write(self)?;
		if result.repr == Repr::Never || self.terminated_block() {
			return Ok(result);
		}
		let notify = self.append_block("notify");
		let done = self.append_block("notified");
		match previous {
			Some((slot, old)) => {
				let current = self.load(slot)?;
				let same = self.values_equal_any(old, current, node)?;
				self.emit_drop(old)?;
				self.builder.build_conditional_branch(same, done, notify)?;
			}
			None => {
				self.builder.build_unconditional_branch(notify)?;
			}
		}
		self.builder.position_at_end(notify);
		for place in &places {
			if let Some(source) = self.place_source(place, false)? {
				self.call_runtime("fa_notify", &[source.into()])?;
			}
		}
		self.builder.build_unconditional_branch(done)?;
		self.builder.position_at_end(done);
		if let Some((slot, before, place)) = size {
			let map = self.load(slot)?;
			let after = self.table_size(map)?.int();
			let changed = self
				.builder
				.build_int_compare(IntPredicate::NE, before, after, "")?;
			let notify = self.append_block("notify_size");
			let done = self.append_block("notified_size");
			self.builder
				.build_conditional_branch(changed, notify, done)?;
			self.builder.position_at_end(notify);
			if let Some(source) = self.place_source(&place, false)? {
				self.call_runtime("fa_notify", &[source.into()])?;
			}
			self.builder.build_unconditional_branch(done)?;
			self.builder.position_at_end(done);
		}
		Ok(result)
	}

	/// `fa_reactive_flush()` where the entry code or a test ends, by
	/// returning or by an error, when the program has `watch` blocks. The
	/// blocks of the scopes an error leaves are destroyed first (at a normal
	/// end, those scopes have ended already).
	pub(crate) fn flush_watches(&mut self) -> Result<(), Error> {
		let watches = |analysis: &fa_analyzer::analysis::Analysis| !analysis.watches.is_empty();
		let any = watches(self.analysis)
			|| self
				.other_files
				.values()
				.any(|state| watches(state.analysis));
		if !any || self.terminated_block() {
			return Ok(());
		}
		let cleanups = self.cleanups.borrow().clone();
		for entry in cleanups.into_iter().rev() {
			match entry {
				super::ownership::Cleanup::Dispose(observer) => {
					self.call_runtime("fa_dispose", &[observer.into()])?;
				}
				super::ownership::Cleanup::Release(made, _) => {
					self.call_runtime("fa_reactive_drop", &[made.into()])?;
				}
				_ => {}
			}
		}
		self.call_runtime("fa_reactive_flush", &[])?;
		Ok(())
	}

	// ── the parameters given reactive places (D24) ──────────────────────

	/// Whether the function `declaration` receives its argument sources: the
	/// analyzer's receivers (this file's), closed across the files by the
	/// program fact (`facts::REACTIVE_CALLEES`; in one module, from every
	/// file once).
	fn receives(&self, declaration: NodeId) -> bool {
		if !self.analysis.reactive_receivers.contains(&declaration) {
			return false;
		}
		let key =
			crate::facts::callee_key(self.session, self.session.module_id(self.file), declaration);
		let Some(facts) = &self.program_facts else {
			let receivers = self.program_receivers.get_or_init(|| {
				let mut files: Vec<_> = self.other_files.keys().copied().collect();
				files.push(self.file);
				let edges = crate::facts::reactive_passes(self.session, &files);
				crate::facts::close_receivers(edges)
			});
			return receivers.contains(&key);
		};
		facts
			.consulted(crate::facts::REACTIVE_CALLEES, self.fact_log.as_deref())
			.contains(&key)
	}

	/// The captures whose sources a borrowed environment holds after them:
	/// the parameters of a function that may receive reactive places.
	pub(crate) fn captured_sources(&mut self, captures: &[SymbolId]) -> Vec<SymbolId> {
		let filter = |symbol: &SymbolId| {
			self.analysis.reactive_elements.contains_key(symbol)
				|| (self.analysis.param_function(*symbol))
					.is_some_and(|function| self.receives(function))
		};
		captures.iter().copied().filter(filter).collect()
	}

	/// A slot holding no source, for a captured parameter whose source this
	/// function doesn't have.
	pub(crate) fn null_source_slot(&mut self) -> Result<PointerValue<'ctx>, Error> {
		let slot = self.alloca_type(self.pointer_type().into(), "no_source")?;
		self.builder
			.build_store(slot, self.pointer_type().const_null())?;
		Ok(slot)
	}

	/// The slot of the source a parameter or a loop variable holds here
	/// (a captured one: its function's); a loop variable's, the child of its
	/// collection's at the round's position, is made (by a write, or a
	/// lambda or a task capturing it).
	pub(crate) fn held_source_slot(
		&mut self,
		symbol: SymbolId,
	) -> Result<Option<PointerValue<'ctx>>, Error> {
		if let Some(&slot) = self.param_sources.get(&symbol) {
			return Ok(Some(slot));
		}
		let Some(&(collection, counter)) = self.element_sources.get(&symbol) else {
			return Ok(None);
		};
		let i64 = self.context.i64_type();
		let position = self.builder.build_load(i64, counter, "")?;
		let arguments = [
			collection.into(),
			i64.const_int(2, false).into(),
			position.into(),
		];
		let source = self.reactive_call("fa_source_child", &arguments)?;
		let slot = self.alloca_type(self.pointer_type().into(), "element_source")?;
		self.builder.build_store(slot, source)?;
		Ok(Some(slot))
	}

	/// Before a call giving reactive places: the source of each argument's
	/// place that has one (the slots of the others stay null), and for a
	/// variadic parameter a list source whose child i is the i-th value's
	/// (a lone spread: its own). A place with a source reaches a function
	/// that receives (`receives`); its object's source is made outside an
	/// observer only for a parameter the callee mutates (`sig`; a read-only
	/// one is a copy for the callee's observers).
	pub(crate) fn pass_argument_sources(
		&mut self,
		call: NodeId,
		sig: Option<SigId>,
		variadic_array: Option<Val<'ctx>>,
		write_backs: &mut Vec<WriteBack<'ctx>>,
	) -> Result<(), Error> {
		// a detached task's arguments are copies, which have no dependents
		let Some(mut places) = self.analysis.reactive_args.get(&call).cloned() else {
			return Ok(());
		};
		if self.is_detached_start(call) {
			return Ok(());
		}
		let mut list = None;
		let arguments = self
			.analysis
			.call(call)
			.map_or(&[][..], |info| &info.arguments);
		for (at, argument) in arguments.iter().enumerate() {
			if let Argument::Variadic(values) = argument {
				let spread =
					(values.iter()).position(|&value| matches!(self.view(value), View::Spread(_)));
				// the values after a spread: their indices are known at run time only
				if values.len() != 1 || spread != Some(0) {
					list = Some((
						at,
						at + spread.unwrap_or(values.len()),
						values.first().copied(),
					));
				}
			}
		}
		if let Some((_, end, _)) = list {
			places.truncate(end);
		}
		let mut sources = Vec::new();
		let variadic = list.map_or(usize::MAX, |(at, ..)| at);
		for (at, place) in places.iter().enumerate() {
			let given = sig.is_none_or(|sig| {
				(self.types()).param_mutated(self.types().sig(sig), at.min(variadic))
			});
			sources.push(match place {
				Some(place) => self.place_source(place, given)?,
				None => None,
			});
		}
		if let Some((at, _, first)) = list {
			let items = sources.split_off(at.min(sources.len()));
			sources.resize(at, None);
			let list = match variadic_array {
				Some(array) if items.iter().any(Option::is_some) => {
					let length = self.array_length(array)?.int();
					Some(self.reactive_call("fa_list_source", &[length.into()])?)
				}
				_ => None,
			};
			// The list belongs to the last task that may use its items.
			if let Some(list) = list {
				let (tasks, _) = self.writable_tasks(call, first.unwrap_or(call), None)?;
				if tasks.is_empty() {
					self.cleanups
						.borrow_mut()
						.push(super::ownership::Cleanup::Release(list, true));
				} else {
					write_backs.push(self.task_pointers(&[list], tasks, |this, saved| {
						this.drop_entry(super::ownership::Cleanup::Release(saved[0], true))
					})?);
				}
			}
			for (key, child) in items.into_iter().enumerate() {
				if let (Some(list), Some(child)) = (list, child) {
					let key = self.context.i64_type().const_int(key as u64, false);
					self.call_runtime("fa_source_adopt", &[list.into(), key.into(), child.into()])?;
				}
			}
			sources.push(list);
		}
		let i32 = self.context.i32_type();
		for (index, source) in sources.into_iter().enumerate().take(16) {
			let Some(source) = source else {
				continue;
			};
			self.call_runtime(
				"fa_argument_source_set",
				&[i32.const_int(index as u64, false).into(), source.into()],
			)?;
		}
		Ok(())
	}

	/// As a function that may receive reactive places starts: the sources
	/// of its parameters, from its caller.
	pub(crate) fn receive_argument_sources(
		&mut self,
		declaration: NodeId,
		params: &[SymbolId],
	) -> Result<(), Error> {
		if !self.receives(declaration) {
			return Ok(());
		}
		let i32 = self.context.i32_type();
		for (index, &param) in params.iter().enumerate().take(16) {
			let source = self.reactive_call(
				"fa_argument_source_get",
				&[i32.const_int(index as u64, false).into()],
			)?;
			let slot = self.alloca_type(self.pointer_type().into(), "parameter_source")?;
			self.builder.build_store(slot, source)?;
			self.param_sources.insert(param, slot);
		}
		Ok(())
	}

	// ── derived values and watch blocks ─────────────────────────────────

	/// Only a mutable capture can require two slots, one for the local
	/// function's live read and one for the observer's own snapshot.
	pub(super) fn observer_borrows_function(&self, declaration: NodeId) -> bool {
		self.analysis.functions[&declaration]
			.captures
			.iter()
			.any(|&symbol| {
				self.analysis.symbols.symbol(symbol).kind == SymbolKind::Mutable
					|| is_mutated_param(self.analysis, self.types(), symbol)
			})
	}

	/// How a derived value or a watch block reads the locals around it.
	fn observer_captures(&mut self, body: NodeId) -> Result<Vec<Capture>, Error> {
		let span = self.tree.spans[body.index()];
		// the values whose reactive fields it reads: referred to, not copied
		let mut referred = Vec::new();
		for (&read, place) in &self.analysis.reactive_reads {
			let at = self.tree.spans[read.index()];
			if !matches!(place.root, ReactiveRoot::Field { .. })
				|| at.start < span.start
				|| at.end > span.end
			{
				continue;
			}
			referred.extend(self.root_symbol(place));
		}
		let mut found: Vec<SymbolId> = Vec::new();
		let symbols = self.named_symbols(body);
		for &symbol in &symbols {
			let data = self.analysis.symbols.symbol(symbol);
			let declared = self.tree.spans[data.decl_node.index()];
			// as for a lambda (`find_captures`): a `for`'s index or a
			// `catch` binding is declared around the block
			let outside = declared.start < span.start || declared.start >= span.end;
			let value = !matches!(
				data.kind,
				SymbolKind::Function
					| SymbolKind::Type
					| SymbolKind::Namespace
					| SymbolKind::Requirement { .. }
			);
			if outside && value && !found.contains(&symbol) {
				found.push(symbol);
			}
		}
		let mut captures = Vec::new();
		for function in self.named_local_functions(body, &symbols) {
			let data = self.analysis.symbols.symbol(function);
			if self.slots.contains_key(&function) {
				found.push(function);
				continue;
			}
			let lambda = self.analysis.functions[&data.decl_node].lambda;
			let locals = self.find_captures(lambda);
			if self.observer_borrows_function(data.decl_node) {
				captures.push(Capture::Function(function, Repr::Function(data.ty)));
			}
			// Locals reached only through a call are read where they are.
			for symbol in locals {
				if !found.contains(&symbol) {
					found.push(symbol);
					referred.push(symbol);
				}
			}
		}
		found.sort();
		for symbol in found {
			let data = self.analysis.symbols.symbol(symbol);
			let kind = data.kind;
			// module values in globals are read directly
			let global =
				self.global_slots.contains_key(&symbol) || self.shared.contains_key(&symbol);
			let repr = self.repr_of(data.ty, data.decl_node.index())?;
			if kind == SymbolKind::Derived {
				if self
					.derived_nodes
					.get(&symbol)
					.is_some_and(|slot| !slot.is_const())
				{
					captures.push(Capture::Reference(symbol, repr));
				}
				continue;
			}
			if !repr.has_value() {
				continue;
			}
			if !global {
				// a unique value can't be copied: the observer refers to it,
				// a reader the analyzer keeps its owner alive and unmoved for
				let copyable = !referred.contains(&symbol)
					&& !self.types().is_unique(self.concrete_type(data.ty));
				let mutated = copyable && is_mutated_param(self.analysis, self.types(), symbol);
				let copy = copyable && matches!(kind, SymbolKind::Mutable | SymbolKind::MutableUse);
				// a `mutates` parameter: copied unless it has a source
				captures.push(if mutated && self.param_sources.contains_key(&symbol) {
					Capture::Either(symbol, repr)
				} else if mutated || copy {
					Capture::Copy(symbol, repr)
				} else {
					Capture::Reference(symbol, repr)
				});
			}
			if self.param_sources.contains_key(&symbol) {
				captures.push(Capture::Param(symbol));
			}
		}
		Ok(captures)
	}

	/// The struct of an environment of these captures.
	fn observer_environment(&self, captures: &[Capture]) -> inkwell::types::StructType<'ctx> {
		let fields: Vec<BasicTypeEnum<'ctx>> = captures
			.iter()
			.map(|capture| match capture {
				Capture::Copy(_, repr) | Capture::Function(_, repr) => self.llvm_type(*repr),
				Capture::Either(_, repr) => self.either_type(*repr).into(),
				_ => self.pointer_type().into(),
			})
			.collect();
		self.context.struct_type(&fields, false)
	}

	/// The field of a `Capture::Either`: the address the observer reads,
	/// then the copy.
	fn either_type(&self, repr: Repr) -> inkwell::types::StructType<'ctx> {
		let fields = [self.pointer_type().into(), self.llvm_type(repr)];
		self.context.struct_type(&fields, false)
	}

	/// The environment of an observer, made when it is declared.
	fn build_observer_environment(
		&mut self,
		captures: &[Capture],
		node: NodeId,
	) -> Result<PointerValue<'ctx>, Error> {
		if captures.is_empty() {
			return Ok(self.pointer_type().const_null());
		}
		let structure = self.observer_environment(captures);
		let pointer = self.allocate(structure.size_of().expect("a sized environment"))?;
		for (index, capture) in captures.iter().enumerate() {
			let field = self
				.builder
				.build_struct_gep(structure, pointer, index as u32, "")?;
			let value: inkwell::values::BasicValueEnum<'ctx> = match *capture {
				Capture::Reference(symbol, _) => self.captured_address(symbol, node)?.into(),
				Capture::Function(symbol, _) => {
					let data = self.analysis.symbols.symbol(symbol);
					let declaration = data.decl_node;
					let lambda = self.analysis.functions[&declaration].lambda;
					let captures = self.find_captures(lambda);
					let environment = self.build_environment(&captures, true, node)?;
					// Only the environment is read. The call selects its own entry.
					self.make_closure_of(self.pointer_type().const_null(), environment, data.ty)?
						.value
						.expect("a closure")
				}
				Capture::Copy(symbol, _) => {
					let slot = self.slot_of(symbol, node)?;
					let value = self.load(slot)?;
					self.emit_copy(value)?.value.expect("a value")
				}
				Capture::Param(symbol) => self.param_sources[&symbol].into(),
				Capture::Either(symbol, repr) => {
					// the copy when the parameter has no source, else a zero
					// value (its drop does nothing)
					let slot = self.slot_of(symbol, node)?;
					let copy =
						self.builder
							.build_struct_gep(self.either_type(repr), field, 1, "")?;
					self.builder
						.build_store(copy, self.llvm_type(repr).const_zero())?;
					let source = self.param_sources[&symbol];
					let source = self.builder.build_load(self.pointer_type(), source, "")?;
					let plain = self
						.builder
						.build_is_null(source.into_pointer_value(), "")?;
					let (copying, done) = (self.append_block("copy"), self.append_block("copied"));
					self.builder
						.build_conditional_branch(plain, copying, done)?;
					self.builder.position_at_end(copying);
					let copied = self.emit_copy(self.load(slot)?)?;
					self.builder
						.build_store(copy, copied.value.expect("a value"))?;
					self.builder.build_unconditional_branch(done)?;
					self.builder.position_at_end(done);
					self.builder.build_select(plain, copy, slot.pointer, "")?
				}
			};
			self.builder.build_store(field, value)?;
		}
		Ok(pointer)
	}

	/// A function of an observer (`void (FaObserver *)`), lowered now with
	/// the captures bound from its environment: `body` lowers what it does.
	fn observer_function(
		&mut self,
		name: &str,
		captures: &[Capture],
		body: impl FnOnce(&mut Self, PointerValue<'ctx>) -> Result<(), Error>,
	) -> Result<FunctionValue<'ctx>, Error> {
		let pointer = self.pointer_type();
		let function = self.module.add_function(
			name,
			self.context.void_type().fn_type(&[pointer.into()], false),
			Some(Linkage::Internal),
		);
		self.runtime.add_attributes(function, &["nounwind"]);
		// the state of the function being lowered, restored after
		let saved_block = self.builder.get_insert_block();
		let saved_frame = self.frame.take();
		let owner = saved_frame.as_ref().and_then(|frame| frame.owner);
		let saved_slots = std::mem::take(&mut self.slots);
		let saved_owned = std::mem::take(&mut self.owned_locals);
		let saved_references = std::mem::take(&mut self.references);
		let reactive = self.enter_reactive_values();
		let saved_params = std::mem::take(&mut self.param_sources);
		self.slots = saved_slots
			.iter()
			.filter(|(_, slot)| slot.pointer.is_const())
			.map(|(symbol, slot)| (*symbol, *slot))
			.collect();
		// the holders of the top-level references that functions read are
		// globals: kept, and those made inside kept after
		self.references = global_references(&saved_references);
		self.begin_function(function, Repr::Void, owner);
		let observer = function
			.get_nth_param(0)
			.expect("an observer")
			.into_pointer_value();
		let result = (|| -> Result<(), Error> {
			if !captures.is_empty() {
				let structure = self.observer_environment(captures);
				let environment = self.reactive_call("fa_observer_env", &[observer.into()])?;
				for (index, capture) in captures.iter().enumerate() {
					let field =
						self.builder
							.build_struct_gep(structure, environment, index as u32, "")?;
					let load = |this: &Self| -> Result<PointerValue<'ctx>, Error> {
						Ok(this
							.builder
							.build_load(this.pointer_type(), field, "")?
							.into_pointer_value())
					};
					match *capture {
						Capture::Reference(symbol, repr) | Capture::Either(symbol, repr) => {
							let pointer = load(self)?;
							self.bind_captured_address(symbol, pointer, repr)?;
						}
						Capture::Copy(symbol, repr) | Capture::Function(symbol, repr) => {
							self.slots.insert(
								symbol,
								Slot {
									pointer: field,
									repr,
								},
							);
						}
						Capture::Param(symbol) => {
							let pointer = load(self)?;
							self.param_sources.insert(symbol, pointer);
						}
					}
				}
			}
			body(self, observer)?;
			if !self.terminated_block() {
				self.drop_to(0)?;
				self.builder.build_return(None)?;
			}
			Ok(())
		})();
		self.cleanups.borrow_mut().clear();
		let ended = self.end_function();
		self.frame = saved_frame;
		self.slots = saved_slots;
		self.owned_locals = saved_owned;
		let made = global_references(&self.references);
		self.references = saved_references;
		self.references.extend(made);
		self.leave_reactive_values(reactive);
		self.param_sources = saved_params;
		if let Some(block) = saved_block {
			self.builder.position_at_end(block);
		}
		result?;
		ended?;
		Ok(function)
	}

	/// The release of an observer: the copies of its environment, its value
	/// (a derived value) or its cleanup (a watch block).
	fn observer_release(
		&mut self,
		captures: &[Capture],
		value: Option<Repr>,
		watch: bool,
	) -> Result<FunctionValue<'ctx>, Error> {
		let pointer = self.pointer_type();
		let function = self.module.add_function(
			"fa.observer.release",
			self.context.void_type().fn_type(&[pointer.into()], false),
			Some(Linkage::Internal),
		);
		self.runtime.add_attributes(function, &["nounwind"]);
		let builder = self.context.create_builder();
		builder.position_at_end(self.context.append_basic_block(function, "entry"));
		let observer = function
			.get_nth_param(0)
			.expect("an observer")
			.into_pointer_value();
		let call = |name: &str| -> Result<PointerValue<'ctx>, Error> {
			Ok(builder
				.build_call(self.runtime.function(name)?, &[observer.into()], "")?
				.try_as_basic_value()
				.basic()
				.expect("a pointer")
				.into_pointer_value())
		};
		if let Some(repr) = value.filter(|repr| self.needs_drop(*repr)) {
			let block = call("fa_observer_value")?;
			let loaded = builder.build_load(self.llvm_type(repr), block, "")?;
			self.call_drop(&builder, repr, loaded)?;
		}
		if watch {
			let slot = call("fa_observer_cleanup")?;
			let closure_type = self.closure_type();
			let closure = builder.build_load(closure_type, slot, "")?;
			// a missing cleanup is a zero value, which a drop accepts
			let repr = Repr::Function(fa_analyzer::ids::TypeId::UNKNOWN);
			self.call_drop(&builder, repr, closure)?;
		}
		let copies: Vec<(usize, Repr, bool)> = captures
			.iter()
			.enumerate()
			.filter_map(|(index, capture)| match capture {
				Capture::Copy(_, repr) => Some((index, *repr, false)),
				Capture::Either(_, repr) => Some((index, *repr, true)),
				_ => None,
			})
			.collect();
		if !captures.is_empty() {
			let structure = self.observer_environment(captures);
			let environment = call("fa_observer_env")?;
			for (index, repr, either) in copies {
				let mut field =
					builder.build_struct_gep(structure, environment, index as u32, "")?;
				if either {
					field = builder.build_struct_gep(self.either_type(repr), field, 1, "")?;
				}
				let loaded = builder.build_load(self.llvm_type(repr), field, "")?;
				self.call_drop(&builder, repr, loaded)?;
			}
			let size = structure.size_of().expect("a sized environment");
			let size = builder.build_int_cast(size, self.usize, "")?;
			builder.build_call(
				self.runtime.free()?,
				&[
					environment.into(),
					size.into(),
					self.usize.const_int(16, false).into(),
				],
				"",
			)?;
		}
		builder.build_return(None)?;
		Ok(function)
	}

	/// `derived name = value`: an observer computing the value when read.
	pub(crate) fn derived_declaration(
		&mut self,
		node: NodeId,
		value: Option<NodeId>,
	) -> Result<Val<'ctx>, Error> {
		let (Some(symbol), Some(value)) = (self.analysis.symbols.symbol_of_decl(node), value)
		else {
			return Err(self.unsupported(node.index(), "this derived value"));
		};
		let repr = self.repr_of(self.analysis.symbols.symbol(symbol).ty, node.index())?;
		if !repr.has_value() {
			return Err(self.unsupported(node.index(), "this derived value"));
		}
		let captures = self.observer_captures(value)?;
		let flat = matches!(
			repr,
			Repr::Int(_)
				| Repr::Bool
				| Repr::F64
				| Repr::F32
				| Repr::Percentage
				| Repr::Str
				| Repr::Enum(_)
		);
		let compute = self.observer_function("fa.derived", &captures, |this, observer| {
			let computed = this.expr(value)?;
			if computed.repr == Repr::Never {
				return Ok(());
			}
			let computed = this.owned_as(computed, repr, Some(value))?;
			let block = this.reactive_call("fa_observer_value", &[observer.into()])?;
			let old = this.load(Slot {
				pointer: block,
				repr,
			})?;
			if flat {
				// the version changes only when the value does
				let was = this
					.call_value(
						this.runtime.function("fa_observer_computed")?,
						&[observer.into()],
					)?
					.into_int_value();
				let was = this.builder.build_int_compare(
					IntPredicate::NE,
					was,
					was.get_type().const_zero(),
					"",
				)?;
				let same = this.values_equal_any(old, computed, value)?;
				let same = this.builder.build_and(same, was, "")?;
				let changed = this.builder.build_not(same, "")?;
				let changed =
					this.builder
						.build_int_z_extend(changed, this.context.i32_type(), "")?;
				this.call_runtime("fa_observer_changed", &[observer.into(), changed.into()])?;
			}
			this.emit_drop(old)?;
			if let Some(raw) = computed.value {
				this.builder.build_store(block, raw)?;
			}
			Ok(())
		})?;
		let release = self.observer_release(&captures, Some(repr), false)?;
		let environment = self.build_observer_environment(&captures, node)?;
		let size = self.llvm_type(repr).size_of().expect("a sized value");
		let observer = self.reactive_call(
			"fa_derived_new",
			&[
				compute.as_global_value().as_pointer_value().into(),
				release.as_global_value().as_pointer_value().into(),
				environment.into(),
				size.into(),
			],
		)?;
		let slot = self.derived_slot(symbol)?;
		self.builder.build_store(slot, observer)?;
		self.release_at_scope_end(node, observer);
		Ok(Val::void())
	}

	/// Whether a local is a `state` value of a function: its slots are cells
	/// (`state_cell`); a module-level one has a global source.
	pub(crate) fn is_state(&mut self, symbol: SymbolId) -> bool {
		let data = self.analysis.symbols.symbol(symbol);
		data.kind == SymbolKind::Reactive && self.owner_of_scope(data.scope).is_some()
	}

	/// Whether a local is a derived value (read through its observer).
	pub(crate) fn is_derived(&self, symbol: SymbolId) -> bool {
		self.analysis.symbols.symbol(symbol).kind == SymbolKind::Derived
	}

	/// The slot holding the node of a derived value.
	pub(crate) fn derived_slot(&mut self, symbol: SymbolId) -> Result<PointerValue<'ctx>, Error> {
		if let Some(&slot) = self.derived_nodes.get(&symbol) {
			return Ok(slot);
		}
		let data = self.analysis.symbols.symbol(symbol);
		let slot = if self.owner_of_scope(data.scope).is_none() {
			let global = self
				.module
				.add_global(self.pointer_type(), None, "fa.derived");
			global.set_linkage(Linkage::Internal);
			global.set_initializer(&self.pointer_type().const_null());
			global.as_pointer_value()
		} else {
			self.alloca_type(self.pointer_type().into(), "derived")?
		};
		self.derived_nodes.insert(symbol, slot);
		Ok(slot)
	}

	/// A read of a derived value: brought up to date and tracked; a view of
	/// the value it keeps.
	pub(crate) fn derived_read(
		&mut self,
		symbol: SymbolId,
		node: NodeId,
	) -> Result<Val<'ctx>, Error> {
		let repr = self.repr_of(self.analysis.symbols.symbol(symbol).ty, node.index())?;
		let slot = self.derived_slot(symbol)?;
		let observer = self
			.builder
			.build_load(self.pointer_type(), slot, "")?
			.into_pointer_value();
		let block = self.reactive_call("fa_derived_read", &[observer.into()])?;
		let value = self.load(Slot {
			pointer: block,
			repr,
		})?;
		// a read the analysis narrowed (`if first != none`): its payload
		self.narrow_to(value, self.node_repr(node).unwrap_or(repr), node)
	}

	/// `watch { … }`: an observer running its body now and after a value it
	/// read changed. Outside of the top level of the module, the end of the
	/// enclosing block disposes it.
	pub(crate) fn watch(&mut self, node: NodeId) -> Result<Val<'ctx>, Error> {
		let Some(info) = self.analysis.watches.get(&node).copied() else {
			return Err(self.unsupported(node.index(), "this `watch` block"));
		};
		let captures = self.observer_captures(info.body)?;
		let cleanup_type = info.cleanup.map(|cleanup| self.type_of(cleanup));
		let run = self.observer_function("fa.watch", &captures, |this, observer| {
			let want = info.cleanup.is_some();
			let value = this.block(info.body, want)?;
			if let (Some(cleanup), true) = (info.cleanup, value.repr.has_value()) {
				let value = this.owned_as(value, value.repr, Some(cleanup))?;
				let slot = this.reactive_call("fa_observer_cleanup", &[observer.into()])?;
				this.builder
					.build_store(slot, value.value.expect("a cleanup"))?;
			}
			Ok(())
		})?;
		let cleanup = self.observer_function("fa.watch.cleanup", &[], |this, observer| {
			let Some(ty) = cleanup_type else {
				return Ok(());
			};
			let slot = this.reactive_call("fa_observer_cleanup", &[observer.into()])?;
			let closure_type = this.closure_type();
			let closure = this
				.builder
				.build_load(closure_type, slot, "")?
				.into_struct_value();
			let function = this
				.builder
				.build_extract_value(closure, 0, "")?
				.into_pointer_value();
			let present = this.builder.build_is_not_null(function, "")?;
			let then = this.append_block("cleanup");
			let end = this.append_block("cleaned");
			this.builder.build_conditional_branch(present, then, end)?;
			this.builder.position_at_end(then);
			// the slot is emptied first: the cleanup runs once
			this.builder.build_store(slot, closure_type.const_zero())?;
			let value = Val::new(Repr::Function(ty), closure);
			let mark = this.mark();
			this.call_closure(value, ty, &[], node)?;
			this.end_statement(mark, None)?;
			this.emit_drop(value)?;
			this.builder.build_unconditional_branch(end)?;
			this.builder.position_at_end(end);
			Ok(())
		})?;
		let release = self.observer_release(&captures, None, true)?;
		let environment = self.build_observer_environment(&captures, node)?;
		let observer = self.reactive_call(
			"fa_watch_new",
			&[
				run.as_global_value().as_pointer_value().into(),
				cleanup.as_global_value().as_pointer_value().into(),
				release.as_global_value().as_pointer_value().into(),
				environment.into(),
			],
		)?;
		// a statement frees it; a `Subscription` used is disposed here, freed at the end
		if self.is_inner_statement(node) {
			self.release_at_scope_end(node, observer);
		} else if !self.is_module_statement(node) {
			self.cleanups
				.borrow_mut()
				.push(super::ownership::Cleanup::Dispose(observer));
		}
		Ok(Val::new(Repr::Watch, observer))
	}

	/// Whether `node` is a statement of a block other than its last (which
	/// may be the block's value): its value is unused.
	fn is_inner_statement(&self, node: NodeId) -> bool {
		let parent = self.parents().get(node.index()).copied();
		parent.filter(|&parent| parent != usize::MAX).is_some_and(|parent| {
			matches!(self.view(NodeId::new(parent)), View::Block { statements } if statements.last() != Some(node))
		})
	}

	/// Whether no block, function or test lies between a `watch` and the
	/// top level of the module: it lives as long as the program, held by a
	/// value or not (JavaScript disposes nothing there either).
	fn is_module_statement(&self, node: NodeId) -> bool {
		let parents = self.parents();
		let mut current = node.index();
		while let Some(&parent) = parents.get(current).filter(|&&parent| parent != usize::MAX) {
			if parent == self.tree.root {
				return true;
			}
			if matches!(
				self.view(NodeId::new(parent)),
				View::Block { .. }
					| View::Lambda { .. }
					| View::Function { .. }
					| View::Test { .. }
			) {
				return false;
			}
			current = parent;
		}
		false
	}

	/// `subscription.stop()`.
	pub(crate) fn stop_subscription(&mut self, node: NodeId) -> Result<Val<'ctx>, Error> {
		let receiver = self.receiver(node)?;
		if let Some(observer) = receiver.value {
			self.call_runtime("fa_dispose", &[observer.into()])?;
		}
		Ok(Val::void())
	}

	/// The sources and observers of the program, released at its end, after
	/// the module's drops (by the event loop once the detached tasks ended,
	/// for an asynchronous program: `fa_run_main`).
	pub(crate) fn release_reactivity(&mut self) -> Result<(), Error> {
		if self.program_uses_reactivity() && !self.terminated_block() && !self.in_coroutine() {
			self.call_runtime("fa_reactive_release", &[])?;
		}
		Ok(())
	}
}

/// The derived values and the sources of `state` values of a function
/// being lowered (`derived_nodes`, `reactive_sources`).
pub(crate) type ReactiveValues<'ctx> = (
	FxHashMap<SymbolId, PointerValue<'ctx>>,
	FxHashMap<SymbolId, PointerValue<'ctx>>,
	FxHashMap<SymbolId, (PointerValue<'ctx>, PointerValue<'ctx>)>,
);

impl<'ctx> Lowering<'_, 'ctx> {
	/// Before lowering a function, maybe in the middle of another one (a
	/// local function of a top-level block): the reactive values of the
	/// function around it are not its own (it binds those it captures,
	/// `bind_captured_address`). Returns them for `leave_reactive_values`.
	pub(crate) fn enter_reactive_values(&mut self) -> ReactiveValues<'ctx> {
		let elements = std::mem::take(&mut self.element_sources);
		let saved = (
			self.derived_nodes.clone(),
			self.reactive_sources.clone(),
			elements,
		);
		self.derived_nodes.retain(|_, slot| slot.is_const());
		self.reactive_sources.retain(|_, slot| slot.is_const());
		saved
	}

	/// After lowering a function: the reactive values of the function
	/// around it again, with the globals made meanwhile (a global is a
	/// constant; an argument of the function lowered is not).
	pub(crate) fn leave_reactive_values(&mut self, saved: ReactiveValues<'ctx>) {
		let (derived, sources, elements) = saved;
		self.element_sources = elements;
		let inner = std::mem::replace(&mut self.derived_nodes, derived);
		(self.derived_nodes).extend(inner.into_iter().filter(|(_, slot)| slot.is_const()));
		let inner = std::mem::replace(&mut self.reactive_sources, sources);
		(self.reactive_sources).extend(inner.into_iter().filter(|(_, slot)| slot.is_const()));
	}
}

/// The references whose addresses are held by globals.
fn global_references<'ctx>(
	references: &FxHashMap<SymbolId, (PointerValue<'ctx>, Repr)>,
) -> FxHashMap<SymbolId, (PointerValue<'ctx>, Repr)> {
	references
		.iter()
		.filter(|(_, (holder, _))| holder.is_const())
		.map(|(symbol, reference)| (*symbol, *reference))
		.collect()
}
