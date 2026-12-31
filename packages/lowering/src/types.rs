//! Compile source types to finite layouts. Recursive occurrences are
//! references on the first pass, and bound to the table on the second.

use std::cell::RefCell;
use std::sync::{Mutex, PoisonError};

use fa_checker::checked::{self, ArrayStorage, Type};
use fa_ir::{Field, Layouts, Range};
use rustc_hash::FxHashMap as HashMap;

use super::Builder;

pub(super) fn layouts(types: &checked::Types) -> Layouts {
	let raw = Layouts::default();
	let shapes = Shapes {
		known: &Known::default(),
		shared: None,
		types,
		layouts: &raw,
		empty: &fa_ir::Type::None,
	};
	Layouts::new(
		types
			.recursive()
			.map(|ty| (types.identity(ty), shapes.definition(ty)))
			.collect(),
	)
}

pub(super) fn storage(types: &checked::Types, layouts: &Layouts, ty: Type) -> fa_ir::Type {
	Shapes {
		known: &Known::default(),
		shared: None,
		types,
		layouts,
		empty: &fa_ir::Type::None,
	}
	.storage_type(ty)
}

/// A module reference stores the path to its place, never the place itself.
pub(super) fn module(
	types: &checked::Types,
	layouts: &Layouts,
	module: &checked::Module,
) -> fa_ir::Type {
	let shapes = Shapes {
		known: &Known::default(),
		shared: None,
		types,
		layouts,
		empty: &fa_ir::Type::None,
	};
	module.selection.map_or_else(
		|| shapes.storage_type(module.value_type),
		|selection| shapes.selection_type(selection),
	)
}

/// The types that the functions already use, for all of them to share these.
pub(super) type Known = RefCell<HashMap<Type, fa_ir::Type>>;

/// The types of the functions that several threads lower, by identity. Two types with the same
/// contents in memory are equal at once, whatever their size.
#[derive(Default)]
pub(super) struct Shared(Mutex<HashMap<u64, fa_ir::Type>>);

impl Shared {
	/// The type that the other threads use, when it is this one.
	fn known(&self, identity: u64, found: fa_ir::Type) -> fa_ir::Type {
		let mut types = self.0.lock().unwrap_or_else(PoisonError::into_inner);
		let known = types.entry(identity).or_insert_with(|| found.clone());
		match *known == found {
			true => known.clone(),
			false => found,
		}
	}
}

struct Shapes<'a> {
	known: &'a Known,
	shared: Option<&'a Shared>,
	types: &'a checked::Types,
	layouts: &'a Layouts,
	empty: &'a fa_ir::Type,
}

impl Builder<'_> {
	fn shapes(&self) -> Shapes<'_> {
		Shapes {
			known: &self.context.known_types,
			shared: self.context.shared_types,
			types: self.context.types,
			layouts: self.context.layouts,
			empty: &self.empty_item,
		}
	}
	pub(super) fn storage_type(&self, ty: Type) -> fa_ir::Type {
		self.shapes().storage_type(ty)
	}
	pub(super) fn value_type(&self, ty: Type) -> fa_ir::Type {
		self.shapes().value_type(ty)
	}
	pub(super) fn selection_type(&self, ty: checked::Selection) -> fa_ir::Type {
		self.shapes().selection_type(ty)
	}
}

