//! Type expressions: the type an expression node denotes in type position
//! (annotations, `type` declarations, `is`). Its own small dispatch over
//! `View`, separate from value-mode `check`. Each node gets `TYPE_EXPR` and,
//! as its type, the type it denotes.

use std::sync::Arc;

use ethnum::I256;

use crate::analysis::NodeFlags;
use crate::builtins;
use crate::check::Walker;
use crate::diagnostics::codes::analyzer::AN001;
use crate::diagnostics::codes::types::{CL020, FN028, GN019, GN030, TY003, TY007, TY008, TY040};
use crate::diagnostics::codes::values::{E_DECL_9, E_NUM_13};
use crate::ids::{NodeId, TypeId};
use crate::symbols::{Resolution, SymbolKind};
use crate::syntax::{self, Name, NodeList, SignatureView, View};
use crate::types::{CollKind, FieldFlags, FnSig, IntType, ParamSig, TypeFlags, TypeKind};

impl Walker<'_> {
	/// The type written for a parameter (of a function, a lambda or a
	/// function type): it may be a generic function type, whose value is then
	/// known wherever the function is compiled (generics page, "Where a
	/// generic function type is written").
	pub(super) fn check_parameter_type(&mut self, n: NodeId) -> TypeId {
		self.parameter_type = true;
		let ty = self.check_reference_type_expr(n);
		self.parameter_type = false;
		ty
	}

	/// Only a whole parameter/result/use annotation may erase a reference to
	/// its runtime item type. A reference nested in that item is still storage.
	pub(super) fn check_reference_type_expr(&mut self, n: NodeId) -> TypeId {
		let mut node = n;
		loop {
			match self.view(node) {
				View::Group(inner) | View::Optional(inner) => node = inner,
				View::RefType { .. } => {
					self.borrowed_type_nodes.insert(node);
					break;
				}
				_ => break,
			}
		}
		self.check_owned_type_expr(n)
	}

	pub(super) fn check_owned_type_expr(&mut self, n: NodeId) -> TypeId {
		let saved = self.type_expression_root.take();
		let ty = self.check_type_expr(n);
		self.type_expression_root = saved;
		ty
	}

	/// The type a type expression denotes.
	pub fn check_type_expr(&mut self, n: NodeId) -> TypeId {
		let root = self.type_expression_root.is_none();
		if root {
			self.type_expression_root = Some(n);
		}
		let ty = self.type_expr_inner(n);
		if root {
			self.type_expression_root = None;
			let mut whole = n;
			while let View::Group(inner) | View::Optional(inner) = self.view(whole) {
				whole = inner;
			}
			if self.borrowed_type_nodes.contains(&whole) {
				if let View::RefType { item, .. } = self.view(whole) {
					self.check_reference_annotation(item);
				}
			} else if !matches!(self.s.types.kind(ty), TypeKind::Sync(..)) {
				self.check_reference_annotation(n);
			}
		}
		ty
	}

	fn type_expr_inner(&mut self, n: NodeId) -> TypeId {
		let tree = Arc::clone(&self.tree);
		// only the type written right after a parameter's name: not its parts
		let parameter_type = std::mem::take(&mut self.parameter_type);
		let method_type = std::mem::take(&mut self.method_type);
		let ty = match syntax::view(&tree, n) {
			View::Name(name) => self.memo(n, |w| w.type_name(n, name)),
			View::Group(inner) => {
				let ty = self.check_type_expr(inner);
				self.memo(n, |_| ty)
			}
			View::Optional(inner) => {
				let inner_ty = self.check_type_expr(inner);
				self.memo(n, |w| w.optional_type(inner, inner_ty))
			}
			View::Call { callee, arguments } => self.type_application(n, callee, arguments),
			// `Task(T) throws E` (tasks.rs)
			View::Throws { signature, errors } if self.is_task_application(signature) => {
				let errors = self.check_type_expr(errors);
				let View::Call { callee, arguments } = syntax::view(&tree, signature) else {
					return TypeId::UNKNOWN;
				};
				self.check_generic_brackets(signature);
				let ty = self.task_type_expr(signature, callee, arguments, errors);
				self.set_flag(signature, NodeFlags::TYPE_EXPR);
				self.memo(n, |_| ty)
			}
			View::Lambda { signature, body } => {
				self.function_type_expr(n, signature, body, parameter_type)
			}
			// literal types (types brief §3.1.2)
			View::Integer(value) => self.memo(n, |w| w.s.types.int_literal(value)),
			View::String(text) => self.memo(n, |w| w.s.types.string_literal(text)),
			View::Boolean(value) => self.memo(n, |w| w.s.types.bool_literal(value)),
			View::Float(value) => self.memo(n, |w| {
				w.s.types.float_literal(crate::types::FloatBits::F64, value)
			}),
			View::None => self.memo(n, |_| TypeId::NONE),
			View::ErrorType => self.memo(n, |_| TypeId::ERROR),
			View::Union { operands } => self.union_type_expr(n, operands),
			View::Arithmetic {
				op: crate::syntax::ArithOp::Subtract,
				operands,
			} => self.type_difference(n, operands),
			View::Object { items } => self.memo(n, |w| w.anonymous_object_type(items)),
			// `Fields { read, write }` (fields.rs)
			View::TypedObject { target, members }
				if matches!(syntax::view(&tree, target), View::Name(name)
					if tree.name(name) == "Fields" && !self.is_declared(name)) =>
			{
				self.set_flag(target, NodeFlags::TYPE_EXPR);
				self.fields_type_expr(n, members)
			}
			View::Access { target, members } => self.type_path(n, target, members),
			// `(A, B)`, `()`: tuples.rs
			View::Tuple { items } => self.tuple_type(n, items),
			// `(): (UInt64, Integer) => …`: the parser reads a return type in
			// parentheses before `=>` like parameters
			View::Parameters { items }
				if items.len() >= 2
					&& items
						.iter()
						.all(|item| !matches!(self.view(item), View::Assignment { .. })) =>
			{
				self.tuple_type(n, items)
			}
			View::EmptyGroup => self.memo(n, |w| w.unit_tuple(n)),
			// `T in c`: a reference to an element of `c` (relations.rs, references.rs)
			View::RefType { item, .. } => {
				let ty = self.check_type_expr(item);
				self.relations.reference_types.insert(n);
				self.memo(n, |_| ty)
			}
			View::Error => TypeId::UNKNOWN,
			// the logic of a type function (type_logic.rs)
			View::If { .. } | View::When { .. } | View::Do(_) => self.check_type_logic(n),
			_ => self.unsupported(n, "this type expression"),
		};
		if !method_type {
			self.check_value_type(n, ty);
		}
		self.set_flag(n, NodeFlags::TYPE_EXPR);
		ty
	}

	/// `GN019`: a type that requires a method is a constraint only, not the
	/// type of a value (generics page, "Constraints").
	pub(super) fn check_value_type(&mut self, n: NodeId, ty: TypeId) {
		let object = self.s.types.unfold(ty);
		if !matches!(self.s.types.kind(object), TypeKind::Object(_)) {
			return;
		}
		let Some(method) = (self.s.types.fields_of(object).iter())
			.find(|field| field.flags.contains(FieldFlags::METHOD))
		else {
			return;
		};
		if self.reported_once.insert((n, "GN019")) {
			let shown = self.display(ty);
			let message = format!(
				"`{shown}` requires the method `{}`: a type that requires a method is a constraint, not the type of a value. Give it to a generic parameter, ex: `<Item: {shown}>`, and write `Item` here",
				self.s.types.syms.resolve(method.name)
			);
			let diagnostic = self.diagnostic(&GN019, n, message);
			self.report(diagnostic);
		}
	}

	/// A type name: a local `type`, then the prelude (`TY007` otherwise).
	fn type_name(&mut self, n: NodeId, name: Name) -> TypeId {
		if name.is_empty() {
			return TypeId::UNKNOWN;
		}
		let tree = Arc::clone(&self.tree);
		let text = tree.name(name);
		let sym = self.s.types.syms.intern(text);
		if let Some(symbol) = self.a.symbols.lookup(self.body.scope, sym) {
			self.set_resolution(n, Resolution::Local(symbol));
			match self.a.symbols.symbol(symbol).kind {
				SymbolKind::Type => {
					let ty = self.symbol_type(symbol, n);
					if self.missing_type_arguments(n, symbol) {
						return TypeId::UNKNOWN;
					}
					return ty;
				}
				SymbolKind::TypeParameter => return self.symbol_type(symbol, n),
				// A `static` value can denote its well-formed literal type.
				SymbolKind::Static => {
					let ty = self.symbol_type(symbol, n);
					let value = self
						.a
						.static_values
						.get(&symbol)
						.cloned()
						.or_else(|| self.external_static(symbol));
					if matches!(value, Some(fa_interpreter::Value::String(text)) if !text.is_well_formed())
					{
						let diagnostic =
							self.diagnostic(&TY008, n, super::schemas::LONE_SURROGATE_TYPE);
						self.report(diagnostic);
						return TypeId::UNKNOWN;
					}
					return if self.s.types.is_literal(ty) {
						ty
					} else {
						TypeId::UNKNOWN
					};
				}
				_ => {}
			}
			let diagnostic = self.diagnostic(
				&TY008,
				n,
				format!("`{text}` is a value, not a type: write its type, or `Type<{text}>`"),
			);
			self.report(diagnostic);
			return TypeId::UNKNOWN;
		}
		// `CString`, `Pointer` without its argument (foreign.rs)
		if let Some(ty) = self.foreign_type_name(n, text) {
			return ty;
		}
		if let Some(builtin) = self.lookup_builtin(text) {
			self.set_resolution(n, Resolution::Builtin(builtin));
			if let Some(ty) = builtins::denoted_type(&mut self.s.types, builtin) {
				return ty;
			}
		}
		if text == "Self"
			&& let Some((ty, _)) = self.self_type(self.body.scope)
		{
			return ty;
		}
		if text == "None" {
			return TypeId::NONE;
		}
		if let Some(kind) = collection_kind(text) {
			let message = if kind == CollKind::InlineArray {
				"`InlineArray` needs its item type and capacity, ex: `InlineArray<Integer, 4>`"
					.to_string()
			} else if matches!(kind, CollKind::Map | CollKind::GrowingMap) {
				format!(
					"`{text}` needs the type of its keys and of its values, ex: `{text}(String, Integer)`"
				)
			} else {
				format!("`{text}` needs the type of its items, ex: `{text}(Integer)`")
			};
			let diagnostic = self.diagnostic(&TY003, n, message);
			self.report(diagnostic);
			return TypeId::UNKNOWN;
		}
		if is_later_prelude_name(text) {
			let message = format!("`{text}` is not supported yet by the analyzer");
			let diagnostic = self.diagnostic(&AN001, n, message);
			self.report(diagnostic);
			return TypeId::UNKNOWN;
		}
		// `Mutex` without `use { Mutex } = std.concurrency` (std_library.rs)
		if self.report_std_name(n, text) {
			return TypeId::UNKNOWN;
		}
		let diagnostic = self.diagnostic(&TY007, n, if text == "Character" { "`Character` is no longer a type: use `String` for text, including a single code unit or code point".to_string() } else { format!("`{text}` is not a type") });
		self.report(diagnostic);
		TypeId::UNKNOWN
	}

	/// `Array(Item)`, `Set(Item)`, `Map(Key, Value)` and their growing
	/// counterparts: the built-in collections (types brief §5.1–§5.4). The
	/// elements of a set and the keys of a map need `==` (`CL020`).
	fn collection_type(
		&mut self,
		n: NodeId,
		callee: NodeId,
		kind: CollKind,
		arguments: NodeList<'_>,
	) -> TypeId {
		if kind == CollKind::InlineArray {
			return self.inline_array_type(n, callee, arguments);
		}
		let is_map = matches!(kind, CollKind::Map | CollKind::GrowingMap);
		let types: Vec<TypeId> = arguments
			.iter()
			.map(|argument| self.check_type_expr(argument))
			.collect();
		self.set_flag(callee, NodeFlags::TYPE_EXPR);
		let ty = self.memo(n, |w| {
			let name = kind.name();
			let (item, key) = match (is_map, types.as_slice()) {
				(false, &[item]) => (item, TypeId::NONE),
				(true, &[key, value]) => (value, key),
				_ => {
					let message = if is_map {
						format!(
							"`{name}` takes the type of its keys and of its values, ex: `{name}(String, Integer)`"
						)
					} else {
						format!("`{name}` takes the type of its items, ex: `{name}(Integer)`")
					};
					let diagnostic = w.diagnostic(&TY003, n, message);
					w.report(diagnostic);
					return TypeId::UNKNOWN;
				}
			};
			if item == TypeId::VOID || key == TypeId::VOID {
				let message = format!("`Void` is not a value type: a `{name}` can't hold it");
				let diagnostic = w.diagnostic(&E_DECL_9, n, message);
				w.report(diagnostic);
				return TypeId::UNKNOWN;
			}
			let hashed = match kind {
				CollKind::Set | CollKind::GrowingSet => Some(("element", item)),
				_ if is_map => Some(("key", key)),
				_ => None,
			};
			if let Some((what, hashed)) = hashed {
				w.check_comparable_element(n, kind, what, hashed);
			}
			w.check_stored_iterator_type(n, item, "stored in a collection");
			// the elements of a columnar are objects: one column per field (CL021)
			if matches!(
				kind,
				CollKind::Columnar | CollKind::GrowingColumnar | CollKind::OrderedColumnar
			) && !w.s.types.is_recovering(item)
				&& !w.s.types.flags(item).contains(TypeFlags::HAS_PARAM)
				&& !matches!(w.s.types.kind(item), TypeKind::Object(_))
			{
				let message = format!(
					"a `{}` stores one column per field: its elements are objects, not `{}`; use a `Pool` or an `Array`",
					kind.name(),
					w.display(item)
				);
				let diagnostic =
					w.diagnostic(&crate::diagnostics::codes::types::CL021, n, message);
				w.report(diagnostic);
			}
			w.s.types.collection(kind, item, key)
		});
		self.memo(callee, |_| ty)
	}

	/// `CL020`: a set element or a map key needs `==` (D17). Type part.
	pub(super) fn check_comparable_element(
		&mut self,
		n: NodeId,
		kind: CollKind,
		what: &str,
		ty: TypeId,
	) {
		let flags = self.s.types.flags(ty);
		if flags.intersects(TypeFlags::HAS_PARAM | TypeFlags::HAS_UNKNOWN)
			|| flags.contains(TypeFlags::COMPARABLE)
		{
			return;
		}
		let message = format!(
			"a `{}` {what} needs `==`, but a `{}` can't be compared (it contains a function, an iterator or a task)",
			kind.name(),
			self.display(ty)
		);
		let diagnostic = self.diagnostic(&CL020, n, message);
		self.report(diagnostic);
	}

	/// `T?`. `Void?` is `E-DECL-9` (`Void` is not a value).
	fn optional_type(&mut self, inner: NodeId, inner_ty: TypeId) -> TypeId {
		if inner_ty == TypeId::VOID {
			let diagnostic = self.diagnostic(
				&crate::diagnostics::codes::values::E_OPT_9,
				inner,
				"`Void` is not a value type: it can't be optional",
			);
			self.report(diagnostic);
			return TypeId::UNKNOWN;
		}
		self.s.types.optional(inner_ty)
	}

	/// `Name(arguments)` in a type: a ranged integer type,
	/// `Integer(min = 0, max = 10)`, `Int8(min = 0)` (values brief §6.2). Generic
	/// applications (`Array(Integer)`) come with collections and generics.
	fn type_application(&mut self, n: NodeId, callee: NodeId, arguments: NodeList<'_>) -> TypeId {
		self.check_generic_brackets(n);
		let tree = Arc::clone(&self.tree);
		// `std.concurrency.Mutex(T)` (std_library.rs)
		if let Some(builtin) = self.std_qualified(callee)
			&& let Some(kind) = crate::types::SyncKind::from_name(builtins::get(builtin).path)
				.filter(|kind| kind.is_generic())
		{
			return self.sync_type_application(n, callee, kind, arguments);
		}
		let base = match syntax::view(&tree, callee) {
			View::Name(name)
				if collection_kind(tree.name(name)).is_some() && !self.is_declared(name) =>
			{
				let kind = collection_kind(tree.name(name)).expect("a collection");
				return self.collection_type(n, callee, kind, arguments);
			}
			// `TypeFromSchema(schema)` (schemas.rs)
			View::Name(name) if tree.name(name) == "TypeFromSchema" && !self.is_declared(name) => {
				return self.type_from_schema(n, callee, arguments);
			}
			View::Name(name) if tree.name(name) == "Type" && !self.is_declared(name) => {
				return self.type_of_value(n, callee, arguments);
			}
			// `Pointer(T)`, `CArray(T, n)` (foreign.rs)
			View::Name(name)
				if matches!(tree.name(name), "Pointer" | "CArray") && !self.is_declared(name) =>
			{
				return self.foreign_type_application(n, callee, tree.name(name), arguments);
			}
			// `Mutex(T)`, `Channel(T)` (concurrency.rs)
			View::Name(name)
				if crate::types::SyncKind::from_name(tree.name(name))
					.is_some_and(crate::types::SyncKind::is_generic)
					&& !self.is_declared(name)
					&& self.std_name_visible(tree.name(name)) =>
			{
				let kind = crate::types::SyncKind::from_name(tree.name(name)).expect("a kind");
				return self.sync_type_application(n, callee, kind, arguments);
			}
			View::Name(name)
				if !self.is_declared(name)
					&& let Some(ty) =
						self.builtin_type_function(n, callee, tree.name(name), arguments) =>
			{
				return ty;
			}
			// `Task(T)` (tasks.rs)
			View::Name(name) if tree.name(name) == "Task" && !self.is_declared(name) => {
				return self.task_type_expr(n, callee, arguments, TypeId::NEVER);
			}
			View::Name(name) if tree.name(name) == "Tuple" && !self.is_declared(name) => {
				self.set_flag(callee, NodeFlags::TYPE_EXPR);
				return self.tuple_type(n, arguments);
			}
			View::Name(name)
				if tree.name(name) == "Iterator"
					&& !self.is_declared(name)
					&& arguments.len() == 1 =>
			{
				// `Iterator(T)`: what `values()` gives (iterators.rs)
				self.set_flag(callee, NodeFlags::TYPE_EXPR);
				let inner = arguments.first().expect("one argument");
				let item = self.check_type_expr(inner);
				return self.memo(n, |w| w.s.types.iterator(item));
			}
			View::Name(name)
				if tree.name(name) == "Optional"
					&& !self.is_declared(name)
					&& arguments.len() == 1 =>
			{
				// `Optional(T)` is `T?`
				self.set_flag(callee, NodeFlags::TYPE_EXPR);
				let inner = arguments.first().expect("one argument");
				let inner_ty = self.check_type_expr(inner);
				return self.memo(n, |w| w.optional_type(inner, inner_ty));
			}
			View::Name(name) => {
				// a generic type of this file: `Point(Float)`
				let sym = self.s.types.syms.intern(tree.name(name));
				if let Some(symbol) = self.a.symbols.lookup(self.body.scope, sym)
					&& self.a.symbols.symbol(symbol).kind == SymbolKind::Type
					&& {
						// analyzed first: its parameters are known then
						self.symbol_type(symbol, callee);
						self.type_generics(symbol).is_some()
					} {
					self.set_resolution(callee, crate::symbols::Resolution::Local(symbol));
					self.set_flag(callee, NodeFlags::TYPE_EXPR);
					return self.generic_type_application(n, symbol, arguments);
				}
				self.check_type_expr(callee)
			}
			// a generic type of another file: `library.Pair<Integer, String>`
			View::Access { target, members } => {
				if let Some(namespace) = self.namespace_target(target)
					&& let Some(symbol) = self.module_type_symbol(target, namespace, members)
					&& self.type_generics(symbol).is_some()
				{
					return self.generic_type_application(n, symbol, arguments);
				}
				self.check_type_expr(callee)
			}
			_ => return self.unsupported(n, "this type expression"),
		};
		if self.s.types.is_recovering(base) {
			return self.memo(n, |_| TypeId::UNKNOWN);
		}
		match self.s.types.as_int(base).copied() {
			Some(int) if int.is_full() => self.memo(n, |w| w.ranged_integer(n, int, arguments)),
			_ => self.unsupported(n, "this generic type"),
		}
	}

	/// `Integer(min = …, max = …)`: the bounds must be constant integers within
	/// the storage's range, with `min <= max` (`E-NUM-13` otherwise). Type part.
	fn ranged_integer(&mut self, n: NodeId, full: IntType, arguments: NodeList<'_>) -> TypeId {
		let tree = Arc::clone(&self.tree);
		let storage = full.storage.name();
		let (mut min, mut max) = (full.min, full.max);
		let mut valid = true;
		for argument in arguments.iter() {
			self.set_flag(argument, NodeFlags::TYPE_EXPR);
			let bound = match syntax::view(&tree, argument) {
				View::Assignment {
					target,
					annotation: None,
					value: Some(value),
				} => match syntax::view(&tree, target) {
					View::Name(name) if matches!(tree.name(name), "min" | "max") => {
						let constant = self.constant_integer(value);
						if constant.is_none() {
							let diagnostic = self.diagnostic(
								&E_NUM_13,
								value,
								"a bound of an integer type is a constant integer, ex: `Integer<min = 0, max = 10>`",
							);
							self.report(diagnostic);
						}
						constant.map(|value| (tree.name(name) == "min", value))
					}
					_ => None,
				},
				_ => None,
			};
			let Some((is_min, value)) = bound else {
				valid = false;
				let diagnostic = self.diagnostic(
					&E_NUM_13,
					argument,
					format!(
						"an integer type takes the named bounds `min` and `max`, ex: `{storage}(min = 0, max = 10)`"
					),
				);
				self.report(diagnostic);
				continue;
			};
			if !full.interval().contains(value) {
				valid = false;
				let diagnostic = self.diagnostic(
					&E_NUM_13,
					argument,
					format!(
						"{value} is out of the range of `{storage}` ({}..={})",
						full.min, full.max
					),
				);
				self.report(diagnostic);
			} else if is_min {
				min = value;
			} else {
				max = value;
			}
		}
		if valid && min > max {
			valid = false;
			let diagnostic = self.diagnostic(
				&E_NUM_13,
				n,
				format!("`min` ({min}) is greater than `max` ({max}): this type has no value"),
			);
			self.report(diagnostic);
		}
		if !valid {
			return TypeId::UNKNOWN;
		}
		self.s.types.int_range(min, max, full.storage)
	}

	/// The value of a constant integer expression: a literal, possibly negated
	/// or in parentheses.
	pub(super) fn constant_integer(&self, n: NodeId) -> Option<I256> {
		match self.view(n) {
			View::Integer(value) => Some(value),
			View::Negate(inner) => self.constant_integer(inner).map(|value| -value),
			View::Group(inner) => self.constant_integer(inner),
			_ => None,
		}
	}

	/// A function type `(a: Integer, b: Integer) => Integer`: the body is the
	/// return type. Parameter names are not part of the type. `throws`,
	/// `requires` and effects in function types come with effects.
	fn function_type_expr(
		&mut self,
		n: NodeId,
		signature: SignatureView<'_>,
		body: NodeId,
		parameter_type: bool,
	) -> TypeId {
		// `<T>(value: T) => T`: a generic function type, whose parameters are
		// declared in a scope of its own
		if !signature.generics.is_empty() {
			if !parameter_type {
				return self.memo(n, |w| {
					let diagnostic = w.diagnostic(
						&GN030,
						n,
						"a value of a generic function type must be known at compile time: only a parameter can have this type, and it is given a named function or a lambda",
					);
					w.report(diagnostic);
					TypeId::UNKNOWN
				});
			}
			let saved = self.body.scope;
			let generics = self.declare_generics(n, "this function type", signature.generics);
			// its body is unknown: it may copy each (copied_params.rs)
			let line = self.line_of(n) as u32;
			for &param in &generics {
				self.copied_params.entry(param).or_insert(line);
				self.framed_params.entry(param).or_insert(line);
			}
			let ty = self.function_type_expr_with(n, signature, body, &generics);
			self.body.scope = saved;
			return ty;
		}
		self.function_type_expr_with(n, signature, body, &[])
	}

	/// A function type whose generic parameters (if any) are declared.
	fn function_type_expr_with(
		&mut self,
		n: NodeId,
		signature: SignatureView<'_>,
		body: NodeId,
		generics: &[crate::ids::ParamId],
	) -> TypeId {
		let parent = self.body.scope;
		let scope = self
			.a
			.symbols
			.scope_for(n, Some(parent), crate::symbols::ScopeKind::Function);
		self.body.scope = scope;
		let ty = self.function_type_expr_in_scope(n, signature, body, generics);
		self.body.scope = parent;
		ty
	}

	fn function_type_expr_in_scope(
		&mut self,
		n: NodeId,
		signature: SignatureView<'_>,
		body: NodeId,
		generics: &[crate::ids::ParamId],
	) -> TypeId {
		if generics
			.iter()
			.any(|&param| self.s.types.param(param).value)
		{
			return self.unsupported(n, "a compile-time value parameter of a function type");
		}
		let tree = Arc::clone(&self.tree);
		// `(…) => R throws E mutates p`: the clauses wrap the return type
		let mut body = body;
		let mut written_throws = signature.throws;
		let mut mutated_paths: Vec<NodeId> = Vec::new();
		let mut unsupported_clause = false;
		loop {
			match syntax::view(&tree, body) {
				View::Throws { signature, errors } => {
					written_throws = Some(errors);
					body = signature;
				}
				View::Effect {
					signature,
					kind: fa_parser::nodes::EffectKind::Mutates,
					paths,
				} => {
					mutated_paths.extend(paths.iter());
					body = signature;
				}
				View::Effect { signature, .. } | View::Requires { signature, .. } => {
					unsupported_clause = true;
					body = signature;
				}
				_ => break,
			}
		}
		let mut param_names: Vec<Option<&str>> = Vec::with_capacity(signature.parameters.len());
		let mut params = Vec::with_capacity(signature.parameters.len());
		for (index, parameter) in signature.parameters.iter().enumerate() {
			self.set_flag(parameter, NodeFlags::TYPE_EXPR);
			if let View::Assignment { value: Some(_), .. } = self.view(parameter) {
				let diagnostic = self.diagnostic(&crate::diagnostics::codes::types::FN030, parameter,
					"a function type cannot declare a default: put the default on a named function, or pass this argument explicitly through the function value");
				self.report(diagnostic);
			}
			// `(self) => String`: a method required by a structural type; the
			// type is the method without its receiver (FieldFlags::METHOD)
			if index == 0 && is_self_parameter(&tree, parameter) {
				continue;
			}
			// `values` of `...values: Counter`: a variadic parameter is named too
			let name = match syntax::view(&tree, parameter) {
				View::Assignment { target, .. } => match syntax::view(&tree, target) {
					View::Spread(inner) => syntax::view(&tree, inner),
					target => target,
				},
				_ => View::Error,
			};
			let name = if let View::Name(name) = name {
				Some(name)
			} else {
				None
			};
			param_names.push(name.map(|name| tree.name(name)));
			let (variadic, ty) = match syntax::view(&tree, parameter) {
				View::Assignment {
					target,
					annotation: Some(annotation),
					..
				} => (
					matches!(syntax::view(&tree, target), View::Spread(_)),
					self.check_parameter_type(annotation),
				),
				// `(Integer) => Integer`: an unnamed parameter is its type
				_ => (false, self.check_parameter_type(parameter)),
			};
			if variadic && index + 1 != signature.parameters.len() {
				self.memo(parameter, |w| {
					let diagnostic =
						w.diagnostic(&FN028, parameter, "a variadic parameter is the last one");
					w.report(diagnostic);
					TypeId::UNKNOWN
				});
			}
			let annotation = match self.view(parameter) {
				View::Assignment { annotation, .. } => annotation,
				_ => None,
			};
			let reference = annotation.and_then(|annotation| self.reference_contract(annotation));
			if reference.is_none()
				&& let Some(annotation) = annotation
			{
				self.check_reference_annotation(annotation);
			}
			let ty = if variadic { self.s.types.array(ty) } else { ty };
			if let Some(name) = name {
				let symbol = self.declare(
					parameter,
					name,
					crate::symbols::SymbolKind::Parameter {
						index: params.len() as u16,
						borrowed: false,
					},
				);
				let entry = self.a.symbols.symbol_mut(symbol);
				entry.ty = ty;
				entry.state = crate::symbols::DeclState::Done;
			}
			params.push(ParamSig {
				reference,
				ty,
				variadic,
				callback: false,
				borrowed: false,
			});
		}
		let ret = self.check_reference_type_expr(body);
		let reference = self.reference_contract(body);
		let throws = written_throws.map_or(TypeId::NEVER, |errors| self.check_type_expr(errors));
		let unsupported = unsupported_clause
			|| !signature.requires.is_empty()
			|| !signature.mutates.is_empty()
			|| !signature.invalidates.is_empty();
		if unsupported {
			return self.unsupported(n, "these effects in function types");
		}
		// `mutates out.text`: the paths of a declaration, from the type's own
		// parameters, matched by position
		for &path in &mutated_paths {
			if !path_root_name(&tree, path).is_some_and(|root| param_names.contains(&Some(root))) {
				return self.unsupported(path, "this path in a function type");
			}
		}
		let effects = self.declared_effects(n, &mutated_paths, &[]);
		let generics: Vec<TypeId> = generics
			.iter()
			.map(|&param| self.s.types.intern(TypeKind::Param(param)))
			.collect();
		self.memo(n, |w| {
			let base = w.s.types.simple_sig(&[], ret, throws);
			let params = w.s.types.param_list(&params);
			let generics = w.s.types.list(&generics);
			w.s.types.function(FnSig {
				reference,
				params,
				is_async: signature.is_async,
				effects,
				generics,
				..base
			})
		})
	}

	/// `A | B | …`: the normalized union; `TY040` when two members can't be
	/// told apart at runtime (types brief §3.4.2).
	fn union_type_expr(&mut self, n: NodeId, operands: NodeList<'_>) -> TypeId {
		let members: Vec<TypeId> = operands
			.iter()
			.map(|operand| self.check_type_expr(operand))
			.collect();
		self.memo(n, |w| {
			if members
				.iter()
				.any(|&member| w.s.types.is_recovering(member))
			{
				return TypeId::UNKNOWN;
			}
			if members.contains(&TypeId::VOID) {
				let diagnostic = w.diagnostic(
					&E_DECL_9,
					n,
					"`Void` is not a value type: it can't be a member of a union",
				);
				w.report(diagnostic);
				return TypeId::UNKNOWN;
			}
			let ty = w.s.types.union(&members);
			// a constraint is "one of these types", not a runtime union
			if w.constraint_depth == 0 {
				w.check_distinguishable(n, ty);
			}
			ty
		})
	}

	/// `TY040` when two members of a union written by the user, or joined
	/// without an expected type, can't be told apart at runtime. Type part.
	pub fn check_distinguishable(&mut self, n: NodeId, ty: TypeId) {
		if let Some((a, b)) = self.s.types.indistinguishable_pair(ty) {
			let message = format!(
				"`{}` and `{}` can't be told apart at runtime: declare a named union, ex: `Union {{ A = …, B = … }}`",
				self.display(a),
				self.display(b)
			);
			let diagnostic = self.diagnostic(&TY040, n, message);
			self.report(diagnostic);
		}
	}

	/// `{ name: String, greeting: String = "Hello" }` in a type. Type part.
	fn anonymous_object_type(&mut self, items: NodeList<'_>) -> TypeId {
		let parts = self.object_type_parts(items, false);
		if parts.incomplete {
			return TypeId::UNKNOWN;
		}
		let names: Vec<crate::ids::Sym> = parts.fields.iter().map(|field| field.name).collect();
		let entries: Vec<crate::types::FieldEntry> = parts
			.fields
			.iter()
			.map(|field| crate::types::FieldEntry {
				name: field.name,
				ty: field.ty,
				flags: field.flags,
			})
			.collect();
		let ty = self.s.types.object(&entries, None);
		// the order `Keys<T>` lists them in (fields.rs)
		self.record_field_order(ty, names);
		ty
	}

	/// `Shape.Circle`, `Color.red`: a member of a named union or of an
	/// enumeration, as a type.
	fn type_path(&mut self, n: NodeId, target: NodeId, members: NodeList<'_>) -> TypeId {
		// `c.Int`: a type of `std.c` (foreign.rs)
		if let Some(ty) = self.std_c_type_path(n, target, members) {
			return ty;
		}
		// `std.concurrency.AtomicInteger`, `std.fs.FileError` (std_library.rs)
		if let Some(builtin) = self.std_qualified(n)
			&& let Some(ty) = builtins::denoted_type(&mut self.s.types, builtin)
		{
			return ty;
		}
		// `library.Person`: a type reached through namespaces (modules.rs)
		if let Some(ty) = self.module_type_path(n, target, members) {
			return ty;
		}
		let base = match self.view(target) {
			View::Name(_) | View::Call { .. } => match self.type_of_target(target) {
				Some(ty) => ty,
				None => self.check_type_expr(target),
			},
			_ => return self.unsupported(n, "this type expression"),
		};
		self.memo(n, |w| {
			let mut current = base;
			for member in members.iter() {
				if w.s.types.is_recovering(current) {
					return TypeId::UNKNOWN;
				}
				let View::Name(name) = w.view(member) else {
					return TypeId::UNKNOWN;
				};
				let text = w.tree.name(name).to_string();
				// a member of a named union, else a type declared inside a type
				let found = match w.nominal_member(current, &text) {
					Some(ty) => Some(ty),
					None => w.nested_type(current, &text, member),
				};
				match found {
					Some(ty) => {
						w.set_type(member, ty);
						w.set_flag(member, NodeFlags::TYPE_EXPR);
						current = ty;
					}
					None => {
						let message = format!(
							"`{}` has no member `{text}`{}",
							w.display(current),
							w.removed_type_member_hint(current, &text)
						);
						let diagnostic = w.diagnostic(&TY007, member, message);
						w.report(diagnostic);
						return TypeId::UNKNOWN;
					}
				}
			}
			current
		})
	}

	/// The member `name` of a named union, `Errors` type or enumeration, as a type.
	pub(super) fn nominal_member(&mut self, ty: TypeId, name: &str) -> Option<TypeId> {
		let (nominal, is_enum) = match self.s.types.kind(ty) {
			TypeKind::NamedUnion(nominal, _) => (nominal, false),
			TypeKind::Enum(nominal, _) => (nominal, true),
			_ => return None,
		};
		let index = self.s.types.member_index(nominal, name)?;
		Some(if is_enum {
			let mask = self.s.types.single_mask(index);
			self.s.types.enumeration(nominal, mask)
		} else {
			self.s.types.member(nominal, index)
		})
	}

	/// Whether a type expression is `Task(T)` (the prelude's `Task`).
	fn is_task_application(&mut self, n: NodeId) -> bool {
		let tree = Arc::clone(&self.tree);
		match syntax::view(&tree, n) {
			View::Call { callee, .. } => {
				matches!(syntax::view(&tree, callee), View::Name(name) if tree.name(name) == "Task" && !self.is_declared(name))
			}
			_ => false,
		}
	}

	/// The type of a function signature, when it is a function type.
	pub(super) fn signature_of(&self, ty: TypeId) -> Option<FnSig> {
		match self.s.types.kind(ty) {
			TypeKind::Function(sig) => Some(self.s.types.sig(sig)),
			_ => None,
		}
	}

	/// A construct that only exists in types (`A | B`, `T?`, `Error`, …) in
	/// value position.
	pub(super) fn check_type_in_value_position(&mut self, n: NodeId) -> TypeId {
		self.unsupported(n, "type expressions in value position")
	}

	/// Whether a name is declared in the current scope or an enclosing one.
	pub(super) fn is_declared(&mut self, name: Name) -> bool {
		let sym = self.s.types.syms.intern(self.tree.name(name));
		self.a.symbols.lookup(self.body.scope, sym).is_some()
	}
}

