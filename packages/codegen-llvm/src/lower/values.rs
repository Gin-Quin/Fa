//! How Fa values are represented in LLVM IR, and the conversions between
//! representations.

use fa_analyzer::analysis::NodeFlags;
use fa_analyzer::ids::{NodeId, NominalId, TypeId};
use fa_analyzer::lower::copies::stored_projection;
use fa_analyzer::types::{CollKind, FloatBits, IntStorage, NominalKind, TypeKind};
use inkwell::types::{BasicType, BasicTypeEnum};
use inkwell::values::{BasicValueEnum, IntValue, PointerValue};
use rustc_hash::FxHashSet;

use crate::error::Error;
use crate::lower::Lowering;

/// The representation of an integer: its width and signedness. An integer
/// node of an arithmetic tree is computed in its compute type (values brief
/// §6.7), so its representation can be wider than its type's storage.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub struct IntRepr {
	pub bits: u32,
	pub signed: bool,
}

impl IntRepr {
	pub const I64: IntRepr = IntRepr {
		bits: 64,
		signed: true,
	};

	/// The representation of an integer storage.
	pub fn of(storage: IntStorage) -> IntRepr {
		IntRepr {
			bits: storage.bits(),
			signed: storage.is_signed(),
		}
	}

	/// A representation holding every value of both.
	pub fn common(self, other: IntRepr) -> IntRepr {
		if self.signed == other.signed {
			return IntRepr {
				bits: self.bits.max(other.bits),
				signed: self.signed,
			};
		}
		let (signed, unsigned) = if self.signed {
			(self, other)
		} else {
			(other, self)
		};
		let bits = if unsigned.bits < signed.bits {
			signed.bits
		} else {
			(unsigned.bits * 2).min(128)
		};
		IntRepr { bits, signed: true }
	}
}

/// The representation of the value of an optional (`T?`).
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub enum Scalar {
	Bool,
	Int(IntRepr),
	F64,
	F32,
	Percentage,
	Str,
	Bytes,
	BigInt,
	Enum(NominalId),
	Union,
	InlineUnion(NominalId),
	Object(TypeId),
	Array(TypeId),
	Tuple(TypeId),
	Range,
	Rec(TypeId),
	Map(TypeId),
	Set(TypeId),
	Growing(TypeId),
	Pointer,
	Sync(TypeId),
	Links(TypeId),
	Function(TypeId),
	Pool(TypeId),
	Columnar(TypeId),
	Task(TypeId),
}

impl Scalar {
	/// Boxes, recursive edges and arrays (a pointer to their header, even
	/// when empty) are never null when present. Their optional uses the
	/// otherwise unused null pointer as its absence tag.
	pub(crate) fn nullable(self) -> bool {
		matches!(
			self,
			Scalar::Rec(_) | Scalar::Union | Scalar::Array(_) | Scalar::Bytes
		)
	}

	pub fn repr(self) -> Repr {
		match self {
			Scalar::Bool => Repr::Bool,
			Scalar::Int(int) => Repr::Int(int),
			Scalar::F64 => Repr::F64,
			Scalar::F32 => Repr::F32,
			Scalar::Percentage => Repr::Percentage,
			Scalar::Str => Repr::Str,
			Scalar::Bytes => Repr::Bytes,
			Scalar::BigInt => Repr::BigInt,
			Scalar::Enum(nominal) => Repr::Enum(nominal),
			Scalar::Union => Repr::Union,
			Scalar::InlineUnion(nominal) => Repr::InlineUnion(nominal),
			Scalar::Object(ty) => Repr::Object(ty),
			Scalar::Array(item) => Repr::Array(item),
			Scalar::Function(ty) => Repr::Function(ty),
			Scalar::Pool(item) => Repr::Pool(item),
			Scalar::Columnar(item) => Repr::Columnar(item),
			Scalar::Task(ty) => Repr::Task(ty),
			Scalar::Tuple(ty) => Repr::Tuple(ty),
			Scalar::Range => Repr::Range,
			Scalar::Rec(ty) => Repr::Rec(ty),
			Scalar::Map(ty) => Repr::Map(ty),
			Scalar::Set(ty) => Repr::Set(ty),
			Scalar::Growing(item) => Repr::Growing(item),
			Scalar::Pointer => Repr::Pointer,
			Scalar::Sync(ty) => Repr::Sync(ty),
			Scalar::Links(element) => Repr::Links(element),
		}
	}

	pub fn of(repr: Repr) -> Option<Scalar> {
		Some(match repr {
			Repr::Bool => Scalar::Bool,
			Repr::Int(int) => Scalar::Int(int),
			Repr::F64 => Scalar::F64,
			Repr::F32 => Scalar::F32,
			Repr::Percentage => Scalar::Percentage,
			Repr::Str => Scalar::Str,
			Repr::Bytes => Scalar::Bytes,
			Repr::BigInt => Scalar::BigInt,
			Repr::Enum(nominal) => Scalar::Enum(nominal),
			Repr::Union => Scalar::Union,
			Repr::InlineUnion(nominal) => Scalar::InlineUnion(nominal),
			Repr::Object(ty) => Scalar::Object(ty),
			Repr::Array(item) => Scalar::Array(item),
			Repr::Function(ty) => Scalar::Function(ty),
			Repr::Pool(item) => Scalar::Pool(item),
			Repr::Columnar(item) => Scalar::Columnar(item),
			Repr::Task(ty) => Scalar::Task(ty),
			Repr::Tuple(ty) => Scalar::Tuple(ty),
			Repr::Range => Scalar::Range,
			Repr::Rec(ty) => Scalar::Rec(ty),
			Repr::Map(ty) => Scalar::Map(ty),
			Repr::Set(ty) => Scalar::Set(ty),
			Repr::Growing(item) => Scalar::Growing(item),
			Repr::Pointer => Scalar::Pointer,
			Repr::Sync(ty) => Scalar::Sync(ty),
			Repr::Links(element) => Scalar::Links(element),
			_ => return None,
		})
	}
}

