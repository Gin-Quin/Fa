//! The resources of foreign code on JavaScript (a type with `destroy`):
//! destroyed at the points where the native backend drops them
//! (`design/decisions.md`, "A type holding a task is move-only").
//!
//! - **Drop functions**: a generated function per type holding a resource
//!   (`drop$Holder`): the resource's `destroy`, then the fields, items,
//!   keys and values holding one. A field moved out of its object is
//!   `undefined` (never a resource, which is an object), which they skip.
//! - **Owners**: a local or a parameter (not `self`) holding a resource is
//!   dropped at the end of its block (`finally`), unless it moved out: a
//!   local moved somewhere has a drop flag (`holder$owned`), cleared where
//!   it moves; a local never moved has none.
//! - **Moves**: a field moved out of a local (`Analysis::moved_reads`)
//!   leaves `undefined` in its object; a replaced value is dropped before
//!   the assignment stores the new one.

use fa_analyzer::analysis::{Argument, NodeFlags, PatternBinding, PatternElement};
use fa_analyzer::ids::{NodeId, Sym, SymbolId, TypeId};
use fa_analyzer::symbols::{Resolution, SymbolKind};
use fa_analyzer::syntax::View;
use fa_analyzer::types::{CollKind, TypeFlags, TypeKind};

use super::generics::Hidden;

use crate::generate::Generator;
use crate::js::{Expr, Prec};

