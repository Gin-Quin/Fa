//! Arrays (types brief §5.1): list literals (of every collection kind: the
//! map and set parts are in `collections.rs`), the members of arrays, the
//! item type of an iteration. Indexing is in `objects.rs`.

use crate::builtins::array::effect_set;
use crate::check::Walker;
use crate::diagnostics::codes::types::CL026;
use crate::diagnostics::codes::values::{E_DECL_9, E_IF_2};
use crate::ids::ParamId;
use crate::ids::{NodeId, TypeId};
use crate::syntax::{NodeList, View};
use crate::types::{CollKind, RuntimeKind, TypeKind};
use crate::types::{FnSig, ParamInfo, ParamSig};

impl Walker<'_> {
	/// A method type with the effects of the collection operation `name`
	/// (types brief §5.0.9) in its signature.
	pub(super) fn with_effects(&mut self, ty: TypeId, kind: CollKind, name: &str) -> TypeId {
		let TypeKind::Function(sig) = self.s.types.kind(ty) else {
			return ty;
		};
		let effects = effect_set(&mut self.s.types, kind, name);
		let sig = self.s.types.sig(sig);
		self.s.types.function(FnSig { effects, ..sig })
	}

	/// The type of the member `name` of an `Array(item)` (types brief §5.1,
	/// §5.0.6): `length`, the methods, with the generic ones (`map`,
	/// `reduce`, `sortInPlace`) using parameters inferred at the call.
	pub(super) fn array_method_type(&mut self, name: &str, item: TypeId) -> Option<TypeId> {
		let natural = {
			let storage = crate::types::IntStorage::Default;
			self.s
				.types
				.int_range(ethnum::I256::ZERO, storage.range().hi, storage)
		};
		let array = self.s.types.array(item);
		let optional_item = self.s.types.optional(item);
		let predicate = self.callback(&[item, TypeId::INTEGER], TypeId::BOOLEAN);
		let ty = match name {
			"length" | "capacity" => return Some(natural),
			"reserve" => self.method(&[natural], TypeId::VOID),
			"get" => self.method(&[TypeId::INTEGER], optional_item),
			"push" => self.method(&[item], TypeId::VOID),
			"insert" => self.method(&[TypeId::INTEGER, item], TypeId::VOID),
			"delete" => self.method(&[TypeId::INTEGER], TypeId::VOID),
			"take" => self.method(&[TypeId::INTEGER], item),
			"pop" => self.method(&[], optional_item),
			"clear" | "reverseInPlace" => self.method(&[], TypeId::VOID),
			"reverse" => self.method(&[], array),
			"isEmpty" => self.method(&[], TypeId::BOOLEAN),
			"includes" => self.method(&[item], TypeId::BOOLEAN),
			"indexOf" => {
				let index = self.s.types.optional(natural);
				self.method(&[item], index)
			}
			"find" => self.method_with_callbacks(&[predicate], optional_item),
			"filter" => self.method_with_callbacks(&[predicate], array),
			"every" | "some" => self.method_with_callbacks(&[predicate], TypeId::BOOLEAN),
			"deleteWhere" => {
				let predicate = self.callback(&[item], TypeId::BOOLEAN);
				self.method_with_callbacks(&[predicate], TypeId::VOID)
			}
			"map" => {
				let result = self.builtin_param("Array.map", "Result", TypeId::UNKNOWN);
				let transform = self.callback(&[item, TypeId::INTEGER], result);
				let mapped = self.s.types.array(result);
				self.method_with_callbacks(&[transform], mapped)
			}
			"reduce" => self.reduce_method("Array.reduce", &[item, TypeId::INTEGER], 1),
			"sort" | "sortInPlace" => {
				let numbers = self.s.types.union(&[TypeId::INTEGER, TypeId::FLOAT]);
				let order = self.builtin_param("Array.sort", "Order", numbers);
				let compare = self.callback(&[item, item], order);
				let ret = if name == "sort" { array } else { TypeId::VOID };
				self.method_with_callbacks(&[compare], ret)
			}
			"values" => self.values_method(item),
			"join" => {
				// strings only: the items are written between separators
				if !self.s.types.satisfies(item, TypeId::STRING) {
					return None;
				}
				self.method(&[TypeId::STRING], TypeId::STRING)
			}
			"sum" => {
				// numbers only (`CL024`): the base numeric type of the items
				match self.s.types.kind(item) {
					TypeKind::Int(_) | TypeKind::Float(_) => {
						let base = self.s.types.widen(item);
						let base = match self.s.types.kind(base) {
							TypeKind::Int(id) => TypeId::of_storage(self.s.types.int(id).storage),
							_ => base,
						};
						self.method(&[], base)
					}
					_ => return None,
				}
			}
			_ => return None,
		};
		Some(self.with_effects(ty, CollKind::Array, name))
	}

	/// A method type `(params) => ret`.
	pub(super) fn method(&mut self, params: &[TypeId], ret: TypeId) -> TypeId {
		let sig = self.s.types.simple_sig(params, ret, TypeId::NEVER);
		self.s.types.function(sig)
	}

	/// A method type `(params) => ret` taking callbacks
	/// ([`Self::callback_with`]).
	pub(super) fn method_with_callbacks(&mut self, params: &[ParamSig], ret: TypeId) -> TypeId {
		self.function_of(params, ret, 0)
	}

	/// The function type `(params) => ret` whose `ignorable` trailing
	/// parameters may be left out.
	fn function_of(&mut self, params: &[ParamSig], ret: TypeId, ignorable: u8) -> TypeId {
		let base = self.s.types.simple_sig(&[], ret, TypeId::NEVER);
		let params = self.s.types.param_list(params);
		self.s.types.function(FnSig {
			params,
			ignorable,
			..base
		})
	}

	/// A callback parameter of a positional collection's method: what a
	/// lambda argument is checked against. A function given for it may leave
	/// out the trailing `index` (D36).
	pub(super) fn callback(&mut self, params: &[TypeId], ret: TypeId) -> ParamSig {
		let ignorable = u8::from(params.last() == Some(&TypeId::INTEGER) && params.len() > 1);
		self.callback_with(params, ret, ignorable)
	}

	/// A callback parameter of a built-in method, whose `ignorable` trailing
	/// parameters may be left out. The built-in only calls the function given
	/// for it: it runs it before it returns, or returns an `Iterator` that
	/// does, which `CL030` binds to the frame. Its argument is not kept
	/// (`ParamSig::callback`). It lends the callback its arguments, items of
	/// the receiver (`ParamSig::borrowed`).
	pub(super) fn callback_with(
		&mut self,
		params: &[TypeId],
		ret: TypeId,
		ignorable: u8,
	) -> ParamSig {
		self.callback_of(None, params, ret, ignorable)
	}

	/// `reduce(combine, initial)` of a collection or an iterator of `items`:
	/// the built-in gives its callback the accumulator, which the callback
	/// returns, and lends it the items ([`Self::callback_with`]).
	pub(super) fn reduce_method(
		&mut self,
		owner: &'static str,
		items: &[TypeId],
		ignorable: u8,
	) -> TypeId {
		let accumulator = self.builtin_param(owner, "Accumulator", TypeId::UNKNOWN);
		let combine = self.callback_of(Some(accumulator), items, accumulator, ignorable);
		self.method_with_callbacks(&[combine, accumulator.into()], accumulator)
	}

	/// A callback given `given` (owned) then lent `lent`.
	fn callback_of(
		&mut self,
		given: Option<TypeId>,
		lent: &[TypeId],
		ret: TypeId,
		ignorable: u8,
	) -> ParamSig {
		let lent = lent.iter().map(|&ty| ParamSig {
			borrowed: true,
			..ParamSig::from(ty)
		});
		let params: Vec<ParamSig> = given.map(ParamSig::from).into_iter().chain(lent).collect();
		ParamSig {
			callback: true,
			..ParamSig::from(self.function_of(&params, ret, ignorable))
		}
	}

	/// The type parameter of a generic built-in method (`Result` of `map`),
	/// created once per file.
	pub(super) fn builtin_param(
		&mut self,
		owner: &'static str,
		name: &'static str,
		constraint: TypeId,
	) -> TypeId {
		// `sort()` without a comparator: the natural order, an `Integer`
		let default = if owner == "Array.sort" {
			TypeId::INTEGER
		} else if name == "Errors" {
			// a callback that throws nothing
			TypeId::NEVER
		} else {
			TypeId::UNSET
		};
		if let Some(&ty) = self.builtin_params.get(owner) {
			return ty;
		}
		let module = self.s.types.module("prelude");
		let key = self.s.types.decl_key(module, &[owner], 0);
		let name = self.s.types.syms.intern(name);
		let param: ParamId = self.s.types.add_param(ParamInfo {
			owner: key,
			index: 0,
			name,
			constraint,
			default,
			value: false,
		});
		let ty = self.s.types.intern(TypeKind::Param(param));
		self.builtin_params.insert(owner, ty);
		ty
	}

	/// `[a, b, c]`: the collection the context expects (types brief §5.0.2: an
	/// `Array`, a `Set`, a `Map` of `(key, value)` pairs), or an `Array` of
	/// the join of the widened item types (D52). `[]` without context is an
	/// `Array(Never)`, which a declaration can't hold (`E-DECL-11`).
	pub(super) fn check_array_literal(
		&mut self,
		n: NodeId,
		items: NodeList<'_>,
		expected: Option<TypeId>,
	) -> TypeId {
		if let Some(expected) = expected
			&& let Some((item, _)) = self.s.types.inline_array_types(expected)
			&& let Some(capacity) = self.s.types.inline_capacity_range(expected)
		{
			return self.check_inline_literal(
				n,
				items,
				expected,
				item,
				u32::try_from(capacity.lo).unwrap_or(0),
			);
		}
		// `[1.0, 2.0, 3.0]` as a `CArray(Float32, 3)` (foreign.rs)
		if let Some(expected) = expected
			&& let TypeKind::CArray(item, count) = self.s.types.kind(expected)
		{
			return self.check_c_array_literal(n, items, expected, item, count);
		}
		let target = expected.and_then(|expected| self.expected_collection(n, expected));
		if let Some((kind @ (CollKind::Map | CollKind::GrowingMap), value, key)) = target {
			return self.check_map_literal(n, items, kind, key, value);
		}
		let expected_item = target.map(|(_, item, _)| item);
		let mut types = Vec::with_capacity(items.len());
		for item in items.iter() {
			// `[...items, "x"]`: the items of a collection
			if let View::Spread(value) = self.view(item) {
				let collection = self.check(value, None);
				let item_ty = match self.iteration_item(collection) {
					Some(item_ty) => item_ty,
					None => {
						self.memo(item, |w| {
							let message = format!(
								"a `{}` can't be spread: spread a collection",
								w.display(collection)
							);
							let diagnostic = w.diagnostic(
								&crate::diagnostics::codes::values::E_TYPE_1,
								value,
								message,
							);
							w.report(diagnostic);
							TypeId::UNKNOWN
						});
						TypeId::UNKNOWN
					}
				};
				self.set_type(item, item_ty);
				if let Some(expected_item) = expected_item {
					self.sink(value, item_ty, expected_item);
				}
				types.push((item, item_ty));
				continue;
			}
			let ty = self.check(item, expected_item);
			self.store_closures(item, n);
			if let Some(expected_item) = expected_item {
				self.sink(item, ty, expected_item);
			}
			types.push((item, ty));
		}
		self.memo(n, |w| {
			if let Some((kind, item, key)) = target {
				return w.s.types.collection(kind, item, key);
			}
			if types.is_empty() {
				return w.s.types.array(TypeId::NEVER);
			}
			if types
				.iter()
				.any(|&(_, ty)| w.s.types.is_recovering(ty) || ty.is_unset())
			{
				return TypeId::UNKNOWN;
			}
			if let Some(&(item, _)) = types.iter().find(|&&(_, ty)| ty == TypeId::VOID) {
				let diagnostic = w.diagnostic(
					&E_DECL_9,
					item,
					"this expression has no value (`Void`): an array can't hold it",
				);
				w.report(diagnostic);
				return TypeId::UNKNOWN;
			}
			let integer = types
				.iter()
				.any(|&(_, ty)| w.s.types.is_literal(ty) && w.s.types.as_int(ty).is_some());
			let float = types
				.iter()
				.any(|&(_, ty)| matches!(w.s.types.kind(ty), TypeKind::FloatLit(..)));
			if integer && float {
				let diagnostic = w.diagnostic(
					&E_IF_2,
					n,
					"integers and floats are mixed: write the integers as floats (`1.0`), or annotate the array",
				);
				w.report(diagnostic);
				return TypeId::UNKNOWN;
			}
			let widened: Vec<TypeId> = types.iter().map(|&(_, ty)| w.join_member(ty)).collect();
			let item = w.s.types.union(&widened);
			w.check_distinguishable(n, item);
			w.s.types.array(item)
		})
	}

	/// A type as a member of a join: widened, and a member of a named union
	/// or an enumeration widens to the whole type (D53).
	pub(super) fn join_member(&mut self, ty: TypeId) -> TypeId {
		match self.s.types.kind(ty) {
			TypeKind::Member(nominal, _) | TypeKind::EnumMember(nominal, _) => {
				self.s.types.nominal_type(nominal)
			}
			_ => self.s.types.widen(ty),
		}
	}

	/// The collection an expected type gives to a list literal `n`: its kind,
	/// item (value) type and key type. A union gives its array member, else
	/// its only collection; several collections without an array are `CL026`.
	fn expected_collection(
		&mut self,
		n: NodeId,
		expected: TypeId,
	) -> Option<(CollKind, TypeId, TypeId)> {
		let literal_kind = |kind: CollKind| {
			matches!(
				kind,
				CollKind::Array
					| CollKind::InlineArray
					| CollKind::GrowingArray
					| CollKind::Set
					| CollKind::GrowingSet
					| CollKind::Map
					| CollKind::GrowingMap
					| CollKind::Pool
					| CollKind::GrowingPool
					| CollKind::Columnar
					| CollKind::GrowingColumnar
					| CollKind::OrderedColumnar
					| CollKind::RelationPool(_)
			)
		};
		match self.s.types.kind(expected) {
			TypeKind::Collection(kind, item, key) if literal_kind(kind) => Some((kind, item, key)),
			TypeKind::Union(list) => {
				let members: Vec<_> = (self.s.types.list_items(list).iter())
					.filter_map(|&member| match self.s.types.kind(member) {
						TypeKind::Collection(kind, item, key) if literal_kind(kind) => {
							Some((member, (kind, item, key)))
						}
						_ => None,
					})
					.collect();
				let array = (members.iter())
					.find(|(_, (kind, ..))| kind.runtime_kind() == RuntimeKind::Array);
				match (array, &members[..]) {
					(Some(&(_, found)), _) | (None, &[(_, found)]) => Some(found),
					(None, []) => None,
					(None, _) => {
						self.memo(n, |w| {
							let names: Vec<String> = (members.iter())
								.map(|&(member, _)| format!("a `{}`", w.display(member)))
								.collect();
							let message = format!(
								"a list literal can be {} here: write `Set.from([…])` or `Map.from([…])`",
								names.join(" or ")
							);
							let diagnostic = w.diagnostic(&CL026, n, message);
							w.report(diagnostic);
							TypeId::UNKNOWN
						});
						None
					}
				}
			}
			_ => None,
		}
	}

	/// The type of the values a `for` loop over a value of type `ty` gives
	/// (`for item in items`): the items of an array or a set, the
	/// `(key, value)` pairs of a map, the characters of a string. `None` for a
	/// value that can't be iterated (yet).
	pub fn iteration_item(&mut self, ty: TypeId) -> Option<TypeId> {
		match self.s.types.kind(ty) {
			TypeKind::Bytes => Some(TypeId::BYTE),
			TypeKind::CArray(item, _) => Some(item),
			TypeKind::Collection(
				CollKind::Array
				| CollKind::InlineArray
				| CollKind::GrowingArray
				| CollKind::Set
				| CollKind::GrowingSet
				| CollKind::Pool
				| CollKind::GrowingPool
				| CollKind::Columnar
				| CollKind::GrowingColumnar
				| CollKind::OrderedColumnar
				| CollKind::RelationPool(_),
				item,
				_,
			) => Some(item),
			TypeKind::Collection(CollKind::Map | CollKind::GrowingMap, value, key) => {
				Some(self.s.types.tuple(&[key, value]))
			}
			TypeKind::String | TypeKind::StringLit(_) => Some(TypeId::STRING),
			TypeKind::Iterator(item, _) => Some(item),
			TypeKind::Unknown => Some(TypeId::UNKNOWN),
			_ => None,
		}
	}
}
