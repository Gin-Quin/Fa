//! String lengths and indices count UTF-16 code units.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	ExpressionKind, Integer, IntegerBase, StringOperation, StringRead, StringSearch, Type,
};
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::values::{Value, Wants};

impl StringOperation {
	pub fn named(receiver: Type, name: &str) -> Option<Self> {
		Some(match (receiver, name) {
			(Type::String, "toUpperCase") => Self::UpperCase,
			(Type::String, "toLowerCase") => Self::LowerCase,
			(Type::String, "trim") => Self::Trim,
			(Type::String, "trimStart") => Self::TrimStart,
			(Type::String, "trimEnd") => Self::TrimEnd,
			(Type::String, "utf8Length") => Self::Utf8Length,
			(Type::String, "isWellFormed") => Self::WellFormed,
			(Type::String, "codePoints") => Self::CodePoints,
			(Type::String, "characters") => Self::Characters,
			(Type::String, "split") => Self::Split,
			(Type::Array(id), "join") if !id.is_pool() => Self::Join,
			(Type::String, "replace") => Self::Replace,
			(Type::String, "replaceAll") => Self::ReplaceAll,
			(Type::String, "repeat") => Self::Repeat,
			(Type::String, "padStart") => Self::PadStart,
			(Type::String, "padEnd") => Self::PadEnd,
			_ => return None,
		})
	}
}

impl StringSearch {
	pub fn named(name: &str) -> Option<Self> {
		Some(match name {
			"includes" => Self::Includes,
			"startsWith" => Self::StartsWith,
			"endsWith" => Self::EndsWith,
			"indexOf" => Self::IndexOf,
			"lastIndexOf" => Self::LastIndexOf,
			_ => return None,
		})
	}
}

impl Interval {
	pub fn units(text: &str) -> Self {
		Self::exact(text.encode_utf16().count() as i128)
	}

	pub fn concatenated(self, other: Self) -> Self {
		let maximum = Self::of_type(Type::String).unwrap().maximum;
		Self {
			minimum: (self.minimum + other.minimum).min(maximum),
			maximum: (self.maximum + other.maximum).min(maximum),
		}
	}
}

impl<'tree> Checker<'tree> {
	pub fn transform_string(
		&mut self,
		body: &mut Body<'tree>,
		mut receiver: Value,
		operation: StringOperation,
		name: &str,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let parameters = self.string_parameters(operation, arguments.len() == 1);
		if operation == StringOperation::Join
			&& let Type::Array(id) = receiver.value_type()
		{
			let expected = self.types.array_with_storage(Type::String, id.storage);
			receiver = self.typed(body, receiver, Wants::Type(expected), false)?;
		}
		self.builtin_operation(
			body,
			receiver,
			arguments,
			(name, &parameters),
			span,
			|checker, _, receiver, values| {
				Some(checker.string_transformation(receiver, operation, values, span))
			},
		)
	}

	pub(crate) fn string_parameters(
		&self,
		operation: StringOperation,
		omit_filler: bool,
	) -> Vec<(&'static str, Type)> {
		use StringOperation::*;
		let mut size = self.integer();
		size.minimum = Integer::ZERO;
		match operation {
			Replace | ReplaceAll => vec![("search", Type::String), ("replacement", Type::String)],
			Join | Split => vec![("separator", Type::String)],
			Repeat => vec![("count", Type::Integer(size))],
			PadStart | PadEnd if omit_filler => {
				vec![("length", Type::Integer(self.integer()))]
			}
			PadStart | PadEnd => vec![
				("length", Type::Integer(self.integer())),
				("filler", Type::String),
			],
			_ => vec![],
		}
	}

