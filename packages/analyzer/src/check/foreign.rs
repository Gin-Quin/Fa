//! Foreign code (advanced brief §13): foreign files, `@extern` functions,
//! `Pointer(T)`, `CString`, `CStruct`, `CArray`, the types of `std.c`, the
//! passing rules of a C call and `destroy`.
//!
//! - A file whose module ends with `.foreign` (`Database.foreign.fa`) is a
//!   foreign file: only there can `@extern` be declared and called
//!   (`FFI001`), `Pointer` and `CString` be used (`FFI002`), and a type
//!   declare `destroy` (`FFI003`).
//! - Another file can't use a value whose public type contains `Pointer` or
//!   `CString` (`FFI002`, D29): the flag `HAS_FOREIGN` of its type. A
//!   private field doesn't count, since it is not part of the shape.
//! - `function name: (…) => R = @extern("symbol")`: the declared function
//!   type, recorded in `Analysis::externs`; a call is recorded in
//!   `Analysis::extern_calls`, its converted arguments in
//!   `Analysis::foreign_args` (§13.3, D50).
//! - `use c = std.c`: `c.Int`, `c.SizeT`… are the integer types of the
//!   target's C (LP64 on native and JavaScript hosts, ILP32 on wasm).
//! - A type with `destroy` is a [`NominalKind::Resource`]: move-only. A
//!   `CStruct` can't declare it (`FFI015`): C code copies it freely.

use std::sync::Arc;

use rustc_hash::FxHashSet;
use smallvec::SmallVec;

use crate::analysis::{Argument, ExternCall, ForeignArg};
use crate::check::Walker;
use crate::diagnostics::codes::advanced::{
	FFI001, FFI002, FFI003, FFI005, FFI006, FFI008, FFI009, FFI010, FFI011, FFI015, MEM002, MEM003,
	REF013,
};
use crate::diagnostics::codes::types::{TY003, TY007};
use crate::flow::{Place, Step};
use crate::ids::{NodeId, PlaceId, SymbolId, TypeId};
use crate::lower::copies::{element_view, is_temporary};
use crate::symbols::{DeclState, Resolution, ScopeKind, SymbolKind};
use crate::syntax::{self, Name, NodeList, View};
use crate::types::{CollKind, FnSig, TypeFlags, TypeKind};

/// The foreign-code state of a walk.
#[derive(Default, Debug)]
pub(crate) struct ForeignState {
	/// The aliases of `std.c` (`use c = std.c`).
	pub std_c: FxHashSet<SymbolId>,
	/// The nodes already reported (`FFI002` once per node).
	pub reported: FxHashSet<NodeId>,
}

/// The integer types of `std.c`, as `(name, bits, signed)` for an LP64
/// target; `Long`, `UnsignedLong`, `SizeT`, `SSizeT`, `PtrDiffT`,
/// `IntPtrT` and `UIntPtrT` have the size of a pointer.
const C_INTEGERS: [(&str, u32, bool); 18] = [
	("Char", 8, true),
	("SignedChar", 8, true),
	("UnsignedChar", 8, false),
	("Short", 16, true),
	("UnsignedShort", 16, false),
	("Int", 32, true),
	("UnsignedInt", 32, false),
	("Long", 0, true),
	("UnsignedLong", 0, false),
	("LongLong", 64, true),
	("UnsignedLongLong", 64, false),
	("SizeT", 0, false),
	("SSizeT", 0, true),
	("PtrDiffT", 0, true),
	("IntPtrT", 0, true),
	("UIntPtrT", 0, false),
	("WChar", 32, true),
	("Bool", 1, false),
];

/// What a later reader reads ([`Walker::reads_of`]): per owner, the places
/// of its chains of fields, or `None` for the whole value.
#[derive(Default)]
pub(crate) struct ReaderReads {
	owners: rustc_hash::FxHashMap<SymbolId, Option<SmallVec<[PlaceId; 2]>>>,
	/// It calls a function value whose closures are not known.
	everything: bool,
}

impl ReaderReads {
	/// `owner` read at `places`, or whole (no place).
	fn add(&mut self, owner: SymbolId, places: &[PlaceId]) {
		let read = self
			.owners
			.entry(owner)
			.or_insert_with(|| Some(SmallVec::new()));
		match read {
			Some(read) if !places.is_empty() => {
				for &place in places {
					if !read.contains(&place) {
						read.push(place);
					}
				}
			}
			_ => *read = None,
		}
	}
}

