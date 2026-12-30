//! The values that exist while compiling: a type, and data without a type. An answer of the driver
//! holds the data alone, since each check has its own table of types.

use num_bigint::BigInt;

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	Expression, ExpressionKind, FieldMode, Integer, IntegerBase, IntegerType, ObjectPart, Type,
	Types,
};
use crate::identity::identity;
use crate::intervals::Interval;
use crate::values::{Effects, Value};

/// How many times the parts of a constant nest: the later stages walk them with plain recursion.
pub const MAXIMUM_NESTING: usize = 200;

/// How many values a constant holds: each one is code of the program.
pub const MAXIMUM_VALUES: usize = 250_000;

/// Why a constant is refused: its parts nest too deep, or there are too many of them.
pub fn too_large(is_nested: bool) -> String {
	match is_nested {
		true => format!("a constant whose parts nest more than {MAXIMUM_NESTING} times"),
		false => format!("a constant of more than {MAXIMUM_VALUES} values"),
	}
}

/// The start of the tag of an object beside others in a union.
const OBJECT_TAG: &str = "Fa.Object%";

/// The name of the member that a tag stands for, like `Circle` for `Shape.Circle%12`.
pub(super) fn member_name(tag: &str) -> &str {
	let path = tag.split('%').next().unwrap_or(tag);
	path.rsplit('.').next().unwrap_or(path)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Constant {
	pub ty: Type,
	pub data: Data,
}

/// What a run of the compiler gives.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Data {
	None,
	Boolean(bool),
	/// Also the value of a member of an enumeration.
	Integer(Integer),
	BigInteger(BigInt),
	/// The bits of a binary64 value.
	Float(u64),
	String(String),
	Flags(u128),
	Items(Vec<Data>),
	Bytes(Vec<u8>),
	Set(Vec<Data>),
	/// The entries of a map.
	Map(Vec<Data>),
	/// An object or a tuple, by the names of its fields.
	Fields(Vec<(String, Data)>),
	/// A member of a named union, or an object among those of a union, by its tag in the IR.
	Member(String, Option<Box<Data>>),
}

impl From<u8> for Data {
	fn from(byte: u8) -> Self {
		Self::Integer(Integer::from(byte))
	}
}

impl Data {
	/// Stops after about `limit` bytes.
	fn spell(&self, text: &mut String, limit: usize) {
		match self {
			Data::None => text.push_str("none"),
			Data::Boolean(value) => *text += &value.to_string(),
			Data::Integer(value) => *text += &value.to_string(),
			Data::BigInteger(value) => *text += &format!("{value}n"),
			Data::Float(bits) => *text += &f64::from_bits(*bits).to_string(),
			Data::String(value) => *text += &format!("{value:?}"),
			Data::Flags(bits) => *text += &bits.to_string(),
			Data::Bytes(bytes) => *text += &format!("{bytes:?}"),
			Data::Items(items) | Data::Set(items) | Data::Map(items) => {
				spell_all(items.iter(), text, limit);
			}
			Data::Fields(fields) => spell_all(fields.iter().map(|(_, data)| data), text, limit),
			Data::Member(tag, data) => {
				let is_named = !tag.starts_with(OBJECT_TAG);
				if is_named {
					text.push_str(member_name(tag));
				}
				if let Some(data) = data {
					text.push_str(if is_named { " " } else { "" });
					data.spell(text, limit);
				}
			}
		}
	}

	/// How many times the parts nest.
	pub(super) fn nesting(&self) -> usize {
		let inner = match self {
			Data::Items(items) | Data::Set(items) | Data::Map(items) => {
				items.iter().map(Self::nesting).max()
			}
			Data::Fields(fields) => fields.iter().map(|(_, data)| data.nesting()).max(),
			Data::Member(_, Some(data)) => Some(data.nesting()),
			_ => None,
		};
		1 + inner.unwrap_or_default()
	}

