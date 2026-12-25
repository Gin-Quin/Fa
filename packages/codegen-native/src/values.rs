//! The operations of the IR: the right side of a declaration or of an assignment.

use fa_ir::{
	BinaryOperator, Callee, Constant, Operand, Overflow, Range, Type, UnaryOperator, Value,
};

use crate::function::Body;
use crate::layout::{Layout, Number, field_offset};
use crate::llvm::{BOOLEAN, Word};
use crate::numbers::Bounded;
use crate::runtime;
use crate::type_functions::Transfer;
use crate::unsupported::{Result, unsupported};

impl Body<'_, '_> {
	/// Writes the result of an operation in a place that owns nothing yet.
	pub fn evaluate(&mut self, to: &Type, value: &Value, target: &Word) -> Result<()> {
		if let Some((record, operands)) = value.constructor(to) {
			let start = self.writer.select(to, record.kind(), target);
			return match record.value_type {
				Type::Record(fields) => moves_last(operands).try_for_each(|(index, operand)| {
					let place = self.writer.offset(&start, field_offset(fields, index));
					self.store_operand(operand, &fields[index].value_type, &place)
				}),
				Type::Tagged(member) => (operands.iter().zip(member.data()))
					.try_for_each(|(operand, data)| self.store_operand(operand, data, &start)),
				Type::Array(item) => self.create_array(item, operands, &start),
				other => unsupported(format_args!("a new {other}")),
			};
		}
		match value {
			Value::Use(operand) => self.store_operand(operand, to, target),
			Value::Call(call) if let Callee::Builtin(builtin) = call.callee => {
				unsupported(format_args!("the call {builtin:?}"))
			}
			Value::Call(call) => {
				let from = self.result_type(call);
				if from == to {
					self.call_into(call, target)
				} else if Layout::of(from).scalar.is_some() {
					let result = self.call(call, None)?.expect("a result");
					self.writer.store_as(result, from, to, target)
				} else {
					let result = self.writer.temporary(from);
					self.call_into(call, &result)?;
					(self.writer).transfer(Transfer::Move, from, &result, to, target)?;
					self.writer.release(from, &result)
				}
			}
			Value::Slice(operands) => self.slice(operands, to, target),
			Value::Unary {
				operator: UnaryOperator::ToBytes | UnaryOperator::BytesToArray,
				operand,
				..
			} => self.copy_as_other_kind(operand, to, target),
			Value::Unary {
				operator: UnaryOperator::EncodeUtf8,
				operand,
				..
			} => self.encode_utf8(operand, to, target),
			Value::Unary {
				operator: UnaryOperator::DecodeUtf8,
				operand,
				..
			} => self.decode_utf8(operand, to, target),
			Value::Binary {
				operator: BinaryOperator::FilledBytes,
				left,
				right,
				..
			} => self.fill_bytes(left, right, to, target),
			_ => {
				let (result, from) = self.compute(to, value)?;
				self.writer.store_as(result, &from, to, target)
			}
		}
	}

	fn call_into(&mut self, call: &fa_ir::Call, target: &Word) -> Result<()> {
		self.call(call, Some(target)).map(|_| ())
	}

	/// The result of an operation on scalars, with its own type.
	fn compute(&mut self, to: &Type, value: &Value) -> Result<(Word, Type)> {
		match value {
			Value::Is(operand, value_type) => {
				let place = operand.place().expect("validated union");
				let (address, union) = self.locate(place)?;
				let kind = value_type.kind().expect("validated alternative");
				Ok((self.writer.holds(union, &address, kind), Type::Boolean))
			}
			Value::Unary {
				operator,
				operand,
				overflow,
			} => match operator {
				UnaryOperator::Not => {
					let value = self.read(operand, &Type::Boolean)?;
					let result = self
						.writer
						.result(BOOLEAN, format_args!("xor {value}, true"));
					Ok((result, Type::Boolean))
				}
				UnaryOperator::ToText => {
					self.print(operand)?;
					Ok((
						self.writer.compute(&runtime::PRINTED_TEXT, &[]),
						Type::String,
					))
				}
				UnaryOperator::Length => self.length(operand),
				UnaryOperator::DecodeUtf8Lossy => {
					let (bytes, _) = self.sequence(operand)?;
					let text = (self.writer).compute(&runtime::DECODE_UTF8_LOSSY, &[bytes]);
					Ok((text, Type::String))
				}
				UnaryOperator::Negate => {
					let zero = Operand::Constant(Constant::Integer(0.into()));
					self.arithmetic(to, BinaryOperator::Subtract, &zero, operand, overflow)
				}
				_ => unsupported(format_args!("the operation {operator:?}")),
			},
			Value::Binary {
				operator,
				left,
				right,
				overflow,
			} => self.binary(to, *operator, left, right, overflow),
			_ => unsupported(format_args!("the value {value:?}")),
		}
	}

