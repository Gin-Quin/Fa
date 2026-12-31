//! `TypeFromSchema<schema>`: the type that a value of the prelude type `Schema` describes.

use std::collections::HashSet;

use fa_parser::SourceSpan;
use fa_parser::tokenize::is_name;

use super::Data;
use super::constant::member_name;
use super::reflection::BASES;
use crate::check::Checker;
use crate::checked::{
	ArrayStorage, Enumeration, Field, FieldDefault, FieldMode, FunctionType, Integer, IntegerType,
	Member, ObjectOrigin, Payload, TableKind, Type, UnionSource,
};
use crate::codes;
use crate::identity::identity;
use crate::intervals::Interval;
use crate::values::Wants;

/// The code of the error and its message. An error without a message is reported already.
type Refusal = Option<(&'static str, String)>;

/// The named schemas around the one being read.
type Around = Vec<(String, Type)>;

fn invalid<T>(message: impl Into<String>) -> Result<T, Refusal> {
	Err(Some((codes::INVALID_SCHEMA, message.into())))
}

fn field<'a>(data: &'a Data, name: &str) -> Option<&'a Data> {
	let Data::Fields(fields) = data else {
		return None;
	};
	let (_, data) = fields.iter().find(|(field, _)| field == name)?;
	Some(data)
}

fn text(data: Option<&Data>) -> &str {
	match data {
		Some(Data::String(text)) => text,
		_ => "",
	}
}

fn items(data: Option<&Data>) -> &[Data] {
	match data {
		Some(Data::Items(items)) => items,
		_ => &[],
	}
}

fn number(data: Option<&Data>) -> Option<Integer> {
	match data? {
		Data::Integer(number) => Some(*number),
		Data::BigInteger(number) => {
			let interval = Interval::for_big(number);
			(interval.minimum == interval.maximum).then_some(interval.minimum)
		}
		_ => None,
	}
}

/// The names of these members, which are public and different.
fn names(members: &[Data]) -> Result<Vec<String>, Refusal> {
	let mut found = HashSet::new();
	let names = members.iter().map(|member| {
		let name = text(field(member, "name"));
		if !is_name(name) {
			return invalid(format!("`{name}` is not a name of Fa"));
		}
		if !found.insert(name) {
			let message = format!("The schema has two members named `{name}`");
			return Err(Some((codes::DUPLICATE_SCHEMA_MEMBER, message)));
		}
		Ok(name.to_owned())
	});
	names.collect()
}

fn refers(data: &Data, name: &str) -> bool {
	match data {
		Data::Member(tag, Some(data)) if member_name(tag) == "Reference" => {
			text(field(data, "name")) == name
		}
		Data::Member(_, Some(data)) => refers(data, name),
		Data::Items(items) => items.iter().any(|item| refers(item, name)),
		Data::Fields(fields) => fields.iter().any(|(_, data)| refers(data, name)),
		_ => false,
	}
}

