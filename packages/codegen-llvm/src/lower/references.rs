//! References: parameters a function changes, `use`, `mutable use` and
//! `reuse`, and `for` variables over collections (advanced brief §4, §6.7,
//! the memory management page: parameters are references).
//!
//! A reference is a pointer to its place, with no runtime tracking: the
//! analyzer proved it valid wherever it is used.
//!
//! - A parameter that is the root of a `mutates` or `invalidates` path of
//!   its function is passed by pointer to the caller's place. When the
//!   place has another object type than the parameter (a structural view,
//!   `rename(player)` for `(scored: { name: String })`), the caller passes a
//!   copy of the fields the parameter has, and writes them back after the
//!   call: the alias rule makes this equivalent to a pointer into the place.
//! - `use x = place` binds `x` to the address of the place, computed once;
//!   `mutable use x` keeps that address in a slot of its own, which
//!   `reuse x = place` changes.

use fa_analyzer::analysis::{Argument, NodeFlags};
use fa_analyzer::ids::{NodeId, PathId, SymbolId, TypeId};
use fa_analyzer::lower::copies::{provider_owner, whole_result_inputs};
use fa_analyzer::modules::ResultBorrow;
use fa_analyzer::symbols::{Resolution, SymbolKind};
use fa_analyzer::syntax::View;
use fa_analyzer::types::{CollKind, FnSig, PathRoot, PathStep, TypeKind};
use inkwell::values::{BasicValue, BasicValueEnum, PointerValue};

use crate::error::Error;
use crate::lower::tasks::TaskProjection;
use crate::lower::values::{Repr, Scalar, Val};
use crate::lower::{Lowering, Slot};

/// The declared payload, or the source and destination of each projected tag.
#[derive(Clone)]
pub(crate) struct ViewMember {
	pub repr: Repr,
	pub projections: Vec<(TypeId, TypeId)>,
}

/// What a call with a parameter passed by pointer does after the call.
pub(crate) enum WriteBack<'ctx> {
	/// The parameter was a view of `place`: its fields written back by name.
	Fields {
		place: Slot<'ctx>,
		view: Slot<'ctx>,
		member: ViewMember,
	},
	/// A view that lives until the task finishes, including its lent box.
	TaskView {
		record: PointerValue<'ctx>,
		task: TaskProjection,
		owner: Option<Slot<'ctx>>,
		publish: Option<(Slot<'ctx>, Slot<'ctx>, ViewMember)>,
	},
	/// A writable statement temporary. A variadic call takes its contents
	/// into the array instead of writing them back to the slot.
	Temporary(Slot<'ctx>),
	/// Copy each item back before projecting any converted arguments.
	Items {
		array: PointerValue<'ctx>,
		item: Repr,
		places: Vec<VariadicPlace<'ctx>>,
	},
}

/// One argument or a spread array. A temporary has no destination.
#[derive(Clone, Copy)]
pub(crate) struct VariadicPlace<'ctx> {
	pub(super) pointer: Option<PointerValue<'ctx>>,
	pub(super) spread: bool,
}

