//! Conversions take a snapshot of the contents and preserve the length proof.
//! A byte sequence has its own runtime kind but shares array indexing and iteration.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	ArrayStorage, Block, Expression, ExpressionKind, Integer, IntegerBase, Statement, Type,
};
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::values::{Effects, Value, Wants};

impl Value {
	// Every UTF-16 unit contributes between one and three bytes, counting a
	// surrogate pair together. The encoded bytes have their own index space.
	pub fn utf8_length(&self) -> Interval {
		if let ExpressionKind::String(text) = &self.expression.kind {
			return Interval::exact(text.len() as i128);
		}
		let units = self.side().interval;
		Interval {
			minimum: units.minimum,
			maximum: units.maximum * 3,
		}
	}
}

impl<'tree> Checker<'tree> {
	pub fn encode_utf8(&mut self, text: Value, span: SourceSpan) -> Value {
		let bytes = self.bytes();
		let mut length = text.utf8_length();
		length.maximum = length
			.maximum
			.min(Interval::of_type(bytes).unwrap().maximum);
		let kind = ExpressionKind::EncodeUtf8(Box::new(text.expression));
		Value::new(kind, bytes, span).with(Some(length), text.effects)
	}

	pub fn decode_utf8(
		&mut self,
		body: &mut Body<'tree>,
		arguments: &[usize],
		lossy: bool,
		span: SourceSpan,
	) -> Option<Value> {
		let operation = if lossy {
			"String.fromUtf8Lossy"
		} else {
			"String.fromUtf8"
		};
		let bytes = self.bytes();
		let params = [("bytes", bytes)];
		let positions = self.positions(operation, span, arguments, &params, |_| false)?;
		let input = self.value(body, positions[0].1, Wants::Type(bytes))?;
		if !input.effects.completes {
			return Some(input.at(span));
		}
		if lossy {
			let kind = ExpressionKind::DecodeUtf8Lossy(Box::new(input.expression));
			return Some(Value::new(kind, Type::String, span).with(None, input.effects));
		}
		// Decode once. An integer result gives the byte offset for Utf8Error.
		let integer = Type::Integer(self.integer());
		let result = self.types.union([Type::String, integer]);
		let kind = ExpressionKind::DecodeUtf8(Box::new(input.expression));
		let decoded = Value::new(kind, result, span).with(None, input.effects);
		self.held(body, decoded, span, |checker, body, local| {
			let valid = checker.alternative_test(body, local, Type::String, span)?;
			let text = Value::new(ExpressionKind::Local(local), Type::String, span);
			let position = Value::new(ExpressionKind::Local(local), integer, span);
			let failure =
				checker.operation_failure(body, operation, "Utf8Error", vec![position], span)?;
			Some(Value::choice(valid, text, failure, Type::String, span))
		})
	}

	fn byte(&self) -> Type {
		Type::Integer(IntegerBase::UInt8.whole(self.target))
	}

	pub fn bytes(&mut self) -> Type {
		self.types
			.array_with_storage(self.byte(), ArrayStorage::Bytes)
	}

	pub fn bytes_from(
		&mut self,
		body: &mut Body<'tree>,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let array = self.types.array(self.byte());
		let params = [("items", array)];
		let positions = self.positions("Bytes.from", span, arguments, &params, |_| false)?;
		let source = self.value(body, positions[0].1, Wants::Type(array))?;
		if !source.effects.completes {
			return Some(source.at(span));
		}
		let side = source.side();
		let effects = source.effects;
		// Even a narrower integer array reaches the IR as Array<UInt8>.
		let operand = if source.value_type() == array {
			source.expression
		} else {
			let mut statements = Vec::new();
			let local = self.bind_argument(body, array, source, &mut statements)?;
			Expression {
				kind: ExpressionKind::Sequence(Block {
					statements,
					result: Some(Box::new(self.local_value(body, local, span)?.expression)),
				}),
				value_type: array,
				span,
			}
		};
		let kind = ExpressionKind::ToBytes(Box::new(operand));
		let mut result = Value::new(kind, self.bytes(), span).with(Some(side.interval), effects);
		result.origin = side.origin;
		Some(result)
	}

	pub fn bytes_to_array(&mut self, source: Value, span: SourceSpan) -> Value {
		let side = source.side();
		let kind = ExpressionKind::BytesToArray(Box::new(source.expression));
		let mut result = Value::new(kind, self.types.array(self.byte()), span)
			.with(Some(side.interval), source.effects);
		result.origin = side.origin;
		result
	}

	pub fn filled_bytes(
		&mut self,
		body: &mut Body<'tree>,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let mut size = self.integer();
		size.minimum = Integer::ZERO;
		let params = [("length", Type::Integer(size)), ("value", self.byte())];
		let positions = self.positions("Bytes.filled", span, arguments, &params, |i| i == 1)?;
		let mut statements = Vec::new();
		let mut effects = Effects::NONE;
		let mut supplied = [None, None];
		// A named byte argument may occur before the length. Save the supplied
		// operands in written order before placing them in instruction order.
		for (position, index) in positions {
			let expected = params[position].1;
			let value = self.value(body, index, Wants::Type(expected))?;
			effects = effects.then(value.effects);
			if !effects.completes {
				statements.push(Statement::Expression(value.expression));
				return Some(Value::stopped(statements, effects, span));
			}
			let local = self.bind_argument(body, expected, value, &mut statements)?;
			supplied[position] = Some(self.local_value(body, local, span)?);
		}
		let [length, byte] = supplied;
		let length = length?;
		let byte = byte.unwrap_or_else(|| Value::integer(Integer::ZERO, self.byte(), span));
		let side = length.side();
		let kind = ExpressionKind::FilledBytes(Box::new([length.expression, byte.expression]));
		let bytes = self.bytes();
		let kind = ExpressionKind::Sequence(Block {
			statements,
			result: Some(Box::new(Expression {
				kind,
				value_type: bytes,
				span,
			})),
		});
		let mut result = Value::new(kind, bytes, span).with(Some(side.interval), effects);
		result.origin = side.origin;
		Some(result)
	}
}