	/// The data of an expression that holds no operation.
	pub(crate) fn read(types: &Types, value: &Expression) -> Option<Self> {
		let all = |items: &[Expression]| -> Option<Vec<_>> {
			items.iter().map(|item| Self::read(types, item)).collect()
		};
		Some(match &value.kind {
			ExpressionKind::None => Data::None,
			ExpressionKind::Boolean(value) => Data::Boolean(*value),
			ExpressionKind::Integer(number) => Data::Integer(*number),
			ExpressionKind::BigInt(number) => Data::BigInteger(number.clone()),
			ExpressionKind::Float(bits) => Data::Float(*bits),
			ExpressionKind::String(text) => Data::String(text.clone()),
			ExpressionKind::Flags(bits) => Data::Flags(*bits),
			// The items of a set can be equal here.
			ExpressionKind::Array(items) if matches!(value.value_type, Type::Array(_)) => {
				Data::Items(all(items)?)
			}
			ExpressionKind::ObjectAlternative(id, value) => {
				let data = Self::read(types, value)?;
				Data::Member(types.object_tag(*id), Some(Box::new(data)))
			}
			ExpressionKind::Object(parts) => {
				let Type::Object(id) = value.value_type else {
					return None;
				};
				let fields = types.fields(id);
				let mut read = vec![None; fields.len()];
				for part in parts {
					let ObjectPart::Value(position, field) = part else {
						return None;
					};
					let data = Self::read(types, field)?;
					*read.get_mut(*position)? = Some((fields[*position].name.clone(), data));
				}
				Data::Fields(read.into_iter().collect::<Option<_>>()?)
			}
			ExpressionKind::Tag(id, data) => {
				let data = match data {
					Some(data) => Some(Box::new(Self::read(types, data)?)),
					None => None,
				};
				Data::Member(types.tagged(*id).ir_tag(), data)
			}
			_ => return None,
		})
	}
}

fn spell_all<'a>(items: impl Iterator<Item = &'a Data>, text: &mut String, limit: usize) {
	text.push('[');
	for (position, item) in items.enumerate() {
		if text.len() > limit {
			return;
		}
		text.push_str(if position > 0 { "," } else { "" });
		item.spell(text, limit);
	}
	text.push(']');
}

impl Constant {
	pub(crate) fn spelling(&self, types: &Types) -> String {
		self.short_spelling(types, usize::MAX)
	}

	/// The start of a long value is enough for a message.
	pub(super) fn short_spelling(&self, types: &Types, limit: usize) -> String {
		if let Some(keys) = self.keys(types) {
			return format!("{{ {} }}", keys.join(", "));
		}
		let mut text = String::new();
		self.data.spell(&mut text, limit);
		text
	}

	/// The names in a set of fields.
	pub(super) fn keys(&self, types: &Types) -> Option<Vec<String>> {
		let (Type::Fields(id), Data::Flags(bits)) = (self.ty, &self.data) else {
			return None;
		};
		let names = types.flags(id).iter().enumerate();
		let names = names.filter(|(position, _)| bits >> position & 1 == 1);
		Some(names.map(|(_, name)| name.clone()).collect())
	}

	pub(crate) fn identity(&self, types: &Types) -> u64 {
		identity((types.identity(self.ty), &self.data))
	}

	pub(crate) fn read(types: &Types, value: &Value) -> Option<Self> {
		let ty = value.value_type();
		// The facts can know the result of a test of constants.
		let known = value.interval.filter(|_| ty == Type::Boolean);
		let data = match known {
			Some(Interval { minimum, maximum }) if minimum == maximum => {
				Data::Boolean(minimum != Integer::ZERO)
			}
			_ => Data::read(types, &value.expression)?,
		};
		Some(Self { ty, data })
	}

	/// Whether a use of the constant can write it again. Anything else has one storage, also what
	/// a test can narrow.
	pub(crate) fn is_scalar(&self) -> bool {
		match &self.data {
			_ if matches!(self.ty, Type::Union(_)) => false,
			Data::Member(_, data) => data.is_none(),
			Data::Items(_) | Data::Bytes(_) | Data::Set(_) | Data::Map(_) | Data::Fields(_) => {
				false
			}
			_ => true,
		}
	}

	/// The same value with the type of the member of a union that holds it.
	pub(super) fn narrowed(&self, ty: Type) -> Self {
		let data = match &self.data {
			Data::Member(tag, Some(data))
				if tag.starts_with(OBJECT_TAG) && !matches!(ty, Type::Union(_)) =>
			{
				(**data).clone()
			}
			data => data.clone(),
		};
		Self { ty, data }
	}

	/// The value of a field of an object, or of an item of a tuple.
	pub(crate) fn field(&self, types: &Types, name: &str) -> Option<Self> {
		let (Type::Object(id), Data::Fields(given)) = (self.ty, &self.data) else {
			return None;
		};
		let field = types.fields(id).iter().find(|field| field.name == name)?;
		let (_, data) = given.iter().find(|(given, _)| given == name)?;
		Some(Self {
			ty: field.value_type,
			data: data.clone(),
		})
	}