impl Shapes<'_> {
	/// `Never` can occur in an empty array, a parameter with no possible
	/// argument, or an uninhabited field. These positions have no data.
	/// A function result keeps `Never` to describe its control flow.
	fn storage_type(&self, ty: Type) -> fa_ir::Type {
		match ty {
			Type::Never => fa_ir::Type::None,
			_ => self.value_type(ty),
		}
	}

	fn value_type(&self, value_type: Type) -> fa_ir::Type {
		// The type of an empty item changes the types that hold it.
		let is_recursive = self.types.is_recursive(value_type);
		if !is_recursive && *self.empty != fa_ir::Type::None {
			return self.definition(value_type);
		}
		if let Some(known) = self.known.borrow().get(&value_type) {
			return known.clone();
		}
		let found = match is_recursive {
			true => self.layouts.reference(self.types.identity(value_type)),
			false => self.definition(value_type),
		};
		let found = match self.shared {
			Some(shared) => shared.known(self.types.identity(value_type), found),
			None => found,
		};
		(self.known.borrow_mut()).insert(value_type, found.clone());
		found
	}

	fn definition(&self, value_type: Type) -> fa_ir::Type {
		match value_type {
			Type::Integer(integer) => {
				let (minimum, maximum) = integer.range();
				fa_ir::Type::Integer(match integer.base.is_wide() {
					true => Range::wide(minimum, maximum),
					false => Range::new(minimum, maximum),
				})
			}
			Type::Fields(id) => fa_ir::Type::Fields(self.types.flags(id).to_vec()),
			Type::Enumeration(id) => fa_ir::Type::Enumeration(
				self.types
					.enumeration(id)
					.members
					.iter()
					.map(|member| fa_ir::Member {
						name: member.name.clone(),
						value: member.value,
					})
					.collect(),
			),
			Type::Tagged(id) => {
				let member = self.types.tagged(id);
				let tag = member.ir_tag();
				fa_ir::Type::Tagged(
					if let Some(literal) = member.literal()
						&& !member.is_error
					{
						fa_ir::Tagged::transparent(tag, self.value_type(literal.value_type))
					} else {
						fa_ir::Tagged::new(tag, member.data().map(|data| self.storage_type(data)))
					},
				)
			}
			Type::Float | Type::FloatLiteral(_) => fa_ir::Type::Float64,
			Type::BigInt => fa_ir::Type::BigInt,
			Type::Float32 => fa_ir::Type::Float32,
			Type::Percentage => fa_ir::Type::Percentage,
			Type::Boolean | Type::BooleanLiteral(_) => fa_ir::Type::Boolean,
			Type::String | Type::Literal(_) => fa_ir::Type::String,
			Type::None => fa_ir::Type::None,
			Type::Union(union) => {
				let distinguish_objects = self.types.has_object_choice(value_type);
				// Keep one hull per integer representation. The string
				// literals follow each other and all become one String.
				let integers = [false, true].into_iter().filter_map(|wide| {
					self.types
						.integer_storage(value_type, Some(wide))
						.map(Type::Integer)
				});
				let others = self
					.types
					.alternatives(union)
					.iter()
					.copied()
					.filter(|item| !matches!(item, Type::Integer(_)));
				let mut alternatives: Vec<_> = integers
					.chain(others)
					.map(|alternative| {
						let data = self.value_type(alternative);
						if distinguish_objects
							&& let Type::Object(id) = alternative
							&& !self.types.is_tuple(id)
						{
							fa_ir::Type::Tagged(fa_ir::Tagged::transparent(
								self.types.object_tag(id),
								data,
							))
						} else {
							data
						}
					})
					.collect();
				alternatives.dedup();
				fa_ir::Type::union(alternatives)
			}
			Type::Table(id) => {
				let item = Box::new(self.storage_type(self.types.table_item(id)));
				if id.is_map() {
					fa_ir::Type::Map(item)
				} else {
					fa_ir::Type::Set(item)
				}
			}
			Type::Function(id) => {
				let signature = self.types.function(id);
				fa_ir::Type::Function(Box::new(fa_ir::FunctionType {
					parameters: signature
						.parameters
						.iter()
						.chain(signature.requirements())
						.enumerate()
						.map(|(position, &parameter)| fa_ir::Parameter {
							ownership: if signature.takes(position) {
								fa_ir::Ownership::Owned
							} else if signature.mutates(position) {
								fa_ir::Ownership::Mutable
							} else {
								fa_ir::Ownership::Borrowed
							},
							value_type: signature.dependent(position).map_or_else(
								|| self.storage_type(parameter),
								|d| self.selection_type(d.input()),
							),
							is_followed: false,
						})
						.collect(),
					result: signature.returned().map_or_else(
						|| self.value_type(signature.result),
						|s| self.selection_type(s),
					),
					errors: signature
						.errors
						.has_values()
						.then(|| self.value_type(signature.errors)),
					is_async: signature.is_async,
				}))
			}
			Type::Task(id) => {
				let task = self.types.task(id);
				let errors = task.errors.has_values();
				fa_ir::Type::Task(Box::new(fa_ir::TaskType {
					result: self.value_type(task.result),
					errors: errors.then(|| self.value_type(task.errors)),
				}))
			}
			Type::Subscription => fa_ir::Type::Observer,
			Type::Pointer(_) => fa_ir::Type::Pointer,
			Type::Cell(object) => {
				// The name in the source, then what makes it unique in the program.
				let name = self.types.worker(value_type);
				let identity = || self.types.identity(value_type);
				let worker = name.map(|name| format!("{name}@{:x}", identity()));
				fa_ir::Type::cell(self.value_type(Type::Object(object)), worker)
			}
			Type::Array(id) => {
				let item = match self.types.item_type(id) {
					Type::Never => self.empty.clone(),
					item => self.value_type(item),
				};
				let storage = match id.storage {
					ArrayStorage::Dynamic => fa_ir::ArrayStorage::Dynamic,
					ArrayStorage::Growing => fa_ir::ArrayStorage::Growing,
					ArrayStorage::Inline(capacity) => fa_ir::ArrayStorage::Inline(capacity),
					ArrayStorage::Bytes => return fa_ir::Type::Bytes,
					ArrayStorage::Pool | ArrayStorage::GrowingPool => fa_ir::ArrayStorage::Pool,
					ArrayStorage::Columnar | ArrayStorage::GrowingColumnar => {
						fa_ir::ArrayStorage::Columnar
					}
				};
				fa_ir::Type::Array(Box::new(item), storage)
			}
			Type::Object(object) => {
				let fields = self.types.fields(object).iter();
				let fields = fields.map(|field| Field {
					is_state: field.mode == checked::FieldMode::State,
					..Field::new(&field.name, self.storage_type(field.value_type))
				});
				fa_ir::Type::Record(fields.collect())
			}
			Type::Void => fa_ir::Type::Void,
			Type::Never => fa_ir::Type::Never,
		}
	}

	fn selection_type(&self, selection: checked::Selection) -> fa_ir::Type {
		fa_ir::Type::Selection(Box::new(fa_ir::Selection {
			owner: self.storage_type(selection.owner),
			item: self.storage_type(selection.item),
			optional: selection.optional,
		}))
	}
}