	fn binary(
		&mut self,
		to: &Type,
		operator: BinaryOperator,
		left: &Operand,
		right: &Operand,
		overflow: &Overflow,
	) -> Result<(Word, Type)> {
		use BinaryOperator::*;
		match operator {
			Concatenate => {
				let sides = [
					self.read(left, &Type::String)?,
					self.read(right, &Type::String)?,
				];
				Ok((
					self.writer.compute(&runtime::TEXT_CONCATENATE, &sides),
					Type::String,
				))
			}
			Equal | NotEqual | Less | LessOrEqual | Greater | GreaterOrEqual => {
				Ok((self.compare(operator, left, right)?, Type::Boolean))
			}
			_ => self.arithmetic(to, operator, left, right, overflow),
		}
	}

	fn arithmetic(
		&mut self,
		to: &Type,
		operator: BinaryOperator,
		left: &Operand,
		right: &Operand,
		overflow: &Overflow,
	) -> Result<(Word, Type)> {
		let (Some(range), Some(left), Some(right)) = (
			to.integer_range(),
			self.integer(left)?,
			self.integer(right)?,
		) else {
			return unsupported(format_args!("the operation {operator:?} on {to}"));
		};
		let file = &self.function.file;
		let result = (self.writer).arithmetic(operator, left, right, range, overflow, file)?;
		Ok((result, Type::Integer(range)))
	}

	/// An integer operand with its own range, or none for another type.
	fn integer(&mut self, operand: &Operand) -> Result<Option<Bounded>> {
		let Type::Integer(range) = self.operand_type(operand) else {
			return Ok(None);
		};
		let word = self.read(operand, &Type::Integer(range))?;
		Ok(Some(Bounded { word, range }))
	}

	fn compare(
		&mut self,
		operator: BinaryOperator,
		left: &Operand,
		right: &Operand,
	) -> Result<Word> {
		let (sides, signed) = if let (Some(left), Some(right)) =
			(self.integer(left)?, self.integer(right)?)
		{
			let minimum = left.range.minimum.min(right.range.minimum);
			let maximum = left.range.maximum.max(right.range.maximum);
			let common = Number::of(Range::wide(minimum, maximum));
			let sides = [left, right].map(|side| {
				self.writer
					.resize(side.word, Number::of(side.range), common)
			});
			(sides, common.signed)
		} else {
			match (self.operand_type(left), self.operand_type(right)) {
				(Type::String, Type::String) => {
					let sides = [
						self.read(left, &Type::String)?,
						self.read(right, &Type::String)?,
					];
					return Ok(self.compare_texts(operator, &sides));
				}
				(Type::Boolean, Type::Boolean) => {
					let sides = [
						self.read(left, &Type::Boolean)?,
						self.read(right, &Type::Boolean)?,
					];
					(sides, false)
				}
				(left, right) => return unsupported(format_args!("comparing {left} with {right}")),
			}
		};
		let test = condition(operator, signed);
		let [left, right] = sides;
		Ok((self.writer).result(BOOLEAN, format_args!("icmp {test} {left}, {}", right.name)))
	}

	fn compare_texts(&mut self, operator: BinaryOperator, sides: &[Word; 2]) -> Word {
		match operator {
			BinaryOperator::Equal => self.writer.compute(&runtime::TEXT_EQUAL, sides),
			BinaryOperator::NotEqual => {
				let equal = self.writer.compute(&runtime::TEXT_EQUAL, sides);
				(self.writer).result(BOOLEAN, format_args!("xor {equal}, true"))
			}
			_ => {
				let order = self.writer.compute(&runtime::TEXT_ORDER, sides);
				let test = condition(operator, true);
				(self.writer).result(BOOLEAN, format_args!("icmp {test} {order}, 0"))
			}
		}
	}

	/// Adds the text of an operand to the text under construction.
	pub fn print(&mut self, operand: &Operand) -> Result<()> {
		if let Operand::Constant(Constant::String(text)) = operand {
			self.writer.print_literal(text);
			return Ok(());
		}
		let value_type = self.operand_type(operand);
		if Layout::of(&value_type).scalar.is_none() {
			return unsupported(format_args!("printing {value_type}"));
		}
		let value = self.read(operand, &value_type)?;
		self.writer.print(value, &value_type)
	}
}

/// The operands of a constructor with their positions. A move empties a place that another operand
/// can still read, so it waits for the reads.
pub fn moves_last(operands: &[Operand]) -> impl Iterator<Item = (usize, &Operand)> {
	let moves = |expected| {
		(operands.iter().enumerate())
			.filter(move |(_, operand)| matches!(operand, Operand::Move(_)) == expected)
	};
	moves(false).chain(moves(true))
}

/// The test of LLVM for a comparison of integers.
fn condition(operator: BinaryOperator, signed: bool) -> &'static str {
	use BinaryOperator::*;
	match (operator, signed) {
		(Equal, _) => "eq",
		(NotEqual, _) => "ne",
		(Less, true) => "slt",
		(Less, false) => "ult",
		(LessOrEqual, true) => "sle",
		(LessOrEqual, false) => "ule",
		(Greater, true) => "sgt",
		(Greater, false) => "ugt",
		(GreaterOrEqual, true) => "sge",
		(GreaterOrEqual, false) => "uge",
		_ => unreachable!("a comparison"),
	}
}