impl<'ctx> Lowering<'_, 'ctx> {
	/// When a result borrows a default, the caller provides the owner's
	/// storage. A supplied argument still denotes its ordinary place.
	pub(super) fn result_owner(&self, sig: fa_analyzer::types::FnSig, position: usize) -> bool {
		fa_analyzer::lower::calls::reference_owner_position(self.types(), sig) == Some(position)
	}

	/// The omitted argument points at the first field. The callee sets
	/// the flag only after successful initialization, even if it later throws.
	pub(super) fn default_owner_type(&self, repr: Repr) -> inkwell::types::StructType<'ctx> {
		self.context.struct_type(
			&[self.llvm_type(repr), self.context.bool_type().into()],
			false,
		)
	}

	/// Slice descriptors belong to the caller, never to the returned callee frame.
	pub(super) fn reference_buffer_repr(&self, ty: TypeId) -> Option<Repr> {
		let TypeKind::Function(sig) = self.types().kind(ty) else {
			return None;
		};
		self.reference_buffer_for_signature(self.types().sig(sig))
	}

	pub(super) fn reference_buffer_for_signature(
		&self,
		sig: fa_analyzer::types::FnSig,
	) -> Option<Repr> {
		sig.reference?;
		let repr = match self.repr_of(sig.ret, 0).ok()? {
			Repr::Optional(item) => item.repr(),
			repr => repr,
		};
		matches!(repr, Repr::Str | Repr::Bytes | Repr::Array(_)).then_some(repr)
	}

	fn reference_buffer_type(&self, repr: Repr) -> inkwell::types::StructType<'ctx> {
		if repr == Repr::Bytes {
			self.bytes_reference_type()
		} else if matches!(repr, Repr::Array(_)) {
			self.context.struct_type(
				&[
					self.pointer_type().into(),
					self.header_type().into(),
					self.context.i64_type().into(),
				],
				false,
			)
		} else {
			self.string_type
		}
	}

	pub(super) fn allocate_reference_buffer(
		&self,
		repr: Repr,
	) -> Result<inkwell::values::PointerValue<'ctx>, Error> {
		self.alloca_type(
			self.reference_buffer_type(repr).into(),
			"reference_result_view",
		)
	}

	fn snapshot_reference_result(
		&mut self,
		slot: Slot<'ctx>,
		node: NodeId,
	) -> Result<Val<'ctx>, Error> {
		let Some(buffer) = self
			.frame()
			.reference_buffer
			.filter(|_| self.frame().reference_returns.contains(&node))
		else {
			return Ok(Val::new(Repr::Pointer, slot.pointer));
		};
		let pointer = self.when_not_null(slot.pointer, |this| {
			this.reference_result_view(slot, buffer)
		})?;
		Ok(Val::new(
			Repr::Pointer,
			inkwell::values::BasicValueEnum::from(pointer),
		))
	}

	/// The view a borrowed result designates (`slot` is not null).
	fn reference_result_view(
		&mut self,
		slot: Slot<'ctx>,
		buffer: PointerValue<'ctx>,
	) -> Result<PointerValue<'ctx>, Error> {
		// A unit indexed from a String is an inline value, not a writable slot.
		let owner_is_text = self
			.frame()
			.owner
			.and_then(|owner| self.analysis.function(owner))
			.and_then(|info| info.sig)
			.is_some_and(|sig| {
				let sig = self.types().sig(sig);
				let roots: Vec<_> = self
					.types()
					.params(sig.params)
					.iter()
					.map(|p| p.ty)
					.collect();
				sig.reference
					.and_then(|path| self.reference_owner_type(path, &roots))
					.is_some_and(|ty| {
						matches!(
							self.types().kind(ty),
							TypeKind::String | TypeKind::StringLit(_)
						)
					})
			});
		if slot.repr == Repr::Str && owner_is_text {
			let value = self.load(slot)?;
			self.builder
				.build_store(buffer, value.value.expect("a borrowed string"))?;
			return Ok(buffer);
		}
		self.content_reference(slot, buffer)
	}

	/// The address a reference to a text, a byte string or an array holds:
	/// the place, or a snapshot of it in `buffer` when the place holds a
	/// view (the runtime's `fa_*_reference`). The place is not null.
	fn content_reference(
		&mut self,
		place: Slot<'ctx>,
		buffer: PointerValue<'ctx>,
	) -> Result<PointerValue<'ctx>, Error> {
		let function = match place.repr {
			Repr::Bytes => "fa_bytes_reference",
			Repr::Array(_) => "fa_array_reference",
			_ => "fa_string_reference",
		};
		Ok(self
			.call_value(
				self.runtime.function(function)?,
				&[place.pointer.into(), buffer.into()],
			)?
			.into_pointer_value())
	}

	/// `pointer` when it is null, else the pointer `present` builds from it:
	/// an address that designates nothing stays null.
	fn when_not_null(
		&mut self,
		pointer: PointerValue<'ctx>,
		present: impl FnOnce(&mut Self) -> Result<PointerValue<'ctx>, Error>,
	) -> Result<PointerValue<'ctx>, Error> {
		let before = self.builder.get_insert_block().expect("a current block");
		let present_block = self.append_block("designation_present");
		let end = self.append_block("designation_end");
		let exists = self.builder.build_is_not_null(pointer, "")?;
		self.builder
			.build_conditional_branch(exists, present_block, end)?;
		self.builder.position_at_end(present_block);
		let built = present(self)?;
		let after = self.builder.get_insert_block().expect("a current block");
		self.builder.build_unconditional_branch(end)?;
		self.builder.position_at_end(end);
		let phi = self.builder.build_phi(self.pointer_type(), "designation")?;
		phi.add_incoming(&[(&pointer, before), (&built, after)]);
		Ok(phi.as_basic_value().into_pointer_value())
	}

	/// Determine borrowed-result expressions before lowering their function.
	/// Nested lambdas own their return ABI and are visited separately.
	pub(super) fn prepare_reference_returns(&mut self, body: NodeId) {
		let mut roots = rustc_hash::FxHashSet::default();
		let tail = match self.view(body) {
			View::Block { statements } => statements.last(),
			_ => Some(body),
		};
		if let Some(tail) = tail
			&& !matches!(self.view(tail), View::Return(_) | View::Throw(_))
		{
			roots.insert(tail);
		}
		let mut pending = vec![body];
		while let Some(node) = pending.pop() {
			match self.view(node) {
				View::Return(Some(value)) => {
					roots.insert(value);
				}
				View::Lambda { .. } | View::Function { .. } => continue,
				_ => pending.extend(fa_analyzer::syntax::children(self.tree, node)),
			}
		}
		self.prepare_reference_values(roots.into_iter().collect());
	}

	fn prepare_reference_values(&mut self, roots: Vec<NodeId>) {
		let mut pending = roots;
		let mut values = rustc_hash::FxHashSet::default();
		while let Some(node) = pending.pop() {
			values.insert(node);
			pending.extend(
				whole_result_inputs(self.tree, self.analysis, node)
					.into_iter()
					.flatten(),
			);
		}
		self.frame_mut().reference_returns.extend(values);
	}

	/// The declared result of a user call, separated from its address ABI.
	pub(super) fn user_reference_result(
		&self,
		node: NodeId,
	) -> Option<(fa_analyzer::ids::TypeId, bool)> {
		if self
			.analysis
			.has_flags(node, fa_analyzer::analysis::NodeFlags::GENERIC_APPLICATION)
		{
			return None;
		}
		let View::Call { callee, .. } = self.view(node) else {
			return None;
		};
		let fa_analyzer::types::TypeKind::Function(sig) = self.types().kind(self.type_of(callee))
		else {
			return None;
		};
		let sig = self.types().sig(sig);
		sig.reference?;
		let result = self.type_of(node);
		let members = self.types().union_members(&result);
		let optional = members.contains(&fa_analyzer::ids::TypeId::NONE);
		Some((result, optional))
	}

	/// Locate the collection's type without evaluating any argument again.
	fn reference_owner_type(&self, path: PathId, roots: &[TypeId]) -> Option<TypeId> {
		let (data, steps) = self.types().path_data(path);
		let mut ty = match data.root {
			PathRoot::Param(index) => *roots.get(index as usize)?,
			PathRoot::SelfParam => *roots.first()?,
			PathRoot::ModuleValue(key) => {
				let (file, symbol) = self.session.external(Resolution::External(key))?;
				self.session.analysis(file).symbols.symbol(symbol).ty
			}
			_ => return None,
		};
		for step in steps {
			ty = self.types().rec_target(ty).unwrap_or(ty);
			ty = match step {
				PathStep::Field(name) | PathStep::Private(name) => {
					self.types()
						.fields_of(ty)
						.iter()
						.find(|field| self.same_field_name(field.name, *name))?
						.ty
				}
				_ => return None,
			};
		}
		Some(self.concrete_type(ty))
	}

	/// Columnar elements keep their row locator, not an object-layout address.
	pub(super) fn reference_item_repr(&self, path: PathId, roots: &[TypeId], repr: Repr) -> Repr {
		if let Repr::Object(object) = repr
			&& let Some(owner) = self.reference_owner_type(path, roots)
			&& let TypeKind::Collection(CollKind::Columnar | CollKind::GrowingColumnar, item, _) =
				self.types().kind(owner)
			&& matches!(self.repr_of(owner, 0), Ok(Repr::Columnar(_)))
			&& self.same_concrete_type(self.types().rec_target(item).unwrap_or(item), object)
		{
			Repr::Row(object)
		} else {
			repr
		}
	}

	pub(super) fn reference_result_repr(
		&self,
		node: NodeId,
		element: TypeId,
	) -> Result<Repr, Error> {
		let repr = match self.repr_of(element, node.index())? {
			// Keep the complete item representation of an optional reference,
			// including every member of an anonymous union. Selecting one
			// member would read or write the slot with the wrong layout.
			Repr::Optional(item) => item.repr(),
			repr => repr,
		};
		let View::Call { callee, .. } = self.view(node) else {
			return Ok(repr);
		};
		let TypeKind::Function(sig) = self.types().kind(self.type_of(callee)) else {
			return Ok(repr);
		};
		let Some(path) = self.types().sig(sig).reference else {
			return Ok(repr);
		};
		let Some(call) = self.analysis.call(node) else {
			return Ok(repr);
		};
		let roots: Vec<_> = call
			.arguments
			.iter()
			.map(|argument| match argument {
				Argument::Given(node) => self.type_of(*node),
				Argument::Receiver(callee) => match self.view(*callee) {
					View::Access { target, members } => self.type_of(if members.len() == 1 {
						target
					} else {
						members.get(members.len() - 2).unwrap_or(target)
					}),
					_ => TypeId::UNKNOWN,
				},
				_ => TypeId::UNKNOWN,
			})
			.collect();
		Ok(self.reference_item_repr(path, &roots, repr))
	}

	/// Evaluate a result as a borrowed address, without a copy, temporary
	/// lifetime extension or a second evaluation of an insertion.
	pub(super) fn borrowed_result(&mut self, value: NodeId) -> Result<Val<'ctx>, Error> {
		if self.reference_control(value) {
			return self.expr_inner(value);
		}
		if let Some((owner, flag, view)) = self.frame().provider_results.get(&value).copied() {
			self.frame_mut().reference_returns.remove(&value);
			let result = self.expr_with_destination(value, Some(owner))?;
			if result.repr == Repr::Never {
				return Ok(result);
			}
			let owned = self.owned_as(result, owner.repr, Some(value))?;
			self.store(owner, owned, value)?;
			self.builder
				.build_store(flag, self.context.bool_type().const_int(1, false))?;
			if owner.pointer != view.pointer {
				let mark = self.mark();
				self.store(view, owned, value)?;
				if self.mark() != mark {
					return Err(self.unsupported(value.index(), "a temporary view (bind it first)"));
				}
			}
			self.frame_mut().provider_results.remove(&value);
			return Ok(Val::new(Repr::Pointer, view.pointer));
		}
		let mut node = value;
		while let View::Group(inner) | View::Try(inner) = self.view(node) {
			node = inner;
		}
		if matches!(self.view(node), View::None) {
			return Ok(Val::new(Repr::Pointer, self.pointer_type().const_null()));
		}
		let slot = if let Some((element, _)) = self.user_reference_result(node) {
			let pointer = self
				.call_present(node)?
				.value
				.expect("a borrowed result")
				.into_pointer_value();
			Slot {
				pointer,
				repr: self.reference_result_repr(node, element)?,
			}
		} else {
			match self.collection_reference(node)? {
				Some((slot, _)) => slot,
				None => self.reference_place(node, None)?,
			}
		};
		self.snapshot_reference_result(slot, value)
	}

	/// The address given to a reference parameter whose place has the layout
	/// `place`: a narrowed local passes its stored place when it has it.
	pub(super) fn reference_argument(
		&mut self,
		value: NodeId,
		place: Repr,
	) -> Result<Val<'ctx>, Error> {
		let mut name = value;
		while let View::Group(inner) | View::Try(inner) = self.view(name) {
			name = inner;
		}
		self.argument_repr = Some((name, place));
		let address = self.borrowed_result(value);
		self.argument_repr = None;
		address
	}

	/// Structured reference values merge addresses, rather than loaded data.
	pub(super) fn reference_control(&self, node: NodeId) -> bool {
		self.frame().reference_returns.contains(&node)
			&& whole_result_inputs(self.tree, self.analysis, node).is_some()
	}

	/// Materialize a borrowed call for an ordinary read; `use` takes the
	/// same returned address directly through `collection_reference`.
	pub(super) fn read_reference_result(
		&mut self,
		node: NodeId,
		raw: Val<'ctx>,
	) -> Result<Val<'ctx>, Error> {
		let Some((element, optional)) = self.user_reference_result(node) else {
			return Ok(raw);
		};
		if raw.repr == Repr::Never {
			return Ok(raw);
		}
		let pointer = raw
			.value
			.expect("a reference result address")
			.into_pointer_value();
		let repr = self.reference_result_repr(node, element)?;
		if optional {
			self.optional_element(pointer, repr, node)
		} else {
			self.load(Slot { pointer, repr })
		}
	}

	/// The address a reference to a text, a byte string or an array holds
	/// (`content_reference`); a `nullable` place may designate nothing.
	fn snapshot_content_designation(
		&mut self,
		symbol: SymbolId,
		place: Slot<'ctx>,
		nullable: bool,
	) -> Result<Slot<'ctx>, Error> {
		if !matches!(place.repr, Repr::Str | Repr::Bytes | Repr::Array(_)) {
			return Ok(place);
		}
		let ty = self.reference_buffer_type(place.repr);
		let shared = self.shared.contains_key(&symbol) || self.frame().owner.is_none();
		let key = (symbol, (!shared).then_some(self.frame().function));
		let snapshot = match self.content_view_slots.get(&key) {
			Some(&slot) => slot,
			None => {
				let slot = if shared {
					let global = self.module.add_global(ty, None, "fa.content_view");
					global.set_initializer(&ty.const_zero());
					global.set_linkage(inkwell::module::Linkage::Internal);
					Slot {
						pointer: global.as_pointer_value(),
						repr: place.repr,
					}
				} else {
					Slot {
						pointer: self.alloca_type(ty.into(), "content_view")?,
						repr: place.repr,
					}
				};
				self.content_view_slots.insert(key, slot);
				slot
			}
		};
		let pointer = if nullable {
			self.when_not_null(place.pointer, |this| {
				this.content_reference(place, snapshot.pointer)
			})?
		} else {
			self.content_reference(place, snapshot.pointer)?
		};
		Ok(Slot {
			pointer,
			repr: place.repr,
		})
	}

	/// Whether a node designates a place (a local, a field, an item). A
	/// derived value is not one: it is read through its observer.
	pub(crate) fn is_place(&self, node: NodeId) -> bool {
		let stored = |kind| {
			!matches!(
				kind,
				SymbolKind::Static
					| SymbolKind::Derived
					| SymbolKind::Function
					| SymbolKind::Type
					| SymbolKind::TypeParameter
					| SymbolKind::Namespace
					| SymbolKind::Test
			)
		};
		match self.view(node) {
			View::Try(inner) | View::Group(inner) => self.is_place(inner),
			View::Call { .. } if self.user_reference_result(node).is_some() => true,
			View::Name(_) => match self.analysis.resolution(node) {
				Resolution::Local(symbol) => stored(self.analysis.symbols.symbol(symbol).kind),
				resolution @ Resolution::External(..) => match self.external(resolution) {
					Some(super::program::Reached::Value(file, symbol)) => {
						stored(self.session.analysis(file).symbols.symbol(symbol).kind)
					}
					Some(super::program::Reached::RemoteValue(_)) => true,
					_ => false,
				},
				_ => false,
			},
			View::Access { target, members } => {
				// A type's member is a constructed value, not a runtime slot.
				if members
					.last()
					.is_some_and(|m| matches!(self.analysis.resolution(m), Resolution::Member(..)))
				{
					return false;
				}
				let list: Vec<NodeId> = members.iter().collect();
				match self.namespace_reach(target, &list) {
					Some((super::program::Reached::Value(file, symbol), _)) => {
						stored(self.session.analysis(file).symbols.symbol(symbol).kind)
					}
					Some((super::program::Reached::RemoteValue(_), _)) => true,
					Some(_) => false,
					None => self.is_place(target),
				}
			}

			View::Index { target, index } => {
				self.node_repr(target).ok() != Some(Repr::Str)
					&& self.node_repr(index).ok() != Some(Repr::Range)
					&& self.is_place(target)
			}
			_ => false,
		}
	}

	fn argument_slot(&mut self, node: NodeId) -> Result<Option<Slot<'ctx>>, Error> {
		if self.is_place(node) {
			return self.place(node).map(Some);
		}
		if self.frame().provider_owner == Some(node) {
			self.frame_mut().provider_owner = None;
			return self.provided_slot(node);
		}
		Ok(None)
	}

	/// The pointer given for a parameter passed by pointer: the argument's
	/// place (`node`, or the receiver of the method call `call`), a view of
	/// it of the parameter's representation, or a temporary.
	pub(crate) fn argument_place(
		&mut self,
		call: NodeId,
		node: Option<NodeId>,
		repr: Repr,
		borrowed: bool,
	) -> Result<(PointerValue<'ctx>, Option<WriteBack<'ctx>>), Error> {
		if borrowed {
			// Taking an address is still a read for reactive dependencies.
			let read = node.or_else(|| match self.view(call) {
				View::Call { callee, .. } => match self.view(callee) {
					View::Access { target, .. } => Some(target),
					_ => None,
				},
				_ => None,
			});
			if let Some(read) = read {
				self.track_read(read)?;
			}
			// An optional recursive receiver is already the address of the
			// object. Preserve it instead of loading all its fields into a
			// stack temporary for the borrowed call.
			if node.is_none()
				&& let Some((value, _)) = self.pending_receiver
				&& let Repr::Rec(target) = value.repr
				&& self.repr_of(target, call.index())? == repr
			{
				self.pending_receiver = None;
				let pointer =
					self.edge_address(&self.builder, value.repr, value.value.expect("an edge"))?;
				return Ok((pointer, None));
			}
		}
		let place = match node {
			Some(node) => self.argument_slot(node)?,
			None => self.receiver_place(call)?,
		};
		let Some(place) = place else {
			// a value: owned by a slot of its own, changed by the call
			let value = match node {
				Some(node) => self.expr(node)?,
				None => self.receiver(call)?,
			};
			let at = node.unwrap_or(call);
			if value.repr != Repr::Never && !self.is_started_call(call) && self.returns_borrow(at) {
				let (tasks, _) = self.writable_tasks(call, at, None)?;
				if !tasks.is_empty() {
					let owner = self.owned_as(value, repr, node)?;
					return self.task_argument(owner, tasks, at);
				}
			}
			let value = if borrowed {
				self.convert(value, repr, call.index())?
			} else {
				self.owned_as(value, repr, node)?
			};
			// lent to a kept task: a constant lives in the program, a computed
			// value is the task's copy (`MODE_VIEWS`), unless its callee may hand
			// back a task reading it (it doesn't copy)
			if borrowed && self.is_started_call(call) && !self.is_detached_start(call) {
				if let Some(raw) = value.value
					&& value.destination.is_none()
					&& raw.is_const()
					&& !matches!(repr, Repr::Row(_))
				{
					return Ok((self.constant_global(raw).as_pointer_value(), None));
				}
				if self.returns_borrow(at) {
					return Err(self.unsupported(
						node.unwrap_or(call).index(),
						"a computed value given to a started call of a function that may hand back a task (declare it first and give the task its name)",
					));
				}
				self.tasks.views.insert(call);
			}
			if borrowed && let Some(pointer) = value.destination {
				return Ok((pointer, None));
			}
			let slot = self.alloca(repr, "argument")?;
			self.store(slot, value, node.unwrap_or(call))?;
			if borrowed {
				return Ok((slot.pointer, None));
			}
			// Own the slot before a later argument can fail. The call
			// changes what it holds, and the statement drops the final value.
			self.cleanups
				.borrow_mut()
				.push(super::ownership::Cleanup::TemporarySlot(slot));
			return Ok((slot.pointer, Some(WriteBack::Temporary(slot))));
		};
		self.place_view(call, node, place, repr, borrowed, None)
	}

	/// An adapter or a union argument may have no single recorded member.
	/// Use the parameter type to select the view of each possible payload.
	fn view_types(
		&self,
		call: NodeId,
		at: NodeId,
		adapter: Option<(TypeId, FnSig, usize)>,
	) -> Option<(TypeId, TypeId)> {
		Some(match adapter {
			Some((source, sig, position)) => {
				(source, self.types().params(sig.params).get(position)?.ty)
			}
			None => {
				let View::Call { callee, .. } = self.view(call) else {
					return None;
				};
				let index = self.analysis.call(call)?.position(at)?;
				let sig = self.signature(self.without_none(self.type_of(callee)))?;
				let param = self.types().params(sig.params).get(index)?;
				let mut target = param.ty;
				if param.variadic
					&& let TypeKind::Collection(_, item, _) = self.types().kind(target)
				{
					target = item;
				}
				(self.type_of(at), target)
			}
		})
	}

	pub(super) fn fitting_member(&self, actual: TypeId, target: TypeId) -> Option<TypeId> {
		let actual = self.without_none(self.concrete_type(actual));
		self.types().fitting_member(
			actual,
			self.concrete_type(target),
			self.session.module_id(self.file),
		)
	}

	fn returns_borrow(&self, at: NodeId) -> bool {
		self.tasks
			.hands_back
			.get(&at)
			.is_some_and(|borrow| *borrow != ResultBorrow::None)
	}

	/// Which tasks keep a writable argument's storage, and whether a
	/// returned reader permits the call's writes to be seen immediately.
	pub(super) fn writable_tasks(
		&mut self,
		call: NodeId,
		at: NodeId,
		adapter: Option<FnSig>,
	) -> Result<(Vec<TaskProjection>, bool), Error> {
		let mut tasks = Vec::new();
		if self.tasks.asynchronous {
			if self.is_detached_start(call) {
				return Err(self.unsupported(at.index(), "a detached call changing a view"));
			}
			if let Some(task) = self.started_task(call) {
				tasks.push(TaskProjection::direct(Repr::Task(task)));
			}
			if adapter.is_some() || self.tasks.hands_back.get(&at) != Some(&ResultBorrow::None) {
				let mut result = adapter.map_or_else(|| self.type_of(call), |sig| sig.ret);
				while self.types().may_carry_task(self.concrete_type(result)) {
					let (projection, inner) = self.view_task(result, at)?;
					if tasks.iter().any(|task| task.repr == projection.repr) {
						return Err(self
							.unsupported(at.index(), "a recursive task result borrowing a view"));
					}
					tasks.push(projection);
					result = inner;
				}
			}
		}
		let publish = !self.is_started_call(call)
			&& adapter.is_none()
			&& self.tasks.hands_back.get(&at) == Some(&ResultBorrow::Reads);
		Ok((tasks, publish))
	}

	/// The pointer given for a parameter of representation `repr` lent
	/// `place`: the place itself, or a view of its fields (written back
	/// after the call unless `borrowed`).
	pub(crate) fn place_view(
		&mut self,
		call: NodeId,
		node: Option<NodeId>,
		mut place: Slot<'ctx>,
		repr: Repr,
		borrowed: bool,
		adapter: Option<(TypeId, FnSig, usize)>,
	) -> Result<(PointerValue<'ctx>, Option<WriteBack<'ctx>>), Error> {
		if let Repr::Rec(target) = place.repr {
			let pointer = self.load_edge(place)?;
			place = Slot {
				pointer,
				repr: self.repr_of(target, call.index())?,
			};
		}
		let at = node.unwrap_or(call);
		let projections = if repr.boxed_union() && place.repr.boxed_union() {
			self.view_types(call, at, adapter)
				.map_or_else(Vec::new, |(from, to)| self.union_projections(from, to))
		} else {
			Vec::new()
		};
		if projections.is_empty() && (place.repr == repr || self.same_layout(place.repr, repr)) {
			return Ok((place.pointer, None));
		}
		if borrowed && self.is_started_call(call) {
			self.tasks.views.insert(call);
		}
		let (mut tasks, publish) = if borrowed && adapter.is_none() && !self.returns_borrow(at) {
			(Vec::new(), false)
		} else {
			self.writable_tasks(call, at, adapter.map(|(_, sig, _)| sig))?
		};
		// A flow-narrowed `none` still has its declared optional's slot.
		let absent = node.is_some_and(|n| self.type_of(n) == TypeId::NONE);
		let mut value = if absent {
			Val::none()
		} else {
			self.load(place)?
		};
		let mut changed = !borrowed && !absent;
		let mut boxed = None;
		let mut member = match repr {
			Repr::Optional(scalar) => scalar.repr(),
			_ => repr,
		};
		if changed {
			let source = match value.repr {
				Repr::Optional(scalar) => scalar.repr(),
				other => other,
			};
			if member == Repr::Union && source != Repr::Union {
				// The parameter cannot be replaced. Lend its payload in a box
				// with no second owner of the fields it can change.
				let ty = if let (None, Some(ty)) = (adapter, self.union_member(at.index())) {
					ty
				} else {
					self.view_types(call, at, adapter)
						.and_then(|(from, to)| self.fitting_member(from, to))
						.ok_or_else(|| {
							self.unsupported(at.index(), "selecting a mutable union member")
						})?
				};
				// A primitive alternative cannot change, even if the
				// parameter can mutate another alternative.
				changed = !self.types().is_primitive(ty);
				member = self.repr_of(ty, at.index())?;
				let projected = if matches!(value.repr, Repr::Optional(_)) {
					member.optional().expect("a union payload")
				} else {
					member
				};
				value = self.convert(value, projected, at.index())?;
				boxed = Some(ty);
			}
			if changed
				&& source != member
				&& !self.same_layout(source, member)
				&& !matches!((source, member), (Repr::Object(_), Repr::Object(_)))
				&& place.repr != Repr::Optional(Scalar::Union)
			{
				return Err(self.unsupported(
					at.index(),
					"changing a value through a parameter of a wider type",
				));
			}
		}
		let member = ViewMember {
			repr: member,
			projections,
		};
		let projected = &member.projections;
		if !tasks.is_empty() {
			// A read-only task keeps the view alive, but the caller can
			// already read the changes the call itself made.
			let publish = changed && publish;
			let (record, view, payload) = self.task_view(
				place,
				repr,
				&member,
				changed && !publish,
				boxed.is_some(),
				&tasks[1..],
			)?;
			if !projected.is_empty() {
				value = self.project_members(value, projected, true, false, Some(payload), at)?;
			} else if let Some(ty) = boxed {
				let (present, inner) = self.optional_split(value)?;
				self.fill_box(payload, ty, inner.expect("a projected member"))?;
				let pointer = self.builder.build_select(
					present,
					payload,
					self.pointer_type().const_null(),
					"",
				)?;
				value = Val::new(repr, pointer);
			} else if matches!(value.repr, Repr::Optional(_)) && !matches!(repr, Repr::Optional(_))
			{
				value = self.narrow_to(value, repr, at)?;
			}
			self.store(view, value, at)?;
			return Ok((
				view.pointer,
				Some(WriteBack::TaskView {
					record,
					task: tasks.remove(0),
					owner: None,
					publish: publish.then_some((place, view, member)),
				}),
			));
		}
		if !projected.is_empty() {
			value = self.project_members(value, projected, true, false, None, at)?;
		} else if let Some(ty) = boxed {
			value = self.box_widened(value, repr, Some(ty), true, at)?;
		}
		if matches!(value.repr, Repr::Optional(_)) && !matches!(repr, Repr::Optional(_)) {
			value = self.narrow_to(value, repr, at)?;
		}
		let view = self.alloca(repr, "view")?;
		self.store(view, value, at)?;
		Ok((
			view.pointer,
			changed.then_some(WriteBack::Fields {
				place,
				view,
				member,
			}),
		))
	}

	pub(crate) fn write_backs(
		&mut self,
		write_backs: &[WriteBack<'ctx>],
		raw: Option<BasicValueEnum<'ctx>>,
		throws: bool,
	) -> Result<(), Error> {
		for write_back in write_backs {
			if let WriteBack::TaskView {
				record,
				task,
				publish,
				..
			} = write_back
			{
				if let Some((place, view, ref member)) = *publish {
					self.write_back(&WriteBack::Fields {
						place,
						view,
						member: member.clone(),
					})?;
				}
				self.attach_task_view(*record, task, raw, throws)?;
			} else {
				self.write_back(write_back)?;
			}
		}
		Ok(())
	}

	/// After a call: the changes of a view written back into its place.
	pub(crate) fn write_back(&mut self, write_back: &WriteBack<'ctx>) -> Result<(), Error> {
		match *write_back {
			WriteBack::TaskView { .. } => unreachable!("a task writes its view at its end"),
			WriteBack::Temporary(_) => {}
			WriteBack::Items {
				array,
				item,
				ref places,
			} => {
				let items = self.array_parts(array)?.0;
				let size = self.item_size(item)?;
				let one = self.context.i64_type().const_int(1, false);
				let mut offset = self.context.i64_type().const_zero();
				for place in places {
					let from = self.item_pointer(items, item, offset)?;
					let count = if let Some(place_pointer) = place.pointer {
						let (to, count) = if place.spread {
							self.array_parts(place_pointer)?
						} else {
							(place_pointer, one)
						};
						let bytes = self.builder.build_int_mul(count, size, "")?;
						self.builder.build_memcpy(to, 1, from, 1, bytes)?;
						count
					} else {
						self.fresh(self.load(Slot {
							pointer: from,
							repr: item,
						})?);
						one
					};
					offset = self.builder.build_int_add(offset, count, "")?;
				}
			}
			WriteBack::Fields {
				place,
				view,
				ref member,
			} => {
				// The tag cannot change. Neither side has a payload to write
				// when the caller supplied an absent optional.
				let done = if matches!(place.repr, Repr::Optional(_)) {
					let (present, _) = self.optional_split(self.load(view)?)?;
					let write = self.append_block("write_back");
					let done = self.append_block("written");
					self.builder
						.build_conditional_branch(present, write, done)?;
					self.builder.position_at_end(write);
					Some(done)
				} else {
					None
				};
				if member.projections.is_empty() {
					let member = member.repr;
					let source = match place.repr {
						Repr::Optional(Scalar::Union) => member,
						Repr::Optional(scalar) => scalar.repr(),
						other => other,
					};
					let place = self.payload_place(place, source, NodeId::new(0))?;
					let view = self.payload_place(view, member, NodeId::new(0))?;
					self.write_fields(place, view)?;
				} else {
					let id = self.box_id(self.load(place)?)?;
					for &(source, target) in &member.projections {
						let next = self.projection_branch(id, source)?;
						let original =
							self.payload_place(place, Repr::Object(source), NodeId::new(0))?;
						let projected =
							self.payload_place(view, Repr::Object(target), NodeId::new(0))?;
						self.write_fields(original, projected)?;
						self.builder.build_unconditional_branch(next)?;
						self.builder.position_at_end(next);
					}
				}
				if let Some(done) = done {
					self.builder.build_unconditional_branch(done)?;
					self.builder.position_at_end(done);
				}
			}
		}
		Ok(())
	}

	fn write_fields(&self, place: Slot<'ctx>, view: Slot<'ctx>) -> Result<(), Error> {
		// Nested objects can themselves project away fields. Only overwrite
		// a whole object when both sides agree on its shape.
		let (place_type, view_type) = match (place.repr, view.repr) {
			(Repr::Object(to) | Repr::Row(to), Repr::Object(from)) if to != from => (to, from),
			_ => return self.store(place, self.load(view)?, NodeId::new(0)),
		};
		let types = self.types();
		let place_fields = types.fields_of(place_type).to_vec();
		let view_fields = types.fields_of(view_type).to_vec();
		let place_struct = self.object_type(place_type);
		let view_struct = self.object_type(view_type);
		for (index, field) in view_fields.iter().enumerate() {
			let Some(target) = place_fields
				.iter()
				.position(|other| self.same_field_name(other.name, field.name))
			else {
				continue;
			};
			let from_repr = self.repr_of(field.ty, 0)?;
			let to_repr = self.repr_of(place_fields[target].ty, 0)?;
			// A writable field must have its exact type. A projected union
			// field is read-only, even when a sibling changes.
			if from_repr.boxed_union() && !self.same_type(place_fields[target].ty, field.ty) {
				continue;
			}
			let from =
				self.builder
					.build_struct_gep(view_struct, view.pointer, index as u32, "")?;
			let to = if matches!(place.repr, Repr::Row(_)) {
				self.row_field(&self.builder, place.pointer, place_type, target)?
			} else {
				self.builder
					.build_struct_gep(place_struct, place.pointer, target as u32, "")?
			};
			self.write_fields(
				Slot {
					pointer: to,
					repr: to_repr,
				},
				Slot {
					pointer: from,
					repr: from_repr,
				},
			)?;
		}
		Ok(())
	}

	/// The place of the receiver of a method call (`a.b` in `a.b.change()`),
	/// or `None` when it isn't one.
	pub(crate) fn receiver_place(&mut self, call: NodeId) -> Result<Option<Slot<'ctx>>, Error> {
		let View::Call { callee, .. } = self.view(call) else {
			return Ok(None);
		};
		// `place?.a?.method()`, `place.a?.method()`: the place of each present
		// payload and member below the already evaluated target.
		if let View::OptionalAccess { target, members } = self.view(callee)
			&& let Some((_, Some(mut slot))) = self.pending_receiver
		{
			self.pending_receiver = None;
			let mut current = self.type_of(target);
			for (index, member) in members.iter().enumerate() {
				if let Repr::Optional(present) = self.repr_of(current, target.index())? {
					slot = self.payload_place(slot, present.repr(), target)?;
					current = self.without_none(current);
				}
				if index + 1 < members.len() {
					slot = self.place_members(slot, current, std::iter::once(member))?;
					current = self.type_of(member);
				}
			}
			return Ok(Some(slot));
		}
		let View::Access { target, members } = self.view(callee) else {
			return Ok(None);
		};
		let count = members.len() - 1;
		// a value of another file reached through namespaces (`library.people`)
		let list: Vec<NodeId> = members.iter().collect();
		if count > 0
			&& let Some(slot) = self.namespace_place(callee, target, &list[..count])?
		{
			return Ok(Some(slot));
		}
		let Some(slot) = self.argument_slot(target)? else {
			return Ok(None);
		};
		let slot = self.place_members(slot, self.type_of(target), members.iter().take(count))?;
		Ok(Some(slot))
	}

	/// `use x = place`, `mutable use x = place`: the address of the place.
	pub(crate) fn use_declaration(
		&mut self,
		node: NodeId,
		value: NodeId,
	) -> Result<Val<'ctx>, Error> {
		let Some(symbol) = self.analysis.symbols.symbol_of_decl(node) else {
			return Err(self.unsupported(node.index(), "this `use`"));
		};
		// a name alias (`use c = std.c`): nothing at run time
		if self.analysis.symbols.symbol(symbol).kind == fa_analyzer::symbols::SymbolKind::NameAlias
		{
			return Ok(Val::void());
		}
		let (place, nullable) = self.designation(symbol, value)?;
		if nullable {
			self.nullable_references.insert(symbol, ());
		}
		let place = self.snapshot_content_designation(symbol, place, nullable)?;
		let data = self.analysis.symbols.symbol(symbol);
		if self.shared.contains_key(&symbol) {
			// a top-level reference that functions read
			let holder = self.reference_holder(symbol, place.repr);
			self.builder.build_store(holder, place.pointer)?;
		} else if matches!(data.kind, fa_analyzer::symbols::SymbolKind::MutableUse) {
			// reseated by `reuse`: the address lives in a slot
			let holder = self.alloca_type(self.pointer_type().into(), "reference")?;
			self.builder.build_store(holder, place.pointer)?;
			self.references.insert(symbol, (holder, place.repr));
		} else {
			self.slots.insert(symbol, place);
		}
		Ok(Val::void())
	}

	/// The layout and address convention a function needs before the module
	/// initializer has supplied the reference's actual address.
	pub(super) fn shared_reference_repr(
		&mut self,
		symbol: SymbolId,
		node: NodeId,
	) -> Result<Repr, Error> {
		let (repr, nullable) = self.declared_reference_repr(symbol, node)?;
		if nullable {
			self.nullable_references.insert(symbol, ());
		}
		Ok(repr)
	}

	/// Bind a narrowed name or final field in its stored layout when
	/// that matches the alias. Intermediate receivers still narrow.
	fn narrowed_reference_repr(
		&self,
		alias: SymbolId,
		value: NodeId,
	) -> Result<Option<(NodeId, Repr)>, Error> {
		let last = match self.view(value) {
			View::Access { members, .. } => members.last().unwrap_or(value),
			_ => value,
		};
		if !self.flags(last).contains(NodeFlags::NARROWED) {
			return Ok(None);
		}
		let ty = self.analysis.symbols.symbol(alias).ty;
		Ok(Some((last, self.repr_of(ty, last.index())?)))
	}

	/// Functions precede module initializers. Determine the designated slot's
	/// layout without evaluating its initializer or confusing a nullable
	/// address with an optional stored value.
	fn declared_reference_repr(
		&self,
		mut symbol: SymbolId,
		node: NodeId,
	) -> Result<(Repr, bool), Error> {
		let mut seen = rustc_hash::FxHashSet::default();
		let mut payload = None;
		let (repr, nullable) = loop {
			if !seen.insert(symbol) {
				return Err(self.unsupported(node.index(), "a cyclic reference declaration"));
			}
			let data = self.analysis.symbols.symbol(symbol);
			if let Some(repr) = self.loop_item_repr(symbol)? {
				break (repr, false);
			}
			if let Some(place) = self.parameter_place(symbol) {
				break place;
			}
			let View::Use { mut value, .. } = self.view(data.decl_node) else {
				break (self.repr_of(data.ty, node.index())?, false);
			};
			while let View::Group(inner) | View::Try(inner) = self.view(value) {
				value = inner;
			}
			let narrowed = self.narrowed_reference_repr(symbol, value)?;
			if let View::Name(_) = self.view(value)
				&& let Resolution::Local(alias) = self.analysis.resolution(value)
				&& matches!(
					self.analysis.symbols.symbol(alias).kind,
					SymbolKind::Use
						| SymbolKind::MutableUse
						| SymbolKind::LoopVariable { copy: false }
				) {
				if let Some((_, expected)) = narrowed
					&& !matches!(expected, Repr::Optional(_))
				{
					payload = Some(self.node_repr(value)?);
				}
				symbol = alias;
				continue;
			}
			if let Some((element, nullable)) = self.user_reference_result(value) {
				break (self.reference_result_repr(value, element)?, nullable);
			}
			if let View::Call { callee, .. } = self.view(value)
				&& let Some(call) = self.analysis.call(value)
				&& let fa_analyzer::analysis::Callee::Builtin(id) = call.callee
				&& let View::Access { target, members } = self.view(callee)
			{
				let receiver = if members.len() == 1 {
					target
				} else {
					members.get(members.len() - 2).unwrap_or(target)
				};
				if let Some(repr) = self.element_place_repr(receiver)? {
					let path = fa_analyzer::builtins::get(id).path;
					break (repr, path.ends_with("#get") || path.ends_with("#find"));
				}
			}
			if matches!(self.view(value), View::None) {
				break (self.reference_result_repr(value, data.ty)?, true);
			}
			if let Some((last, expected)) = narrowed {
				let stored = match self.analysis.resolution(last) {
					Resolution::Field(shape, index) => {
						self.types().shape_fields(shape)[index as usize].ty
					}
					Resolution::Local(source) => self.analysis.symbols.symbol(source).ty,
					_ => self.type_of(value),
				};
				if self.repr_of(stored, last.index())? == expected {
					break (expected, false);
				}
			}
			break (self.node_repr(value)?, false);
		};
		// An alias of an alias can borrow just the payload. A nullable
		// lookup of a plain element already points at that element.
		if matches!(repr, Repr::Optional(_))
			&& let Some(payload) = payload
		{
			return Ok((payload, false));
		}
		Ok((repr, nullable))
	}

	/// The layout of the slot a `for` binds its item to, when it designates
	/// an element of a collection (not a copy): an element, or a row.
	fn loop_item_repr(&self, symbol: SymbolId) -> Result<Option<Repr>, Error> {
		let data = self.analysis.symbols.symbol(symbol);
		if data.kind != (SymbolKind::LoopVariable { copy: false }) {
			return Ok(None);
		}
		let parent = self.parents().get(data.decl_node.index()).copied();
		let Some(parent) = parent.filter(|&parent| parent != usize::MAX) else {
			return Ok(None);
		};
		match self.view(NodeId::new(parent)) {
			View::For {
				pattern: Some(pattern),
				iterable,
				..
			} if pattern == data.decl_node && matches!(self.view(pattern), View::Name(_)) => {
				self.element_place_repr(iterable)
			}
			_ => Ok(None),
		}
	}

	/// The layout of the caller's place a parameter passed by pointer
	/// designates (a local function captures it): see [`Self::parameter_place_repr`].
	fn parameter_place(&self, symbol: SymbolId) -> Option<(Repr, bool)> {
		let data = self.analysis.symbols.symbol(symbol);
		let owner = (*self.scope_owners.get(&data.scope)?)?;
		let function = self.enclosing_function(owner)?;
		let position = function
			.info
			.params
			.iter()
			.position(|param| param.symbol == symbol)?;
		let (repr, _) = *function.params.get(position)?;
		function.by_pointer[position]
			.then(|| self.parameter_place_repr(function.info.ty, position, repr))
	}

	/// The layout of the caller's place a parameter passed by pointer
	/// designates, and whether its address may be null: an optional
	/// reference's element, a row of a columnar.
	pub(super) fn parameter_place_repr(
		&self,
		ty: TypeId,
		position: usize,
		repr: Repr,
	) -> (Repr, bool) {
		let (place, nullable) = match repr {
			Repr::Optional(element) if self.explicit_reference_parameter(ty, position) => {
				(element.repr(), true)
			}
			repr => (repr, false),
		};
		let TypeKind::Function(sig) = self.types().kind(ty) else {
			return (place, nullable);
		};
		let params = self.types().params(self.types().sig(sig).params);
		let Some(path) = params.get(position).and_then(|param| param.reference) else {
			return (place, nullable);
		};
		let roots: Vec<_> = params.iter().map(|param| param.ty).collect();
		// optional items keep their complete stored layout (a tag and a payload)
		let optional_items = self
			.reference_owner_type(path, &roots)
			.is_some_and(|owner| {
				matches!(self.types().kind(owner), TypeKind::Collection(_, item, _)
				if matches!(self.repr_of(item, 0), Ok(Repr::Optional(_))))
			});
		let place = if optional_items { repr } else { place };
		(self.reference_item_repr(path, &roots, place), nullable)
	}

	/// The layout of the place of an element of `collection`: its item, or
	/// a row of a columnar; `None` when it isn't a collection.
	fn element_place_repr(&self, collection: NodeId) -> Result<Option<Repr>, Error> {
		let owner = self.concrete_type(self.type_of(collection));
		let TypeKind::Collection(_, item, _) = self.types().kind(owner) else {
			return Ok(None);
		};
		let repr = self.repr_of(owner, collection.index())?;
		Ok(Some(self.element_slot_repr(repr, item, collection)?))
	}

	/// Create the shared address holder after its referent layout is known.
	pub(crate) fn reference_holder(&mut self, symbol: SymbolId, repr: Repr) -> PointerValue<'ctx> {
		if let Some(&(holder, _)) = self.references.get(&symbol) {
			return holder;
		}
		let global = self
			.module
			.add_global(self.pointer_type(), None, "fa.reference");
		global.set_linkage(inkwell::module::Linkage::Internal);
		global.set_initializer(&self.pointer_type().const_null());
		let holder = global.as_pointer_value();
		self.references.insert(symbol, (holder, repr));
		holder
	}

	/// `provide Key = value`: the place of the value, or a temporary owned by
	/// the block, which the calls below give to the functions that require it.
	pub(crate) fn provide(
		&mut self,
		node: NodeId,
		ty: NodeId,
		value: NodeId,
	) -> Result<Val<'ctx>, Error> {
		if let Some(results) = self.analysis.provider_views.get(&node) {
			// Merge addresses as for reference returns. Reserve the owners in
			// the enclosing block, before any branch can throw or return.
			let view = self.alloca(self.node_repr(ty)?, "provided_view")?;
			let mut owners = rustc_hash::FxHashMap::default();
			for &result in results {
				self.frame_mut().reference_returns.insert(result);
				if self.reference_control(result) {
					continue;
				}
				let repr = self.node_repr(result)?;
				let (owner, flag) = match owners.get(&repr) {
					Some(&slots) => slots,
					None => {
						let owner = if repr == view.repr {
							view
						} else {
							self.alloca(repr, "provided")?
						};
						let flag = self.alloca(Repr::Bool, "provided_owner")?.pointer;
						self.builder
							.build_store(flag, self.context.bool_type().const_zero())?;
						self.own_flagged(owner, flag);
						owners.insert(repr, (owner, flag));
						(owner, flag)
					}
				};
				self.frame_mut()
					.provider_results
					.insert(result, (owner, flag, view));
			}
			if self.expr(value)?.repr == Repr::Never {
				return Ok(Val::never());
			}
			self.provided.insert(node, view);
			return Ok(Val::void());
		}
		let Some(slot) = self.provided_slot(value)? else {
			return Ok(Val::never());
		};
		self.provided.insert(node, slot);
		Ok(Val::void())
	}

	fn provided_slot(&mut self, value: NodeId) -> Result<Option<Slot<'ctx>>, Error> {
		if self.is_place(value) {
			let owner = provider_owner(self.tree, self.analysis, self.types(), value);
			let outer = self.frame_mut().provider_owner.replace(owner);
			let slot = self.place(value);
			self.frame_mut().provider_owner = outer;
			return slot.map(Some);
		}
		// An item borrows its array. Own the array for the block, before
		// evaluating the index so that a failed lookup drops it too.
		let mut inner = value;
		while let View::Group(node) | View::Try(node) = self.view(inner) {
			inner = node;
		}
		if let View::Index { target, index } = self.view(inner)
			&& matches!(self.node_repr(target)?, Repr::Array(_) | Repr::Growing(_))
			&& self.node_repr(index)? != Repr::Range
		{
			let Some(owner) = self.provided_slot(target)? else {
				return Ok(None);
			};
			return self.item_place(inner, self.load(owner)?, index).map(Some);
		}
		let lowered = self.expr(value)?;
		if lowered.repr == Repr::Never {
			return Ok(None);
		}
		let repr = lowered.repr;
		let owned = self.owned_as(lowered, repr, Some(value))?;
		let slot = self.alloca(repr, "provided")?;
		self.store(slot, owned, value)?;
		if self.needs_drop(repr) {
			self.cleanups
				.borrow_mut()
				.push(super::ownership::Cleanup::Local(slot));
		}
		Ok(Some(slot))
	}

	/// The hidden arguments of a call to a function with requirements: a
	/// pointer to what provides each one.
	pub(crate) fn requirement_arguments(
		&mut self,
		call: NodeId,
		keys: &[fa_analyzer::ids::TypeId],
	) -> Result<Vec<PointerValue<'ctx>>, Error> {
		let Some(arguments) = self.analysis.requirement_args.get(&call).cloned() else {
			return Ok(Vec::new());
		};
		let mut pointers = Vec::new();
		for (argument, key) in arguments.into_iter().zip(keys) {
			let slot = match argument {
				fa_analyzer::analysis::RequirementArg::Provided(provide) => {
					match self.provided.get(&provide) {
						Some(slot) => *slot,
						None => return Err(self.unsupported(call.index(), "this requirement")),
					}
				}
				fa_analyzer::analysis::RequirementArg::Own(own) => {
					let found = self
						.frame()
						.requirements
						.iter()
						.find(|(_, key)| *key == own)
						.copied();
					let Some((pointer, key)) = found else {
						return Err(self.unsupported(call.index(), "this requirement"));
					};
					Slot {
						pointer,
						repr: self.repr_of(key, call.index())?,
					}
				}
				fa_analyzer::analysis::RequirementArg::Missing => {
					return Err(self.unsupported(call.index(), "a missing requirement"));
				}
			};
			let repr = self.repr_of(*key, call.index())?;
			if slot.repr == repr || self.same_layout(slot.repr, repr) {
				pointers.push(slot.pointer);
			} else {
				// a view of the provided value, of the required type
				let value = self.load(slot)?;
				let value = self.convert(value, repr, call.index())?;
				let view = self.alloca_type(self.llvm_type(repr), "requirement")?;
				self.builder
					.build_store(view, value.value.expect("a value"))?;
				pointers.push(view);
			}
		}
		Ok(pointers)
	}

	/// `reuse x = place`: `x` designates another place from there on.
	pub(crate) fn reuse(&mut self, node: NodeId, value: NodeId) -> Result<Val<'ctx>, Error> {
		let Resolution::Local(symbol) = self.analysis.resolution(node) else {
			return Err(self.unsupported(node.index(), "this `reuse`"));
		};
		// Functions are lowered before module initializers. A reseating may
		// therefore be the first lowered use of a module-level reference.
		if !self.references.contains_key(&symbol) && self.shared.contains_key(&symbol) {
			let repr = self.shared_reference_repr(symbol, node)?;
			self.reference_holder(symbol, repr);
		}
		let Some(&(holder, _)) = self.references.get(&symbol) else {
			return Err(self.unsupported(node.index(), "this `reuse`"));
		};
		// Absence designates no slot. Keep the nullable address convention of
		// lookup and user-function results rather than manufacturing a value.
		if self.node_repr(value)? == Repr::None {
			self.builder
				.build_store(holder, self.pointer_type().const_null())?;
			return Ok(Val::void());
		}
		let (place, nullable) = self.designation(symbol, value)?;
		let place = self.snapshot_content_designation(symbol, place, nullable)?;
		self.builder.build_store(holder, place.pointer)?;
		Ok(Val::void())
	}

	pub(super) fn array_lookup(path: &str) -> bool {
		matches!(
			path,
			"Array#get" | "Array#find" | "OrderedColumnar#get" | "OrderedColumnar#find"
		)
	}

	/// Array lookups return the existing slot address, including absent
	/// optionals. Ordinary value reads keep the existing lookup lowering.
	fn array_reference(&mut self, node: NodeId) -> Result<Option<(Slot<'ctx>, bool)>, Error> {
		let Some(info) = self.analysis.call(node).cloned() else {
			return Ok(None);
		};
		let fa_analyzer::analysis::Callee::Builtin(id) = info.callee else {
			return Ok(None);
		};
		let path = fa_analyzer::builtins::get(id).path;
		if !Self::array_lookup(path) && path != "OrderedColumnar#add" {
			return Ok(None);
		}
		let array = if let Some(ty) = self.inline_receiver_type(node) {
			let Some(slot) = self.receiver_place(node)? else {
				return Ok(None);
			};
			self.inline_view_at(slot, ty)?
		} else {
			self.receiver(node)?
		};
		let (Repr::Array(item_type) | Repr::Growing(item_type)) = array.repr else {
			return Ok(None);
		};
		let repr = self.item_repr(item_type, node)?;
		let pointer = array.value.expect("an array").into_pointer_value();
		let length = if matches!(array.repr, Repr::Growing(_)) {
			self.growing_length(&self.builder, pointer)?
		} else {
			self.array_parts(pointer)?.1
		};
		let argument = match info.arguments.first() {
			Some(fa_analyzer::analysis::Argument::Given(value)) => *value,
			_ => return Err(self.unsupported(node.index(), "this lookup")),
		};
		let argument_value = self.expr(argument)?;
		if path == "OrderedColumnar#add" {
			self.materialize_array(pointer, repr)?;
			let index = self.array_length(array)?.int();
			self.array_push(array, argument_value, node, Some(argument))?;
			return Ok(Some((
				self.array_reference_slot(array, repr, index)?,
				false,
			)));
		}
		let result = self.pointer_alloca("reference")?;
		self.builder
			.build_store(result, self.pointer_type().const_null())?;
		let end = self.append_block("reference_found");
		if matches!(path, "Array#get" | "OrderedColumnar#get") {
			let index = self
				.convert(
					argument_value,
					Repr::Int(super::values::IntRepr::I64),
					node.index(),
				)?
				.int();
			let index = self.counted_from_end(index, length)?;
			let inside =
				self.builder
					.build_int_compare(inkwell::IntPredicate::ULT, index, length, "")?;
			let present = self.append_block("reference_present");
			self.builder
				.build_conditional_branch(inside, present, end)?;
			self.builder.position_at_end(present);
			let slot = self.array_reference_slot(array, repr, index)?;
			self.builder.build_store(result, slot.pointer)?;
			self.builder.build_unconditional_branch(end)?;
		} else {
			self.for_each_index(length, |this, index| {
				let slot = this.array_reference_slot(array, repr, index)?;
				let index_value = Val::new(Repr::Int(super::values::IntRepr::I64), index);
				let holds = this.call_collection_callback(
					argument_value,
					argument,
					&[],
					&[slot],
					&[index_value],
				)?;
				let found = this.append_block("reference_present");
				let next = this.append_block("reference_next");
				this.builder
					.build_conditional_branch(holds.int(), found, next)?;
				this.builder.position_at_end(found);
				this.builder.build_store(result, slot.pointer)?;
				this.builder.build_unconditional_branch(end)?;
				this.builder.position_at_end(next);
				Ok(())
			})?;
			self.builder.build_unconditional_branch(end)?;
		}
		self.builder.position_at_end(end);
		let pointer = self
			.builder
			.build_load(self.pointer_type(), result, "")?
			.into_pointer_value();
		Ok(Some((Slot { pointer, repr }, true)))
	}

	fn array_reference_slot(
		&self,
		array: Val<'ctx>,
		repr: Repr,
		index: inkwell::values::IntValue<'ctx>,
	) -> Result<Slot<'ctx>, Error> {
		let pointer = array.value.expect("an array").into_pointer_value();
		if matches!(array.repr, Repr::Growing(_)) {
			Ok(Slot {
				pointer: self.growing_at(&self.builder, pointer, repr, index)?,
				repr,
			})
		} else {
			self.array_item_slot(pointer, repr, index)
		}
	}

	/// The element a reference to a collection's element designates, and
	/// whether it may be null: `pool.add(…)`, `pool.find(…)` (pools.rs),
	/// `map.get(key)` (tables.rs).
	pub(super) fn collection_reference(
		&mut self,
		value: NodeId,
	) -> Result<Option<(Slot<'ctx>, bool)>, Error> {
		let node = self.unwrapped(value);
		if let Some((element, optional)) = self.user_reference_result(node) {
			let raw = self.call_present(node)?;
			let pointer = raw
				.value
				.ok_or_else(|| {
					self.unsupported(node.index(), "a reference result without a place")
				})?
				.into_pointer_value();
			let repr = self.reference_result_repr(node, element)?;
			return Ok(Some((Slot { pointer, repr }, optional)));
		}
		if let Some(reference) = self.set_reference(node)? {
			return Ok(Some(reference));
		}
		if let Some(reference) = self.array_reference(node)? {
			return Ok(Some(reference));
		}
		if let Some(found) = self.pool_reference(node)? {
			return Ok(Some(found));
		}
		Ok(self.map_get_reference(node)?.map(|slot| (slot, true)))
	}

	/// The place `use` or `reuse` binds a reference to, and whether its
	/// address may be null: a lookup that finds nothing designates nothing.
	fn designation(
		&mut self,
		symbol: SymbolId,
		value: NodeId,
	) -> Result<(Slot<'ctx>, bool), Error> {
		if let Some(found) = self.collection_reference(value)? {
			return Ok(found);
		}
		let place = self.reference_place(value, Some(symbol))?;
		let nullable = matches!(self.node_repr(value)?, Repr::Optional(_))
			&& !matches!(place.repr, Repr::Optional(_));
		Ok((place, nullable))
	}

	/// The place a reference designates: a place, or the result of a call
	/// returning one (a temporary of its own otherwise).
	fn reference_place(
		&mut self,
		value: NodeId,
		alias: Option<SymbolId>,
	) -> Result<Slot<'ctx>, Error> {
		let mut inner = value;
		while let View::Group(group) | View::Try(group) = self.view(inner) {
			inner = group;
		}
		if let View::Index { target, index } = self.view(inner)
			&& let Repr::Array(item_type) = self.node_repr(target)?
			&& self.node_repr(index)? == Repr::Range
		{
			let array = self.expr(target)?;
			let range = self.expr(index)?;
			let (start, end, flags) = self.range_parts(range)?;
			let item = self.item_repr(item_type, inner)?;
			let ty = self.context.struct_type(
				&[self.header_type().into(), self.context.i64_type().into()],
				false,
			);
			let descriptor = self.alloca_type(ty.into(), "array_slice_view")?;
			let error = self
				.call_value(
					self.runtime.function("fa_array_slice_view")?,
					&[
						array.value.expect("an array").into(),
						start.into(),
						end.into(),
						flags.into(),
						self.item_size(item)?.into(),
						descriptor.into(),
					],
				)?
				.into_pointer_value();
			self.raise_if_error(error)?;
			let slot = self.alloca(Repr::Array(item_type), "array_slice_place")?;
			self.builder.build_store(slot.pointer, descriptor)?;
			return Ok(slot);
		}
		if let View::Index { target, index } = self.view(inner)
			&& self.node_repr(target)? == Repr::Bytes
			&& self.node_repr(index)? == Repr::Range
		{
			let value = self.bytes_slice(inner, target, index, true)?;
			let slot = self.alloca(Repr::Bytes, "bytes_slice_place")?;
			self.builder
				.build_store(slot.pointer, value.value.expect("a byte view"))?;
			return Ok(slot);
		}
		if let View::Index { target, index } = self.view(inner)
			&& self.node_repr(target)? == Repr::Str
			&& self.node_repr(index)? == Repr::Range
		{
			let source = self
				.is_place(target)
				.then(|| self.place(target))
				.transpose()?;
			let text = match source {
				Some(source) => self.load(source)?,
				None => self.expr(target)?,
			};
			let range = self.expr(index)?;
			let (bytes, length) = match source {
				Some(source) => self.string_place_parts(text, source.pointer)?,
				None => self.string_parts(text)?,
			};
			let capacity = self.string_capacity(text)?;
			let (start, end, flags) = self.range_parts(range)?;
			let slot = if self.frame().owner.is_none() {
				let global = self
					.module
					.add_global(self.string_type, None, "fa.string_slice");
				global.set_initializer(&self.string_type.const_zero());
				global.set_linkage(inkwell::module::Linkage::Internal);
				Slot {
					pointer: global.as_pointer_value(),
					repr: Repr::Str,
				}
			} else {
				self.alloca(Repr::Str, "string_slice")?
			};
			let error = self
				.call_value(
					self.runtime.function("fa_string_slice_view")?,
					&[
						bytes.into(),
						length.into(),
						capacity.into(),
						start.into(),
						end.into(),
						flags.into(),
						slot.pointer.into(),
					],
				)?
				.into_pointer_value();
			self.raise_if_error(error)?;
			return Ok(slot);
		}
		if let View::Index { target, .. } = self.view(inner)
			&& self.node_repr(target)? == Repr::Str
		{
			let value = self.expr_inner(inner)?;
			let slot = self.alloca(Repr::Str, "string_unit_reference")?;
			self.builder
				.build_store(slot.pointer, value.value.expect("a string unit"))?;
			return Ok(slot);
		}
		if self.is_place(inner) {
			let saved = self.argument_repr;
			if let Some(alias) = alias
				&& let Some(place) = self.narrowed_reference_repr(alias, inner)?
			{
				self.argument_repr = Some(place);
			}
			let place = self.place(inner)?;
			self.argument_repr = saved;
			if let Repr::Link(target) = place.repr {
				let pointer = self
					.builder
					.build_load(self.pointer_type(), place.pointer, "relation_target")?
					.into_pointer_value();
				return Ok(Slot {
					pointer,
					repr: self.repr_of(target, inner.index())?,
				});
			}
			return Ok(place);
		}
		// `map.getOrInsert(key, value)`: the value in the map
		if let Some(info) = self.analysis.call(inner).cloned()
			&& let fa_analyzer::analysis::Callee::Builtin(id) = info.callee
			&& fa_analyzer::builtins::get(id).path == "Map#getOrInsert"
		{
			return self.get_or_insert_place(inner, &info);
		}
		Err(self.unsupported(value.index(), "a `use` of this value"))
	}
}