	pub(crate) fn string_transformation(
		&mut self,
		receiver: Value,
		operation: StringOperation,
		values: Vec<Value>,
		span: SourceSpan,
	) -> Value {
		use StringOperation::*;
		let mut size = self.integer();
		size.minimum = Integer::ZERO;
		let pad = matches!(operation, PadStart | PadEnd) && values.len() == 1;
		let effects = values.iter().fold(receiver.effects, |effects, value| {
			effects.then(value.effects)
		});
		let interval = (operation == Utf8Length).then(|| receiver.utf8_length());
		let mut operands = vec![receiver.expression];
		operands.extend(values.into_iter().map(|value| value.expression));
		if pad {
			let space = Value::new(ExpressionKind::String(" ".to_string()), Type::String, span);
			operands.push(space.expression);
		}
		let result = match operation {
			Utf8Length => Type::Integer(size),
			WellFormed => Type::Boolean,
			Characters | Split => self.types.array(Type::String),
			CodePoints => self
				.types
				.array(Type::Integer(IntegerBase::UInt32.whole(self.target))),
			_ => Type::String,
		};
		let kind = ExpressionKind::Transform(operation, operands);
		Value::new(kind, result, span).with(interval, effects)
	}

	pub fn search_string(
		&mut self,
		text: Value,
		search: Value,
		operation: StringSearch,
		span: SourceSpan,
	) -> Option<Value> {
		if !search.effects.completes {
			return Some(search.after(text).at(span));
		}
		let result = match operation {
			StringSearch::IndexOf | StringSearch::LastIndexOf => {
				self.optional(Type::Integer(self.integer()))
			}
			_ => Type::Boolean,
		};
		let kind = ExpressionKind::SearchString {
			text: Box::new(text.expression),
			search: Box::new(search.expression),
			operation,
		};
		Some(Value::new(kind, result, span).with(None, text.effects.then(search.effects)))
	}

	/// The brackets and both methods use the same normalized position.
	pub fn string_item(
		&mut self,
		body: &mut Body<'tree>,
		text: Value,
		index: Value,
		operation: Option<&str>,
		span: SourceSpan,
	) -> Option<Value> {
		let read = match operation {
			Some("codeUnitAt") => StringRead::CodeUnit,
			_ => StringRead::Unit,
		};
		self.read_at(
			body,
			text,
			index,
			operation,
			span,
			|checker, text, position, span| checker.read_string(text, position, read, span),
		)
	}

	/// The printed length of a string is its own length. Leave other
	/// conversions to the engines.
	pub fn printed_length(&self, value: &Value) -> Interval {
		if value.value_type() == Type::String {
			value.side().interval
		} else {
			self.literal_length(value.value_type())
				.unwrap_or_else(|| Interval::of_type(Type::String).unwrap())
		}
	}

	/// When widening a literal union to String, its position in that union
	/// gives way to the possible lengths of its alternatives.
	pub fn literal_length(&self, value_type: Type) -> Option<Interval> {
		let mut lengths = self.types.members(&value_type).iter().map(|member| {
			let Type::Literal(id) = member else {
				return None;
			};
			Some(Interval::units(self.types.literal(*id)))
		});
		let first = lengths.next()??;
		lengths.try_fold(first, |all, length| Some(all.hull(length?)))
	}

	pub fn read_string(
		&self,
		text: Value,
		index: Value,
		operation: StringRead,
		span: SourceSpan,
	) -> Value {
		let (value_type, interval) = match operation {
			StringRead::Unit => (Type::String, Interval::exact(1)),
			StringRead::CodeUnit => (
				Type::Integer(self.integer()),
				Interval {
					minimum: 0.into(),
					maximum: 65535.into(),
				},
			),
			StringRead::CodePoint => (
				Type::String,
				Interval {
					minimum: 1.into(),
					maximum: 2.into(),
				},
			),
		};
		let kind = ExpressionKind::ReadString {
			text: Box::new(text.expression),
			index: Box::new(index.expression),
			operation,
		};
		Value::new(kind, value_type, span).with(Some(interval), text.effects.then(index.effects))
	}
}
