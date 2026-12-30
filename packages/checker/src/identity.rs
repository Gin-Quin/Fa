//! Numbers that name the same declaration, type or contract in every compilation. The positions
//! of a table depend on what was checked before, so nothing that outlives a compilation uses
//! them: an identity comes only from names, files and structure.

use std::cmp::Ordering;
use std::hash::{DefaultHasher, Hash, Hasher};

use fa_parser::Name;

use crate::check::Checker;
use crate::checked::{FunctionType, ObjectOrigin, Type, Types};

pub fn identity(parts: impl Hash) -> u64 {
	let mut hasher = DefaultHasher::new();
	parts.hash(&mut hasher);
	hasher.finish()
}

impl Checker<'_> {
	/// A name of a file, a namespace or a block.
	pub(crate) fn name_identity(&self, name: Name) -> u64 {
		let scope = self.modules.scope_of(name);
		identity((self.modules.scope_identity(scope), self.text(name)))
	}

	/// The declared type being read.
	pub(crate) fn type_declaration(&self) -> u64 {
		let position = self
			.type_scope
			.expect("a type is read from its declaration");
		self.types.declarations[position]
	}

	/// Runs `check` for the declaration with this identity: what it generates belongs to it.
	pub(crate) fn producing<T>(&mut self, identity: u64, check: impl FnOnce(&mut Self) -> T) -> T {
		let producer = std::mem::replace(&mut self.producer, identity);
		let result = check(self);
		self.producer = producer;
		result
	}

	/// The identity of the next thing that the declaration being checked generates.
	pub(crate) fn generated_identity(&mut self) -> u64 {
		let count = self.generated.entry(self.producer).or_default();
		*count += 1;
		identity((self.producer, *count))
	}

	/// A type or a function, for the identity of its generic arguments.
	pub(crate) fn member_identity(&self, name: Name, owner: Option<usize>, arguments: u64) -> u64 {
		let scope = match owner {
			Some(owner) => self.types.declarations[owner],
			None => self.modules.scope_identity(self.modules.current),
		};
		identity((scope, self.text(name), arguments))
	}

	/// Interns a signature with its identity: only the checker knows the modules that its
	/// contract names.
	pub(crate) fn add_signature(&mut self, signature: FunctionType) -> Type {
		let parts = |types: &[Type]| -> Vec<_> {
			types.iter().map(|&ty| self.types.identity(ty)).collect()
		};
		let identity = identity((
			parts(&signature.parameters),
			parts(&[signature.result, signature.errors]),
			(
				signature.prints_arguments,
				signature.variadic,
				signature.is_async,
				signature.is_lent,
			),
			(signature.names.iter())
				.map(|&name| self.text(name))
				.collect::<Vec<_>>(),
			self.contract_identity(&signature.contract),
		));
		self.types.function_type(signature, identity)
	}
}

impl Types {
	/// A nominal type is its declaration, so that no cycle of types is ever followed.
	pub fn identity(&self, ty: Type) -> u64 {
		self.identity_with(ty, true)
	}

	/// The identity that a type shares with those whose fields only differ by how the source
	/// declares them: `state`, `readonly` or with a default.
	pub(crate) fn storage_identity(&self, ty: Type) -> u64 {
		self.identity_with(ty, false)
	}

	fn identity_with(&self, ty: Type, has_marks: bool) -> u64 {
		let part = |ty| self.identity_with(ty, has_marks);
		let parts = |types: &[Type]| -> Vec<_> { types.iter().map(|&ty| part(ty)).collect() };
		match ty {
			Type::Literal(id) => identity(("literal", self.literal(id))),
			Type::Fields(id) => identity(("fields", self.flags(id))),
			Type::Enumeration(id) => {
				let members: Vec<_> = self.enumeration_members(id).map(|m| m.value).collect();
				identity(("enumeration", self.enumeration(id).declaration, members))
			}
			Type::Tagged(id) => {
				let member = self.tagged(id);
				identity(("member", member.declaration, member.tag()))
			}
			Type::Object(id) => {
				let fields = self.fields(id).iter();
				let fields = fields.map(|field| {
					let marks = (field.mode, field.required_method, field.default.is_some());
					(
						&field.name,
						part(field.value_type),
						has_marks.then_some(marks),
					)
				});
				match self.object_origin(id) {
					// Its fields can still be unknown.
					ObjectOrigin::Declaration(owner) => {
						identity(("object", self.declarations[owner]))
					}
					ObjectOrigin::Component(owner) => {
						identity(("element", self.declarations[owner]))
					}
					ObjectOrigin::Payload(owner) => {
						identity((self.declarations[owner], fields.collect::<Vec<_>>()))
					}
					ObjectOrigin::Structure => identity(("record", fields.collect::<Vec<_>>())),
					ObjectOrigin::Callback(table) => identity(("closures", table)),
					ObjectOrigin::Rebuilt(schema) => identity(("rebuilt", schema)),
				}
			}
			Type::Array(id) => match self.recursive_array(id) {
				Some(declaration) => identity(("recursive", declaration)),
				None => identity(("array", part(self.item_type(id)), id.storage)),
			},
			Type::Table(id) => identity(("table", part(self.table_item(id)), id.kind)),
			Type::Union(id) => identity(("union", parts(self.alternatives(id)))),
			Type::Function(id) => identity(("function", self.function_identity(id))),
			Type::Task(id) => {
				let task = self.task(id);
				identity(("task", parts(&[task.result, task.errors])))
			}
			Type::Cell(id) => identity(("cell", part(Type::Object(id)))),
			Type::Pointer(id) => identity(("pointer", part(self.pointer_target(id)))),
			scalar => identity(("scalar", scalar)),
		}
	}

	/// The order of the alternatives of a union: by kind, then by what the source writes.
	pub(crate) fn order(&self, first: Type, second: Type) -> Ordering {
		match (first, second) {
			_ if first == second => Ordering::Equal,
			(Type::Literal(a), Type::Literal(b)) => self.literal(a).cmp(self.literal(b)),
			(Type::Tagged(a), Type::Tagged(b)) => {
				let owner = |id| {
					let member = self.tagged(id);
					(&member.union_name, member.declaration)
				};
				owner(a).cmp(&owner(b)).then(a.cmp(&b))
			}
			(Type::Enumeration(a), Type::Enumeration(b)) => {
				let name = |id| &self.enumeration(id).name;
				(name(a).cmp(name(b)))
					.then_with(|| self.identity(first).cmp(&self.identity(second)))
			}
			(Type::Object(a), Type::Object(b)) => {
				let (a, b) = (self.fields(a), self.fields(b));
				let names = a.iter().map(|f| &f.name).cmp(b.iter().map(|f| &f.name));
				// Two unions with the same storage have their members at the same positions.
				let storage = |ty| self.storage_identity(ty);
				(names.then_with(|| storage(first).cmp(&storage(second))))
					.then_with(|| self.identity(first).cmp(&self.identity(second)))
			}
			(Type::Array(_), Type::Array(_))
			| (Type::Table(_), Type::Table(_))
			| (Type::Fields(_), Type::Fields(_))
			| (Type::Task(_), Type::Task(_))
			| (Type::Pointer(_), Type::Pointer(_))
			| (Type::Function(_), Type::Function(_)) => self.identity(first).cmp(&self.identity(second)),
			_ => first.cmp(&second),
		}
	}
}
