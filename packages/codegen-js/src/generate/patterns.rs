//! Destructuring (values brief §16, `Analysis::patterns`): `let { a, b } =
//! o`, `let [first, ...rest] = items`, `let (x, y) = pair`, nested
//! patterns, `for (key, value) in …` and destructured parameters.
//!
//! The value is evaluated once (a temporary unless it is a stable name),
//! then each element is bound in order by its own declaration: a field is
//! `value.field`, an item `value[index]`, a default `read ?? default` (none
//! is `undefined`, so `??` is exactly "when the field holds `none`"). An
//! array pattern whose length isn't proven checks it once and throws
//! `IndexError`. A composite element is copied when the binding is
//! `mutable` or the value is read from a mutable place, like a plain
//! binding.

use fa_analyzer::analysis::{NodeFlags, PatternBinding};
use fa_analyzer::ids::{NodeId, SymbolId, TypeId};
use fa_analyzer::lower::copies::Transfer;

use crate::generate::Generator;
use crate::js::{Expr, Prec};

impl Generator<'_> {
	/// The names a pattern declares, nested patterns included, in order.
	pub(crate) fn pattern_symbols(&self, pattern: NodeId) -> Vec<SymbolId> {
		let mut symbols = Vec::new();
		let mut pending = vec![pattern];
		while let Some(pattern) = pending.pop() {
			let Some(info) = self.analysis.pattern(pattern) else {
				continue;
			};
			for element in info.elements.iter().rev() {
				match element.binding {
					PatternBinding::Symbol(symbol) => symbols.push(symbol),
					PatternBinding::Nested(nested) => pending.push(nested),
					PatternBinding::None => {}
				}
			}
			if let Some((symbol, _)) = info.rest {
				symbols.push(symbol);
			}
		}
		symbols
	}

	/// Binds the names of a pattern to the parts of `value`: `const` (or
	/// `let` when `mutable`) declarations. `copy` copies the composite
	/// parts (a mutable binding, or a value read from a mutable place).
	pub(crate) fn bind_pattern(&mut self, pattern: NodeId, value: Expr, mutable: bool, copy: bool) {
		let Some(info) = self.analysis.pattern(pattern).cloned() else {
			self.internal_error(
				pattern,
				"the analyzer did not publish the destructuring pattern",
			);
			return;
		};
		let value = if value.stable {
			value
		} else {
			let temp = self.temp();
			let keyword = if self.guard_binding(&temp) {
				""
			} else {
				"const "
			};
			self.out.line(format!("{keyword}{temp} = {};", value.text));
			Expr::name(temp, true)
		};
		let target = value.primary_text();
		// where a consumed parameter's cleanup finds this value's parts (E3f)
		if self.hoisted_bindings.is_some() {
			self.hoisted_places.insert(pattern, target.clone());
		}
		let items = info
			.elements
			.iter()
			.filter(|element| element.field.is_none())
			.count();
		if self.has(pattern, NodeFlags::INDEX_CHECK) && items > 0 {
			let error = self.helper("IndexError");
			self.out.line(format!(
				"if ({target}.length < {items}) throw new {error}({}, {target}.length);",
				items - 1
			));
		}
		let mut position = 0;
		for element in &info.elements {
			let read = match element.field {
				Some(field) => {
					let property = Self::property(self.types.syms.resolve(field));
					format!("{target}.{property}")
				}
				None => {
					position += 1;
					format!("{target}[{}]", position - 1)
				}
			};
			let read = Expr::new(read, Prec::Primary).with_purity(true, value.stable);
			match element.binding {
				PatternBinding::Symbol(symbol) => {
					self.bind_element(
						symbol,
						read,
						element.ty,
						element.default,
						element.absent,
						mutable,
						copy,
					);
				}
				PatternBinding::Nested(nested) => {
					self.bind_nested_element(
						nested,
						read,
						element.ty,
						element.default,
						element.absent,
						mutable,
						copy,
					);
				}
				PatternBinding::None => {}
			}
		}
		if let Some((symbol, ty)) = info.rest {
			let rest = if info.elements.iter().all(|element| element.field.is_none()) {
				// the items after the named ones: a new array
				Expr::primary(format!("{target}.slice({items})"))
			} else {
				self.object_rest(&target, ty, info.ty)
			};
			self.bind_element(symbol, rest, ty, None, false, mutable, copy);
		}
	}

	/// One name of a pattern: `const name = read` (or its default).
	#[allow(clippy::too_many_arguments)]
	fn bind_element(
		&mut self,
		symbol: SymbolId,
		read: Expr,
		ty: TypeId,
		default: Option<NodeId>,
		absent: bool,
		mutable: bool,
		copy: bool,
	) {
		let module_value = self.is_module_value(symbol);
		let name = self.declare(symbol);
		let keyword = if module_value {
			""
		} else if mutable {
			"let "
		} else {
			"const "
		};
		match default {
			Some(default) if absent => {
				let fallback = self.expr(default);
				let value = self.copy_into(default, fallback, mutable);
				let keyword = if !module_value && self.guard_binding(&name) {
					""
				} else {
					keyword
				};
				self.out.line(format!("{keyword}{name} = {};", value.text));
			}
			Some(default) => {
				let present_needs_copy = copy && self.is_composite(ty);
				let indent = self.out.indentation() + 1;
				let (lines, fallback) = self.capture_at(indent, |g| {
					let expr = g.expr(default);
					g.copy_into(default, expr, mutable)
				});
				if lines.is_empty() && !present_needs_copy {
					let value = crate::js::binary(&read, "??", &fallback, Prec::Nullish);
					let keyword = if !module_value && self.guard_binding(&name) {
						""
					} else {
						keyword
					};
					self.out.line(format!("{keyword}{name} = {};", value.text));
					return;
				}
				// statement-emitting default or present-branch copy: evaluate lazily
				let declared = if module_value || self.guard_binding(&name) {
					name.clone()
				} else {
					format!("let {name}")
				};
				self.out.line(format!("{declared} = {};", read.text));
				self.out.open(format!("if ({name} === undefined)"));
				self.out.append(lines);
				self.out.line(format!("{name} = {};", fallback.text));
				if present_needs_copy {
					let copied = self.copy_value(Expr::name(name.clone(), true), ty);
					self.out.reopen("else");
					self.out.line(format!("{name} = {};", copied.text));
				}
				self.out.close("");
			}
			None => {
				let value = if copy && self.is_composite(ty) {
					self.copy_value(read, ty)
				} else {
					read
				};
				let keyword = if !module_value && self.guard_binding(&name) {
					""
				} else {
					keyword
				};
				self.out.line(format!("{keyword}{name} = {};", value.text));
			}
		}
	}

	/// A nested pattern element, applying branch-specific copy/share decisions
	/// when a default is present so neither a place default nor a mutable RHS
	/// aliases the destination.
	#[allow(clippy::too_many_arguments)]
	fn bind_nested_element(
		&mut self,
		nested: NodeId,
		read: Expr,
		ty: TypeId,
		default: Option<NodeId>,
		absent: bool,
		mutable: bool,
		copy: bool,
	) {
		match default {
			None => self.bind_pattern(nested, read, mutable, copy),
			Some(default) if absent => {
				let nested_copy = self.transfer(default, mutable) == Transfer::Copy;
				let fallback = self.expr(default);
				self.bind_pattern(nested, fallback, mutable, nested_copy);
			}
			Some(default) => {
				let nested_ty = self.analysis.pattern(nested).map_or(ty, |info| info.ty);
				let present_needs_copy = copy && self.is_composite(nested_ty);
				let absent_needs_copy = self.is_composite(nested_ty)
					&& self.transfer(default, mutable) == Transfer::Copy;
				let indent = self.out.indentation() + 1;
				let (lines, fallback) = self.capture_at(indent, |g| {
					let expr = g.expr(default);
					if absent_needs_copy {
						g.copy_value(expr, nested_ty)
					} else {
						expr
					}
				});
				if lines.is_empty() && !present_needs_copy {
					let combined = crate::js::binary(&read, "??", &fallback, Prec::Nullish);
					self.bind_pattern(nested, combined, mutable, false);
					return;
				}
				let temp = self.temp();
				let keyword = if self.guard_binding(&temp) {
					""
				} else {
					"let "
				};
				self.out.line(format!("{keyword}{temp} = {};", read.text));
				self.out.open(format!("if ({temp} === undefined)"));
				self.out.append(lines);
				self.out.line(format!("{temp} = {};", fallback.text));
				if present_needs_copy {
					let copied = self.copy_value(Expr::name(temp.clone(), true), nested_ty);
					self.out.reopen("else");
					self.out.line(format!("{temp} = {};", copied.text));
				}
				self.out.close("");
				self.bind_pattern(nested, Expr::name(temp, true), mutable, false);
			}
		}
	}

	/// `...rest` of an object pattern: a new object with the other fields,
	/// in the order of the value's type.
	pub(crate) fn object_rest(&mut self, target: &str, rest: TypeId, value: TypeId) -> Expr {
		let wanted: Vec<String> = self
			.types
			.fields_of(rest)
			.iter()
			.map(|field| self.types.syms.resolve(field.name).to_string())
			.collect();
		let order: Vec<String> = match self
			.analysis
			.type_decls
			.values()
			.find(|decl| decl.ty == value)
		{
			Some(decl) => decl
				.fields
				.iter()
				.map(|field| self.types.syms.resolve(field.name).to_string())
				.collect(),
			None => self
				.types
				.fields_of(value)
				.iter()
				.map(|field| self.types.syms.resolve(field.name).to_string())
				.collect(),
		};
		let parts: Vec<String> = order
			.iter()
			.filter(|name| wanted.contains(name))
			.map(|name| {
				let property = Self::property(name);
				format!("{property}: {target}.{property}")
			})
			.collect();
		if parts.is_empty() {
			return Expr::primary("{}");
		}
		Expr::primary(format!("{{ {} }}", parts.join(", ")))
	}

	/// `let { a, b } = value`, `mutable [x, y] = value`.
	pub(crate) fn destructuring(&mut self, pattern: NodeId, value: NodeId, mutable: bool) {
		// parts of a fresh value are not shared: only a place's are copied
		let copy = self.transfer(value, mutable) == Transfer::Copy;
		let value = self.expr(value);
		self.bind_pattern(pattern, value, mutable, copy);
	}
}
