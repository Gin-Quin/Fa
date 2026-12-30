//! Types without the positions of a table, for what one check tells the next. A declared type is
//! its identity. The types that hold a contract or a default have no such form.

use std::collections::HashMap;

use crate::check::Checker;
use crate::checked::{ArrayStorage, Field, FieldMode, ObjectOrigin, TableKind, Type};

#[derive(Clone, Debug)]
pub(crate) enum Portable {
	/// It holds no position.
	Plain(Type),
	Literal(String),
	/// An error of the prelude.
	Builtin(String),
	/// A declared type, or one member of it.
	Declared(u64),
	Array(Box<Self>, ArrayStorage),
	Table(Box<Self>, TableKind),
	Record(Vec<(String, FieldMode, Self)>),
	Union(Vec<Self>),
	/// Its result and its errors.
	Task(Box<(Self, Self)>),
	Pointer(Box<Self>),
}

impl Checker<'_> {
	pub(crate) fn portable(&self, ty: Type) -> Option<Portable> {
		let types = &self.types;
		Some(match ty {
			Type::Literal(id) => Portable::Literal(types.literal(id).to_owned()),
			Type::Tagged(id) if types.tagged(id).declaration == 0 => {
				Portable::Builtin(types.tagged(id).name.clone())
			}
			Type::Tagged(_) | Type::Enumeration(_) | Type::Cell(_) => {
				Portable::Declared(types.identity(ty))
			}
			Type::Object(id) => match types.object_origin(id) {
				ObjectOrigin::Declaration(_) | ObjectOrigin::Component(_) => {
					Portable::Declared(types.identity(ty))
				}
				ObjectOrigin::Structure => {
					let field = |field: &Field| {
						let is_plain = !field.required_method && field.default.is_none();
						let ty = self.portable(field.value_type).filter(|_| is_plain)?;
						Some((field.name.clone(), field.mode, ty))
					};
					let fields = types.fields(id).iter().map(field);
					Portable::Record(fields.collect::<Option<_>>()?)
				}
				_ => return None,
			},
			Type::Array(id) if types.recursive_array(id).is_none() => {
				let item = self.portable(types.item_type(id))?;
				Portable::Array(Box::new(item), id.storage)
			}
			Type::Table(id) => {
				let item = self.portable(types.table_item(id))?;
				Portable::Table(Box::new(item), id.kind)
			}
			Type::Union(id) => {
				let alternatives = types.alternatives(id).iter();
				let alternatives = alternatives.map(|&ty| self.portable(ty));
				Portable::Union(alternatives.collect::<Option<_>>()?)
			}
			Type::Task(id) => {
				let task = types.task(id);
				let parts = (self.portable(task.result)?, self.portable(task.errors)?);
				Portable::Task(Box::new(parts))
			}
			Type::Pointer(id) => {
				Portable::Pointer(Box::new(self.portable(types.pointer_target(id))?))
			}
			Type::Array(_) | Type::Fields(_) | Type::Function(_) => return None,
			plain => Portable::Plain(plain),
		})
	}

	/// The type in the table of this check, unless a declaration that it needs is unknown.
	pub(crate) fn install(&mut self, ty: &Portable) -> Option<Type> {
		Some(match ty {
			Portable::Plain(ty) => *ty,
			Portable::Literal(text) => self.types.add_literal(text),
			Portable::Builtin(name) => Type::Tagged(self.builtin_error(name)?),
			Portable::Declared(identity) => *self.revision.declared.get(identity)?,
			Portable::Array(item, storage) => {
				let item = self.install(item)?;
				self.types.array_with_storage(item, *storage)
			}
			Portable::Table(item, kind) => {
				let item = self.install(item)?;
				self.types.table(item, *kind)
			}
			Portable::Record(fields) => {
				let mut installed = Vec::with_capacity(fields.len());
				for (name, mode, ty) in fields {
					let mut field = Field::new(name.clone(), self.install(ty)?);
					field.mode = *mode;
					installed.push(field);
				}
				Type::Object(self.types.add_object(installed))
			}
			Portable::Union(alternatives) => {
				let alternatives = alternatives.iter().map(|ty| self.install(ty));
				let alternatives: Vec<_> = alternatives.collect::<Option<_>>()?;
				self.types.union(alternatives)
			}
			Portable::Task(parts) => {
				let (result, errors) = (self.install(&parts.0)?, self.install(&parts.1)?);
				self.types.task_type(result, errors)
			}
			Portable::Pointer(target) => {
				let target = self.install(target)?;
				self.types.pointer(target)
			}
		})
	}

	/// The declared types by identity, and the members of the named unions.
	pub(crate) fn declared_identities(&self) -> HashMap<u64, Type> {
		let mut found = HashMap::new();
		for declared in &self.declared_types {
			let Some(ty) = declared.known() else { continue };
			for &member in self.types.members(&ty) {
				if matches!(
					member,
					Type::Object(_) | Type::Tagged(_) | Type::Enumeration(_) | Type::Cell(_)
				) {
					found.insert(self.types.identity(member), member);
				}
			}
		}
		found
	}
}