	/// The items of a collection.
	pub(crate) fn items(&self, types: &Types) -> Option<Vec<Self>> {
		let ty = types.collection_item(self.ty)?;
		let item = |data| Self { ty, data };
		Some(match &self.data {
			Data::Items(items) | Data::Set(items) | Data::Map(items) => {
				items.iter().cloned().map(item).collect()
			}
			Data::Bytes(bytes) => bytes.iter().map(|&byte| item(byte.into())).collect(),
			_ => return None,
		})
	}

	pub(crate) fn matches(&self, types: &Types, expected: Type) -> bool {
		if let (Data::Integer(number), Type::Integer(_), Type::Integer(required)) =
			(&self.data, self.ty, expected)
		{
			return Interval::of(required).contains(Interval::exact(*number));
		}
		types.accepts(expected, self.ty)
	}
}

impl Types {
	/// Whether the compiler can keep the values of this type: data, without code nor identity.
	pub(crate) fn is_data(&self, ty: Type) -> bool {
		!self.contains_type([ty], |held| match held {
			Type::Function(_)
			| Type::Task(_)
			| Type::Subscription
			| Type::Pointer(_)
			| Type::Cell(_) => true,
			Type::Object(id) => {
				let mut fields = self.fields(id).iter();
				fields.any(|field| field.mode == FieldMode::State)
					|| self.destructor(held).is_some()
			}
			_ => false,
		})
	}

	/// The type of an integer among those of a value, when one of them holds it.
	pub(crate) fn integer_within(&self, ty: Type, literal: Type) -> Type {
		let Type::Integer(exact) = literal else {
			return literal;
		};
		let mut members = self.members(&ty).iter();
		let found = members.find_map(|member| match member {
			Type::Integer(range) if Interval::of(*range).contains(Interval::of(exact)) => {
				let base = range.base;
				Some(Type::Integer(IntegerType { base, ..exact }))
			}
			_ => None,
		});
		found.unwrap_or(literal)
	}

	/// Whether the type holds this value. The members of a union are always distinguishable, so
	/// one of them at most holds it.
	fn fits_data(&self, ty: Type, data: &Data) -> bool {
		match (ty, data) {
			(Type::Union(id), _) => {
				(self.alternatives(id).iter()).any(|&item| self.fits_data(item, data))
			}
			(Type::Integer(range), Data::Integer(number)) => {
				Interval::of(range).contains(Interval::exact(*number))
			}
			(Type::Enumeration(id), Data::Integer(number)) => {
				self.enumeration(id).values().any(|value| value == *number)
			}
			(Type::BooleanLiteral(value), Data::Boolean(given)) => value == *given,
			(Type::Literal(id), Data::String(text)) => self.literal(id) == text,
			(Type::FloatLiteral(bits), Data::Float(given)) => {
				f64::from_bits(bits) == f64::from_bits(*given)
			}
			(Type::None, Data::None)
			| (Type::Boolean, Data::Boolean(_))
			| (Type::BigInt, Data::BigInteger(_))
			| (Type::Float | Type::Float32 | Type::Percentage, Data::Float(_))
			| (Type::String, Data::String(_))
			| (Type::Fields(_), Data::Flags(_)) => true,
			(Type::Array(id), Data::Bytes(_)) => id.is_bytes(),
			(Type::Array(id), Data::Items(items)) if !id.is_bytes() => items
				.iter()
				.all(|item| self.fits_data(self.item_type(id), item)),
			(Type::Table(id), Data::Set(items) | Data::Map(items)) => {
				id.is_map() == matches!(data, Data::Map(_)) && {
					let item = self.collection_item(ty);
					item.is_some_and(|ty| items.iter().all(|item| self.fits_data(ty, item)))
				}
			}
			(Type::Object(id), Data::Fields(given)) => {
				let fields = self.fields(id);
				fields.len() == given.len()
					&& fields.iter().all(|field| {
						let data = given.iter().find(|(name, _)| *name == field.name);
						data.is_some_and(|(_, data)| self.fits_data(field.value_type, data))
					})
			}
			(Type::Tagged(id), Data::Member(tag, _)) => self.tagged(id).has_tag(tag),
			(Type::Object(id), Data::Member(tag, _)) => {
				tag.starts_with(OBJECT_TAG) && self.object_tag(id) == *tag
			}
			_ => false,
		}
	}
}