impl Checker<'_> {
	pub(crate) fn type_from_schema(
		&mut self,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Type> {
		let &[schema] = arguments else {
			let message = "`TypeFromSchema` takes one schema that the compiler knows";
			self.error(codes::GENERIC_ARITY, message, span);
			return None;
		};
		let wanted = self.prelude_type("Schema", span)?;
		let schema = self.computed(None, schema, Wants::Type(wanted))?;
		// The same declaration gives the same type for the same schema.
		let key = identity((self.producer, &schema.data));
		if let Some(&ty) = self.compile_time.rebuilt.get(&key) {
			return Some(ty);
		}
		match self.rebuilt(&schema.data, &mut Vec::new(), span) {
			Ok(ty) => {
				self.compile_time.rebuilt.insert(key, ty);
				Some(ty)
			}
			Err(refusal) => {
				if let Some((code, message)) = refusal {
					self.error(code, message, self.asked_at(span));
				}
				None
			}
		}
	}

	fn rebuilt(
		&mut self,
		schema: &Data,
		around: &mut Around,
		span: SourceSpan,
	) -> Result<Type, Refusal> {
		let ty = self.nested(span, 1, |checker| {
			Some(checker.rebuilt_in(schema, around, span))
		});
		ty.unwrap_or(Err(None))
	}

	fn rebuilt_in(
		&mut self,
		schema: &Data,
		around: &mut Around,
		span: SourceSpan,
	) -> Result<Type, Refusal> {
		let Data::Member(tag, data) = schema else {
			return invalid("This is not a schema");
		};
		let get = |name: &str| data.as_deref().and_then(|data| field(data, name));
		let bits = number(get("bits"));
		let member = member_name(tag);
		Ok(match member {
			"Named" => {
				let (name, Some(definition)) = (text(get("name")), get("definition")) else {
					return invalid("A named schema needs a definition");
				};
				return self.rebuilt_named(name, definition, around, span);
			}
			"Reference" => {
				let name = text(get("name"));
				let named = around.iter().rev().find(|(known, _)| known == name);
				let Some(&(_, ty)) = named else {
					let message = format!("No schema named `{name}` holds this reference");
					return Err(Some((codes::UNKNOWN_SCHEMA_REFERENCE, message)));
				};
				ty
			}
			"NamedUnion" | "Enum" => return self.rebuilt_named("Type", schema, around, span),
			"Boolean" => Type::Boolean,
			"String" => Type::String,
			"Bytes" => self.bytes(),
			"Percentage" => Type::Percentage,
			"BigInt" => Type::BigInt,
			"None" => Type::None,
			"Never" => Type::Never,
			"Void" => Type::Void,
			"Float" if bits.is_some_and(|bits| bits == 32) => Type::Float32,
			"Float" => Type::Float,
			"Integer" => {
				let is_signed = get("signed") != Some(&Data::Boolean(false));
				let mut bases = BASES.iter();
				let base = bases.find(|(_, size, signed)| {
					bits.is_some_and(|bits| bits == *size) && *signed == is_signed
				});
				let Some(&(base, ..)) = base else {
					return invalid("No integer type has this size");
				};
				let whole = base.whole(self.target);
				let bound = |name, whole| match get(name) {
					None | Some(Data::None) => Some(whole),
					bound => number(bound),
				};
				let minimum = bound("min", whole.minimum);
				let (Some(minimum), Some(maximum)) = (minimum, bound("max", whole.maximum)) else {
					return invalid("A bound of this integer is out of its range");
				};
				if minimum < whole.minimum || maximum > whole.maximum || minimum > maximum {
					return invalid("A bound of this integer is out of its range");
				}
				Type::Integer(IntegerType {
					base,
					minimum,
					maximum,
				})
			}
			"BooleanLiteral" => Type::BooleanLiteral(get("value") == Some(&Data::Boolean(true))),
			"FloatLiteral" => match get("value") {
				Some(Data::Float(bits)) if f64::from_bits(*bits).is_finite() => {
					Type::float_literal(f64::from_bits(*bits))
				}
				_ => return invalid("A literal type needs a finite number"),
			},
			"StringLiteral" => self.types.add_literal(text(get("value"))),
			"IntegerLiteral" => {
				let value = number(get("value"));
				let whole = Interval::of(self.integer());
				match value.filter(|&value| whole.contains(Interval::exact(value))) {
					Some(value) => Type::Integer(IntegerType {
						minimum: value,
						maximum: value,
						..self.integer()
					}),
					None => return invalid("This literal is out of the range of `Integer`"),
				}
			}
			"Object" => {
				let fields = self.rebuilt_fields(items(get("properties")), around, span)?;
				Type::Object(self.types.add_object(fields))
			}
			"Tuple" => {
				let items = items(get("items"));
				if items.len() < 2 {
					return invalid("A tuple has at least two items");
				}
				let items = self
					.rebuilt_all(items, around, span)?
					.into_iter()
					.enumerate();
				let fields = items.map(|(position, ty)| Field::new(position.to_string(), ty));
				let fields = fields.collect();
				Type::Object(self.types.add_object(fields))
			}
			"Union" => {
				let members = self.rebuilt_all(items(get("items")), around, span)?;
				if members.contains(&Type::Void) {
					return invalid("`Void` cannot be a union member");
				}
				self.union(members, UnionSource::Written, span)
					.ok_or(None)?
			}
			"Fields" => {
				let mut paths = Vec::new();
				flag_paths("", items(get("flags")), &mut paths)?;
				self.types.add_flags(paths)
			}
			"InlineArray" => {
				let item = self.rebuilt_value(get("item"), around, span)?;
				let capacity = number(get("capacity"));
				match capacity.and_then(|capacity| u32::try_from(capacity).ok()) {
					Some(capacity) => {
						(self.types).array_with_storage(item, ArrayStorage::Inline(capacity))
					}
					None => return invalid("The capacity of this array is out of its range"),
				}
			}
			"Collection" => {
				let kind = text(get("kind"));
				let mut item = self.rebuilt_value(get("item"), around, span)?;
				if let Some(storage) = ArrayStorage::named(kind) {
					return self.checked_array(item, storage, span).ok_or(None);
				}
				let Some(kind) = TableKind::named(kind) else {
					let message = format!("`{kind}` is not a collection");
					return Err(Some((codes::UNKNOWN_SCHEMA_COLLECTION, message)));
				};
				if matches!(kind, TableKind::Map | TableKind::GrowingMap) {
					let key = self.rebuilt_value(get("key"), around, span)?;
					let pair = [("0", key), ("1", item)];
					let pair = pair.map(|(name, ty)| Field::new(name.to_owned(), ty));
					item = Type::Object(self.types.add_object(pair.to_vec()));
				}
				self.checked_table(item, kind, span).ok_or(None)?
			}
			"Function" => {
				let parameters = items(get("parameters")).iter();
				let parameters = parameters.map(|parameter| {
					self.rebuilt_value(field(parameter, "definition"), around, span)
				});
				let parameters = parameters.collect::<Result<_, _>>()?;
				let returns = self.rebuilt_part(get("returns"), around, span)?;
				let errors = match get("errors") {
					None | Some(Data::None) => Type::Never,
					errors => self.rebuilt_value(errors, around, span)?,
				};
				let signature = FunctionType {
					is_async: get("isAsync") == Some(&Data::Boolean(true)),
					parameters,
					errors,
					..FunctionType::of_block(returns)
				};
				self.add_signature(signature)
			}
			_ => return invalid(format!("`{member}` is not a schema")),
		})
	}

	fn rebuilt_part(
		&mut self,
		schema: Option<&Data>,
		around: &mut Around,
		span: SourceSpan,
	) -> Result<Type, Refusal> {
		match schema {
			Some(schema) if *schema != Data::None => self.rebuilt(schema, around, span),
			_ => invalid("A part of this schema is missing"),
		}
	}

	/// The type of something that holds a value.
	fn rebuilt_value(
		&mut self,
		schema: Option<&Data>,
		around: &mut Around,
		span: SourceSpan,
	) -> Result<Type, Refusal> {
		match self.rebuilt_part(schema, around, span)? {
			Type::Void => invalid("`Void` is the type of no value"),
			ty => Ok(ty),
		}
	}

	fn rebuilt_all(
		&mut self,
		schemas: &[Data],
		around: &mut Around,
		span: SourceSpan,
	) -> Result<Vec<Type>, Refusal> {
		let schemas = schemas.iter();
		schemas
			.map(|schema| self.rebuilt_value(Some(schema), around, span))
			.collect()
	}

	fn rebuilt_fields(
		&mut self,
		properties: &[Data],
		around: &mut Around,
		span: SourceSpan,
	) -> Result<Vec<Field>, Refusal> {
		let mut fields = Vec::with_capacity(properties.len());
		for (name, property) in names(properties)?.into_iter().zip(properties) {
			let ty = self.rebuilt_value(field(property, "definition"), around, span)?;
			let mut written = Field::new(name, ty);
			if field(property, "isReadonly") == Some(&Data::Boolean(true)) {
				written.mode = FieldMode::Readonly;
			}
			if let Some(default @ Data::Member(..)) = field(property, "default") {
				let default = self.rebuilt(default, around, span)?;
				let default = self.types.integer_within(ty, default);
				let is_literal = match default {
					Type::Integer(range) => range.minimum == range.maximum,
					_ => self.types.has_one_value(default),
				};
				if !is_literal || !self.types.accepts(ty, default) {
					return invalid(format!(
						"The default of `{}` is not a literal of its type",
						written.name
					));
				}
				written.default = Some(FieldDefault::Literal(default));
			}
			fields.push(written);
		}
		Ok(fields)
	}

	/// An enumeration and a named union are types of their own. An object only needs its name to
	/// hold itself.
	fn rebuilt_named(
		&mut self,
		name: &str,
		definition: &Data,
		around: &mut Around,
		span: SourceSpan,
	) -> Result<Type, Refusal> {
		let Data::Member(tag, data) = definition else {
			return invalid("A named schema needs a definition");
		};
		let get = |name: &str| data.as_deref().and_then(|data| field(data, name));
		let declaration = identity((self.producer, name, definition));
		let members = items(get("members"));
		let refers = refers(definition, name);
		match member_name(tag) {
			"Enum" => {
				let mut values = HashSet::new();
				let named = names(members)?.into_iter().zip(members);
				let members = named.map(|(name, member)| {
					let value = number(field(member, "value"));
					let value = value.filter(|&value| value >= 0 && i64::try_from(value).is_ok());
					match value.filter(|&value| values.insert(value)) {
						Some(value) => Ok(Member { name, value }),
						None => invalid(format!("The value of `{name}` is not its own")),
					}
				});
				let members = members.collect::<Result<Vec<_>, _>>()?;
				if members.is_empty() {
					return invalid("An enumeration needs at least one member");
				}
				Ok(self.types.add_enumeration(Enumeration {
					declaration,
					name: name.to_owned(),
					members,
				}))
			}
			"NamedUnion" => {
				if get("errors") == Some(&Data::Boolean(true)) {
					return invalid("A schema can't declare errors: write them with `Errors`");
				}
				let names = names(members)?;
				if names.is_empty() {
					return invalid("A named union needs at least one member");
				}
				let empty = names.iter().map(|name| (name.clone(), None)).collect();
				let union = self.types.add_named_union(name, declaration, empty, false);
				around.push((name.to_owned(), union));
				let payloads = members
					.iter()
					.map(|member| match field(member, "definition") {
						None | Some(Data::None) => Ok::<_, Refusal>(None),
						definition => {
							let ty = self.rebuilt_value(definition, around, span)?;
							Ok(Some(match ty {
								Type::Object(id) if !self.types.is_tuple(id) => Payload::Record(id),
								_ => Payload::Typed(ty),
							}))
						}
					});
				let payloads = payloads.collect::<Result<Vec<_>, _>>();
				around.pop();
				let is_finite =
					(self.types).define_members(union, names.into_iter().zip(payloads?).collect());
				self.finished(union, name, refers, is_finite)
			}
			_ if !refers => self.rebuilt(definition, around, span),
			"Object" => {
				// The fields of the reserved type tell it from any other until they are known.
				let reserved = Field::new(name.to_owned(), Type::Never);
				let origin = ObjectOrigin::Rebuilt(declaration);
				let reserved = self.types.object_with_origin(origin, vec![reserved]);
				let reserved = Type::Object(reserved);
				around.push((name.to_owned(), reserved));
				let object = self.rebuilt(definition, around, span);
				around.pop();
				self.types.complete(reserved, object?);
				let is_finite = self.types.finite(reserved);
				self.finished(reserved, name, true, is_finite)
			}
			_ => invalid("Only an object or a named union can hold itself"),
		}
	}

	fn finished(
		&mut self,
		ty: Type,
		name: &str,
		is_recursive: bool,
		is_finite: bool,
	) -> Result<Type, Refusal> {
		if !is_finite {
			let message = "This schema describes a type without a finite value";
			return Err(Some((codes::INFINITE_TYPE, message.to_owned())));
		}
		if is_recursive {
			self.types.mark_recursive(ty, name.to_owned());
		}
		Ok(ty)
	}
}

fn flag_paths(prefix: &str, flags: &[Data], paths: &mut Vec<String>) -> Result<(), Refusal> {
	for (name, flag) in names(flags)?.into_iter().zip(flags) {
		let path = format!("{prefix}{name}");
		match items(field(flag, "flags")) {
			[] if paths.len() == 128 => {
				let message = "A Fields type can have at most 128 flags";
				return Err(Some((codes::TOO_MANY_FLAGS, message.to_owned())));
			}
			[] => paths.push(path),
			group => flag_paths(&format!("{path}."), group, paths)?,
		}
	}
	Ok(())
}
