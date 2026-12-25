//! Float operations: `design/intermediate-representation.md`, section 2.5.
//!
//! Every operation computes in binary64, and its result is rounded once when the destination is a
//! `Float32`. The IR defines them so. LLVM then takes the 32-bit instructions that give the same
//! bits.

use fa_ir::{BinaryOperator, FloatFunction, Kind, Operand, Type};

use crate::function::Body;
use crate::layout::{Layout, Number, integers};
use crate::llvm::{BOOLEAN, Machine, Word, list};
use crate::module::Writer;
use crate::runtime;
use crate::unsupported::{Result, unsupported};

/// Whether a value of this type is stored as a float.
pub fn is_float(value_type: &Type) -> bool {
	matches!(
		Layout::of(value_type).scalar,
		Some(Machine::Float | Machine::Double)
	)
}

impl Body<'_, '_> {
	pub fn float_operation(
		&mut self,
		operator: BinaryOperator,
		left: &Operand,
		right: &Operand,
		to: &Type,
	) -> Result<(Word, Type)> {
		let sides = [self.float(left)?, self.float(right)?];
		let result = match operator {
			BinaryOperator::Add => self.writer.combine("fadd", &sides[0], &sides[1]),
			BinaryOperator::Subtract => self.writer.combine("fsub", &sides[0], &sides[1]),
			BinaryOperator::Multiply => self.writer.combine("fmul", &sides[0], &sides[1]),
			BinaryOperator::Divide => self.writer.combine("fdiv", &sides[0], &sides[1]),
			BinaryOperator::Minimum => self.writer.float_intrinsic("minimum", &sides),
			BinaryOperator::Maximum => self.writer.float_intrinsic("maximum", &sides),
			BinaryOperator::FloorDivide => {
				(self.writer).compute(&runtime::FLOAT_FLOOR_DIVIDE, &sides)
			}
			BinaryOperator::FloorRemainder => {
				(self.writer).compute(&runtime::FLOAT_FLOOR_REMAINDER, &sides)
			}
			BinaryOperator::Power => self.writer.compute(&runtime::FLOAT_POWER, &sides),
			_ => return unsupported(format_args!("the operation {operator:?} on floats")),
		};
		Ok(self.writer.round_for(result, to))
	}

	pub fn float_function(
		&mut self,
		function: FloatFunction,
		operand: &Operand,
		to: &Type,
	) -> Result<(Word, Type)> {
		let value = self.float(operand)?;
		let name = match function {
			FloatFunction::Floor => "floor",
			FloatFunction::Ceiling => "ceil",
			FloatFunction::Truncate => "trunc",
			FloatFunction::Round => "round",
			FloatFunction::SquareRoot => "sqrt",
			FloatFunction::Absolute => "fabs",
			FloatFunction::IsNan => return Ok((self.writer.is_nan(&value), Type::Boolean)),
			FloatFunction::IsFinite => {
				let size = self.writer.float_intrinsic("fabs", &[value]);
				let infinity = Word::float(size.machine, f64::INFINITY);
				let test = format_args!("fcmp one {size}, {}", infinity.name);
				return Ok((self.writer.result(BOOLEAN, test), Type::Boolean));
			}
		};
		let result = self.writer.float_intrinsic(name, &[value]);
		Ok(self.writer.round_for(result, to))
	}

	pub fn negate_float(&mut self, operand: &Operand, to: &Type) -> Result<(Word, Type)> {
		let value = self.float(operand)?;
		let result = (self.writer).result(value.machine, format_args!("fneg {value}"));
		Ok(self.writer.round_for(result, to))
	}

	pub fn convert_to_float(&mut self, operand: &Operand, to: &Type) -> Result<(Word, Type)> {
		let result = self.nearest_float(operand)?;
		Ok(self.writer.round_for(result, to))
	}

	pub fn convert_to_percentage(&mut self, operand: &Operand, to: &Type) -> Result<(Word, Type)> {
		let value = self.nearest_float(operand)?;
		let hundred = Word::float(Machine::Double, 100.0);
		let result = self.writer.combine("fdiv", &value, &hundred);
		Ok(self.writer.round_for(result, to))
	}

	/// The checker proved that the float is an integer of the destination.
	pub fn convert_to_integer(&mut self, operand: &Operand, to: &Type) -> Result<(Word, Type)> {
		let value = self.float(operand)?;
		let range = to.integer_range().expect("validated destination");
		let number = Number::of(range);
		let machine = number.machine();
		let instruction = if number.signed { "fptosi" } else { "fptoui" };
		let result = format_args!("{instruction} {value} to {machine}");
		Ok((self.writer.result(machine, result), Type::Integer(range)))
	}

	/// Gives the float of a whole text, or `none`.
	pub fn parse_float(&mut self, text: &Operand, to: &Type, target: &Word) -> Result<()> {
		let text = self.read(text, &Type::String)?;
		let place = self.writer.temporary(&Type::Float64);
		let valid = (self.writer).compute(&runtime::PARSE_FLOAT, &[text, place.clone()]);
		self.writer.choose(valid, |writer, valid| {
			if valid {
				let value = writer.load(Machine::Double, &place);
				writer.store_as(value, &Type::Float64, to, target)
			} else {
				writer.store_empty(&Type::None, to, target)
			}
		})
	}

	/// An operand that is stored as a float, in binary64.
	fn float(&mut self, operand: &Operand) -> Result<Word> {
		let value_type = self.operand_type(operand);
		if !is_float(&value_type) {
			return unsupported(format_args!("a float operation on {value_type}"));
		}
		let value = self.read(operand, &value_type)?;
		Ok(self.writer.widen(value))
	}

	/// The binary64 value nearest to a number.
	fn nearest_float(&mut self, operand: &Operand) -> Result<Word> {
		if self.is_big(operand) {
			let value = self.big_integer(operand)?;
			return Ok(self.writer.compute(&runtime::BIG_TO_FLOAT, &[value]));
		}
		let value_type = self.operand_type(operand);
		let Some(range) = integers(&value_type) else {
			return self.float(operand);
		};
		let value = self.read(operand, &value_type)?;
		let instruction = if Number::of(range).signed {
			"sitofp"
		} else {
			"uitofp"
		};
		let result = format_args!("{instruction} {value} to double");
		Ok(self.writer.result(Machine::Double, result))
	}
}

impl Writer<'_, '_> {
	pub fn is_nan(&mut self, value: &Word) -> Word {
		self.result(BOOLEAN, format_args!("fcmp uno {value}, {}", value.name))
	}

	/// The same float in binary64.
	pub fn widen(&mut self, value: Word) -> Word {
		match value.machine {
			Machine::Float => self.result(Machine::Double, format_args!("fpext {value} to double")),
			_ => value,
		}
	}

	/// A binary64 result in the float type of its destination.
	fn round_for(&mut self, value: Word, to: &Type) -> (Word, Type) {
		let number = to.alternative(Kind::Number);
		let number = number.expect("validated destination").clone();
		let value = match number {
			Type::Float32 => self.result(Machine::Float, format_args!("fptrunc {value} to float")),
			_ => value,
		};
		(value, number)
	}

	fn float_intrinsic(&mut self, name: &str, arguments: &[Word]) -> Word {
		let call = format_args!("call double @llvm.{name}.f64({})", list(arguments));
		self.result(Machine::Double, call)
	}
}