impl Checker<'_> {
	/// The type of this value alone.
	pub(crate) fn exact_type(&mut self, constant: &Constant) -> Option<Type> {
		Some(match (&constant.data, constant.ty) {
			(Data::Integer(number), Type::Enumeration(id)) => {
				Type::Enumeration(self.types.enumeration_subset(id, vec![*number]))
			}
			(Data::Integer(number), _) => {
				let base = match constant.ty {
					Type::Integer(integer) => integer.base,
					_ => IntegerBase::Integer,
				};
				Type::Integer(IntegerType {
					base,
					minimum: *number,
					maximum: *number,
				})
			}
			(Data::String(text), _) => self.types.add_literal(text),
			(Data::Boolean(value), _) => Type::BooleanLiteral(*value),
			(Data::Float(bits), Type::Float) => Type::float_literal(f64::from_bits(*bits)),
			(Data::None, _) => Type::None,
			(Data::Member(_, None), Type::Tagged(_)) => constant.ty,
			_ => return None,
		})
	}

	/// The value of a literal type or of `None`.
	pub(crate) fn only_value(&self, ty: Type, span: SourceSpan) -> Option<Value> {
		let data = match ty {
			Type::None => Data::None,
			Type::Integer(integer) => Data::Integer(integer.minimum),
			Type::FloatLiteral(bits) => Data::Float(bits),
			Type::BooleanLiteral(value) => Data::Boolean(value),
			Type::Literal(id) => Data::String(self.types.literal(id).to_owned()),
			_ => return None,
		};
		Some(self.literal_of(&Constant { ty, data }, span))
	}

	/// The literal that writes this constant.
	pub(crate) fn literal_of(&self, constant: &Constant, span: SourceSpan) -> Value {
		let value = self.literal_data(constant.ty, &constant.data, span);
		value.expect("data of the type of the constant")
	}

	fn literal_data(&self, ty: Type, data: &Data, span: SourceSpan) -> Option<Value> {
		let new = |kind| Value::new(kind, ty, span);
		let part = |ty, data| Some(self.literal_data(ty, data, span)?.expression);
		if let Type::Union(id) = ty {
			let mut members = self.types.alternatives(id).iter().copied();
			let member = members.find(|&item| self.types.fits_data(item, data))?;
			return Some(match (member, data) {
				(Type::Object(object), Data::Member(_, Some(data))) => {
					let value = Box::new(part(member, data)?);
					new(ExpressionKind::ObjectAlternative(object, value))
				}
				_ => self.literal_data(member, data, span)?,
			});
		}
		Some(match data {
			Data::None => new(ExpressionKind::None),
			Data::Boolean(value) => {
				let interval = Interval::exact(i128::from(*value));
				new(ExpressionKind::Boolean(*value)).with(Some(interval), Effects::NONE)
			}
			Data::Integer(number) => Value::integer(*number, ty, span),
			Data::BigInteger(number) => new(ExpressionKind::BigInt(number.clone())),
			Data::Float(bits) => new(ExpressionKind::Float(*bits)),
			Data::String(text) => new(ExpressionKind::String(text.clone()))
				.with(Some(Interval::units(text)), Effects::NONE),
			Data::Flags(bits) => new(ExpressionKind::Flags(*bits)),
			Data::Bytes(bytes) => {
				let Type::Array(id) = ty else { return None };
				let items = bytes.iter().copied().map(Data::from).collect();
				let items = part(Type::Array(id.dynamic()), &Data::Items(items))?;
				new(ExpressionKind::ToBytes(Box::new(items)))
					.with(Some(Interval::exact(bytes.len() as i128)), Effects::NONE)
			}
			Data::Items(items) | Data::Set(items) | Data::Map(items) => {
				let item = self.types.collection_item(ty)?;
				let literals = items.iter().map(|data| part(item, data));
				new(ExpressionKind::Array(literals.collect::<Option<_>>()?))
					.with(Some(Interval::exact(items.len() as i128)), Effects::NONE)
			}
			Data::Fields(given) => {
				let Type::Object(id) = ty else { return None };
				let parts = self.types.fields(id).iter().enumerate();
				let parts = parts.map(|(position, field)| {
					let (_, data) = given.iter().find(|(name, _)| *name == field.name)?;
					Some(ObjectPart::Value(position, part(field.value_type, data)?))
				});
				new(ExpressionKind::Object(parts.collect::<Option<_>>()?))
			}
			Data::Member(_, data) => {
				let Type::Tagged(id) = ty else { return None };
				let data = match (self.types.tagged(id).data(), data) {
					(Some(ty), Some(data)) => Some(Box::new(part(ty, data)?)),
					_ => None,
				};
				new(ExpressionKind::Tag(id, data))
			}
		})
	}
}