/// The representation of a value.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub enum Repr {
	/// No value: a statement.
	Void,
	/// No value: the code after it is unreachable.
	Never,
	/// `i1`
	Bool,
	/// `iN`
	Int(IntRepr),
	/// `double`
	F64,
	/// `float`
	F32,
	/// A `Percentage`: a `double` holding the fraction.
	Percentage,
	/// A string: `{ ptr, usize }`, UTF-8 bytes.
	Str,
	/// Fixed-length bytes, distinct from an Array: a pointer to its block header.
	Bytes,
	/// A `BigInt`: an `i64` word, inline when odd, else the address of a
	/// block of limbs (`big_integers.rs`, the runtime's `FaBig`).
	BigInt,
	/// `none`: no value at run time.
	None,
	/// `T?`: a nullable pointer for boxes/recursive edges, otherwise `{ i1, T }`.
	Optional(Scalar),
	/// A member of an enumeration: its index, an `i32`.
	Enum(NominalId),
	/// A value of a named union or `Errors` type (an error): a pointer to a
	/// box holding the global id of its member (`i64`), then its data.
	Union,
	/// A small, nonrecursive named union: tag and maximum payload inline.
	InlineUnion(NominalId),
	/// An object, by value: a struct of its fields in the order of its shape.
	Object(TypeId),
	/// An array of items of this type: a pointer to `{ ptr items, i64 length, i64 capacity }`.
	Array(TypeId),
	/// A function value of this type: `{ ptr function, ptr environment }`.
	Function(TypeId),
	/// A tuple, by value: a struct of its items.
	Tuple(TypeId),
	/// A range: `{ i64 start, i64 end, i8 flags }`.
	Range,
	/// The recursive edge of a type to this type (`next: Node?` in `Node`):
	/// a pointer to a heap block holding the value, owned by its parent
	/// (`TypeKind::Rec`). A named union is a box already: its edge is the box.
	Rec(TypeId),
	/// A map of this collection type: a pointer to a table (`tables.rs`).
	Map(TypeId),
	/// A set of this collection type: a pointer to a table.
	Set(TypeId),
	/// A `GrowingArray` of items of this type: a pointer to segments that
	/// never move (`growing.rs`).
	Growing(TypeId),
	/// A `Pool` or `GrowingPool` of elements of this type: a pointer to a
	/// slab whose elements never move (`pools.rs`).
	Pool(TypeId),
	/// A `Pointer(T)` or a `CString` of foreign code: a `ptr` Fa doesn't
	/// manage (`lower/foreign.rs`).
	Pointer,
	/// A value of `std.concurrency` of this type (`parallel.rs`): a pointer
	/// to a reference-counted block (a guard: to its mutex's block).
	Sync(TypeId),
	/// A relation side holding one element of this object type (a direct
	/// side, a reverse one-to-one side, a symmetric side, an owner field):
	/// the element's address, null for `none` (`relations.rs`). It reads
	/// as an optional view of the element.
	Link(TypeId),
	/// A relation side holding several elements of this object type (a
	/// many-to-many direct side, a `Pool` reverse side): a pointer to a set
	/// of addresses of the runtime (`FaLinks`), null while empty.
	Links(TypeId),
	/// A `Columnar` or `GrowingColumnar` of objects of this item type, by
	/// columns: a pointer to a pool of 4-byte slots followed by one run per
	/// field in each chunk (`columns.rs`).
	Columnar(TypeId),
	/// The place of an element of a columnar, only in a [`Slot`](super::Slot):
	/// the address of its slot (`columns.rs`); loading it gathers the
	/// object of this type, storing it scatters it.
	Row(TypeId),
	/// A `Subscription`: the observer of a `watch` block (`reactivity.rs`),
	/// which lives until the end of the program.
	Watch,
	/// The hidden last field of an object type that declares a `state`
	/// field: the object's source (`fa_object_source`), null in a copy,
	/// freed by the object's drop; not a field of its shape.
	Source,
	/// A `Task(T) throws E` of this type (`tasks.rs`): the frame of its
	/// coroutine or a finished block; 1 once cancelled.
	Task(TypeId),
}

impl Repr {
	pub(super) fn boxed_union(self) -> bool {
		matches!(self, Repr::Union | Repr::Optional(Scalar::Union))
	}

	pub(super) fn union_source(self) -> bool {
		self.boxed_union() || matches!(self, Repr::Optional(Scalar::Object(_)))
	}

	/// Optionality is flattened: an absent lookup and a stored `none` have
	/// the same value, including for a collection whose only item is None.
	pub fn optional(self) -> Option<Self> {
		match self {
			Repr::Optional(_) | Repr::None => Some(self),
			repr => Scalar::of(repr).map(Repr::Optional),
		}
	}

	/// Whether values of this representation exist at run time.
	pub fn has_value(self) -> bool {
		!matches!(self, Repr::Void | Repr::Never | Repr::None)
	}
}

/// A lowered value: its representation and, unless `Void` or `Never`, its IR value.
#[derive(Copy, Clone, Debug)]
pub struct Val<'ctx> {
	/// Fresh aggregate already constructed at this address.
	pub destination: Option<PointerValue<'ctx>>,
	pub repr: Repr,
	pub value: Option<BasicValueEnum<'ctx>>,
}

impl<'ctx> Val<'ctx> {
	pub fn new(repr: Repr, value: impl Into<BasicValueEnum<'ctx>>) -> Self {
		Val {
			destination: None,
			repr,
			value: Some(value.into()),
		}
	}

	pub fn void() -> Self {
		Val {
			destination: None,
			repr: Repr::Void,
			value: None,
		}
	}

	pub fn never() -> Self {
		Val {
			destination: None,
			repr: Repr::Never,
			value: None,
		}
	}

	/// `none`: no IR value.
	pub fn none() -> Self {
		Val {
			destination: None,
			repr: Repr::None,
			value: None,
		}
	}

	/// The integer value (a bug of the lowering when it isn't one).
	pub fn int(&self) -> IntValue<'ctx> {
		self.value.expect("an integer value").into_int_value()
	}
}