impl Generator<'_> {
	/// A fresh result holding a resource or a task remains the caller's
	/// temporary when printed, borrowed by a parameter or looped over.
	pub(crate) fn temporary_resource_drop(&mut self, node: NodeId) -> Option<String> {
		if self.has(node, NodeFlags::ARGUMENT_OWNER) || self.is_temporary(node) {
			self.owned_drop(self.type_of(node))
		} else {
			None
		}
	}

	pub(super) fn provider_binding(&self, node: NodeId) -> Option<&str> {
		let (target, owner) = self.fcx.provider_owner.as_ref()?;
		(*target == node).then_some(owner)
	}

	/// A temporary of its statement holding a resource (a printed value, an
	/// argument, a `when` subject, the base of `give(1)?.value`): kept in a
	/// variable that the statement (its guard frame) drops at its end, and
	/// clears, which a branch that didn't run leaves `undefined`.
	pub(crate) fn statement_temporary(&mut self, node: NodeId, value: Expr) -> Expr {
		if self.guard_frames.is_empty() || self.provider_binding(node).is_some() {
			return value;
		}
		let Some(drop) = self.temporary_resource_drop(node) else {
			return value;
		};
		let temp = self.inline_temp();
		self.guard_frames
			.last_mut()
			.expect("a statement")
			.push(format!("{drop}({temp}); {temp} = undefined;"));
		Expr::primary(format!("({temp} = {})", value.at(Prec::Assign)))
	}

	/// Whether an operand is a temporary of its statement, not borrowed (the
	/// analyzer's `lower::copies::is_temporary`).
	pub(crate) fn is_temporary(&self, node: NodeId) -> bool {
		fa_analyzer::lower::copies::is_temporary(self.tree, self.analysis, self.types, node)
	}

	/// The JavaScript function of the `destroy` of a resource type: of this
	/// file, or imported from the file declaring the type.
	fn destroy_call(&mut self, ty: TypeId) -> Option<String> {
		let TypeKind::Object(shape) = self.types.kind(ty) else {
			return None;
		};
		let nominal = self.types.shape(shape).nominal?;
		let key = self.types.nominal(nominal).key;
		let module = self.types.decl_key_data(key).module;
		if self.types.module_path(module) == self.session.module(self.file) {
			let destroy = self
				.analysis
				.type_decls
				.values()
				.filter(|decl| decl.ty == ty)
				.flat_map(|decl| decl.functions.iter().copied())
				.find(|&function| {
					self.types
						.syms
						.resolve(self.analysis.symbols.symbol(function).name)
						== "destroy"
				})?;
			return Some(self.name_of(destroy));
		}
		// another file's: by its interface (the type's functions, their export names)
		let interface = self.session.interface(module)?;
		let destroy = interface.type_method(self.types, ty, "destroy")?.decl;
		let export = interface.export_names.get(&destroy)?.clone();
		let path = crate::generate::modules::js_path(self.types.module_path(module));
		Some(self.import(&path, &export))
	}

	/// The generated drop function of a type holding a resource
	/// (`drop$Holder`), `None` for a type holding none. Its name is declared
	/// before its body, which a recursive type calls.
	pub(crate) fn drop_function(&mut self, ty: TypeId) -> Option<String> {
		let ty = self.types.unfold(ty);
		if let TypeKind::Param(param) = self.types.kind(ty) {
			return self.hidden_names.get(&Hidden::Drop(param)).cloned();
		}
		if !self.may_hold_resource(ty) {
			return None;
		}
		if let Some(name) = self.drops.get(&ty) {
			return Some(name.clone());
		}
		// A drop containing a type parameter captures this function's
		// destructor capability; it cannot be hoisted to module scope.
		if self.types.flags(ty).contains(TypeFlags::HAS_PARAM) {
			let name = self.scopes.declare_global("drop$generic");
			self.drops.insert(ty, name.clone());
			let body = self.drop_body(ty);
			self.drops.remove(&ty);
			let lines = body?;
			if lines.is_empty() {
				return None;
			}
			return Some(format!(
				"(function {name}($value) {{ if ($value === undefined) return; {} }})",
				lines.join(" ")
			));
		}
		let wanted = self
			.types
			.type_name(ty)
			.map_or("drop$value".to_string(), |name| format!("drop${name}"));
		let name = self.scopes.declare_global(&wanted);
		self.drops.insert(ty, name.clone());
		// a part this backend can't walk is not destroyed (design/todo.md)
		let lines = self.drop_body(ty).unwrap_or_default();
		self.constants.push((
			name.clone(),
			format!(
				"($value) => {{ if ($value === undefined) return; {} }}",
				lines.join(" ")
			),
		));
		Some(name)
	}

	/// The drop function of the entries the receiver of the call `n` holds
	/// (a map's values; a key never holds a resource or a task): a removal
	/// (`clear`, `delete`, `deleteWhere`) destroys each entry it removes, or
	/// cancels the tasks it holds, as the end of a scope does.
	pub(crate) fn removed_entry_drop(&mut self, n: NodeId) -> Option<String> {
		let View::Call { callee, .. } = self.view(n) else {
			return None;
		};
		let TypeKind::Collection(_, item, _) = self.types.kind(self.receiver_type(callee)) else {
			return None;
		};
		self.owned_drop(item)
	}

	/// The drop of a value its owner lets go (removed, discarded, replaced):
	/// its type's drop function, or the helper for a task or tasks.
	pub(crate) fn owned_drop(&mut self, ty: TypeId) -> Option<String> {
		if matches!(self.types.kind(ty), TypeKind::Task(..)) {
			return Some(self.helper("faDrop").to_string());
		}
		self.drop_function(ty).or_else(|| {
			self.contains_task(ty)
				.then(|| self.helper("faDropTasks").to_string())
		})
	}

	/// The drop function of the accumulators the `reduce` call `n` owns
	/// (its initial value is consumed, then each result of its callback):
	/// each one lent to the callback is destroyed once replaced or when the
	/// callback fails. `None` when the callback owns its accumulator (a
	/// task: it drops it or returns it); one declared with a type parameter
	/// borrows it in every instance (`TypeStore::substitute`).
	pub(crate) fn replaced_accumulator_drop(&mut self, n: NodeId) -> Option<String> {
		let callback = match self.analysis.call(n)?.arguments.first()? {
			Argument::Given(callback) => *callback,
			_ => return None,
		};
		let TypeKind::Function(signature) = self.types.kind(self.type_of(callback)) else {
			return None;
		};
		let accumulator = self
			.types
			.params(self.types.sig(signature).params)
			.first()?;
		if self.types.owns(*accumulator) {
			return None;
		}
		self.drop_function(self.type_of(n))
	}

	/// The drop function of the values an iterator gives when a `map` of its
	/// chain made them: the chain owns them (as natively, `lower/iterators.rs`
	/// of `codegen-llvm`), a later `filter` or `firstValues` passes them on,
	/// and a local that is never reassigned names its chain (the analyzer's
	/// `made_by_map`). `None` for a collection's elements.
	pub(crate) fn made_items_drop(&mut self, iterator: NodeId) -> Option<String> {
		if !fa_analyzer::lower::copies::made_by_map(self.tree, self.analysis, iterator) {
			return None;
		}
		match self.types.kind(self.type_of(iterator)) {
			TypeKind::Iterator(item, _) => self.drop_function(item),
			_ => None,
		}
	}

	pub(crate) fn may_hold_resource(&self, ty: TypeId) -> bool {
		self.types.contains_resource(ty) || self.types.flags(ty).contains(TypeFlags::HAS_PARAM)
	}

	/// The drop a generic function is given for a type parameter: its
	/// argument type's `owned_drop`, else one doing nothing.
	pub(crate) fn drop_argument(&mut self, ty: TypeId) -> String {
		self.owned_drop(ty)
			.unwrap_or_else(|| self.helper("faDropNone").to_string())
	}

	/// Copy data out of a resource or move the selected fields of a record.
	pub(super) fn project(&mut self, source: TypeId, target: TypeId, copy: bool) -> Option<String> {
		let mut arms = String::new();
		let types = self.types;
		let module = self.session.module_id(self.file);
		if let Some(from) = types.rec_target(self.without_none(source))
			&& let Some(to) = types.rec_target(self.without_none(target))
		{
			if let Some(name) = self.projections.get(&(from, to)) {
				return Some(name.clone());
			}
			let name = self.scopes.declare_global("project");
			self.projections.insert((from, to), name.clone());
			let body = self.project(from, to, copy);
			self.projections.remove(&(from, to));
			// A back edge queues its destination. No recursive JavaScript calls.
			let body = body?;
			return Some(format!(
				"(($root) => {{
				const $pending = [];
				function {name}($item) {{
					if ($item === undefined) return;
					const $result = {{}};
					$pending.push(() => Object.assign($result, {body}($item)));
					return $result;
				}}
				const $result = {name}($root);
				while ($pending.length) $pending.pop()();
				return $result;
			}})"
			));
		}
		let members = types.union_members(&source);
		for &item in members {
			if !matches!(types.kind(item), TypeKind::Object(_)) || !copy && types.is_resource(item)
			{
				continue;
			}
			let kept = match types.kind(target) {
				TypeKind::Object(_) => target,
				TypeKind::Union(_) => types.fitting_member(item, target, module)?,
				_ => return None,
			};
			if kept == item {
				continue;
			}
			let test = self.member_test(source, item, members)?;
			if copy {
				let copy = self.narrowing_copy(kept)?;
				arms.push_str(&format!("if ({test}) return {copy}($value); "));
				continue;
			}
			let mut fields = Vec::new();
			let mut drops = String::new();
			let kept = types.fields_of(kept);
			for field in types.fields_of(item).iter().rev() {
				let raw = types.syms.resolve(field.name);
				let name = Self::property(raw);
				if let Some(other) = kept
					.iter()
					.find(|other| types.syms.resolve(other.name) == raw)
				{
					let mut read = format!("$value.{name}");
					if field.ty != other.ty
						&& let Some(project) = self.project(field.ty, other.ty, false)
					{
						read = format!("{project}({read})");
					}
					fields.push(format!("{name}: {read}"));
				} else if let Some(drop) = self.owned_drop(field.ty) {
					drops.push_str(&format!("{drop}($value.{name}); "));
				}
			}
			// Project retained fields in shape order before the outer drops.
			fields.reverse();
			arms.push_str(&format!(
				"if ({test}) {{ const kept = {{ {} }}; {drops}return kept; }} ",
				fields.join(", ")
			));
		}
		(!arms.is_empty()).then(|| format!("(($value) => {{ {arms}return $value; }})"))
	}

	/// The statements of the drop function of a type: each part's drop,
	/// which cancels a part holding tasks only, in native's order.
	fn drop_body(&mut self, ty: TypeId) -> Option<Vec<String>> {
		match self.types.kind(ty) {
			TypeKind::Object(_) => {
				let mut lines = Vec::new();
				if self.types.is_resource(ty) {
					let destroy = self.destroy_call(ty)?;
					lines.push(format!("{destroy}($value);"));
				}
				let fields: Vec<(String, TypeId)> = self
					.types
					.fields_of(ty)
					.iter()
					.map(|field| {
						(
							Self::property(self.types.syms.resolve(field.name)),
							field.ty,
						)
					})
					.collect();
				for (name, field_type) in fields.into_iter().rev() {
					if let Some(drop) = self.owned_drop(field_type) {
						lines.push(format!("{drop}($value.{name});"));
					}
				}
				Some(lines)
			}
			TypeKind::Tuple(list) => {
				let items = self.types.list_items(list).to_vec();
				let mut lines = Vec::new();
				for (index, item) in items.into_iter().enumerate().rev() {
					if let Some(drop) = self.owned_drop(item) {
						lines.push(format!("{drop}($value[{index}]);"));
					}
				}
				Some(lines)
			}
			TypeKind::Collection(kind, item, key) => {
				let item_drop = self.owned_drop(item);
				let line = match kind {
					CollKind::Map | CollKind::GrowingMap => {
						let mut each = Vec::new();
						if let Some(drop) = self.owned_drop(key) {
							each.push(format!("{drop}($key);"));
						}
						if let Some(drop) = item_drop {
							each.push(format!("{drop}($item);"));
						}
						format!(
							"for (const [$key, $item] of $value) {{ {} }}",
							each.join(" ")
						)
					}
					CollKind::Array
					| CollKind::InlineArray
					| CollKind::GrowingArray
					| CollKind::Set
					| CollKind::GrowingSet
					| CollKind::Pool
					| CollKind::GrowingPool
					| CollKind::Columnar
					| CollKind::GrowingColumnar
					| CollKind::OrderedColumnar => {
						let drop = item_drop?;
						format!("for (const $item of $value) {drop}($item);")
					}
					_ => return None,
				};
				// Skip a settled array entirely when its caller has nothing to drop.
				if kind == CollKind::Array
					&& let Some(parameter) = self.outcome_parameter(item)
				{
					let drop = self.drop_function(parameter)?;
					let none = self.helper("faDropNone");
					return Some(vec![format!("if ({drop} === {none}) return;"), line]);
				}
				Some(vec![line])
			}
			// a member of a named union: by its tag
			TypeKind::NamedUnion(nominal, _) | TypeKind::Member(nominal, _) => {
				let only = match self.types.kind(ty) {
					TypeKind::Member(_, index) => Some(index),
					_ => None,
				};
				let count = self
					.types
					.sym_list(self.types.nominal(nominal).members)
					.len() as u16;
				let mut lines = Vec::new();
				for index in (0..count).filter(|&index| only.is_none_or(|only| only == index)) {
					let payload = self.types.payload(nominal, index);
					if payload.is_unset() {
						continue;
					}
					let Some(drop) = self.owned_drop(payload) else {
						continue;
					};
					let tag =
						crate::js::string_literal(&self.member_qualified_name(nominal, index));
					// an object payload is the member's object, other data its `$v`
					let data = if matches!(self.types.kind(payload), TypeKind::Object(_)) {
						"$value"
					} else {
						"$value.$v"
					};
					lines.push(format!("if ($value.$t === {tag}) {drop}({data});"));
				}
				Some(lines)
			}
			// an optional value (`none` holds nothing), the others told apart
			TypeKind::Union(list) => {
				let mut members = self.types.list_items(list).to_vec();
				members.retain(|&member| member != TypeId::NONE);
				let mut lines = Vec::new();
				for &member in &members {
					let Some(drop) = self.owned_drop(member) else {
						continue;
					};
					if members.len() == 1 {
						lines.push(format!("{drop}($value);"));
					} else {
						let test = self.member_test(ty, member, &members)?;
						lines.push(format!("if ({test}) {drop}($value);"));
					}
				}
				Some(lines)
			}
			_ => None,
		}
	}

	/// A generic result is the only possible owner in a union with errors.
	/// The errors have a runtime identity even if their payloads look like it.
	fn outcome_parameter(&self, ty: TypeId) -> Option<TypeId> {
		let TypeKind::Union(list) = self.types.kind(ty) else {
			return None;
		};
		let mut result = None;
		for &member in self.types.list_items(list) {
			match self.types.kind(member) {
				TypeKind::Param(_) if result.is_none() => result = Some(member),
				TypeKind::NamedUnion(nominal, _) | TypeKind::Member(nominal, _)
					if self.is_errors(nominal) => {}
				TypeKind::ErrorTop | TypeKind::None => {}
				_ => return None,
			}
		}
		result
	}

	/// Narrowing's test of a value of `union` being `member`, if distinguishable.
	fn member_test(&mut self, union: TypeId, member: TypeId, members: &[TypeId]) -> Option<String> {
		if matches!(self.types.kind(member), TypeKind::Param(_)) {
			return (self.outcome_parameter(union) == Some(member))
				.then(|| format!("!{}($value)", self.helper("faIsError")));
		}
		// Narrowing cannot distinguish two objects without a separating field.
		let told_apart = |other| match (self.types.kind(member), self.types.kind(other)) {
			(TypeKind::Object(shape), TypeKind::Object(other_shape)) => {
				other == member
					|| self
						.types
						.distinguishing_field(shape, other_shape)
						.is_some()
			}
			_ => true,
		};
		members.iter().all(|&other| told_apart(other)).then(|| {
			self.type_test(&Expr::name("$value", true), union, member)
				.text
		})
	}

	/// The local or parameter that a declaration (or a parameter) makes
	/// own a value holding a resource, dropped at the end of its block.
	pub(crate) fn owned_resource(&self, n: NodeId) -> Option<SymbolId> {
		if !matches!(self.view(n), View::Declaration { .. }) {
			return None;
		}
		let symbol = self.analysis.symbols.symbol_of_decl(n)?;
		self.owns_resource(symbol).then_some(symbol)
	}

	/// Whether a local or a parameter owns a value holding a resource.
	pub(crate) fn owns_resource(&self, symbol: SymbolId) -> bool {
		let info = self.analysis.symbols.symbol(symbol);
		matches!(
			info.kind,
			SymbolKind::Let | SymbolKind::Mutable | SymbolKind::Parameter { .. }
		) && (self.types.contains_resource(info.ty)
			|| (!matches!(info.kind, SymbolKind::Parameter { .. })
				&& self.may_hold_resource(info.ty)))
	}

	/// Whether a local moves out somewhere (as a whole): it needs a drop flag.
	fn moves_out(&self, symbol: SymbolId) -> bool {
		self.moving_reads().1.contains(&symbol)
	}

	/// Whether the read of a local at a node moves it out.
	pub(crate) fn moves_whole(&self, node: NodeId) -> bool {
		self.analysis.moved_reads.contains(&node) || self.is_move(node)
	}

	/// Starts owning a binding holding a resource or tasks: its drop
	/// function, and its drop flag (`own_value`).
	pub(crate) fn own_binding(&mut self, symbol: SymbolId) -> Option<String> {
		let drop = self.owned_drop(self.analysis.symbols.symbol(symbol).ty)?;
		Some(self.own_value(symbol, &drop))
	}

	/// Starts owning a local or a parameter dropped by `drop` (a resource,
	/// tasks): its drop flag (declared here) when it moves out somewhere.
	/// The statement that drops it: `if (flag) drop(local);`.
	pub(crate) fn own_value(&mut self, symbol: SymbolId, drop: &str) -> String {
		let name = self.name_of(symbol);
		if !self.moves_out(symbol) {
			return format!("{drop}({name});");
		}
		let flag = self.scopes.declare(&format!("{name}$owned"));
		self.out.line(format!("let {flag} = true;"));
		self.drop_flags.insert(symbol, flag.clone());
		format!("if ({flag}) {drop}({name});")
	}

	/// The pattern of a parameter its function consumes owns the parts it
	/// binds, and the function drops what it doesn't bind, in the native
	/// order (E3f, `bind_pattern` of `fa-codegen-llvm`): each part of the
	/// value has its drop, in the order of its fields, a nested pattern's
	/// parts in place of its own; a binding or a rest that takes a part
	/// leaves a drop of the part while it is unbound (a default failed
	/// before it), and its own drop comes after, as a local's in the order
	/// of the declarations (declared before the function's `try`,
	/// `hoisted_bindings`). `target` is the parameter, or the place a nested
	/// pattern found a default's value in (`hoisted_places`, read with `?.`).
	/// A resource stays whole for its `destroy`: its pattern borrows.
	pub(crate) fn own_pattern_parts(
		&mut self,
		pattern: NodeId,
		target: Option<&str>,
		drops: &mut Vec<String>,
	) {
		let mut owners = Vec::new();
		self.own_parts(pattern, target, &mut owners);
		drops.extend(
			(owners.into_iter()).filter_map(|(_, drop)| (!drop.is_empty()).then_some(drop)),
		);
	}

	/// The drops of a pattern's parts and bindings (`owners`: each keyed by
	/// the part it drops, `None` for a binding's own).
	fn own_parts(&mut self, pattern: NodeId, target: Option<&str>, owners: &mut Vec<PartOwner>) {
		let Some(info) = self.analysis.pattern(pattern).cloned() else {
			return;
		};
		// `$t1?` reads `$t1?.field`, `$t1?.[0]`
		let read = |this: &Self, target: &str, field: Option<Sym>, position: usize| match field {
			Some(field) => format!(
				"{target}.{}",
				Self::property(this.types.syms.resolve(field))
			),
			None if target.ends_with('?') => format!("{target}.[{position}]"),
			None => format!("{target}[{position}]"),
		};
		let object = match self.types.kind(info.ty) {
			TypeKind::Member(nominal, index) => self.types.payload(nominal, index),
			_ => info.ty,
		};
		let resource = self.types.is_resource(self.types.unfold(object));
		let fields = self.types.fields_of(object).to_vec();
		let items = (info.elements.iter()).filter(|element| element.field.is_none());
		// the parts: the fields, the items of a tuple, or a whole array or resource
		let parts: Vec<(String, TypeId, Option<Sym>)> = match target {
			None => Vec::new(),
			Some(target) if !fields.is_empty() && !resource => (fields.iter())
				.map(|field| {
					(
						read(self, target, Some(field.name), 0),
						field.ty,
						Some(field.name),
					)
				})
				.collect(),
			Some(target) if items.clone().count() > 0 => (items.enumerate())
				.map(|(position, element)| (read(self, target, None, position), element.ty, None))
				.collect(),
			Some(target) => vec![(target.to_string(), info.ty, None)],
		};
		let dropped = (parts.iter())
			.filter_map(|(part, ty, _)| {
				let drop = self.owned_drop(*ty)?;
				Some((
					Some(part.clone()),
					format!("{drop}({});", part.trim_end_matches('?')),
				))
			})
			.collect();
		replace_owner(owners, target, dropped);
		if resource {
			return;
		}
		let mut position = 0;
		for element in &info.elements {
			let part = target
				.filter(|_| !element.absent)
				.map(|target| read(self, target, element.field, position));
			position += usize::from(element.field.is_none());
			self.own_element(element, part, owners);
		}
		if let Some((symbol, _)) = info.rest {
			// the parts it takes: the fields no element names, or the whole array
			let named =
				|field: &Option<Sym>| info.elements.iter().any(|element| element.field == *field);
			for (part, ty, _) in parts.into_iter().filter(|(_, _, field)| !named(field)) {
				self.own_part(symbol, part, ty, owners);
			}
			owners.extend(self.own_binding(symbol).map(|drop| (None, drop)));
		}
	}

	/// The drop of one element of a consumed parameter's pattern, which
	/// takes the drop of its part.
	fn own_element(
		&mut self,
		element: &PatternElement,
		part: Option<String>,
		owners: &mut Vec<PartOwner>,
	) {
		match element.binding {
			PatternBinding::Symbol(symbol) => {
				if let Some(part) = part {
					self.own_part(symbol, part, element.ty, owners);
				}
				owners.extend(self.own_binding(symbol).map(|drop| (None, drop)));
			}
			// a default's value, in the place its nested pattern found it;
			// until the default ran, the part keeps its drop
			PatternBinding::Nested(nested) if element.default.is_some() => {
				let place = self
					.hoisted_places
					.get(&nested)
					.map(|place| format!("{place}?"));
				let given = match (&place, &part, self.owned_drop(element.ty)) {
					(Some(place), Some(part), Some(drop)) => format!(
						"if ({} === undefined) {drop}({part});",
						place.trim_end_matches('?')
					),
					_ => String::new(),
				};
				replace_owner(
					owners,
					part.as_deref(),
					vec![(None, given), (place.clone(), String::new())],
				);
				self.own_parts(nested, place.as_deref(), owners);
			}
			PatternBinding::Nested(nested) => self.own_parts(nested, part.as_deref(), owners),
			// a part bound to nothing keeps its drop
			PatternBinding::None => {}
		}
	}

	/// A part that the binding `symbol` takes: dropped through the part
	/// while the binding is unbound (`undefined`), at the part's place.
	fn own_part(
		&mut self,
		symbol: SymbolId,
		part: String,
		ty: TypeId,
		owners: &mut Vec<PartOwner>,
	) {
		let name = self.name_of(symbol);
		let whole = part.trim_end_matches('?');
		let drop = (self.owned_drop(ty))
			.map(|drop| format!("if ({name} === undefined) {drop}({whole});"))
			.unwrap_or_default();
		replace_owner(owners, Some(&part), vec![(None, drop)]);
	}

	/// The read of a local that moves it out: its drop flag cleared; a
	/// `mutable` local holding a task is left `undefined` (natively, its
	/// slot is zeroed), which the drop of its replaced value skips.
	pub(crate) fn moving_read(&mut self, node: NodeId, symbol: SymbolId, read: Expr) -> Expr {
		if !self.moves_whole(node) {
			return read;
		}
		let info = self.analysis.symbols.symbol(symbol);
		if let Some(flag) = self.drop_flags.get(&symbol)
			&& self.moving_reads().0.contains(&node)
		{
			Expr::new(format!("({flag} = false, {})", read.text), Prec::Primary)
		} else if info.kind == SymbolKind::Mutable && self.contains_task(info.ty)
			// A module initializer can transfer ownership to another initializer.
			// Clear the module slot itself, since the functions share no locals.
			|| self.is_module_value(symbol) && self.moving_reads().0.contains(&node)
				&& (self.owns_resource(symbol) || self.contains_task(info.ty))
		{
			self.take_read(read)
		} else {
			read
		}
	}

	/// Move out of a stable place. Its owner's drop skips the empty slot.
	pub(super) fn take_read(&mut self, read: Expr) -> Expr {
		let temp = self.inline_temp();
		let place = read.text;
		Expr::primary(format!("({temp} = {place}, {place} = undefined, {temp})"))
	}

	/// A field holding a resource or a task moved out of its local
	/// (`holder.handle`): `undefined` left in its object, which its drop skips.
	pub(crate) fn field_moved_out(
		&mut self,
		n: NodeId,
		target: NodeId,
		members: &[NodeId],
	) -> Option<Expr> {
		let ty = self.type_of(n);
		if !self.analysis.moved_reads.contains(&n)
			|| !(self.may_hold_resource(ty) || self.contains_task(ty))
		{
			return None;
		}
		let (&last, before) = members.split_last()?;
		let Resolution::Field(..) = self.analysis.resolution(last) else {
			return None;
		};
		let container = if before.is_empty() {
			self.expr(target)
		} else {
			self.access_chain(n, target, before)
		};
		let read = self.apply_member(container, last);
		Some(self.take_read(read))
	}

	/// A field read out of a new value holding a resource (`open().handle`,
	/// `Handle { descriptor = 4 }.descriptor`): the value is dropped once
	/// the field is read, but the field when it moves out (it holds a
	/// resource itself), like the native drop of a temporary.
	pub(crate) fn temporary_access(
		&mut self,
		n: NodeId,
		target: NodeId,
		members: &[NodeId],
	) -> Option<Expr> {
		if !self.is_temporary(target)
			|| !members
				.iter()
				.all(|&member| match self.analysis.resolution(member) {
					Resolution::Field(..) => true,
					Resolution::Builtin(id) => matches!(
						fa_analyzer::builtins::get(id).path,
						"Array#length" | "Array#capacity"
					),
					_ => false,
				}) {
			return None;
		}
		let drop = self.drop_function(self.type_of(target))?;
		let value = self.expr(target);
		let temp = self.inline_temp();
		let result = self.inline_temp();
		let mut read = Expr::name(temp.clone(), false);
		for &member in members {
			read = self.apply_member(read, member);
		}
		let field = self.type_of(n);
		let moved = if self.may_hold_resource(field) || self.contains_task(field) {
			format!("{} = undefined, ", read.text)
		} else {
			String::new()
		};
		// dropped at the end of the statement, like natively
		let drop = match self.guard_frames.last_mut() {
			Some(frame) => {
				frame.push(format!("{drop}({temp}); {temp} = undefined;"));
				String::new()
			}
			None => format!("{drop}({temp}), "),
		};
		Some(Expr::new(
			format!(
				"({temp} = {}, {result} = {}, {moved}{drop}{result})",
				value.at(Prec::Assign),
				read.text
			),
			Prec::Primary,
		))
	}

	/// The receiver of a method call when it is a new value holding a
	/// resource (`open(1).describe()`): kept in a temporary, and the
	/// statement dropping it after the call.
	pub(crate) fn temporary_receiver(
		&mut self,
		callee: NodeId,
		receiver: Expr,
	) -> (Expr, Option<String>) {
		let target = match self.view(callee) {
			View::Access { target, members }
				if members.len() == 1 && self.provider_binding(target).is_none() =>
			{
				self.strip_groups(target)
			}
			_ => return (receiver, None),
		};
		// a detached task takes its receiver (`take_argument`)
		let taken = (self
			.tasks
			.detached_call
			.and_then(|call| self.detached_receiver(call)))
		.is_some_and(|(node, _)| self.strip_groups(node) == target && !self.is_worker(node));
		if taken || !self.is_temporary(target) {
			return (receiver, None);
		}
		let Some(drop) = self.drop_function(self.type_of(target)) else {
			return (receiver, None);
		};
		self.hold_base(receiver, drop)
	}

	pub(super) fn hold_base(&mut self, receiver: Expr, drop: String) -> (Expr, Option<String>) {
		let temp = self.inline_temp();
		let receiver = Expr::new(
			format!("({temp} = {})", receiver.at(Prec::Assign)),
			Prec::Primary,
		);
		// dropped at the end of the statement, like natively
		if let Some(frame) = self.guard_frames.last_mut() {
			frame.push(format!("{drop}({temp}); {temp} = undefined;"));
			return (receiver, None);
		}
		(receiver, Some(format!("{drop}({temp})")))
	}

	/// The result of a call whose receiver is dropped after it.
	pub(crate) fn after_call_drop(
		&mut self,
		node: NodeId,
		result: Expr,
		drop: Option<String>,
	) -> Expr {
		let Some(drop) = drop else {
			return result;
		};
		if self.call_returns_reference(node)
			&& !self.is_object_reference(self.type_of(node))
			&& self.reference_call_layout(node) == fa_analyzer::analysis::ReferenceLayout::General
		{
			let result_temp = self.inline_temp();
			let key_temp = self.inline_temp();
			let key = self.helper("faReferenceKey");
			self.reference_call_keys
				.insert(node, Expr::name(key_temp.clone(), true));
			return Expr::new(
				format!(
					"({result_temp} = {}, {key_temp} = {key}, {drop}, {result_temp})",
					result.at(Prec::Assign)
				),
				Prec::Primary,
			);
		}
		let temp = self.inline_temp();
		Expr::new(
			format!("({temp} = {}, {drop}, {temp})", result.at(Prec::Assign)),
			Prec::Primary,
		)
	}

	/// Before `target = value` replaces a value holding a resource or a task:
	/// the statement dropping the old value (but what moved out of it), and
	/// the one setting its drop flag again.
	pub(crate) fn drop_replaced(&mut self, target: NodeId) -> Option<(String, Option<String>)> {
		let ty = self.type_of(target);
		let drop = self.owned_drop(ty)?;
		let flag = match self.view(self.strip_groups(target)) {
			View::Name(_) => match self.analysis.resolution(self.strip_groups(target)) {
				Resolution::Local(symbol) => self.drop_flags.get(&symbol).cloned(),
				_ => None,
			},
			_ => None,
		};
		Some((drop, flag))
	}
}

/// The drop of a part of a consumed parameter's pattern, keyed by the part
/// (`None`: a binding's own drop).
type PartOwner = (Option<String>, String);

/// Replaces the drop of the part `part` by `new`, at its place (on top
/// without one), as the native cleanups do (`replace_cleanup` of
/// `fa-codegen-llvm`).
fn replace_owner(owners: &mut Vec<PartOwner>, part: Option<&str>, new: Vec<PartOwner>) {
	let position = part.and_then(|part| {
		owners
			.iter()
			.rposition(|(key, _)| key.as_deref() == Some(part))
	});
	let place = match position {
		Some(position) => {
			owners.remove(position);
			position
		}
		None => owners.len(),
	};
	owners.splice(place..place, new);
}