/// Whether a parameter of a function type is the receiver `self`.
pub(super) fn is_self_parameter(tree: &fa_parser::TypedSyntaxTree, parameter: NodeId) -> bool {
	matches!(syntax::view(tree, parameter), View::Name(name) if tree.name(name) == "self")
}

/// Whether a type annotation is a required method: a function type whose
/// first parameter is `self`.
pub(super) fn is_method_type(tree: &fa_parser::TypedSyntaxTree, annotation: NodeId) -> bool {
	match syntax::view(tree, annotation) {
		View::Lambda { signature, .. } => signature
			.parameters
			.first()
			.is_some_and(|first| is_self_parameter(tree, first)),
		_ => false,
	}
}

/// The collections the analyzer knows, by name.
pub(super) fn collection_kind(text: &str) -> Option<CollKind> {
	Some(match text {
		"Array" => CollKind::Array,
		"InlineArray" => CollKind::InlineArray,
		"GrowingArray" => CollKind::GrowingArray,
		"Set" => CollKind::Set,
		"GrowingSet" => CollKind::GrowingSet,
		"Map" => CollKind::Map,
		"GrowingMap" => CollKind::GrowingMap,
		"Pool" => CollKind::Pool,
		"GrowingPool" => CollKind::GrowingPool,
		"Columnar" => CollKind::Columnar,
		"GrowingColumnar" => CollKind::GrowingColumnar,
		"OrderedColumnar" => CollKind::OrderedColumnar,
		_ => return None,
	})
}