impl<'ctx> Lowering<'_, 'ctx> {
	/// The representation of the values of a type.
	pub(crate) fn repr_of(&self, ty: TypeId, node: usize) -> Result<Repr, Error> {
		let types = self.types();
		Ok(match types.kind(ty) {
			TypeKind::Never => Repr::Never,
			TypeKind::Void => Repr::Void,
			TypeKind::Boolean | TypeKind::BoolLit(_) => Repr::Bool,
			TypeKind::Int(id) => Repr::Int(IntRepr::of(types.int(id).storage)),
			TypeKind::Float(FloatBits::F64) | TypeKind::FloatLit(FloatBits::F64, _) => Repr::F64,
			TypeKind::Float(FloatBits::F32) | TypeKind::FloatLit(FloatBits::F32, _) => Repr::F32,
			TypeKind::Percentage => Repr::Percentage,
			TypeKind::String | TypeKind::StringLit(_) => Repr::Str,
			TypeKind::BigInt | TypeKind::BigIntLit(_) => Repr::BigInt,
			TypeKind::None => Repr::None,
			TypeKind::Enum(nominal, _) | TypeKind::EnumMember(nominal, _) => Repr::Enum(nominal),
			// an unsigned integer, one bit per flag (fields.rs)
			TypeKind::Fields(_) => self.fields_repr(ty),
			TypeKind::ErrorTop => Repr::Union,
			TypeKind::NamedUnion(nominal, _) | TypeKind::Member(nominal, _)
				if matches!(
					types.nominal(nominal).kind,
					NominalKind::Union | NominalKind::Errors
				) =>
			{
				if self.inline_union_words(nominal).is_some() {
					Repr::InlineUnion(nominal)
				} else {
					Repr::Union
				}
			}
			TypeKind::Object(_) => Repr::Object(ty),
			TypeKind::Param(param) => match self.bindings.borrow().get(&param) {
				Some(repr) => *repr,
				None => {
					return Err(self.unsupported(node, "a generic type outside an instance"));
				}
			},
			TypeKind::Function(_) => Repr::Function(ty),
			TypeKind::Tuple(_) => Repr::Tuple(ty),
			// a `CArray(T, n)` is laid out as a tuple of `n` items: C's layout
			// of `T[n]` (`tuples.rs`)
			TypeKind::CArray(..) => Repr::Tuple(ty),
			TypeKind::Range => Repr::Range,
			TypeKind::Pointer(_) | TypeKind::CString => Repr::Pointer,
			TypeKind::Subscription => Repr::Watch,
			TypeKind::Task(..) => Repr::Task(ty),
			TypeKind::Rec(_) => {
				let Some(target) = types.rec_target(ty) else {
					return Err(self.unsupported(node, "this recursive type"));
				};
				match self.repr_of(target, node)? {
					// These layouts already stop at pointers. A recursive alias
					// of any such value needs no second owning box.
					repr @ (Repr::Union
					| Repr::InlineUnion(_)
					| Repr::Array(_)
					| Repr::Growing(_)
					| Repr::Map(_)
					| Repr::Set(_)
					| Repr::Pool(_)
					| Repr::Columnar(_)
					| Repr::Function(_)
					| Repr::Pointer
					| Repr::Sync(_)
					| Repr::Task(_)
					| Repr::Watch
					| Repr::Link(_)
					| Repr::Links(_)) => repr,
					// Collections already break an object's recursive layout.
					// Store finite aggregates directly in the containing slot.
					repr if self.recursive_layout_is_finite(target) => repr,
					_ => Repr::Rec(target),
				}
			}
			TypeKind::Bytes => Repr::Bytes,
			TypeKind::Collection(CollKind::InlineArray, ..) => {
				// Unlike a heap array, this aggregate's layout must remain
				// concrete after the instance's binding scope ends (thunks,
				// returned values and declarations in another unit).
				let ty = self.shared_type(self.concrete_type(ty));
				if self.inline_info(ty).is_none() {
					return Err(
						self.unsupported(node, "an inline array outside a concrete instance")
					);
				}
				Repr::Tuple(ty)
			}
			TypeKind::Collection(CollKind::Array, item, _) => Repr::Array(item),
			TypeKind::Collection(CollKind::GrowingArray, item, _) => Repr::Growing(item),
			// a columnar is stored like a pool for now, by rows (the column
			// layout of `collections/columnars.md` is not implemented); an
			// ordered columnar like an array
			TypeKind::Collection(CollKind::Pool | CollKind::GrowingPool, item, _) => {
				Repr::Pool(item)
			}
			// by columns, unless its elements have relation sides
			TypeKind::Collection(CollKind::Columnar | CollKind::GrowingColumnar, item, _) => {
				match self.columnar_element(self.item_repr(item, NodeId::new(node))?) {
					Some(_) => Repr::Columnar(item),
					None => Repr::Pool(item),
				}
			}
			TypeKind::Collection(CollKind::OrderedColumnar, item, _) => Repr::Array(item),
			// a relation side holding several elements (`relations.rs`)
			TypeKind::Collection(CollKind::RelationPool(_), item, _) => {
				match self.repr_of(item, node)? {
					Repr::Object(element) | Repr::Rec(element) => Repr::Links(element),
					_ => return Err(self.unsupported(node, "this relation side")),
				}
			}
			// a reference is the value it designates (`T in pool`)
			TypeKind::Ref(target, _) => return self.repr_of(target, node),
			TypeKind::Collection(CollKind::Map | CollKind::GrowingMap, _, _) => {
				Repr::Map(self.concrete_type(ty))
			}
			// a worker is its state (parallel.rs), or in asynchronous mode a
			// handle to its thread (tasks.rs)
			TypeKind::Sync(fa_analyzer::types::SyncKind::Worker, state)
				if !self.tasks.asynchronous =>
			{
				return self.repr_of(state, node);
			}
			TypeKind::Sync(kind, _) if kind != fa_analyzer::types::SyncKind::Ordering => {
				Repr::Sync(ty)
			}
			TypeKind::Collection(CollKind::Set | CollKind::GrowingSet, _, _) => {
				Repr::Set(self.concrete_type(ty))
			}
			TypeKind::Union(list) => {
				// a union of literals of one kind (`0 | 1`, `"a" | "b"`), with `none` or not
				let items = types.list_items(list);
				let mut common: Option<Repr> = None;
				let first = items.iter().find(|&&item| item != TypeId::NONE);
				let kind = first.map(|&item| types.runtime_kind(item));
				for &item in items.iter().filter(|&&item| item != TypeId::NONE) {
					let mut repr = self.repr_of(item, node)?;
					// Some pointer-backed aliases have no optional scalar layout.
					// Preserve their existing nullable box only in that position.
					if items.contains(&TypeId::NONE)
						&& Scalar::of(repr).is_none()
						&& matches!(types.kind(item), TypeKind::Rec(_))
						&& let Some(target) = types.rec_target(item)
					{
						repr = Repr::Rec(target);
					}
					common = Some(match (common, repr) {
						(None, repr) => repr,
						// members of two runtime kinds (`Integer | Int64`): a box
						_ if Some(types.runtime_kind(item)) != kind => Repr::Union,
						// Distinct widths keep their tags too: after narrowing a larger
						// union, each payload still has its original storage.
						(Some(a), b) if a == b => a,
						// members of different kinds: a box
						_ => Repr::Union,
					});
				}
				let Some(common) = common else {
					return Ok(Repr::None);
				};
				if !items.contains(&TypeId::NONE) {
					return Ok(common);
				}
				if matches!(common, Repr::Optional(_) | Repr::None) {
					return Ok(common);
				}
				match Scalar::of(common) {
					Some(scalar) => Repr::Optional(scalar),
					None => {
						return Err(self.unsupported(
							node,
							&format!("values of type `{}`", self.session.display_type(ty)),
						));
					}
				}
			}
			_ => {
				return Err(self.unsupported(
					node,
					&format!("values of type `{}`", self.session.display_type(ty)),
				));
			}
		})
	}

	/// Unfolding this object by value has a finite layout when every cycle
	/// crosses an existing pointer (a collection, named union, function, ...).
	/// Direct recursive objects and optionals keep their boxes. Check the
	/// complete inline graph, including mutual recursion and nested tuples,
	/// rather than assuming that seeing a collection anywhere is sufficient.
	pub(super) fn recursive_layout_is_finite(&self, ty: TypeId) -> bool {
		let mut active = FxHashSet::default();
		let mut done = FxHashSet::default();
		let mut stack = vec![(ty, false)];
		while let Some((at, exit)) = stack.pop() {
			if exit {
				active.remove(&at);
				done.insert(at);
				continue;
			}
			if done.contains(&at) {
				continue;
			}
			if !active.insert(at) {
				return false;
			}
			stack.push((at, true));
			match self.types().kind(at) {
				TypeKind::Object(_) => {
					stack.extend(self.types().fields_of(at).iter().map(|f| (f.ty, false)));
				}
				TypeKind::Collection(CollKind::InlineArray, item, _) => {
					if self
						.inline_info(at)
						.is_none_or(|(_, capacity)| capacity != 0)
					{
						stack.push((item, false));
					}
				}
				TypeKind::Tuple(list) | TypeKind::Union(list) => {
					stack.extend(self.types().list_items(list).iter().map(|t| (*t, false)));
				}
				TypeKind::Rec(_) => match self.types().rec_target(at) {
					Some(target) => stack.push((target, false)),
					None => return false,
				},
				TypeKind::Ref(target, _)
				| TypeKind::Sync(fa_analyzer::types::SyncKind::Worker, target) => {
					stack.push((target, false));
				}
				// Unresolved generic data has no proven finite inline layout.
				TypeKind::Param(_) | TypeKind::ImplicitParam(..) => return false,
				_ => {}
			}
		}
		true
	}

	/// The integer type of `bits` bits.
	pub(crate) fn int_type(&self, bits: u32) -> inkwell::types::IntType<'ctx> {
		match bits {
			1 => self.context.bool_type(),
			8 => self.context.i8_type(),
			16 => self.context.i16_type(),
			32 => self.context.i32_type(),
			64 => self.context.i64_type(),
			128 => self.context.i128_type(),
			_ => panic!("no integer representation has {bits} bits"),
		}
	}

	/// A collection's optional result can keep an item in its actual storage
	/// layout; wrapping an inline recursive item must not allocate a box.
	pub(super) fn collection_optional_repr(&self, expected: Repr, item: Repr) -> Repr {
		if let Repr::Optional(Scalar::Rec(target)) = expected
			&& self.repr_of(target, 0).is_ok_and(|repr| repr == item)
			&& let Some(scalar) = Scalar::of(item)
		{
			Repr::Optional(scalar)
		} else {
			expected
		}
	}

	/// A recursive edge used as a borrowed view of an inline stored object.
	/// Taking this view copies it; the entry itself keeps ownership.
	pub(super) fn collection_item_view(
		&self,
		slot: super::Slot<'ctx>,
		expected: Repr,
		node: usize,
	) -> Result<Val<'ctx>, Error> {
		if let Repr::Rec(target) = expected
			&& self.repr_of(target, node)? == slot.repr
		{
			return Ok(Val::new(expected, slot.pointer));
		}
		self.convert(self.load(slot)?, expected, node)
	}

	/// The struct of an object type: its fields in the order of its shape.
	pub(crate) fn object_type(&self, ty: TypeId) -> inkwell::types::StructType<'ctx> {
		let generic = !self.bindings.borrow().is_empty();
		if !generic && let Some(structure) = self.object_types.borrow().get(&ty) {
			return *structure;
		}
		let fields: Vec<BasicTypeEnum<'ctx>> = self
			.object_fields(ty)
			.into_iter()
			.map(|repr| self.llvm_type(repr))
			.collect();
		let structure = self.context.struct_type(&fields, false);
		if !generic {
			self.object_types.borrow_mut().insert(ty, structure);
		}
		structure
	}

	/// The IR type of a representation with values.
	pub(crate) fn llvm_type(&self, repr: Repr) -> BasicTypeEnum<'ctx> {
		if self.compressed_edge(repr) {
			return self.context.i32_type().into();
		}
		match repr {
			// None carries no payload; a collection slot still has a byte stride.
			Repr::Bool | Repr::None => self.context.bool_type().into(),
			Repr::Int(int) => self.int_type(int.bits).into(),
			Repr::BigInt => self.context.i64_type().into(),
			Repr::F64 | Repr::Percentage => self.context.f64_type().into(),
			Repr::F32 => self.context.f32_type().into(),
			Repr::Str => self.string_type.into(),
			Repr::Enum(_) => self.context.i32_type().into(),
			Repr::InlineUnion(nominal) => self.inline_union_type(nominal).into(),
			Repr::Union
			| Repr::Bytes
			| Repr::Array(_)
			| Repr::Rec(_)
			| Repr::Map(_)
			| Repr::Set(_)
			| Repr::Growing(_)
			| Repr::Pool(_)
			| Repr::Pointer
			| Repr::Sync(_)
			| Repr::Link(_)
			| Repr::Links(_)
			| Repr::Columnar(_)
			| Repr::Task(_)
			| Repr::Watch
			| Repr::Source => self
				.context
				.ptr_type(inkwell::AddressSpace::default())
				.into(),
			Repr::Object(ty) | Repr::Row(ty) => self.object_type(ty).into(),
			Repr::Function(_) => self.closure_type().into(),
			Repr::Tuple(ty) => self.tuple_type(ty).into(),
			Repr::Range => self.range_type().into(),
			Repr::Optional(scalar) if scalar.nullable() => self.pointer_type().into(),
			Repr::Optional(scalar) => self
				.context
				.struct_type(
					&[
						self.context.bool_type().into(),
						self.llvm_type(scalar.repr()),
					],
					false,
				)
				.into(),
			Repr::Void | Repr::Never => panic!("{repr:?} has no IR type"),
		}
	}

	/// Decode an optional using the given builder (also used in generated
	/// copy, drop and hash functions).
	pub(crate) fn split_optional(
		&self,
		builder: &inkwell::builder::Builder<'ctx>,
		value: Val<'ctx>,
	) -> Result<(IntValue<'ctx>, Val<'ctx>), Error> {
		let Repr::Optional(scalar) = value.repr else {
			unreachable!("an optional")
		};
		let raw = value.value.expect("an optional");
		if self.compressed_edge(value.repr) {
			let link = raw.into_int_value();
			return Ok((
				builder.build_int_compare(
					inkwell::IntPredicate::NE,
					link,
					link.get_type().const_zero(),
					"",
				)?,
				Val::new(scalar.repr(), raw),
			));
		}
		if scalar.nullable() {
			return Ok((
				builder.build_is_not_null(raw.into_pointer_value(), "")?,
				Val::new(scalar.repr(), raw),
			));
		}
		let pair = raw.into_struct_value();
		Ok((
			builder.build_extract_value(pair, 0, "")?.into_int_value(),
			Val::new(scalar.repr(), builder.build_extract_value(pair, 1, "")?),
		))
	}

	pub(crate) fn pack_optional(
		&self,
		builder: &inkwell::builder::Builder<'ctx>,
		scalar: Scalar,
		present: IntValue<'ctx>,
		inner: BasicValueEnum<'ctx>,
	) -> Result<BasicValueEnum<'ctx>, Error> {
		if self.compressed_edge(scalar.repr()) {
			return Ok(builder.build_select(
				present,
				inner,
				self.context.i32_type().const_zero().into(),
				"",
			)?);
		}
		if scalar.nullable() {
			return Ok(builder.build_select(
				present,
				inner,
				self.pointer_type().const_null().into(),
				"",
			)?);
		}
		let ty = self.llvm_type(Repr::Optional(scalar)).into_struct_type();
		let pair = builder.build_insert_value(ty.get_undef(), present, 0, "")?;
		Ok(builder
			.build_insert_value(pair, inner, 1, "")?
			.into_struct_value()
			.into())
	}

	/// Converts an integer to another representation: extends by its own
	/// signedness, or truncates. The caller has proven that the value fits.
	pub(crate) fn int_to(
		&self,
		value: IntValue<'ctx>,
		from: IntRepr,
		to: IntRepr,
	) -> Result<IntValue<'ctx>, Error> {
		let target = self.int_type(to.bits);
		Ok(if to.bits == from.bits {
			value
		} else if to.bits > from.bits {
			if from.signed {
				self.builder.build_int_s_extend(value, target, "")?
			} else {
				self.builder.build_int_z_extend(value, target, "")?
			}
		} else {
			self.builder.build_int_truncate(value, target, "")?
		})
	}

	/// Whether two representations have the same layout and field names, so
	/// that a value of one is a value of the other (two recursive types
	/// with the same unfolding, `Node` and `Link`). Recursive edges are
	/// compared by their layout: pointers.
	pub(crate) fn same_layout(&self, from: Repr, to: Repr) -> bool {
		if self.compressed_edge(from) != self.compressed_edge(to) {
			return false;
		}
		let (from, to) = match (from, to) {
			(Repr::InlineUnion(a), Repr::InlineUnion(b)) | (Repr::Enum(a), Repr::Enum(b)) => {
				let mut merger = self.types().merger(Some(self.session.module_id(self.file)));
				return merger.nominal(a) == merger.nominal(b);
			}
			(Repr::Tuple(a), Repr::Tuple(b)) if self.same_type(a, b) => return true,
			(Repr::Rec(a), Repr::Rec(b)) => match (self.repr_of(a, 0), self.repr_of(b, 0)) {
				(Ok(a), Ok(b)) => (a, b),
				_ => return false,
			},
			(Repr::Optional(a), Repr::Optional(b)) => {
				return a != b && self.same_layout(a.repr(), b.repr());
			}
			(Repr::Sync(a), Repr::Sync(b)) => return self.same_concrete_type(a, b),
			(Repr::Map(_), Repr::Map(_)) | (Repr::Set(_), Repr::Set(_)) => {
				return match (self.table_of(from), self.table_of(to)) {
					(Ok(a), Ok(b)) => {
						a.key == b.key
							&& a.value == b.value
							&& a.growing == b.growing
							&& a.dense == b.dense
							&& a.inline == b.inline
					}
					_ => false,
				};
			}
			// arrays of items with the same representation (an instance's
			// `Array(Item)` and the `Array(String)` it was made for)
			// pools too (a generic `Pool<Item>` parameter of another file)
			(Repr::Array(a), Repr::Array(b))
			| (Repr::Growing(a), Repr::Growing(b))
			| (Repr::Columnar(a), Repr::Columnar(b))
			| (Repr::Pool(a), Repr::Pool(b)) => {
				return match (self.repr_of(a, 0), self.repr_of(b, 0)) {
					(Ok(a), Ok(b)) => a == b || self.same_layout(a, b),
					_ => false,
				};
			}
			pair => pair,
		};
		let (Repr::Object(a), Repr::Object(b)) = (from, to) else {
			return false;
		};
		if a == b || (self.same_concrete_type(a, b) && self.object_type(a) == self.object_type(b)) {
			return true;
		}
		let types = self.types();
		// A box pointer alone says nothing about the active member's layout.
		let fields = types.fields_of(a);
		let other = types.fields_of(b);
		self.object_type(a) == self.object_type(b)
			&& fields.len() == other.len()
			&& fields.iter().zip(other).all(|(from, to)| {
				self.same_field_name(from.name, to.name)
					&& self.union_projections(from.ty, to.ty).is_empty()
					&& (!matches!(types.kind(from.ty), TypeKind::Object(_))
						|| self.same_type(from.ty, to.ty))
			})
	}

	/// An optional converted to an optional of another representation (`Node?`
	/// stored as the recursive edge `Node?`): the value, when present. A
	/// temporary gives its value to the conversion when the conversion takes
	/// it (boxes it).
	pub(super) fn convert_optional(
		&self,
		value: Val<'ctx>,
		from: Scalar,
		scalar: Scalar,
		node: usize,
		member: Option<(TypeId, bool)>,
		owned: bool,
	) -> Result<Val<'ctx>, Error> {
		let to = Repr::Optional(scalar);
		let (present, inner) = self.split_optional(&self.builder, value)?;
		let inner = inner.value.expect("an inner value");
		let ty = self.llvm_type(to);
		let start = self.builder.get_insert_block().expect("a block");
		let function = start.get_parent().expect("a function");
		let some = self.context.append_basic_block(function, "convert_some");
		let join = self.context.append_basic_block(function, "converted");
		self.builder.build_conditional_branch(present, some, join)?;
		self.builder.position_at_end(some);
		let moved = self.is_temporary(value);
		let inner = Val::new(from.repr(), inner);
		if moved {
			self.fresh(inner);
		}
		let boxed = if let Some((member, lent)) = member {
			self.box_widened(inner, scalar.repr(), Some(member), lent, NodeId::new(node))?
		} else {
			inner
		};
		let converted = self.convert_with_ownership(boxed, scalar.repr(), node, owned)?;
		// whether the conversion took the value (and the optional gives it up)
		let inner_moved = moved && !self.is_temporary(inner);
		if moved && !inner_moved {
			self.take(inner, None)?;
		}
		let owned = self.is_temporary(converted);
		if owned {
			self.take(converted, None)?;
		}
		let wrapped = self.pack_optional(
			&self.builder,
			scalar,
			self.context.bool_type().const_int(1, false),
			converted.value.expect("a value"),
		)?;
		let some_end = self.builder.get_insert_block().expect("a block");
		self.builder.build_unconditional_branch(join)?;
		self.builder.position_at_end(join);
		let phi = self.builder.build_phi(ty, "")?;
		phi.add_incoming(&[(&super::zero_of(ty), start), (&wrapped, some_end)]);
		let result = Val::new(to, phi.as_basic_value());
		if inner_moved {
			self.take(value, None)?;
		}
		if owned {
			self.fresh(result);
		}
		Ok(result)
	}

	/// Converts a value to the representation of a sink whose type accepts it
	/// (the analyzer checked it, and range-checked what needed it).
	/// The representation of the value of a task type (`Void` for `Never`).
	fn task_result_repr(&self, task: TypeId, node: usize) -> Result<Repr, Error> {
		match self.types().kind(task) {
			TypeKind::Task(value, _) => {
				let repr = self.repr_of(value, node)?;
				Ok(if repr == Repr::Never {
					Repr::Void
				} else {
					repr
				})
			}
			_ => Err(self.unsupported(node, "this task type")),
		}
	}

	/// Convert a recursive edge once per pair of shapes. Follow the last
	/// matching optional link in a loop, as the copy and drop helpers do.
	fn convert_edge(
		&self,
		value: Val<'ctx>,
		source: TypeId,
		target: TypeId,
		node: usize,
	) -> Result<Val<'ctx>, Error> {
		let to = Repr::Rec(target);
		let moved = !self.arena_object(source) && self.unregister(value);
		if self.types().is_unique(source)
			&& (!moved || !stored_projection(self.tree, self.analysis, NodeId::new(node)))
		{
			return Err(self.unsupported(
				node,
				"borrowing a recursive resource through a narrower record (store the converted record first)",
			));
		}
		let source_key = self.shape_key(value.repr);
		let key = format!("convert:{moved}:{source_key}:{}", self.shape_key(to));
		let cached = self.copy_functions.borrow().get(&key).copied();
		let function = if let Some(function) = cached {
			function
		} else {
			let builder = &self.builder;
			let caller = builder.get_insert_block().expect("a block");
			let pointer = self.pointer_type();
			let signature = self.llvm_type(to).fn_type(&[pointer.into()], false);
			let (function, entry) = self.helper_function("fa.convert", signature);
			self.copy_functions.borrow_mut().insert(key, function);
			let start = entry.get_insert_block().expect("entry");
			builder.position_at_end(start);
			let from = Repr::Object(source);
			let into = Repr::Object(target);
			let tail = self.last_edge(into).and_then(|index| {
				let field = self.types().fields_of(target)[index];
				let position = self.field_index(source, field.name)?;
				let other = self.types().fields_of(source)[position as usize];
				(self.repr_of(field.ty, node).ok()? == Repr::Optional(Scalar::Rec(target))
					&& self.repr_of(other.ty, node).ok()? == Repr::Optional(Scalar::Rec(source)))
				.then_some((position, index as u32))
			});
			if self.arena_object(target) {
				builder.build_call(self.runtime.function("fa_arena_enter")?, &[], "")?;
			}
			let root = builder.build_alloca(self.llvm_type(to), "root")?;
			let body = self.context.append_basic_block(function, "edge");
			builder.build_unconditional_branch(body)?;
			builder.position_at_end(body);
			let current = builder.build_phi(pointer, "source")?;
			let destination = builder.build_phi(pointer, "destination")?;
			current.add_incoming(&[(&function.get_first_param().expect("an edge"), start)]);
			destination.add_incoming(&[(&root, start)]);
			let address = current.as_basic_value().into_pointer_value();
			let mut raw = builder.build_load(self.llvm_type(from), address, "")?;
			let mut next = None;
			if let Some((position, index)) = tail {
				let object = raw.into_struct_value();
				let edge = builder.build_extract_value(object, position, "")?;
				next = Some((self.edge_address(builder, value.repr, edge)?, index));
				let none = super::zero_of(edge.get_type());
				let cleared = builder.build_insert_value(object, none, position, "")?;
				raw = cleared.into_struct_value().into();
			}
			let mark = self.mark();
			let item = Val::new(from, raw);
			if moved {
				self.free_block(address, from)?;
				self.fresh(item);
			}
			let converted = self.convert(item, into, node)?;
			let converted = self.take(converted, None)?;
			let result = self.alloc_rec(into)?;
			builder.build_store(result, converted.value.expect("an object"))?;
			let slot = destination.as_basic_value().into_pointer_value();
			builder.build_store(slot, self.address_edge(builder, to, result)?)?;
			self.end_scope(mark, None)?;
			if let Some((edge, index)) = next {
				let field = builder.build_struct_gep(self.llvm_type(into), result, index, "")?;
				let last = builder.get_insert_block().expect("a block");
				current.add_incoming(&[(&edge, last)]);
				destination.add_incoming(&[(&field, last)]);
				let end = self.context.append_basic_block(function, "end");
				let present = builder.build_is_not_null(edge, "")?;
				builder.build_conditional_branch(present, body, end)?;
				builder.position_at_end(end);
			}
			let result = builder.build_load(self.llvm_type(to), root, "")?;
			if self.arena_object(target) {
				let pointer = self.edge_address(builder, to, result)?;
				let leave = self.runtime.function("fa_arena_leave")?;
				builder.build_call(leave, &[pointer.into()], "")?;
			}
			builder.build_return(Some(&result))?;
			builder.position_at_end(caller);
			function
		};
		let address =
			self.edge_address(&self.builder, value.repr, value.value.expect("an edge"))?;
		let result = self.call_value(function, &[address.into()])?;
		Ok(self.fresh(Val::new(to, result)))
	}

	pub(crate) fn convert(
		&self,
		value: Val<'ctx>,
		to: Repr,
		node: usize,
	) -> Result<Val<'ctx>, Error> {
		self.convert_with_ownership(value, to, node, false)
	}

	/// An owned result can require a structural conversion without a
	/// written coercion, for example when a callback adapter returns it.
	pub(super) fn convert_with_ownership(
		&self,
		value: Val<'ctx>,
		to: Repr,
		node: usize,
		owned: bool,
	) -> Result<Val<'ctx>, Error> {
		if value.repr == to || !to.has_value() || value.repr == Repr::Never {
			return Ok(Val {
				destination: value.destination.filter(|_| to.has_value()),
				repr: if to.has_value() { value.repr } else { to },
				value: if to.has_value() { value.value } else { None },
			});
		}
		// Promotion to the shared type store preserves identity and storage.
		// Rebuilding that same object would create an extra owning value.
		if let (Repr::Object(from), Repr::Object(target)) = (value.repr, to)
			&& self.same_type(from, target)
		{
			return Ok(Val { repr: to, ..value });
		}
		if to == Repr::Union && value.repr != Repr::Union {
			if let Repr::Rec(target) = value.repr
				&& self.compressed_union_link(value.repr).is_some()
			{
				let decoded = self.unfold_rec(value, target, node)?;
				self.transfer(value, decoded);
				return Ok(decoded);
			}
			return self.box_value(value, None, false, NodeId::new(node));
		}
		// a relation side starts empty
		if let (Repr::None, Repr::Link(_) | Repr::Links(_)) = (value.repr, to) {
			return Ok(Val::new(to, self.pointer_type().const_null()));
		}
		if self.same_layout(value.repr, to) {
			// `Node` and `Link`, with the same unfolding: the same bits
			return Ok(Val::new(to, value.value.expect("a value")));
		}
		if let (Repr::Rec(source), Repr::Rec(target)) = (value.repr, to)
			&& matches!(self.repr_of(source, node)?, Repr::Object(_))
			&& matches!(self.repr_of(target, node)?, Repr::Object(_))
		{
			return self.convert_edge(value, source, target, node);
		}
		if let Repr::Rec(target) = value.repr
			&& !matches!(to, Repr::Optional(_))
		{
			// the value the edge holds: a view of it, or the value of a
			// temporary edge, its block freed without it
			let unfolded = self.unfold_rec(value, target, node)?;
			if self.is_temporary(value)
				&& self.compressed_union_link(value.repr).is_none()
				&& !self.arena_repr(value.repr)
			{
				self.free_block(
					value.value.expect("an edge").into_pointer_value(),
					unfolded.repr,
				)?;
				self.transfer(value, unfolded);
			}
			return self.convert(unfolded, to, node);
		}
		if let Repr::Rec(target) = to {
			let target_repr = self.repr_of(target, node)?;
			let value = self.convert(value, target_repr, node)?;
			return self.box_rec(value, to);
		}
		if let (Repr::Optional(from), Repr::Optional(scalar)) = (value.repr, to)
			&& from != scalar
		{
			// A store from T? into an optional union has no single recorded
			// member. Only its present branch needs a box, tagged as T.
			let member = (scalar == Scalar::Union)
				.then(|| {
					let ty = self.concrete_type(self.type_of(self.value_node(node)));
					let present = self.without_none(ty);
					(present != ty).then_some((present, false))
				})
				.flatten();
			return self.convert_optional(value, from, scalar, node, member, owned);
		}
		if let Repr::Optional(scalar) = to {
			// `none`, or a value injected into an optional
			let ty = self.llvm_type(to);
			if value.repr == Repr::None {
				return Ok(Val::new(to, super::zero_of(ty)));
			}
			let inner = self.convert_with_ownership(value, scalar.repr(), node, owned)?;
			let present = self.context.bool_type().const_int(1, false);
			let pair = self.pack_optional(
				&self.builder,
				scalar,
				present,
				inner.value.expect("a value"),
			)?;
			let wrapped = Val::new(to, pair);
			// the optional of a temporary is the temporary
			self.transfer(inner, wrapped);
			return Ok(wrapped);
		}
		let Some(raw) = value.value else {
			return Err(self.unsupported(node, "a value of type `Void`"));
		};
		Ok(match (value.repr, to) {
			(Repr::Enum(nominal), Repr::Int(int)) => self.enum_integer(value, nominal, int)?,
			(Repr::Int(from), Repr::Int(int)) => {
				Val::new(to, self.int_to(raw.into_int_value(), from, int)?)
			}
			(Repr::Int(from), Repr::F64 | Repr::F32) => {
				let target = if to == Repr::F64 {
					self.context.f64_type()
				} else {
					self.context.f32_type()
				};
				let raw = raw.into_int_value();
				Val::new(
					to,
					if from.signed {
						self.builder.build_signed_int_to_float(raw, target, "")?
					} else {
						self.builder.build_unsigned_int_to_float(raw, target, "")?
					},
				)
			}
			(Repr::Int(from), Repr::BigInt) => self.big_from_int(raw.into_int_value(), from)?,
			(Repr::BigInt, Repr::F64 | Repr::F32) => {
				let wide = self.big_to_float(value)?;
				if to == Repr::F64 {
					Val::new(to, wide)
				} else {
					Val::new(
						to,
						self.builder
							.build_float_trunc(wide, self.context.f32_type(), "")?,
					)
				}
			}
			(Repr::F32, Repr::F64) => Val::new(
				to,
				self.builder.build_float_ext(
					raw.into_float_value(),
					self.context.f64_type(),
					"",
				)?,
			),
			(Repr::F64, Repr::F32) => Val::new(
				to,
				self.builder.build_float_trunc(
					raw.into_float_value(),
					self.context.f32_type(),
					"",
				)?,
			),
			// items of the same representation (an instance's `Array(Item)`)
			(Repr::Array(a), Repr::Array(b))
				if self.item_repr(a, NodeId::new(node))?
					== self.item_repr(b, NodeId::new(node))?
					|| self.repr_of(a, node)? == Repr::Never =>
			{
				Val::new(to, raw)
			}
			(Repr::Growing(a), Repr::Growing(b))
				if self.item_repr(a, NodeId::new(node))?
					== self.item_repr(b, NodeId::new(node))?
					|| self.repr_of(a, node)? == Repr::Never =>
			{
				Val::new(to, raw)
			}
			(Repr::Array(a), Repr::Growing(b)) | (Repr::Growing(a), Repr::Array(b))
				if self.item_repr(a, NodeId::new(node))?
					== self.item_repr(b, NodeId::new(node))?
					|| self.repr_of(a, node)? == Repr::Never =>
			{
				self.convert_growing(value, to)?
			}
			// a function that throws fewer errors (closures.rs)
			(Repr::Function(from), Repr::Function(to_type)) => {
				self.adapt_function_value(value, from, to_type, node)?
			}
			// a task that throws fewer errors: the same frame, its promise
			// has room for an error either way (tasks.rs, `promise_type`)
			(Repr::Task(from), Repr::Task(to_type))
				if self.task_result_repr(from, node)?
					== self.task_result_repr(to_type, node)? =>
			{
				Val::new(to, raw)
			}
			(Repr::Tuple(from_type), Repr::Tuple(to_type))
				if self.inline_info(from_type).is_some()
					&& self.inline_info(to_type).is_some()
					&& self.llvm_type(value.repr) == self.llvm_type(to) =>
			{
				Val::new(to, raw)
			}
			(Repr::Tuple(from_type), Repr::Tuple(to_type)) => {
				let from = self.tuple_items(from_type);
				let fields = self.tuple_items(to_type);
				if from.len() != fields.len() {
					return Err(self.unsupported(node, "converting this tuple"));
				}
				let mut converted = self.tuple_type(to_type).get_undef();
				for (index, (from, to)) in from.into_iter().zip(fields).enumerate() {
					let item = self.builder.build_extract_value(
						raw.into_struct_value(),
						index as u32,
						"",
					)?;
					let from = self.repr_of(from, node)?;
					let to = self.repr_of(to, node)?;
					let item = self.convert(Val::new(from, item), to, node)?;
					// `none` has no value, but occupies a Boolean placeholder.
					let item = item
						.value
						.unwrap_or_else(|| self.context.bool_type().const_zero().into());
					converted = self
						.builder
						.build_insert_value(converted, item, index as u32, "")?
						.into_struct_value();
				}
				Val::new(to, converted)
			}

			// tables of the same keys and values (`GrowingMap`, literal types)
			(Repr::Map(_), Repr::Map(_)) | (Repr::Set(_), Repr::Set(_)) => {
				let (a, b) = (self.table_of(value.repr)?, self.table_of(to)?);
				let same = |from, to| from == to || self.same_layout(from, to);
				let same_value = match (a.value, b.value) {
					(Some(from), Some(to)) => same(from, to),
					(None, None) => true,
					_ => false,
				};
				if !same(a.key, b.key)
					|| !same_value
					|| a.growing != b.growing
					|| a.dense != b.dense
					|| a.inline != b.inline
				{
					return Err(self.unsupported(node, "converting this collection"));
				}
				Val::new(to, raw)
			}
			// structural typing: the fields of the target, by name
			(Repr::Object(from_type), Repr::Object(to_type)) => {
				let original = value;
				let at = NodeId::new(node);
				let moved = (owned || stored_projection(self.tree, self.analysis, at))
					&& self.is_temporary(original)
					&& !self.flags(at).contains(NodeFlags::RESOURCE_PROJECTION)
					&& self.types().is_unique(from_type)
					&& !self.types().is_resource(from_type);
				let source = raw.into_struct_value();
				// the hidden source, carried as the fields are
				let mut value = self.new_object(to_type);
				if let (Some(from), Some(to)) =
					(self.source_field(from_type), self.source_field(to_type))
				{
					let source = self.builder.build_extract_value(source, from, "")?;
					value = self
						.builder
						.build_insert_value(value, source, to, "")?
						.into_struct_value();
				}
				let from_fields = self.types().fields_of(from_type).to_vec();
				let to_fields = self.types().fields_of(to_type).to_vec();
				for (index, field) in to_fields.iter().enumerate() {
					let Some(position) = from_fields.iter().position(|from| {
						self.types().syms.resolve(from.name)
							== self.types().syms.resolve(field.name)
					}) else {
						return Err(self.unsupported(node, "converting this object"));
					};
					let from = from_fields[position].ty;
					let from_repr = self.repr_of(from, node)?;
					let to_repr = self.repr_of(field.ty, node)?;
					let extracted =
						self.builder
							.build_extract_value(source, position as u32, "")?;
					let mut item = Val::new(from_repr, extracted);
					if moved {
						self.fresh(item);
					}
					if to_repr.boxed_union() {
						item = self.project_union(item, from, field.ty, !moved, at)?;
						if !moved && item.value != Some(extracted) && self.task_borrows_view(at) {
							return Err(self.unsupported(
								node,
								"a task borrowing a projected union field (store the converted record first)",
							));
						}
					}
					let converted = if moved {
						self.owned_as(item, to_repr, Some(at))?
					} else {
						self.convert(item, to_repr, node)?
					};
					if let Some(converted) = converted.value {
						value = self
							.builder
							.build_insert_value(value, converted, index as u32, "")?
							.into_struct_value();
					}
				}
				let projected = Val::new(to, value);
				if moved {
					self.drop_omitted_fields(original, from_type, to_type)?;
					self.fresh(projected);
				}
				projected
			}
			(Repr::Union, Repr::Int(_)) => self.union_integer(value, to, node)?,
			(Repr::Union | Repr::InlineUnion(_), to) if to.has_value() => self.unbox(value, to)?,
			(from, to) => {
				return Err(
					self.unsupported(node, &format!("converting a value from {from:?} to {to:?}"))
				);
			}
		})
	}

	/// A fallback like `small ?? 0` can join integers of different widths.
	/// Read the stored member before extending it to the destination.
	fn union_integer(&self, value: Val<'ctx>, to: Repr, node: usize) -> Result<Val<'ctx>, Error> {
		let ty = self.concrete_type(self.type_of(self.value_node(node)));
		let members = self.types().union_members(&ty);
		let Some((&last, rest)) = members.split_last() else {
			return self.unbox(value, to);
		};
		if rest.is_empty()
			|| members
				.iter()
				.any(|&item| self.types().as_int(item).is_none())
		{
			return self.unbox(value, to);
		}
		let read = |member| {
			let repr = self.repr_of(member, node)?;
			self.convert(self.unbox(value, repr)?, to, node)
		};
		let result = self.alloca(to, "integer")?;
		let end = self.append_block("integer_join");
		let id = self.box_id(value)?;
		for &member in rest {
			let next = self.projection_branch(id, member)?;
			self.store(result, read(member)?, NodeId::new(node))?;
			self.builder.build_unconditional_branch(end)?;
			self.builder.position_at_end(next);
		}
		self.store(result, read(last)?, NodeId::new(node))?;
		self.builder.build_unconditional_branch(end)?;
		self.builder.position_at_end(end);
		self.load(result)
	}
}
