//! Conversions take a snapshot of the contents and preserve the length proof.
//! A byte sequence has its own runtime kind but shares array indexing and iteration.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	ArrayStorage, Block, Expression, ExpressionKind, Integer, IntegerBase, Statement, Type,
};
use crate::scopes::Body;
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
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
				kind: ExpressionKind::Do(Block {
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
		let kind = ExpressionKind::Do(Block {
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
