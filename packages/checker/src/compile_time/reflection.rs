//! `@typeToString` and `@typeToSchema`: a type as a value.

use std::collections::HashMap;
use std::iter;

use fa_parser::SourceSpan;

use super::{Constant, Data, MAXIMUM_NESTING, MAXIMUM_VALUES, too_large};
use crate::big_integers::big;
use crate::check::Checker;
use crate::checked::{
	ArrayStorage, FieldDefault, FieldMode, FieldsId, FunctionType, IntegerBase, IntegerType, Type,
};
use crate::codes;
use crate::syntax::{self, Pattern, View};
use crate::values::Wants;

/// A type around the one being described, by the name that a reference to it gives.
type Named = (String, Type);

/// The size in bits of each integer type, and whether it has negative values. `Integer` comes
/// before the types of its size.
pub(super) const BASES: [(IntegerBase, i128, bool); 11] = [
	(IntegerBase::Integer, 64, true),
	(IntegerBase::Int8, 8, true),
	(IntegerBase::Int16, 16, true),
	(IntegerBase::Int32, 32, true),
	(IntegerBase::Int64, 64, true),
	(IntegerBase::Int128, 128, true),
	(IntegerBase::UInt8, 8, false),
	(IntegerBase::UInt16, 16, false),
	(IntegerBase::UInt32, 32, false),
	(IntegerBase::UInt64, 64, false),
	(IntegerBase::UInt128, 128, false),
];

/// A member of the prelude type `Schema`, by its name until [`with_tags`] completes it.
pub(super) fn schema(member: &str, fields: Vec<(&str, Data)>) -> Data {
	let data = (!fields.is_empty()).then(|| Box::new(record(fields)));
	Data::Member(member.to_owned(), data)
}

/// Gives their tag to the members of a schema.
fn with_tags(data: Data, tags: &HashMap<&str, String>) -> Data {
	match data {
		Data::Member(name, data) => {
			let data = data.map(|data| Box::new(with_tags(*data, tags)));
			Data::Member(tags[name.as_str()].clone(), data)
		}
		Data::Items(items) => Data::Items(
			items
				.into_iter()
				.map(|item| with_tags(item, tags))
				.collect(),
		),
		Data::Fields(fields) => {
			let fields = fields.into_iter();
			Data::Fields(
				fields
					.map(|(name, data)| (name, with_tags(data, tags)))
					.collect(),
			)
		}
		data => data,
	}
}

pub(super) fn record(fields: Vec<(&str, Data)>) -> Data {
	let fields = fields.into_iter();
	Data::Fields(fields.map(|(name, data)| (name.to_owned(), data)).collect())
}

fn text(text: &str) -> Data {
	Data::String(text.to_owned())
}

/// The flags of a `Fields` type, whose paths like `nested.name` are in order.
fn flags(paths: &[&str]) -> Data {
	let mut items = Vec::new();
	let mut rest = paths;
	while let Some(first) = rest.first() {
		let (name, _) = first.split_once('.').unwrap_or((first, ""));
		let inner = rest
			.iter()
			.map_while(|path| path.strip_prefix(name)?.strip_prefix('.'));
		let group: Vec<_> = inner.collect();
		rest = &rest[group.len().max(1)..];
		items.push(record(vec![("name", text(name)), ("flags", flags(&group))]));
	}
	Data::Items(items)
}

