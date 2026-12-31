//! A back edge refers to a slot reserved in the same type table as any
//! other object or union. Once the fields are known, check for a finite
//! construction independently of the order of the declarations.

use std::collections::HashSet;

use fa_parser::SourceSpan;

use super::Resolution;
use crate::check::Checker;
use crate::checked::{ObjectOrigin, Type, Types};
use crate::codes;
use crate::syntax::{self, View};

impl Checker<'_> {
	pub(crate) fn resolving(&self, index: usize) -> bool {
		self.declared_types[index].state == Resolution::Resolving
	}

	/// An alias such as `type Forest = Map<String, Tree>` that `Tree` holds in turn. `Tree` is
	/// being resolved, so reading the alias again finds its slot. A cycle of such aliases alone
	/// has no slot.
	fn reread_alias(&mut self, index: usize, span: SourceSpan) -> Option<Type> {
		self.declared_types[index].state = Resolution::Rereading;
		let value_type = self.read_declaration(index, span);
		self.declared_types[index].state = Resolution::Resolving;
		value_type
	}

	/// The names lead to each other, and nothing on the way has a slot.
	pub(super) fn nameless_cycle(&mut self, span: SourceSpan) {
		self.error(
			codes::INFINITE_TYPE,
			"This type names itself, and only an object, a named union or an `Array` can hold itself. Use the name inside one of them, like `type Tree = { children: Map<String, Tree> }`",
			span,
		);
	}

	pub(super) fn recursive_slot(&mut self, mut index: usize, span: SourceSpan) -> Option<Type> {
		let mut aliases = HashSet::new();
		while aliases.insert(index) {
			let declared = &self.declared_types[index];
			if let Some((ty, _)) = declared.recursive {
				return Some(ty);
			}
			let name = self.text(declared.name);
			let declaration = self.types.declarations[index];
			let ty = match syntax::view(self.tree, declared.value) {
				_ if syntax::component(self.tree, declared.value).is_some() => {
					let origin = ObjectOrigin::Component(index);
					Type::Object(self.types.object_with_origin(origin, Vec::new()))
				}
				View::Object(_) => {
					let origin = ObjectOrigin::Declaration(index);
					let object = self.types.object_with_origin(origin, Vec::new());
					match syntax::is_cell(self.tree, declared.value) {
						true => Type::Cell(object),
						false => Type::Object(object),
					}
				}
				View::NamedUnion {
					members,
					are_errors,
				} => {
					let mut tags = Vec::new();
					for &member in members {
						let name = match syntax::view(self.tree, member) {
							View::Name(n) => n,
							View::Assignment { target, .. } => {
								syntax::identifier(self.tree, target)?
							}
							View::Function { .. } => continue,
							_ => return None,
						};
						tags.push((self.text(name).to_string(), None));
					}
					self.types
						.add_named_union(name, declaration, tags, are_errors)
				}
				View::Name(alias)
					if let Some(target) = self.declared_type(self.text(alias))
						&& self.resolving(target) =>
				{
					index = target;
					continue;
				}
				_ if syntax::generic_type(self.tree, declared.value)
					.is_some_and(|(name, _)| self.text(name) == "Array") =>
				{
					self.types.reserve_array(declaration)
				}
				_ => return self.reread_alias(index, span),
			};
			self.declared_types[index].recursive = Some((ty, span));
			return Some(ty);
		}
		self.nameless_cycle(span);
		None
	}

	/// Whether a type that names itself does not have its fields yet.
	pub(crate) fn is_open(&self, ty: Type) -> bool {
		let is_this = |&position: &usize| {
			let slot = self.declared_types[position].recursive;
			slot.is_some_and(|(slot, _)| slot == ty)
		};
		self.open_types.iter().any(is_this)
	}

	pub(super) fn finish_recursion(&mut self, index: usize, ty: Type) -> Option<Type> {
		let Some((reserved, span)) = self.declared_types[index].recursive else {
			return Some(ty);
		};
		self.types.complete(reserved, ty);
		if !self.types.finite(reserved) {
			self.error(
				codes::INFINITE_TYPE,
				"This type has no finite value. End the recursion with an optional, a collection or a union member without a recursive child",
				span,
			);
			return None;
		}
		let name = self.text(self.declared_types[index].name).to_owned();
		self.types.mark_recursive(reserved, name);
		self.check_cells(reserved, span)?;
		Some(reserved)
	}
}

impl Types {
	/// Empty collections and nullary members are leaves. A union needs one
	/// finite member, while a record needs all of its fields.
	pub(crate) fn finite(&self, ty: Type) -> bool {
		let mut pending = Vec::new();
		self.contains_type([ty], |t| {
			pending.push(t);
			false
		});
		let mut finite = HashSet::new();
		while !pending.is_empty() {
			let before = pending.len();
			pending.retain(|&t| {
				let possible = match t {
					Type::Object(id) => self
						.fields(id)
						.iter()
						.all(|f| finite.contains(&f.value_type)),
					Type::Cell(id) => finite.contains(&Type::Object(id)),
					Type::Tagged(id) => self.tagged(id).data().is_none_or(|v| finite.contains(&v)),
					Type::Union(id) => self.alternatives(id).iter().any(|t| finite.contains(t)),
					// Abstract generic fields carry a private Never marker. They are leaves.
					_ => true,
				};
				if possible {
					finite.insert(t);
				}
				!possible
			});
			if pending.len() == before || finite.contains(&ty) {
				break;
			}
		}
		finite.contains(&ty)
	}
}