/// The names of the prelude that the analyzer doesn't know yet (collections,
/// type functions, built-in errors): `AN001` rather than `TY007`/`E-DECL-1`.
pub(super) fn is_later_prelude_name(text: &str) -> bool {
	text.starts_with('@')
		|| matches!(
			text,
			"GrowingArray"
				| "Set"
				| "GrowingSet"
				| "Map"
				| "GrowingMap"
				| "Pool"
				| "GrowingPool"
				| "Columnar"
				| "GrowingColumnar"
				| "OrderedColumnar"
				| "Type"
				| "Partial"
				| "Required"
				| "Pick"
				| "Omit"
				| "Parameters"
				| "ReturnType"
				| "Uppercase"
				| "Lowercase"
				| "Capitalize"
				| "Iterator"
				| "Task"
				| "TypeFromSchema"
				| "IndexError"
				| "ParseError"
				| "ArithmeticError"
				| "DivisionByZero"
				| "KeyError"
				| "Math"
				| "arguments"
				| "target"
				| "configuration"
		)
}

/// The name an effect path starts from: `out` in `out.text[..]`.
fn path_root_name(tree: &fa_parser::TypedSyntaxTree, mut node: NodeId) -> Option<&str> {
	loop {
		match syntax::view(tree, node) {
			View::Name(name) => return Some(tree.name(name)),
			View::Access { target, .. } | View::Index { target, .. } | View::Group(target) => {
				node = target;
			}
			_ => return None,
		}
	}
}