impl Checker<'_> {
	pub(crate) fn fields_name(&self, id: FieldsId) -> String {
		fn list(flags: &Data) -> String {
			let Data::Items(items) = flags else {
				return String::new();
			};
			let names = items.iter().filter_map(|flag| match flag {
				Data::Fields(fields) => match fields.as_slice() {
					[(_, Data::String(name)), (_, flags)] => Some(match list(flags) {
						inner if inner.is_empty() => name.clone(),
						inner => format!("{name} {inner}"),
					}),
					_ => None,
				},
				_ => None,
			});
			let names: Vec<_> = names.collect();
			match names.is_empty() {
				true => String::new(),
				false => format!("{{ {} }}", names.join(", ")),
			}
		}
		let paths: Vec<_> = self.types.flags(id).iter().map(String::as_str).collect();
		format!("Fields {}", list(&flags(&paths)))
	}

	/// A type that the library declares for the prelude.
	pub(super) fn prelude_type(&mut self, name: &str, span: SourceSpan) -> Option<Type> {
		let name = self.modules.prelude(name)?;
		let position = self.type_named(name)?;
		self.resolved(position, span)
	}

	/// The name of the type where it is written, or else its spelling.
	pub(super) fn type_to_string(&mut self, index: usize) -> Option<Constant> {
		let ty = self.type_or_constraint(index, true)?;
		let name = self.name_written(index, ty);
		Some(Constant {
			ty: Type::String,
			data: Data::String(name.unwrap_or_else(|| self.type_name(ty))),
		})
	}

	pub(super) fn type_to_schema(&mut self, index: usize) -> Option<Constant> {
		let (ty, span) = (self.type_or_constraint(index, true)?, self.span(index));
		let result = self.prelude_type("Schema", span)?;
		self.compile_time.described = 0;
		let written = self.name_written(index, ty);
		let data = match written.filter(|_| self.declared_name(ty).is_none()) {
			Some(name) => {
				let definition = self.structure(ty, &mut vec![(name.clone(), ty)], span)?;
				schema(
					"Named",
					vec![("name", text(&name)), ("definition", definition)],
				)
			}
			None => self.schema_of(ty, &mut Vec::new(), span)?,
		};
		if data.nesting() > MAXIMUM_NESTING {
			return self.refuse_large(true, span);
		}
		let members = self.types.members(&result).iter();
		let tags = members.filter_map(|member| match member {
			Type::Tagged(id) => Some(self.types.tagged(*id)),
			_ => None,
		});
		let tags = tags
			.map(|member| (member.name.as_str(), member.ir_tag()))
			.collect();
		let data = with_tags(data, &tags);
		Some(Constant { ty: result, data })
	}

	fn refuse_large<T>(&mut self, is_nested: bool, span: SourceSpan) -> Option<T> {
		if !self.compile_time.is_too_large {
			self.compile_time.is_too_large = true;
			let message = format!("The schema passes a limit: {}", too_large(is_nested));
			self.error(codes::EVALUATION_LIMIT, message, span);
		}
		None
	}

	/// The name of the declaration that this expression names. A generic parameter stands for its
	/// argument.
	fn name_written(&mut self, index: usize, ty: Type) -> Option<String> {
		let index = syntax::ungrouped(self.tree, index);
		if let View::Name(name) = syntax::view(self.tree, index)
			&& self.bound_type(self.text(name)).is_some()
		{
			return None;
		}
		if self.generic_at(None, index).is_some() {
			return self.declared_name(ty);
		}
		let name = self.referenced_declaration(None, index)?;
		self.type_named(name).map(|_| self.text(name).to_owned())
	}

	/// The declaration that gives this type. A type keeps no trace of its aliases.
	pub(crate) fn declared_name(&self, ty: Type) -> Option<String> {
		let has_name = match ty {
			Type::Object(id) => !self.types.is_tuple(id) && !self.is_range(ty),
			Type::Fields(_) | Type::Enumeration(_) | Type::Cell(_) => true,
			_ => self.types.union_owner(ty) == Some(ty),
		};
		if !has_name {
			return None;
		}
		let is_it = |known| match (known, ty) {
			// The contents of a shared value have the name of its type.
			(Type::Cell(cell), Type::Object(contents)) => cell == contents,
			_ => known == ty,
		};
		let declared = self.declared_types.iter().enumerate();
		let declared = declared.filter(|(_, declared)| declared.known().is_some_and(is_it));
		let (position, _) =
			declared.min_by_key(|(_, declared)| syntax::names_type(self.tree, declared.value()))?;
		let name = self.specialization_name(position);
		Some(name.unwrap_or_else(|| self.text(self.declared_types[position].name).to_owned()))
	}

	/// `within` holds the names around this type, which their own definitions refer to.
	fn schema_of(&mut self, ty: Type, within: &mut Vec<Named>, span: SourceSpan) -> Option<Data> {
		let name = self.declared_name(ty);
		let name = name.or_else(|| self.types.recursive_name(ty).map(str::to_owned));
		let Some(name) = name else {
			return self.structure(ty, within, span);
		};
		let around = within.iter().find(|(_, around)| *around == ty);
		if let Some((name, _)) = around {
			return Some(schema("Reference", vec![("name", text(name))]));
		}
		// Another type around this one can have the same name.
		let is_free = |name: &String| within.iter().all(|(around, _)| around != name);
		let others = (2..).map(|number| format!("{name}{number}"));
		let name = iter::once(name.clone()).chain(others).find(is_free)?;
		let named = ("name", text(&name));
		within.push((name, ty));
		let definition = self.structure(ty, within, span);
		within.pop();
		Some(schema("Named", vec![named, ("definition", definition?)]))
	}

	fn structure(&mut self, ty: Type, within: &mut Vec<Named>, span: SourceSpan) -> Option<Data> {
		// Each one is about ten values of the schema.
		self.compile_time.described += 1;
		if self.compile_time.described > MAXIMUM_VALUES / 10 {
			return self.refuse_large(false, span);
		}
		self.nested(span, 1, |checker| checker.structure_in(ty, within, span))
	}

	fn structure_in(
		&mut self,
		ty: Type,
		within: &mut Vec<Named>,
		span: SourceSpan,
	) -> Option<Data> {
		let value = |member, data| schema(member, vec![("value", data)]);
		let bits = |bits: i128| ("bits", Data::Integer(bits.into()));
		Some(match ty {
			Type::None => schema("None", vec![]),
			Type::BigInt => schema("BigInt", vec![]),
			Type::Percentage => schema("Percentage", vec![]),
			Type::Boolean => schema("Boolean", vec![]),
			Type::String => schema("String", vec![]),
			Type::Void => schema("Void", vec![]),
			Type::Never => schema("Never", vec![]),
			Type::Float => schema("Float", vec![bits(64)]),
			Type::Float32 => schema("Float", vec![bits(32)]),
			Type::Integer(number) => self.integer_schema(number),
			Type::FloatLiteral(bits) => value("FloatLiteral", Data::Float(bits)),
			Type::BooleanLiteral(literal) => value("BooleanLiteral", Data::Boolean(literal)),
			Type::Literal(id) => value("StringLiteral", text(self.types.literal(id))),
			Type::Fields(id) => {
				let paths = self.types.flags(id).iter().map(String::as_str);
				schema("Fields", vec![("flags", flags(&paths.collect::<Vec<_>>()))])
			}
			Type::Enumeration(id) => {
				let members = self.types.enumeration_members(id).map(|member| {
					let value = Data::Integer(member.value);
					record(vec![("name", text(&member.name)), ("value", value)])
				});
				schema("Enum", vec![("members", Data::Items(members.collect()))])
			}
			Type::Tagged(_) => self.union_schema(&[ty], within, span)?,
			Type::Union(_) if self.types.union_owner(ty) == Some(ty) => {
				let members = self.types.members(&ty).to_vec();
				self.union_schema(&members, within, span)?
			}
			Type::Union(_) => {
				let mut items = match self.without_none(ty) {
					// The named union beside `none` keeps its name.
					Some(rest) if self.declared_name(rest).is_some() => vec![rest],
					Some(rest) => self.types.members(&rest).to_vec(),
					None => Vec::new(),
				};
				items.extend(ty.may_be_none().then_some(Type::None));
				schema("Union", vec![("items", self.schemas(items, within, span)?)])
			}
			Type::Array(id) => {
				let item = self.types.item_type(id);
				let kind = match id.storage {
					ArrayStorage::Bytes => return Some(schema("Bytes", vec![])),
					ArrayStorage::Inline(limit) => {
						let capacity = ("capacity", Data::Integer(i128::from(limit).into()));
						let item = self.schema_of(item, within, span)?;
						return Some(schema("InlineArray", vec![("item", item), capacity]));
					}
					ArrayStorage::Growing => "GrowingArray",
					ArrayStorage::Dynamic => "Array",
					ArrayStorage::Pool => "Pool",
					ArrayStorage::GrowingPool => "GrowingPool",
				};
				self.collection_schema(kind, None, item, within, span)?
			}
			Type::Table(id) => {
				let kind = format!("{:?}", id.kind);
				let (key, item) = match self.types.map_pair(id) {
					Some((key, value)) => (Some(key), value),
					None => (None, self.types.table_item(id)),
				};
				self.collection_schema(&kind, key, item, within, span)?
			}
			Type::Object(id) if self.types.is_tuple(id) => {
				let items = self.types.fields(id).iter().map(|field| field.value_type);
				let items = items.collect();
				schema("Tuple", vec![("items", self.schemas(items, within, span)?)])
			}
			Type::Object(id) if !self.is_range(ty) && self.types.component(ty).is_none() => {
				let mut properties = Vec::new();
				for field in self.types.fields(id).to_vec() {
					if field.name.starts_with('#') || field.required_method {
						continue;
					}
					let definition = self.schema_of(field.value_type, within, span)?;
					let default = match field.default {
						Some(default) => self.default_schema(default, field.value_type),
						None => Data::None,
					};
					let is_readonly = field.mode == FieldMode::Readonly;
					properties.push(property(&field.name, definition, is_readonly, default));
				}
				schema("Object", vec![("properties", Data::Items(properties))])
			}
			Type::Function(id) => {
				let signature = self.types.function(id).clone();
				self.function_schema(&signature, within, span)?
			}
			Type::Object(_)
			| Type::Task(_)
			| Type::Subscription
			| Type::Pointer(_)
			| Type::Cell(_) => {
				let message = format!("{} has no schema", self.describe(ty));
				self.error(codes::NO_SCHEMA, message, span);
				return None;
			}
		})
	}

	fn schemas(
		&mut self,
		types: Vec<Type>,
		within: &mut Vec<Named>,
		span: SourceSpan,
	) -> Option<Data> {
		let schemas = types.into_iter().map(|ty| self.schema_of(ty, within, span));
		schemas.collect::<Option<_>>().map(Data::Items)
	}

	fn integer_schema(&self, number: IntegerType) -> Data {
		if number.minimum == number.maximum {
			let value = big(number.minimum);
			return schema("IntegerLiteral", vec![("value", Data::BigInteger(value))]);
		}
		let whole = number.base.whole(self.target);
		let bound = |bound, whole| match bound == whole {
			true => Data::None,
			false => Data::BigInteger(big(bound)),
		};
		let mut bases = BASES.iter();
		let (_, bits, is_signed) = bases
			.find(|(base, ..)| *base == number.base)
			.expect("a base");
		schema(
			"Integer",
			vec![
				("bits", Data::Integer((*bits).into())),
				("signed", Data::Boolean(*is_signed)),
				("min", bound(number.minimum, whole.minimum)),
				("max", bound(number.maximum, whole.maximum)),
			],
		)
	}

	fn union_schema(
		&mut self,
		members: &[Type],
		within: &mut Vec<Named>,
		span: SourceSpan,
	) -> Option<Data> {
		let mut items = Vec::with_capacity(members.len());
		let mut errors = false;
		for &member in members {
			let Type::Tagged(id) = member else {
				return None;
			};
			let tagged = self.types.tagged(id);
			let (name, data) = (tagged.name.clone(), tagged.data());
			errors = tagged.is_error;
			let definition = match data {
				Some(data) => self.schema_of(data, within, span)?,
				None => Data::None,
			};
			items.push(record(vec![
				("name", text(&name)),
				("definition", definition),
			]));
		}
		let members = ("members", Data::Items(items));
		Some(schema(
			"NamedUnion",
			vec![("errors", Data::Boolean(errors)), members],
		))
	}

	fn collection_schema(
		&mut self,
		kind: &str,
		key: Option<Type>,
		item: Type,
		within: &mut Vec<Named>,
		span: SourceSpan,
	) -> Option<Data> {
		let key = match key {
			Some(key) => self.schema_of(key, within, span)?,
			None => Data::None,
		};
		let item = self.schema_of(item, within, span)?;
		Some(schema(
			"Collection",
			vec![("kind", text(kind)), ("key", key), ("item", item)],
		))
	}

	fn function_schema(
		&mut self,
		signature: &FunctionType,
		within: &mut Vec<Named>,
		span: SourceSpan,
	) -> Option<Data> {
		let mut parameters = Vec::with_capacity(signature.parameters.len());
		for (position, &ty) in signature.parameters.iter().enumerate() {
			let definition = self.schema_of(ty, within, span)?;
			let name = format!("parameter{}", position + 1);
			parameters.push(property(&name, definition, false, Data::None));
		}
		let returns = self.schema_of(signature.result, within, span)?;
		let errors = match signature.errors {
			Type::Never => Data::None,
			errors => self.schema_of(errors, within, span)?,
		};
		Some(schema(
			"Function",
			vec![
				("parameters", Data::Items(parameters)),
				("returns", returns),
				("errors", errors),
				("isAsync", Data::Boolean(signature.is_async)),
			],
		))
	}

	/// The literal type of a default that is a literal.
	fn default_schema(&mut self, default: FieldDefault, field: Type) -> Data {
		let ty = match default {
			FieldDefault::Literal(ty) => Some(ty),
			FieldDefault::Expression { node, .. } if is_literal(self, node) => {
				let wants = Wants::Type(field);
				let constant = self.computed(None, node, wants);
				constant.and_then(|constant| self.exact_type(&constant))
			}
			_ => None,
		};
		let literal = ty.and_then(|ty| match ty {
			Type::Enumeration(_) => None,
			_ => self.structure(ty, &mut Vec::new(), SourceSpan::new(0, 0)),
		});
		literal.unwrap_or(Data::None)
	}
}

fn property(name: &str, definition: Data, is_readonly: bool, default: Data) -> Data {
	record(vec![
		("name", text(name)),
		("definition", definition),
		("isReadonly", Data::Boolean(is_readonly)),
		("default", default),
	])
}

fn is_literal(checker: &Checker, index: usize) -> bool {
	let index = syntax::ungrouped(checker.tree, index);
	matches!(
		syntax::pattern(checker.tree, index),
		Pattern::Literal | Pattern::None
	)
}