impl Walker<'_> {
	/// Whether the file being analyzed is a foreign file (`*.foreign.fa`).
	pub(crate) fn in_foreign_file(&self) -> bool {
		self.s.module(self.file).ends_with(".foreign")
	}

	/// `FFI002` outside foreign files: `what` (`Pointer`, `CString`) is used.
	fn require_foreign_file(&mut self, n: NodeId, what: &str) {
		if self.in_foreign_file() || !self.foreign.reported.insert(n) {
			return;
		}
		let message = format!(
			"`{what}` can only be used in a foreign file (`*.foreign.fa`): bind the C library there, and export a safe interface"
		);
		let diagnostic = self.diagnostic(&FFI002, n, message);
		self.report(diagnostic);
	}

	// ── types ────────────────────────────────────────────────────────────

	/// `CString`, and `Pointer`/`CArray`/`CStruct` without their arguments.
	pub(super) fn foreign_type_name(&mut self, n: NodeId, text: &str) -> Option<TypeId> {
		match text {
			// `double`, as the table of C types writes it
			"Float64" => Some(TypeId::FLOAT),
			"CString" => {
				self.require_foreign_file(n, "CString");
				Some(self.s.types.intern(TypeKind::CString))
			}
			"Pointer" | "CArray" => {
				let example = if text == "Pointer" {
					"Pointer<Int32>"
				} else {
					"CArray<Float32, 3>"
				};
				let message = format!("`{text}` needs its arguments, ex: `{example}`");
				let diagnostic = self.diagnostic(&TY003, n, message);
				self.report(diagnostic);
				Some(TypeId::UNKNOWN)
			}
			_ => None,
		}
	}

	/// `Pointer.allocate(value)` (foreign files only): the value moves into a
	/// new block of memory, and the call is a `Pointer(T)` to it, `T` the
	/// value's type (or the target of the expected pointer). `None` for
	/// another callee.
	pub(super) fn check_pointer_allocate(
		&mut self,
		n: NodeId,
		callee: NodeId,
		arguments: crate::syntax::NodeList<'_>,
		expected: Option<TypeId>,
	) -> Option<TypeId> {
		let tree = std::sync::Arc::clone(&self.tree);
		let View::Access { target, members } = crate::syntax::view(&tree, callee) else {
			return None;
		};
		let member = members.first()?;
		if members.len() != 1 || tree.text(member.index()) != "allocate" {
			return None;
		}
		let View::Name(name) = crate::syntax::view(&tree, target) else {
			return None;
		};
		if tree.name(name) != "Pointer" {
			return None;
		}
		let sym = self.s.types.syms.intern("Pointer");
		if self.a.symbols.lookup(self.body.scope, sym).is_some() {
			return None;
		}
		self.require_foreign_file(target, "Pointer");
		self.check_foreign_target(n, "`Pointer.allocate`");
		let allocate = crate::builtins::by_path("Pointer.allocate")?;
		self.set_flag(target, crate::analysis::NodeFlags::TYPE_EXPR);
		let expected_target = expected.and_then(|expected| self.s.types.pointer_target(expected));
		let values: Vec<NodeId> = arguments.iter().collect();
		let [value] = values.as_slice() else {
			for &value in &values {
				self.check(value, None);
			}
			let diagnostic = self.diagnostic(
				&crate::diagnostics::codes::values::E_TYPE_1,
				n,
				"`Pointer.allocate` takes the value to move into the new block: `Pointer.allocate(value)`",
			);
			self.report(diagnostic);
			return Some(TypeId::UNKNOWN);
		};
		let value = *value;
		let actual = self.check(value, expected_target);
		if let Some(target_ty) = expected_target {
			self.sink(value, actual, target_ty);
		}
		self.note_copy_site(value);
		let pointed = expected_target.unwrap_or_else(|| self.s.types.widen(actual));
		self.memo(member, |w| {
			w.set_resolution(member, Resolution::Builtin(allocate));
			TypeId::UNKNOWN
		});
		self.memo(callee, |_| TypeId::UNKNOWN);
		let ty = self.memo(n, |w| {
			w.a.calls.insert(
				n,
				crate::analysis::CallInfo {
					callee: crate::analysis::Callee::Builtin(allocate),
					arguments: vec![crate::analysis::Argument::Given(value)],
					owned: smallvec::smallvec![true],
				},
			);
			let pointer = w.s.types.pointer(pointed);
			// an expectation already refused: reported there
			if expected.is_some_and(|ty| w.s.types.is_recovering(ty)) {
				pointer
			} else {
				w.check_c_value(n, pointer)
			}
		});
		Some(ty)
	}

	/// `[a, b, c]` where a `CArray(T, n)` is expected: `n` items of type `T`
	/// (`E-TYPE-1` for another count, or a spread).
	pub(super) fn check_c_array_literal(
		&mut self,
		n: NodeId,
		items: crate::syntax::NodeList<'_>,
		expected: TypeId,
		item: TypeId,
		count: u32,
	) -> TypeId {
		let mut given = 0u32;
		let mut spreads = false;
		for value in items.iter() {
			if let View::Spread(spread) = self.view(value) {
				spreads = true;
				self.check(spread, None);
				let diagnostic = self.diagnostic(
					&crate::diagnostics::codes::values::E_TYPE_1,
					value,
					"a `CArray` is written with its items, without spreads",
				);
				self.report(diagnostic);
				continue;
			}
			let ty = self.check(value, Some(item));
			self.sink(value, ty, item);
			self.store_closures(value, n);
			given += 1;
		}
		if given != count && !spreads {
			let message = format!(
				"a `{}` holds {count} items, not {given}",
				self.display(expected)
			);
			let diagnostic =
				self.diagnostic(&crate::diagnostics::codes::values::E_TYPE_1, n, message);
			self.report(diagnostic);
		}
		self.memo(n, |_| expected)
	}

	/// `Pointer(T)` and `CArray(T, n)`.
	pub(super) fn foreign_type_application(
		&mut self,
		n: NodeId,
		callee: NodeId,
		text: &str,
		arguments: NodeList<'_>,
	) -> TypeId {
		self.set_flag(callee, crate::analysis::NodeFlags::TYPE_EXPR);
		let tree = Arc::clone(&self.tree);
		let first = arguments.first();
		let item = first.map(|first| match syntax::view(&tree, first) {
			// `Pointer(Void)`: C's `void *`
			View::Name(name) if tree.name(name) == "Void" && !self.is_declared(name) => {
				TypeId::VOID
			}
			_ => self.check_type_expr(first),
		});
		if text == "Pointer" {
			self.require_foreign_file(n, "Pointer");
			return self.memo(n, |w| match (item, arguments.len()) {
				(Some(item), 1) if !w.s.types.is_recovering(item) => {
					let pointer = w.s.types.pointer(item);
					w.check_c_value(n, pointer)
				}
				(Some(_), 1) => TypeId::UNKNOWN,
				_ => {
					let diagnostic = w.diagnostic(
						&TY003,
						n,
						"`Pointer` takes the type it points to, ex: `Pointer<Int32>`",
					);
					w.report(diagnostic);
					TypeId::UNKNOWN
				}
			});
		}
		let count = arguments
			.get(1)
			.and_then(|count| self.constant_integer(count));
		self.memo(n, |w| {
			let (Some(item), Some(count)) = (item, count) else {
				let diagnostic = w.diagnostic(
					&TY003,
					n,
					"`CArray` takes the type of its items and their count, ex: `CArray<Float32, 3>`",
				);
				w.report(diagnostic);
				return TypeId::UNKNOWN;
			};
			if w.s.types.is_recovering(item) {
				return TypeId::UNKNOWN;
			}
			let Some(count) = u32::try_from(count).ok().filter(|&count| count > 0) else {
				let diagnostic = w.diagnostic(
					&TY003,
					n,
					"the count of a `CArray` is a positive integer known at compile time",
				);
				w.report(diagnostic);
				return TypeId::UNKNOWN;
			};
			let array = w.s.types.c_array(item, count);
			w.check_c_value(n, array)
		})
	}

	/// `use c = std.c`: declares the alias. `None` when the value is not `std.c`.
	pub(super) fn check_std_c_use(
		&mut self,
		n: NodeId,
		name: Name,
		value: NodeId,
	) -> Option<TypeId> {
		let tree = Arc::clone(&self.tree);
		let View::Access { target, members } = syntax::view(&tree, value) else {
			return None;
		};
		let View::Name(root) = syntax::view(&tree, target) else {
			return None;
		};
		if tree.name(root) != "std" || self.is_declared(root) || members.len() != 1 {
			return None;
		}
		let member = members.first()?;
		let View::Name(module) = syntax::view(&tree, member) else {
			return None;
		};
		if tree.name(module) != "c" {
			return None;
		}
		Some(self.memo(n, |w| {
			if !name.is_empty() {
				let symbol = w.declare(n, name, SymbolKind::NameAlias);
				let data = w.a.symbols.symbol_mut(symbol);
				data.ty = TypeId::UNKNOWN;
				data.state = DeclState::Done;
				w.foreign.std_c.insert(symbol);
			}
			TypeId::VOID
		}))
	}

	/// `c.Int`: a type of `std.c` through its alias. `None` when the target
	/// is not an alias of `std.c`.
	pub(super) fn std_c_type_path(
		&mut self,
		n: NodeId,
		target: NodeId,
		members: NodeList<'_>,
	) -> Option<TypeId> {
		let tree = Arc::clone(&self.tree);
		let View::Name(name) = syntax::view(&tree, target) else {
			return None;
		};
		let sym = self.s.types.syms.intern(tree.name(name));
		let symbol = self.a.symbols.lookup(self.body.scope, sym)?;
		if !self.foreign.std_c.contains(&symbol) {
			return None;
		}
		self.set_resolution(target, Resolution::Local(symbol));
		Some(self.memo(n, |w| {
			let member = members.first().filter(|_| members.len() == 1);
			let text = member.map(|member| w.tree.text(member.index()).to_string());
			match text.as_deref().and_then(|text| w.std_c_type(text)) {
				Some(ty) => ty,
				None => {
					let shown = text.unwrap_or_default();
					let message = format!(
						"`std.c` has no type `{shown}`: its types are `Char`, `Int`, `Long`, `SizeT`, `Float`, `Double`…"
					);
					let diagnostic = w.diagnostic(&TY007, n, message);
					w.report(diagnostic);
					TypeId::UNKNOWN
				}
			}
		}))
	}

	/// A type of `std.c`, sized for the target.
	fn std_c_type(&mut self, text: &str) -> Option<TypeId> {
		match text {
			"Float" => return Some(TypeId::FLOAT32),
			"Double" => return Some(TypeId::FLOAT),
			_ => {}
		}
		let &(_, bits, signed) = C_INTEGERS.iter().find(|(name, ..)| *name == text)?;
		if bits == 1 {
			return Some(TypeId::BOOLEAN);
		}
		let pointer_bits = if self.s.target() == "wasm" { 32 } else { 64 };
		Some(
			match (if bits == 0 { pointer_bits } else { bits }, signed) {
				(8, true) => TypeId::INT8,
				(8, false) => TypeId::UINT8,
				(16, true) => TypeId::INT16,
				(16, false) => TypeId::UINT16,
				(32, true) => TypeId::INT32,
				(32, false) => TypeId::UINT32,
				(_, true) => TypeId::INT64,
				(_, false) => TypeId::UINT64,
			},
		)
	}

	/// Whether a type is a C type: what a `CStruct` field or a C parameter can be.
	/// A `CArray` is one when its items own nothing; a type parameter, which
	/// may own storage, is not (c-array-owning-boundary).
	fn is_c_type(&self, ty: TypeId) -> bool {
		let types = &self.s.types;
		match types.kind(ty) {
			TypeKind::Int(id) => {
				let int = types.int(id);
				int.is_full()
					&& ty != TypeId::INTEGER
					&& ty != TypeId::INT128
					&& ty != TypeId::UINT128
			}
			TypeKind::Float(_) | TypeKind::Boolean | TypeKind::Void => true,
			TypeKind::Pointer(_) | TypeKind::CString => true,
			// C copies what it sees freely: no item owns storage; a `CStruct`
			// item's fields are checked at its declaration
			TypeKind::CArray(item, _) => {
				types.flags(item).contains(TypeFlags::TRIVIALLY_COPYABLE) || self.is_c_type(item)
			}
			TypeKind::Object(shape) => types.shape(shape).nominal.is_some_and(|nominal| {
				types.nominal(nominal).kind == crate::types::NominalKind::CStruct
			}),
			TypeKind::Union(_) => {
				types.pointer_target(ty).is_some() || {
					// `CString?`
					let (inner, had_none) = self.strip_none_type(ty);
					had_none && types.kind(inner) == TypeKind::CString
				}
			}
			TypeKind::Unknown => true,
			_ => false,
		}
	}

	/// `T?` without its `none`.
	pub(super) fn strip_none_type(&self, ty: TypeId) -> (TypeId, bool) {
		match self.s.types.kind(ty) {
			TypeKind::Union(list) => {
				let items = self.s.types.list_items(list);
				if items.len() == 2 && items.contains(&TypeId::NONE) {
					let other = if items[0] == TypeId::NONE {
						items[1]
					} else {
						items[0]
					};
					(other, true)
				} else {
					(ty, false)
				}
			}
			_ => (ty, false),
		}
	}

	/// `FFI009`: a `Pointer` or a `CArray` in `ty` (and so a `CStruct`
	/// field) never holds an iterator: C can't keep the collection it reads
	/// alive. `ty`, or `Unknown` (no cascade) when one does.
	pub(super) fn check_c_value(&mut self, n: NodeId, ty: TypeId) -> TypeId {
		let types = &self.s.types;
		if types.is_recovering(ty) {
			return ty;
		}
		// the C types it holds, then their items: two walks, not one per C type
		let mut holders = Vec::new();
		let mut items = Vec::new();
		types.holds(ty, TypeFlags::HAS_ITERATOR, &mut |part| {
			if let TypeKind::Pointer(item) | TypeKind::CArray(item, _) = types.kind(part) {
				holders.push(part);
				items.push(item);
			}
			false
		});
		let Some(index) = types.first_holding_iterator(&items) else {
			return ty;
		};
		let holder = holders[index];
		let message = format!(
			"an iterator is never a C value: a `{}` can't hold one. Consume the iterator first, ex: `.toArray()`",
			self.display(holder)
		);
		let diagnostic = self.diagnostic(&FFI009, n, message);
		self.report(diagnostic);
		TypeId::UNKNOWN
	}

	/// `FFI009`: the fields of a `CStruct` have C types.
	pub(super) fn check_c_struct_fields(&mut self, fields: &[crate::analysis::FieldDecl]) {
		for field in fields {
			if self.s.types.is_recovering(field.ty) {
				continue;
			}
			let pointer = self
				.s
				.types
				.flags(field.ty)
				.contains(TypeFlags::HAS_FOREIGN);
			if !self.is_c_type(field.ty) || (pointer && !self.in_foreign_file()) {
				let message = format!(
					"a `CStruct` field has a C type (numbers, `std.c` types, `CStruct`, `CArray` of items owning no storage, and `Pointer` in foreign files), not `{}`",
					self.display(field.ty)
				);
				let diagnostic = self.diagnostic(&FFI009, field.node, message);
				self.report(diagnostic);
			}
		}
	}

	// ── `@extern` ────────────────────────────────────────────────────────

	/// Whether a function value is `@extern("symbol")`.
	pub(super) fn is_extern_value(&self, value: NodeId) -> bool {
		let View::Call { callee, .. } = self.view(value) else {
			return false;
		};
		matches!(self.view(callee), View::Name(name) if self.tree.name(name) == "@extern")
	}

	/// `function name: (…) => R = @extern("symbol")`: the declared type.
	pub(super) fn check_extern_decl(
		&mut self,
		n: NodeId,
		annotation: Option<NodeId>,
		value: NodeId,
	) -> TypeId {
		let symbol = self.a.symbols.symbol_of_decl(n);
		let declared = annotation.map(|annotation| self.check_type_expr(annotation));
		let tree = Arc::clone(&self.tree);
		let View::Call { callee, arguments } = syntax::view(&tree, value) else {
			return TypeId::VOID;
		};
		self.set_flag(callee, crate::analysis::NodeFlags::TYPE_EXPR);
		let name = arguments
			.first()
			.filter(|_| arguments.len() == 1)
			.and_then(|first| match syntax::view(&tree, first) {
				View::String(text) => Some(text.to_string()),
				_ => None,
			});
		let ty = self.memo(value, |w| {
			if !w.in_foreign_file() {
				let diagnostic = w.diagnostic(
					&FFI001,
					n,
					"C functions can only be declared in a foreign file (`*.foreign.fa`): move this declaration into one",
				);
				w.report(diagnostic);
			}
			let Some(name) = &name else {
				let diagnostic = w.diagnostic(
					&FFI001,
					value,
					"`@extern` takes the name of the C symbol, a string literal, ex: `@extern(\"strlen\")`",
				);
				w.report(diagnostic);
				return TypeId::UNKNOWN;
			};
			let Some(declared) = declared else {
				let diagnostic = w.diagnostic(
					&FFI001,
					n,
					"a C function declares its function type, ex: `function length: (text: CString) => c.SizeT = @extern(\"strlen\")`",
				);
				w.report(diagnostic);
				return TypeId::UNKNOWN;
			};
			if w.s.types.is_recovering(declared) {
				return TypeId::UNKNOWN;
			}
			let Some(sig) = w.signature_of(declared) else {
				let message = format!("`{}` is not a function type", w.display(declared));
				let diagnostic = w.diagnostic(&FFI001, n, message);
				w.report(diagnostic);
				return TypeId::UNKNOWN;
			};
			if sig.throws != TypeId::NEVER || !w.s.types.requirements(sig.requires).is_empty() {
				let diagnostic = w.diagnostic(
					&FFI005,
					annotation.unwrap_or(n),
					"a C function can't declare `throws` or `requires`: C can't propagate a Fa error",
				);
				w.report(diagnostic);
			}
			w.check_c_signature(annotation.unwrap_or(n), sig);
			w.a.externs.insert(n, name.clone());
			declared
		});
		if let Some(symbol) = symbol {
			self.a.symbols.symbol_mut(symbol).ty = ty;
		}
		TypeId::VOID
	}

	/// The parameters and the result of a C function have C types (a
	/// function type for a callback, whose own parameters have C types).
	fn check_c_signature(&mut self, at: NodeId, sig: FnSig) {
		let params: Vec<TypeId> = self
			.s
			.types
			.params(sig.params)
			.iter()
			.map(|param| param.ty)
			.collect();
		for ty in params.into_iter().chain([sig.ret]) {
			let ok = match self.s.types.kind(ty) {
				TypeKind::Function(inner) => {
					let inner = self.s.types.sig(inner);
					let inner_params: Vec<TypeId> = self
						.s
						.types
						.params(inner.params)
						.iter()
						.map(|param| param.ty)
						.collect();
					inner_params
						.into_iter()
						.chain([inner.ret])
						.all(|ty| self.is_c_type(ty))
				}
				_ => self.is_c_type(ty),
			};
			if !ok {
				let message = format!(
					"a C function takes and returns C types (numbers, `std.c` types, `Pointer`, `CString`, `CStruct`, `CArray` of items owning no storage, functions of C types), not `{}`",
					self.display(ty)
				);
				let diagnostic = self.diagnostic(&FFI009, at, message);
				self.report(diagnostic);
			}
		}
	}

	/// The `@extern` declaration a name or a member access designates.
	pub(super) fn extern_of(&self, callee: NodeId) -> Option<ExternCall> {
		let node = match self.view(callee) {
			View::Access { members, .. } => members.last()?,
			View::Group(inner) => return self.extern_of(inner),
			_ => callee,
		};
		let Resolution::Local(symbol) = self.a.resolution(node) else {
			return None;
		};
		let data = self.a.symbols.symbol(symbol);
		if data.kind != SymbolKind::Function {
			return None;
		}
		if let Some(name) = self.a.externs.get(&data.decl_node) {
			return Some(ExternCall {
				file: self.file,
				decl: data.decl_node,
				symbol: name.clone(),
			});
		}
		// a function of another file: its interface (check/interface.rs)
		let (module, decl) = self.proxy_decl(symbol)?;
		let name = self.s.interface(module)?.externs.get(&decl)?;
		Some(ExternCall {
			file: self.s.file_of(module)?,
			decl,
			symbol: name.clone(),
		})
	}

	/// A call of an `@extern` function: recorded; `FFI001` outside foreign
	/// files, `FFI008` on a target that can't call C.
	pub(super) fn note_extern_call(&mut self, n: NodeId, callee: NodeId) -> bool {
		let Some(call) = self.extern_of(callee) else {
			return false;
		};
		if self.a.extern_calls.contains_key(&n) {
			return true;
		}
		if !self.in_foreign_file() {
			let diagnostic = self.diagnostic(
				&FFI001,
				callee,
				"C functions can only be called from a foreign file (`*.foreign.fa`): call them through the safe interface it exports",
			);
			self.report(diagnostic);
		}
		self.check_foreign_target(n, "C functions");
		self.a.extern_calls.insert(n, call);
		true
	}

	/// Foreign operations require the target's C interface, including
	/// allocation and freeing without a user-written `@extern` call.
	pub(super) fn check_foreign_target(&mut self, n: NodeId, what: &str) {
		self.a.reads_target = true;
		let target = self.s.target().to_string();
		if matches!(target.as_str(), "web" | "node") {
			let message = format!(
				"{what} can't be called on target `{target}`: branch with `@if std.build.target` around the code that uses the binding"
			);
			let diagnostic = self.diagnostic(&FFI008, n, message);
			self.report(diagnostic);
		}
	}

	// ── passing values to C ──────────────────────────────────────────────

	/// An argument of a call of a C function (advanced brief §13.3, D50).
	/// Returns its type; the conversion goes to `Analysis::foreign_args`.
	pub(super) fn check_c_argument(
		&mut self,
		value: NodeId,
		expected: TypeId,
		mutated: bool,
	) -> TypeId {
		let (param, optional) = self.strip_none_type(expected);
		let kind = self.s.types.kind(param);
		match kind {
			TypeKind::CString => {
				let actual = self.check(value, Some(TypeId::STRING));
				if matches!(
					self.s.types.kind(actual),
					TypeKind::String | TypeKind::StringLit(_)
				) {
					self.a.foreign_args.insert(value, ForeignArg::CString);
				} else {
					self.sink(value, actual, expected);
				}
				actual
			}
			TypeKind::Pointer(target) => {
				let actual = self.check(value, None);
				if self.s.types.is_recovering(actual) {
					return actual;
				}
				if self.s.types.satisfies(actual, expected)
					|| (optional && actual == TypeId::NONE)
					|| (target == TypeId::VOID && self.s.types.pointer_target(actual).is_some())
				{
					return actual;
				}
				let item = match self.s.types.kind(actual) {
					TypeKind::Collection(CollKind::Array | CollKind::GrowingArray, item, _) => {
						Some(item)
					}
					_ => None,
				};
				let conversion = match item {
					Some(item)
						if target == TypeId::VOID || self.s.types.satisfies(item, target) =>
					{
						ForeignArg::Array { mutated }
					}
					_ if target == TypeId::VOID || self.s.types.satisfies(actual, target) => {
						ForeignArg::Address { mutated }
					}
					_ => {
						self.sink(value, actual, expected);
						return actual;
					}
				};
				if mutated && !self.is_mutable_place(value) {
					let message = format!(
						"C writes through this parameter (`mutates`): pass a `mutable` value, not `{}`",
						self.tree.text(value.index())
					);
					let diagnostic = self.diagnostic(&FFI010, value, message);
					self.report(diagnostic);
				}
				self.a.foreign_args.insert(value, conversion);
				actual
			}
			TypeKind::Function(_) => {
				let actual = self.check(value, Some(expected));
				// C converts pointers: a callback may take `Pointer(Int32)`
				// where C gives a `void *`
				if !self.c_callback_compatible(actual, expected) {
					self.sink(value, actual, expected);
				}
				self.check_callback(value);
				actual
			}
			_ => {
				let actual = self.check(value, Some(expected));
				self.sink(value, actual, expected);
				actual
			}
		}
	}

	/// Whether a function satisfies a C function pointer type, pointer
	/// parameters being interchangeable (C converts `void *` implicitly).
	fn c_callback_compatible(&mut self, actual: TypeId, expected: TypeId) -> bool {
		let (Some(actual), Some(expected)) =
			(self.signature_of(actual), self.signature_of(expected))
		else {
			return false;
		};
		let actual_params: Vec<TypeId> = self
			.s
			.types
			.params(actual.params)
			.iter()
			.map(|param| param.ty)
			.collect();
		let expected_params: Vec<TypeId> = self
			.s
			.types
			.params(expected.params)
			.iter()
			.map(|param| param.ty)
			.collect();
		if actual_params.len() != expected_params.len() || actual.throws != TypeId::NEVER {
			return false;
		}
		let pointer = |w: &Self, ty: TypeId| w.s.types.pointer_target(ty).is_some();
		actual_params
			.iter()
			.zip(&expected_params)
			.all(|(&a, &e)| (pointer(self, a) && pointer(self, e)) || self.s.types.satisfies(e, a))
			&& self.s.types.satisfies(actual.ret, expected.ret)
	}

	/// Whether a value is a place rooted at a `mutable` local (or a
	/// mutable parameter, or `self` of a mutating method).
	fn is_mutable_place(&mut self, value: NodeId) -> bool {
		let value = self.strip_groups(value);
		let places = self.places_of(value);
		!places.is_empty()
			&& places
				.iter()
				.all(|&place| self.place_writable(place) == super::effects::Writable::Yes)
	}

	/// `FFI006`: a callback is a `function` known at compile time, which
	/// captures nothing and can't throw.
	fn check_callback(&mut self, value: NodeId) {
		let value = self.strip_groups(value);
		let symbol = match self.view(value) {
			View::Name(_) | View::Access { .. } => {
				let node = match self.view(value) {
					View::Access { members, .. } => members.last().unwrap_or(value),
					_ => value,
				};
				match self.a.resolution(node) {
					Resolution::Local(symbol)
						if self.a.symbols.symbol(symbol).kind == SymbolKind::Function =>
					{
						Some(symbol)
					}
					_ => None,
				}
			}
			_ => None,
		};
		let problem = match symbol {
			None => {
				Some("a C callback is a `function` declared with a name, known at compile time")
			}
			Some(symbol) => {
				let ty = self.a.symbols.symbol(symbol).ty;
				let throws = self
					.signature_of(ty)
					.is_some_and(|sig| sig.throws != TypeId::NEVER);
				let captures = self
					.direct_function(symbol)
					.and_then(|decl| self.a.functions.get(&decl))
					.is_some_and(|info| !info.captures.is_empty());
				if throws {
					Some("a C callback can't throw: C can't propagate a Fa error")
				} else if captures {
					Some(
						"a C callback can't capture local values: pass its data through a `Pointer<Void>?` parameter",
					)
				} else {
					None
				}
			}
		};
		match problem {
			Some(message) => {
				let diagnostic = self.diagnostic(&FFI006, value, message);
				self.report(diagnostic);
			}
			None => {
				self.a.foreign_args.insert(value, ForeignArg::Callback);
			}
		}
	}

	// ── values outside foreign files (D29) ───────────────────────────────

	/// `FFI002`: a value whose public type contains `Pointer` or `CString`,
	/// used outside foreign files.
	pub(super) fn check_foreign_value(&mut self, n: NodeId, ty: TypeId) {
		if !self.s.types.flags(ty).contains(TypeFlags::HAS_FOREIGN) || self.in_foreign_file() {
			return;
		}
		// a C function called from here is `FFI001` (calls.rs)
		if self.extern_of(n).is_some() || !self.foreign.reported.insert(n) {
			return;
		}
		let message = format!(
			"a `{}` holds a `Pointer` or a `CString`, which only foreign files can use: give it a safe interface in its foreign file",
			self.display(ty)
		);
		let diagnostic = self.diagnostic(&FFI002, n, message);
		self.report(diagnostic);
	}

	// ── destroy ───────────────────────────────────────────────────────────

	/// `FFI015`: a `CStruct` declaring `destroy`. C code copies a C value
	/// freely, so it can't own anything: a Fa type owns it instead.
	pub(super) fn refuse_c_struct_destroy(&mut self, function: NodeId, name: &str) {
		let message = format!(
			"a `CStruct` is a C value that C code copies freely, so it can't declare `destroy`: make the resource a Fa type owning the C value, ex: `type {name}Owner = {{ value: {name}, function destroy = (self) => … }}`"
		);
		let diagnostic = self.diagnostic(&FFI015, function, message);
		self.report(diagnostic);
	}

	/// A type declaring `destroy`: `FFI003` outside foreign files, `FFI011`
	/// for a `destroy` that isn't `(self) => …` or that throws.
	pub(super) fn check_destroy_declaration(&mut self, function: NodeId) -> bool {
		let View::Function {
			value, is_async, ..
		} = self.view(function)
		else {
			return false;
		};
		if !self.in_foreign_file() {
			let diagnostic = self.diagnostic(
				&FFI003,
				function,
				"only a type of a foreign file (`*.foreign.fa`) can declare `destroy`",
			);
			self.report(diagnostic);
			return false;
		}
		let valid = match self.view(value) {
			View::Lambda { signature, .. } => {
				signature.throws.is_none()
					&& signature.parameters.len() == 1
					&& signature
						.parameters
						.first()
						.is_some_and(|first| super::type_expr::is_self_parameter(&self.tree, first))
			}
			_ => false,
		};
		if !valid || is_async {
			let diagnostic = self.diagnostic(
				&FFI011,
				function,
				"`destroy` takes `self` only, and can't throw or be `async`: `function destroy = (self) => { … }`",
			);
			self.report(diagnostic);
		}
		true
	}

	/// Whether values of a type can't be copied, only moved: a task, a
	/// worker's handle, a resource, and every type holding one
	/// (`TypeStore::is_move_only`).
	pub(crate) fn is_moved_handle(&self, ty: crate::ids::TypeId) -> bool {
		self.s.types.is_move_only(ty)
	}

	/// The move-only values a call moves into its callee (its arguments: the
	/// callee owns them), a literal into its fields, a closure into its
	/// environment.
	pub(crate) fn move_handles(&mut self, values: &[NodeId]) {
		for &value in values {
			self.consume_local(value, true);
		}
	}

	/// The arguments `given` a call consumes, taken when it runs, after every
	/// argument was read: another of its `arguments` (a method's receiver
	/// included) that designates what one takes is a second move when it is
	/// consumed too (`both(tasks, tasks)`: `MEM002`), else a reference the
	/// callee may outlive (`read(holder.values, holder)`: `REF013`), unless
	/// the signature relates them. A value loaded when it is read (a number)
	/// is read before.
	pub(crate) fn move_arguments(
		&mut self,
		call: NodeId,
		given: &[NodeId],
		arguments: &[Argument],
	) {
		if given.is_empty() {
			return;
		}
		let designated = self.designated_arguments(arguments);
		let mut reported = false;
		for &value in given {
			let mark = self.taken_mark();
			self.consume_local(value, true);
			let taken = self.taken_since(mark);
			if reported || taken.is_empty() {
				continue;
			}
			for (other, places, receiver) in &designated {
				let overlap = places
					.iter()
					.copied()
					.find(|&place| taken.iter().any(|&taken| self.may_overlap(place, taken)));
				// a reference parameter declared into the taken one (`item: Item in shelf.items`)
				let Some(place) = overlap.filter(|_| {
					*other != value && !self.declared_reference_overlap(call, Some(value), *other)
				}) else {
					continue;
				};
				let text = self.tree.text(value.index()).to_string();
				let other_text = match receiver {
					true => self.place_text(place),
					false => self.tree.text(other.index()).to_string(),
				};
				let (code, consequence) = if given.contains(other) {
					(&MEM002, "a value that can't be copied has one owner, so it can't be given twice: give it once".to_string())
				} else {
					(
						&REF013,
						format!(
							"the function it calls owns `{text}` and may move it while `{other_text}` is read: give a copy (`copy {other_text}`), or compute what the call needs from it first with `let`"
						),
					)
				};
				let message = format!(
					"this call takes `{text}`, and its argument `{other_text}` overlaps it (the same value, a part of it, or a value holding it): {consequence}"
				);
				let diagnostic = self.diagnostic(code, *other, message);
				self.report_flow(diagnostic);
				reported = true;
				break;
			}
		}
	}

	/// A conditional, a block or a loop given to a parameter that borrows
	/// (not one its callee owns, `CallInfo::owned`) is the call's own value.
	pub(crate) fn refuse_borrowed_unique_copies(&mut self, call: NodeId) {
		let Some(info) = self.a.calls.get(&call).cloned() else {
			return;
		};
		for (position, argument) in info.arguments.iter().enumerate() {
			let values = match argument {
				_ if info.owns(position) => continue,
				Argument::Given(value) => std::slice::from_ref(value),
				Argument::Variadic(values) => values.as_slice(),
				_ => continue,
			};
			for &value in values {
				self.refuse_unique_copies(value);
			}
		}
	}

	/// A conditional, a block or a loop used as a value (an argument lent, a
	/// receiver, a member's or an index's target, a `for` iterable, a
	/// `when` subject, an interpolation's part) is a copy of each place it results in (a
	/// call's reference included): `MEM003` for one that can't be copied.
	pub(crate) fn refuse_unique_copies(&mut self, value: NodeId) {
		for result in self.value_argument_results(value).unwrap_or_default() {
			if (!self.places_of(result).is_empty() || self.borrowed_item(result))
				&& self.copies_unique(result, self.a.type_of(result))
				&& self.reported_once.insert((result, MEM003.id))
			{
				let message = "this value can't be copied, and a conditional (`if`, `when`, `??`, `catch`) used as a value (an argument, a receiver, a target, an iterable, a `when` subject, an interpolation) is a copy of the place it chose: use it in each branch, or choose the place with `mutable use` and `reuse`";
				self.report_flow(self.diagnostic(&MEM003, result, message));
			}
		}
	}

	/// What the arguments of a call designate, read once before it takes
	/// any: each given or variadic value that isn't loaded when it is read,
	/// and the receiver of a method (`a.b` in `a.b.method(…)`: `true`).
	fn designated_arguments(
		&mut self,
		arguments: &[Argument],
	) -> SmallVec<[(NodeId, Vec<PlaceId>, bool); 4]> {
		let mut designated = SmallVec::new();
		for argument in arguments {
			let values = match argument {
				Argument::Given(value) => std::slice::from_ref(value),
				Argument::Variadic(values) => values.as_slice(),
				Argument::Receiver(callee) => {
					designated.push((*callee, self.callee_receiver_places(*callee), true));
					continue;
				}
				Argument::Default | Argument::Missing => continue,
			};
			for &value in values {
				if !self.is_loaded(self.a.type_of(value)) {
					designated.push((value, self.places_of(value), false));
				}
			}
		}
		designated
	}

	/// A default value may read the parameters before it, never take one:
	/// the body owns them. What it took of one (`flow` holds what was
	/// consumed before it: a store, an argument a call consumes, an `await`,
	/// the default itself) is `MEM002`, and given back to the body.
	pub(crate) fn refuse_taken_parameters(&mut self, flow: crate::flow::FlowState) {
		let now = &self.body.flow;
		let consumed = now
			.consumed
			.iter()
			.filter(|entry| !flow.consumed.contains(entry));
		let fields = now
			.moved_fields
			.iter()
			.filter(|entry| !flow.moved_fields.contains(entry));
		let taken: Vec<NodeId> = (consumed.map(|&(symbol, node)| (Some(symbol), node)))
			.chain(fields.map(|&(place, node)| (self.place_symbol(place), node)))
			// a parameter, or a binding of a parameter's pattern (E3f)
			.filter(|&(symbol, _)| {
				symbol.is_some_and(|symbol| {
					let data = self.a.symbols.symbol(symbol);
					let function = self.a.symbols.scope(data.scope).kind == ScopeKind::Function;
					matches!(data.kind, SymbolKind::Parameter { .. })
						|| (data.kind == SymbolKind::Let && function)
				})
			})
			.map(|(_, node)| node)
			.collect();
		for &node in &taken {
			let name = self.tree.text(node.index()).to_string();
			let message = format!(
				"a default value can't take the parameter `{name}`: the function's body owns it: only read it here, or give the value as an argument"
			);
			let diagnostic =
				self.diagnostic(&crate::diagnostics::codes::advanced::MEM002, node, message);
			self.report_flow(diagnostic);
		}
		if !taken.is_empty() {
			self.body.flow.consumed = flow.consumed;
			self.body.flow.moved_fields = flow.moved_fields;
		}
	}

	/// Consumes what `value` reads, or each value it results in (the branch
	/// of a conditional, `for_each_stored_result`), when its type is move-only: a local or a
	/// parameter as a whole, or a field of one (a partial move: the value
	/// can't be used whole until the field is assigned again). A value not
	/// owned here (a `use`, a loop variable, `self`) can't give a field up:
	/// `MEM002`, saying to move the whole value.
	pub(crate) fn consume_local(&mut self, value: NodeId, handles: bool) {
		self.for_each_stored_result(value, true, |walker, result| {
			walker.consume_result(result, handles);
		});
	}

	/// [`Self::consume_local`] of one result of the stored value.
	pub(crate) fn consume_result(&mut self, value: NodeId, handles: bool) {
		let ty = self.a.type_of(value);
		if !self.body.flow.reachable || !self.s.types.is_move_only(ty) {
			return;
		}
		if !handles
			&& matches!(
				self.s.types.kind(ty),
				crate::types::TypeKind::Sync(crate::types::SyncKind::Worker, _)
			) {
			return;
		}
		self.set_flag(value, crate::analysis::NodeFlags::CONSUMED);
		let tree = std::sync::Arc::clone(&self.tree);
		let Some(root) = self.taken_root(value) else {
			return;
		};
		let symbol = match self.a.resolution(root) {
			Resolution::Local(symbol) if !self.is_outer_value(symbol) => symbol,
			resolution @ (Resolution::Local(_) | Resolution::External(..)) => {
				let text = tree.text(value.index()).to_string();
				let captured = match resolution {
					Resolution::Local(symbol) => !self.is_module_level(symbol),
					_ => false,
				};
				let message = Self::outer_value_take(&text, tree.text(root.index()), captured);
				let diagnostic =
					self.diagnostic(&crate::diagnostics::codes::advanced::MEM002, value, message);
				self.report_flow(diagnostic);
				return;
			}
			_ => return,
		};
		let kind = self.a.symbols.symbol(symbol).kind;
		// a `when` binding designates a part of its subject, which the code around still owns
		let borrowed = matches!(
			kind,
			SymbolKind::SelfParameter
				| SymbolKind::Use
				| SymbolKind::MutableUse
				| SymbolKind::LoopVariable { copy: false }
				| SymbolKind::PatternBinding
		) || (matches!(kind, SymbolKind::Parameter { .. })
			&& !self
				.a
				.symbols
				.symbol(symbol)
				.is_consumed_parameter(&self.s.types));
		if borrowed {
			let text = tree.text(value.index());
			let diagnostic = self.diagnostic(&crate::diagnostics::codes::advanced::MEM002, value,
				format!("`{text}` is borrowed and cannot move into owned storage: borrow it, move an owned local, or return a copyable data projection"));
			self.report_flow(diagnostic);
			return;
		}
		let owned = matches!(
			kind,
			SymbolKind::Let | SymbolKind::Mutable | SymbolKind::Parameter { .. }
		);
		// the backends make the place give the value up (`moved_reads`)
		if owned && self.s.types.owns_unique(ty) {
			self.a.moved_reads.insert(value);
		}
		if root == value {
			let whole = self.places.symbol(symbol);
			if owned
				&& !self
					.body
					.flow
					.consumed
					.iter()
					.any(|&(other, _)| other == symbol)
				&& (self.is_module_level(symbol)
					|| !self.refuse_moving_read(symbol, &[whole], value, true))
			{
				self.record_move(whole, value);
				self.body.flow.consumed.push((symbol, value));
			}
			return;
		}
		// a field moved out
		let places = self.places_of(value);
		if let Some(resource) = places.iter().find_map(|&place| self.resource_holder(place)) {
			self.report_resource_take(value, self.place_text(resource));
			return;
		}
		if !owned {
			let text = tree.text(value.index()).to_string();
			let name = tree.text(root.index()).to_string();
			let message = format!(
				"`{text}` can't be moved out: `{name}` isn't owned here (a reference, a loop variable or `self`); move the whole value instead"
			);
			let diagnostic =
				self.diagnostic(&crate::diagnostics::codes::advanced::MEM002, value, message);
			self.report_flow(diagnostic);
			return;
		}
		if !self.is_module_level(symbol) && self.refuse_moving_read(symbol, &places, value, true) {
			return;
		}
		for place in places {
			self.record_move(place, value);
			if !self
				.body
				.flow
				.moved_fields
				.iter()
				.any(|&(other, _)| other == place)
			{
				self.body.flow.moved_fields.push((place, value));
			}
		}
	}

	/// `MEM002` for each value moved out of a module-level value that code
	/// which may run later reads (`Walker::refuse_moving_read`), once the walk has
	/// seen every reader: the bodies of the module's functions are walked
	/// after the top-level code, and they live as long as the program.
	pub(crate) fn refuse_pinned_moves(&mut self) {
		let mut moved: Vec<NodeId> = self.a.moved_reads.iter().copied().collect();
		moved.sort_unstable();
		for value in moved {
			if let Some(Resolution::Local(symbol)) = self
				.field_chain_root(value)
				.map(|root| self.a.resolution(root))
				&& self.is_module_level(symbol)
			{
				let places = self.places_of(value);
				self.refuse_moving_read(symbol, &places, value, false);
			}
		}
	}

	/// `MEM002` when the move of `symbol`'s value, or of fields of it
	/// (`places`), at `value` takes what code that may run later still reads
	/// (`Walker::pin`): a value that can't be copied has no copy to leave it.
	/// `alive`: only a reader still alive at this point of the flow counts
	/// (its scope is open, its subscription not stopped). True when refused.
	pub(crate) fn refuse_moving_read(
		&mut self,
		symbol: SymbolId,
		places: &[PlaceId],
		value: NodeId,
		alive: bool,
	) -> bool {
		let readers = self
			.borrowing_read_later
			.get(&symbol)
			.cloned()
			.unwrap_or_default();
		let Some(reader) = readers.into_iter().find(|&reader| {
			(!alive || self.reader_alive(reader)) && self.reader_reads(reader, symbol, places)
		}) else {
			return false;
		};
		let text = self.tree.text(value.index()).to_string();
		let reader_text = match self.a.functions.get(&reader).map(|info| info.symbol) {
			Some(Some(function)) => format!(
				"the function `{}`",
				self.s
					.types
					.syms
					.resolve(self.a.symbols.symbol(function).name)
			),
			Some(None) => "a function".to_string(),
			None if matches!(self.view(reader), View::Do(_)) => "the started block".to_string(),
			None if self.a.watches.contains_key(&reader) => "the `watch` block".to_string(),
			None => "the `derived` value".to_string(),
		};
		let message = format!(
			"`{text}` can't be moved: {reader_text} (line {}) reads it and may run later, and it can't be copied: move it where nothing reads it afterwards",
			self.line_of(reader)
		);
		let diagnostic =
			self.diagnostic(&crate::diagnostics::codes::advanced::MEM002, value, message);
		self.report_flow(diagnostic);
		true
	}

	/// Whether a `watch` block or a `derived` value may still run here: it
	/// was given to a subscription (which may be kept elsewhere, and whose
	/// stop on every path the flow doesn't know), or the scope it is
	/// declared in is open.
	fn reader_alive(&self, reader: NodeId) -> bool {
		let watch = self.a.watches.get(&reader);
		if watch.is_some_and(|watch| watch.subscription) {
			return true;
		}
		let body = watch.map_or(reader, |watch| watch.body);
		let declared = (self.a.symbols.scope_of_owner(body))
			.and_then(|scope| self.a.symbols.scope(scope).parent);
		let mut scope = Some(self.body.scope);
		while scope.is_some() && scope != declared {
			scope = scope.and_then(|scope| self.a.symbols.scope(scope).parent);
		}
		declared.is_none() || scope.is_some()
	}

	/// Whether the code of `reader` may read one of `places` of `symbol`
	/// (`Walker::reader_places`, found once per reader).
	fn reader_reads(&mut self, reader: NodeId, symbol: SymbolId, places: &[PlaceId]) -> bool {
		let reads = match self.reader_places.remove(&reader) {
			Some(reads) => reads,
			None => self.reads_of(reader),
		};
		let read = reads.everything
			|| reads.owners.get(&symbol).is_some_and(|read| {
				read.as_ref().is_none_or(|read| {
					read.iter()
						.any(|&read| places.iter().any(|&moved| self.may_overlap(read, moved)))
				})
			});
		self.reader_places.insert(reader, reads);
		read
	}

	/// What the code of `reader` reads, in one walk: a name or a chain of
	/// fields of one reads its places, as places of the owners they designate
	/// (`Walker::owner_places`; the whole owners when they are not known); a
	/// function (a local function, a value of a function type) reads the
	/// owners its closures capture, whole; a function value whose closures
	/// are not known reads everything.
	fn reads_of(&mut self, reader: NodeId) -> ReaderReads {
		let mut reads = ReaderReads::default();
		let mut pending = vec![reader];
		while let Some(node) = pending.pop() {
			let Some(root) = self.field_chain_root(node) else {
				self.tree.nodes[node.index()]
					.for_each_child(|child| pending.push(NodeId::new(child)));
				continue;
			};
			let Resolution::Local(local) = self.a.resolution(root) else {
				continue;
			};
			match self.function_captures(node, local) {
				Some(captures) => {
					for capture in captures {
						for owner in self.owner_roots(capture) {
							reads.add(owner, &[]);
						}
					}
				}
				None => reads.everything = true,
			}
			let places = self.places_of(node);
			let mut owned: SmallVec<[PlaceId; 2]> = SmallVec::new();
			for &place in &places {
				let designated = self.owner_places(place);
				if designated.is_empty() {
					owned.clear();
					break;
				}
				owned.extend(designated);
			}
			if owned.is_empty() {
				for owner in self.owner_roots(local) {
					reads.add(owner, &[]);
				}
			}
			for place in owned {
				if let Some(owner) = self.place_symbol(place) {
					reads.add(owner, &[place]);
				}
			}
		}
		reads
	}

	/// The places of owners `place` designates: a place rooted at an alias
	/// (a `use`, a loop item, a `when … as` binding, a reference parameter)
	/// is the place the alias designates with the same steps after it, until
	/// the root is an owner. Empty when what an alias designates is not known.
	fn owner_places(&mut self, place: PlaceId) -> SmallVec<[PlaceId; 2]> {
		let mut owned = SmallVec::new();
		let mut pending: SmallVec<[PlaceId; 2]> = smallvec::smallvec![place];
		let mut visited: SmallVec<[SymbolId; 4]> = SmallVec::new();
		while let Some(place) = pending.pop() {
			// a reference parameter: its owner (references.rs)
			let place = self.canonical_reference_place(place);
			let Some(root) = self.place_symbol(place) else {
				return SmallVec::new();
			};
			let targets = match self.a.symbols.symbol(root).kind {
				SymbolKind::Use
				| SymbolKind::MutableUse
				| SymbolKind::LoopVariable { copy: false } => self.symbol_places(root),
				SymbolKind::PatternBinding => self
					.pattern_binding_places
					.get(&root)
					.cloned()
					.unwrap_or_default(),
				_ => {
					owned.push(self.without_payloads(place));
					continue;
				}
			};
			if visited.contains(&root) {
				return SmallVec::new();
			}
			visited.push(root);
			let steps = self.place_steps(place);
			let mut known = false;
			for target in targets {
				if self.place_symbol(target) == Some(root) {
					continue;
				}
				known = true;
				let mut target = target;
				for &step in &steps {
					target = self.places.child(target, step);
				}
				pending.push(target);
			}
			if !known {
				return SmallVec::new();
			}
		}
		owned
	}

	/// `place` without its union payload steps (`Step::Payload`, a `when`
	/// binding's place): a member's fields are the subject's own storage, so
	/// a move of `subject.field` reaches a read of `subject.Payload(member).field`.
	fn without_payloads(&mut self, place: PlaceId) -> PlaceId {
		let steps = self.place_steps(place);
		if !steps.iter().any(|step| matches!(step, Step::Payload(_))) {
			return place;
		}
		let mut stripped = self.places.root(self.places.get(place).root);
		for step in steps {
			if !matches!(step, Step::Payload(_)) {
				stripped = self.places.child(stripped, step);
			}
		}
		stripped
	}

	/// The locals reading `symbol` at `node` may run code over: what a local
	/// function or a function value's closures capture (none for any other
	/// value); `None` when those closures are not known.
	fn function_captures(&mut self, node: NodeId, symbol: SymbolId) -> Option<Vec<SymbolId>> {
		let data = self.a.symbols.symbol(symbol);
		if data.kind == SymbolKind::Function {
			let declaration = self.direct_function(symbol)?;
			return Some(self.a.functions.get(&declaration)?.captures.clone());
		}
		if !matches!(self.s.types.kind(data.ty), TypeKind::Function(_)) {
			return Some(Vec::new());
		}
		let origins = self.evaluated_origins(node);
		if origins.opaque {
			return None;
		}
		let captures = (origins.closures.iter())
			.filter_map(|closure| closure.callable.local())
			.filter_map(|closure| self.a.functions.get(&closure))
			.flat_map(|info| info.captures.iter().copied())
			.collect();
		Some(captures)
	}

	/// The name at the root of a place a value that can't be copied is taken
	/// from: a local written as a name or as a chain of its fields
	/// (parentheses included), the only places every engine gives up. Any
	/// other value is taken only when its origins say it is fresh (a literal,
	/// a call's owned result); one that designates storage is refused.
	fn taken_root(&mut self, value: NodeId) -> Option<NodeId> {
		if let Some(root) = self.field_chain_root(value) {
			return Some(root);
		}
		let places = self.places_of(value);
		let origins = self.evaluated_origins(value);
		if !places.is_empty()
			|| !origins.bounds.is_empty()
			|| origins.opaque
			|| self.borrowed_item(value)
		{
			self.report_designated_take(value, &places);
		} else if let Some(owner) = self.temporary_resource_holder(value) {
			self.report_resource_take(value, self.tree.text(owner.index()).to_string());
		}
		None
	}

	/// A fresh object has no place. Its destructor still needs every
	/// field, including through an optional chain.
	fn temporary_resource_holder(&self, mut value: NodeId) -> Option<NodeId> {
		loop {
			match self.view(value) {
				View::Access { target, members } | View::OptionalAccess { target, members } => {
					let path = std::iter::once(target).chain(members.iter());
					for holder in path.take(members.len()) {
						let types = &self.s.types;
						if types
							.union_members(&self.type_of(holder))
							.iter()
							.any(|&ty| types.is_resource(ty))
						{
							return Some(holder);
						}
					}
					value = target;
				}
				View::Try(inner) | View::Group(inner) => value = inner,
				_ => return None,
			}
		}
	}

	fn report_resource_take(&mut self, value: NodeId, name: String) {
		let text = self.tree.text(value.index());
		let message = format!(
			"`{text}` can't be moved out of `{name}`: its type has `destroy`, which uses every field; move the whole value instead"
		);
		self.report_flow(self.diagnostic(&MEM002, value, message));
	}

	/// An item is borrowed even when its temporary owner has no named
	/// place. An owning removal or an iterator producing a fresh item is not.
	fn borrowed_item(&self, mut node: NodeId) -> bool {
		while let View::Group(inner)
		| View::Try(inner)
		| View::Access { target: inner, .. }
		| View::OptionalAccess { target: inner, .. } = self.view(node)
		{
			node = inner;
		}
		matches!(self.view(node), View::Index { index, .. } if self.type_of(index) != TypeId::RANGE)
			|| (matches!(self.view(node), View::Call { .. })
				&& self.a.has_flags(node, crate::analysis::NodeFlags::PLACE))
			|| (matches!(element_view(&self.tree, &self.a, node), Some((_, false)))
				&& !is_temporary(&self.tree, &self.a, &self.s.types, node))
	}

	/// The name at the root of a name or of a chain of fields of one.
	fn field_chain_root(&self, value: NodeId) -> Option<NodeId> {
		let value = self.strip_groups(value);
		match self.view(value) {
			View::Name(_) => Some(value),
			View::Access { target, members }
				if members
					.iter()
					.all(|member| matches!(self.a.resolution(member), Resolution::Field(..))) =>
			{
				self.field_chain_root(target)
			}
			_ => None,
		}
	}

	/// `MEM002` for a value that can't be copied, taken from storage that
	/// can't give it up: an item of a collection (the message names its
	/// owning removal), an owned place reached through a value (a
	/// conditional target, an optional chain), or storage the function
	/// doesn't own.
	fn report_designated_take(&mut self, value: NodeId, places: &[PlaceId]) {
		let text = self.tree.text(value.index()).to_string();
		let message = if let View::Index { target, .. } = self.view(value)
			&& matches!(self.s.types.kind(self.type_of(target)), TypeKind::Tuple(_))
		{
			format!(
				"`{text}` can't be copied or moved out of this tuple yet. Move the whole tuple or store the items separately"
			)
		} else if let Some(collection) = places.iter().find_map(|&place| self.collection_of(place))
		{
			let name = self.place_text(collection);
			let kind = self.place_type(collection).map(|ty| self.s.types.kind(ty));
			let removal = match kind {
				Some(TypeKind::Collection(CollKind::Array | CollKind::GrowingArray, ..)) => {
					format!("take it out with `{name}.take(index)` or `{name}.pop()`")
				}
				Some(TypeKind::Collection(CollKind::Map | CollKind::GrowingMap, ..)) => {
					format!("take it out with `{name}.take(key)`")
				}
				Some(TypeKind::Collection(CollKind::Set | CollKind::GrowingSet, ..)) => {
					format!("take it out with `{name}.take(value)`")
				}
				Some(TypeKind::Collection(
					CollKind::Pool
					| CollKind::GrowingPool
					| CollKind::Columnar
					| CollKind::GrowingColumnar,
					..,
				)) => format!("take it out with `{name}.take(…)`"),
				_ => "build a new value".to_string(),
			};
			format!(
				"`{text}` can't be moved out of `{name}`: its value can't be copied, and a collection can't keep a hole; {removal}, or move the whole collection"
			)
		} else if let Some(symbol) = places
			.iter()
			.filter_map(|&place| self.place_symbol(place))
			.find(|&symbol| self.is_outer_value(symbol))
		{
			let name = self.a.symbols.symbol(symbol).name;
			let captured = !self.is_module_level(symbol);
			Self::outer_value_take(&text, self.s.types.syms.resolve(name), captured)
		} else if let [place, ..] = places
			&& places.iter().all(|&place| {
				self.place_symbol(place)
					.is_some_and(|symbol| self.owns(symbol))
			}) {
			let name = self.place_text(*place);
			format!(
				"`{text}` reaches `{name}` through a conditional or an optional chain, which can't give it up: its value can't be copied; take it where it is written directly: `if … {{ {name} }} else {{ … }}`, or `when … is {{ none => …; else => {name} }}`"
			)
		} else {
			format!(
				"`{text}` designates storage this function doesn't own, and its value can't be copied: take it out of its owner with an owning removal (`take`, `pop`), or move the owner"
			)
		};
		let diagnostic =
			self.diagnostic(&crate::diagnostics::codes::advanced::MEM002, value, message);
		self.report_flow(diagnostic);
	}

	/// The collection above the outermost item a place goes through.
	fn collection_of(&self, place: PlaceId) -> Option<PlaceId> {
		let mut collection = None;
		let mut current = place;
		while let Place {
			parent: Some(parent),
			step: Some(step),
			..
		} = self.places.get(current)
		{
			if !matches!(step, Step::Field(_) | Step::Payload(_)) {
				collection = Some(parent);
			}
			current = parent;
		}
		collection
	}

	/// The value with `destroy` above a place, if one holds it: it can't
	/// give a field up.
	fn resource_holder(&self, place: PlaceId) -> Option<PlaceId> {
		let mut current = self.places.get(place).parent;
		while let Some(holder) = current {
			if self
				.place_type(holder)
				.is_some_and(|ty| self.s.types.is_resource(ty))
			{
				return Some(holder);
			}
			current = self.places.get(holder).parent;
		}
		None
	}

	/// The message of a take from a value declared outside the function: a
	/// module-level value, or a local of the code around it (`captured`).
	fn outer_value_take(text: &str, name: &str, captured: bool) -> String {
		if captured {
			format!(
				"`{text}` can't be taken: `{name}` belongs to the code around this function, which still owns it, and a function (a lambda, a started or reactive body) may run again; take it where it is declared, or give it as an argument"
			)
		} else {
			format!(
				"`{text}` can't be taken: `{name}` is a module-level value, which no function can take from; `take` it from a collection, or keep it and pass a reference"
			)
		}
	}

	/// A value declared outside the function being walked, which it can't
	/// take: a module-level value seen from a function (a test's locals are
	/// not), or a local of the code around it, captured by a local function,
	/// a lambda, a started block or a reactive body. Every call, every run
	/// would take the same one, and the code around it still owns it.
	pub(crate) fn is_outer_value(&self, symbol: SymbolId) -> bool {
		let Some(function) = self.body.functions.last() else {
			return false;
		};
		let mut scope = Some(self.a.symbols.symbol(symbol).scope);
		while let Some(id) = scope {
			if id == function.scope {
				return false;
			}
			scope = self.a.symbols.scope(id).parent;
		}
		true
	}

	/// Whether the function owns a local: a `let`, a `mutable`, or a
	/// parameter its type makes the function consume.
	fn owns(&self, symbol: SymbolId) -> bool {
		if self.is_outer_value(symbol) {
			return false;
		}
		let symbol = self.a.symbols.symbol(symbol);
		match symbol.kind {
			SymbolKind::Let | SymbolKind::Mutable => true,
			SymbolKind::Parameter { .. } => symbol.is_consumed_parameter(&self.s.types),
			_ => false,
		}
	}

	/// `MEM002` when an access reads a field moved out of its local, or
	/// below one (flow part; `written`: the whole access is assigned, which
	/// gives the field a value again).
	pub(crate) fn check_moved_fields(&mut self, n: NodeId, target: NodeId, written: bool) {
		if self.body.flow.moved_fields.is_empty() || !self.body.flow.reachable {
			return;
		}
		let tree = std::sync::Arc::clone(&self.tree);
		let View::Access { members, .. } = syntax::view(&tree, n) else {
			return;
		};
		for mut place in self.places_of(target) {
			let count = members.len();
			for (position, member) in members.iter().enumerate() {
				let Some(next) = self.member_step(place, member) else {
					return;
				};
				place = next;
				if written && position + 1 == count {
					return;
				}
				if let Some(&(_, at)) = self
					.body
					.flow
					.moved_fields
					.iter()
					.find(|&&(other, _)| other == place)
				{
					let text = tree.text(n.index()).to_string();
					let line = self.line_of(at);
					let message = format!(
						"`{}` was moved out on line {line}: assign it again before using `{text}`",
						tree.text(at.index())
					);
					let diagnostic =
						self.diagnostic(&crate::diagnostics::codes::advanced::MEM002, n, message);
					self.report_flow(diagnostic);
					return;
				}
			}
		}
	}

	/// A field assigned again (`holder.task = …`), or its local as a whole:
	/// its moved fields are back.
	pub(crate) fn restore_moved_fields(&mut self, target: NodeId) {
		if self.body.flow.moved_fields.is_empty() {
			return;
		}
		let targets = self.places_of(target);
		if targets.is_empty() {
			return;
		}
		let places = std::mem::take(&mut self.body.flow.moved_fields);
		let kept = places
			.into_iter()
			.filter(|&(moved, _)| {
				!targets
					.iter()
					.all(|&place| self.places.is_at_or_below(moved, place))
			})
			.collect();
		self.body.flow.moved_fields = kept;
	}

	/// The node at which a field of `symbol` was moved out, if one was.
	pub(crate) fn moved_field_of(&self, symbol: SymbolId) -> Option<NodeId> {
		self.body
			.flow
			.moved_fields
			.iter()
			.find(|&&(place, _)| self.place_symbol(place) == Some(symbol))
			.map(|&(_, at)| at)
	}
}
