//! Integers of any size. The runtime holds the digits and computes.

use fa_ir::{BigInt, Constant, Operand, Type};
use fa_operations::integers::Operator;

use crate::function::Body;
use crate::integers::WIDE;
use crate::layout::Number;
use crate::llvm::{BOOLEAN, Word};
use crate::runtime::{self, OPERATOR};
use crate::unsupported::Result;

impl Body<'_, '_> {
	pub fn is_big(&self, operand: &Operand) -> bool {
		self.operand_type(operand) == Type::BigInt
	}

	pub fn big_integer(&mut self, operand: &Operand) -> Result<Word> {
		self.read(operand, &Type::BigInt)
	}

	pub fn compute_big(
		&mut self,
		operator: Operator,
		left: &Operand,
		right: &Operand,
	) -> Result<(Word, Type)> {
		let operator = Word::new(OPERATOR, operator as u32);
		let arguments = [operator, self.big_integer(left)?, self.big_integer(right)?];
		let result = self.writer.compute(&runtime::BIG_COMPUTE, &arguments);
		Ok((result, Type::BigInt))
	}

	pub fn negate_big(&mut self, operand: &Operand) -> Result<(Word, Type)> {
		let zero = Operand::Constant(Constant::BigInt(BigInt::ZERO));
		self.compute_big(Operator::Subtract, &zero, operand)
	}

	pub fn convert_to_big(&mut self, operand: &Operand) -> Result<(Word, Type)> {
		let value = self.integer(operand)?;
		let value = self.writer.lend(&value);
		let result = (self.writer).compute(&runtime::BIG_FROM_INTEGER, &[value]);
		Ok((result, Type::BigInt))
	}

	/// The checker proved that the destination holds the integer.
	pub fn convert_from_big(&mut self, operand: &Operand, to: &Type) -> Result<(Word, Type)> {
		let range = to.integer_range().expect("validated destination");
		let value = self.big_integer(operand)?;
		let result = (self.writer).compute_wide(&runtime::BIG_TO_INTEGER, &[value]);
		let result = self.writer.resize(&result, WIDE, Number::of(range));
		Ok((result, Type::Integer(range)))
	}

	/// Gives the integer of a whole text, or `none`.
	pub fn parse_integer(&mut self, text: &Operand, to: &Type, target: &Word) -> Result<()> {
		let text = self.read(text, &Type::String)?;
		let number = (self.writer).compute(&runtime::PARSE_INTEGER, &[text]);
		let valid = (self.writer).result(BOOLEAN, format_args!("icmp ne {number}, null"));
		self.writer.choose(valid, |writer, valid| {
			if valid {
				writer.store_as(number.clone(), &Type::BigInt, to, target)
			} else {
				writer.store_empty(&Type::None, to, target)
			}
		})
	}
}
