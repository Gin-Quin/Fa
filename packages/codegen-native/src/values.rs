//! The operations of the IR: the right side of a declaration or of an assignment.

use fa_ir::{BinaryOperator, Constant, Operand, Overflow, Type, UnaryOperator, Value};

use crate::function::Body;
use crate::layout::{Layout, field_offset};
use crate::llvm::Word;
use crate::numbers::Bounded;
use crate::printing::Context;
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
			Value::Call(call) if let Some(change) = call.array_change() => {
				self.change_array(&change, Some((to, target)))
			}
			Value::Call(call) => {
				let from = self.result_type(call);
				if from != to && Layout::of(from).scalar.is_some() {
					let result = self.call(call, None)?.expect("a result");
					return self.writer.store_as(result, from, to, target);
				}
				self.store_result(from, to, target, |body, place| {
					body.call(call, Some(place)).map(|_| ())
				})
			}
			Value::Transform(operation, operands) => {
				self.transform(*operation, operands, to, target)
			}
			Value::Slice(operands) if !self.is_text(&operands[0]) => {
				self.slice(operands, to, target)
			}
			Value::Binary {
				operator: operator @ (BinaryOperator::IndexOf | BinaryOperator::LastIndexOf),
				left,
				right,
				..
			} => self.find_text(*operator, [left, right], to, target),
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

	/// Writes a result of type `from`, which `write` gives, as a value of `to`.
	pub fn store_result(
		&mut self,
		from: &Type,
		to: &Type,
		target: &Word,
		write: impl FnOnce(&mut Self, &Word) -> Result<()>,
	) -> Result<()> {
		if from == to {
			return write(self, target);
		}
		let result = self.writer.temporary(from);
		write(self, &result)?;
		(self.writer).transfer(Transfer::Move, from, &result, to, target)?;
		self.writer.release(from, &result)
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
					Ok((self.writer.not(&value), Type::Boolean))
				}
				UnaryOperator::ToText => {
					self.print(Context::Alone, operand)?;
					Ok((
						self.writer.compute(&runtime::PRINTED_TEXT, &[]),
						Type::String,
					))
				}
				UnaryOperator::Length if self.is_text(operand) => self.text_length(operand),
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
			Value::Slice(operands) => self.text_slice(operands),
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
			UnitAt | CodeUnitAt | CodePointAt => self.text_at(operator, left, right),
			Includes | StartsWith | EndsWith => self.text_holds(operator, left, right),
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
		let types = [left, right].map(|operand| self.operand_type(operand));
		let [one, other] = types.each_ref();
		if [one, other]
			.map(Layout::of)
			.iter()
			.all(|layout| layout.scalar.is_some())
		{
			let sides = [self.read(left, one)?, self.read(right, other)?];
			return self.writer.compare(operator, [one, other], sides);
		}
		let sides = [self.lend(left)?, self.lend(right)?];
		let equal = self.writer.equal((one, &sides[0]), (other, &sides[1]))?;
		Ok(match operator {
			BinaryOperator::Equal => equal,
			_ => self.writer.not(&equal),
		})
	}

	/// Adds the text of an operand to the text under construction.
	pub fn print(&mut self, context: Context, operand: &Operand) -> Result<()> {
		let value_type = self.operand_type(operand);
		if Layout::of(&value_type).scalar.is_some() {
			let value = self.read(operand, &value_type)?;
			return self.writer.print_scalar(context, &value_type, value);
		}
		let address = self.lend(operand)?;
		self.writer.print(context, &value_type, &address)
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
