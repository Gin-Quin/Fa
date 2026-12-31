//! Integer operations: `design/intermediate-representation.md`, section 2.5.
//!
//! An operation gives its exact result, in a machine type with room for it. The overflow policy
//! then decides what the destination receives.

use fa_ir::{BinaryOperator, Integer, Location, Overflow, Range};
use fa_operations::integers::Operator;

use crate::layout::Number;
use crate::llvm::{BOOLEAN, Machine, Word, list};
use crate::module::Writer;
use crate::runtime::{self, OPERATOR};
use crate::type_functions::TypeFunction;
use crate::unsupported::{Result, unsupported};

/// An integer in the register of its range.
#[derive(Clone, Debug)]
pub struct Bounded {
	pub word: Word,
	pub range: Range,
}

/// An operation whose result can be outside the range of its destination.
pub struct Operation {
	pub operator: Operator,
	pub left: Bounded,
	pub right: Bounded,
}

/// The exact result of an operation, in a signed register with room for it. The range ends with
/// the largest `Integer` when the result can be larger.
struct Exact {
	word: Word,
	range: Range,
}

/// What the runtime receives by address. It holds every operand.
pub const WIDE: Number = Number {
	bits: 256,
	signed: true,
};

impl Bounded {
	pub fn constant(value: Integer) -> Self {
		let range = Range::wide(value, value);
		let word = Word::new(Number::of(range).machine(), value);
		Self { word, range }
	}

	fn number(&self) -> Number {
		Number::of(self.range)
	}
}

impl Operation {
	/// Every exact result.
	fn range(&self) -> Range {
		let (left, right) = (self.left.range, self.right.range);
		let ends = |apply: fn(Integer, Integer) -> Integer| {
			let ends = [left.minimum, left.maximum].map(|left| {
				let ends = [right.minimum, right.maximum].map(|right| apply(left, right));
				(ends[0].min(ends[1]), ends[0].max(ends[1]))
			});
			Range::wide(ends[0].0.min(ends[1].0), ends[0].1.max(ends[1].1))
		};
		match self.operator {
			Operator::Add => ends(Integer::saturating_add),
			Operator::Subtract => ends(Integer::saturating_sub),
			Operator::Multiply => ends(Integer::saturating_mul),
			Operator::FloorDivide => self.quotients(),
			// Zero, or the sign of the divisor and closer to zero.
			Operator::FloorRemainder => Range::wide(
				(right.minimum + 1).min(Integer::ZERO),
				(right.maximum - 1).max(Integer::ZERO),
			),
			Operator::Power => Range::wide(Integer::MIN, Integer::MAX),
		}
	}

	/// A divisor is at least one away from zero, so no quotient is larger than the dividend.
	fn quotients(&self) -> Range {
		let (left, right) = (self.left.range, self.right.range);
		let same_sign = (right.maximum > 0).then_some(left);
		let opposite = Range::wide(-left.maximum, -left.minimum);
		let opposite_sign = (right.minimum < 0).then_some(opposite);
		let zero = Some(single(Integer::ZERO));
		hull([zero, same_sign, opposite_sign].into_iter().flatten())
	}

	/// The instruction for the operations whose low bits depend only on those of the operands.
	fn instruction(&self) -> Option<&'static str> {
		match self.operator {
			Operator::Add => Some("add"),
			Operator::Subtract => Some("sub"),
			Operator::Multiply => Some("mul"),
			_ => None,
		}
	}
}

impl Writer<'_, '_> {
	/// The same integer in another width, which can hold it.
	pub fn resize(&mut self, value: &Word, from: Number, to: Number) -> Word {
		let instruction = match from.bits.cmp(&to.bits) {
			std::cmp::Ordering::Equal => return value.clone(),
			std::cmp::Ordering::Greater => "trunc",
			std::cmp::Ordering::Less if from.signed => "sext",
			std::cmp::Ordering::Less => "zext",
		};
		let machine = to.machine();
		self.result(machine, format_args!("{instruction} {value} to {machine}"))
	}

	/// The result of an operation in the register of the destination.
	pub fn settle(
		&mut self,
		operation: &Operation,
		target: Range,
		overflow: &Overflow,
		file: &str,
	) -> Result<Word> {
		Ok(match overflow {
			Overflow::Impossible => self.low_bits(operation, target),
			_ if target.includes(operation.range()) => self.low_bits(operation, target),
			Overflow::Stop {
				type_name,
				location,
			} => {
				let (result, fits) = self.tested(operation, target);
				self.require(fits, |writer| {
					writer.stop_overflow(operation, type_name, location, file)
				})?;
				result
			}
			Overflow::Wrap
				if operation.instruction().is_some() && Number::of(target).is_filled_by(target) =>
			{
				self.low_bits(operation, target)
			}
			Overflow::Wrap => self.wrap(operation, target),
			Overflow::Saturate => self.clamp(operation, target),
			// `or none` has an optional destination, and only a JavaScript number rounds.
			Overflow::None | Overflow::Round => {
				return unsupported(format_args!("integer arithmetic with {overflow:?}"));
			}
		})
	}

	/// The result of an operation, which the destination can hold.
	fn low_bits(&mut self, operation: &Operation, target: Range) -> Word {
		let stored = Number::of(target);
		if let Some(instruction) = operation.instruction() {
			let [left, right] = [&operation.left, &operation.right]
				.map(|side| self.resize(&side.word, side.number(), stored));
			return self.combine(instruction, &left, &right);
		}
		let exact = self.exact(operation, target);
		self.fit(&exact.word, stored)
	}

	/// An operation in its destination, and whether the result fits there.
	pub fn tested(&mut self, operation: &Operation, target: Range) -> (Word, Word) {
		let stored = Number::of(target);
		let sides = [&operation.left, &operation.right];
		if let Some(instruction) = operation.instruction()
			&& stored.is_filled_by(target)
			&& (sides.iter()).all(|side| target.includes(side.range))
		{
			let sides = sides.map(|side| self.resize(&side.word, side.number(), stored));
			return self.with_overflow_flag(instruction, sides, stored.signed);
		}
		let exact = self.exact(operation, target);
		let fits = self.within(&exact, target);
		(self.fit(&exact.word, stored), fits)
	}

	/// The operation of the processor on whole machine integers, which says when it overflows.
	fn with_overflow_flag(
		&mut self,
		instruction: &str,
		[left, right]: [Word; 2],
		signed: bool,
	) -> (Word, Word) {
		let machine = left.machine;
		let sign = if signed { 's' } else { 'u' };
		let intrinsic = format!("@llvm.{sign}{instruction}.with.overflow.{machine}");
		let pair = self.result(
			machine,
			format_args!("call {{ {machine}, i1 }} {intrinsic}({left}, {right})"),
		);
		let part =
			|position: u32| format!("extractvalue {{ {machine}, i1 }} {}, {position}", pair.name);
		let result = self.result(machine, part(0));
		let overflows = self.result(BOOLEAN, part(1));
		let fits = self.not(&overflows);
		(result, fits)
	}

	/// The register has room for the destination too, whose ends an overflow policy uses.
	fn exact(&mut self, operation: &Operation, target: Range) -> Exact {
		let range = operation.range();
		let sides = [&operation.left, &operation.right];
		if operation.operator == Operator::Power {
			let [base, exponent] = sides.map(|side| self.lend(side));
			let word = self.compute_wide(&runtime::POWER, &[base, exponent]);
			return Exact { word, range };
		}
		let instruction = operation.instruction();
		// A division computes its quotient even when it gives the remainder.
		let largest = instruction.map_or_else(|| operation.quotients(), |_| range);
		let room = room([sides[0].range, sides[1].range, largest, target]);
		let [left, right] = sides.map(|side| self.resize(&side.word, side.number(), room));
		let word = match instruction {
			Some(instruction) => self.combine(instruction, &left, &right),
			None => self.floor_division(operation.operator, &left, &right),
		};
		Exact { word, range }
	}

	/// LLVM rounds a quotient towards zero and gives a remainder the sign of the dividend. A
	/// remainder with another sign than the divisor asks for one step down.
	fn floor_division(&mut self, operator: Operator, left: &Word, right: &Word) -> Word {
		let remainder = self.combine("srem", left, right);
		let inexact = self.result(BOOLEAN, format_args!("icmp ne {remainder}, 0"));
		let signs = self.combine("xor", &remainder, right);
		let opposite = self.result(BOOLEAN, format_args!("icmp slt {signs}, 0"));
		let step = self.combine("and", &inexact, &opposite);
		let machine = left.machine;
		if operator == Operator::FloorRemainder {
			let missing = format_args!("select {step}, {right}, {machine} 0");
			let missing = self.result(machine, missing);
			return self.combine("add", &remainder, &missing);
		}
		let quotient = self.combine("sdiv", left, right);
		let step = self.result(machine, format_args!("zext {step} to {machine}"));
		self.combine("sub", &quotient, &step)
	}

	/// An operation on the low bits of two integers, in the width of the destination.
	pub fn bits(
		&mut self,
		operator: BinaryOperator,
		sides: [Bounded; 2],
		target: Range,
	) -> Bounded {
		let number = Number::of(target);
		let instruction = match operator {
			BinaryOperator::BitAnd => "and",
			BinaryOperator::BitOr => "or",
			BinaryOperator::BitXor => "xor",
			BinaryOperator::ShiftLeft => "shl",
			BinaryOperator::ShiftRight if number.signed => "ashr",
			_ => "lshr",
		};
		let [left, right] = sides.map(|side| self.resize(&side.word, side.number(), number));
		Bounded {
			word: self.combine(instruction, &left, &right),
			range: number.range(),
		}
	}

	/// An operation on two sets of bits of one type.
	pub fn sets(&mut self, operator: BinaryOperator, [left, right]: [Word; 2]) -> Word {
		match operator {
			BinaryOperator::FlagUnion => self.combine("or", &left, &right),
			BinaryOperator::FlagDifference => {
				let ones = Word::new(right.machine, -1);
				let others = self.combine("xor", &right, &ones);
				self.combine("and", &left, &others)
			}
			_ => {
				let common = self.combine("and", &left, &right);
				self.result(BOOLEAN, format_args!("icmp eq {common}, {}", left.name))
			}
		}
	}

	/// An instruction on two registers of one type.
	pub fn combine(&mut self, instruction: &str, left: &Word, right: &Word) -> Word {
		let text = format_args!("{instruction} {left}, {}", right.name);
		self.result(left.machine, text)
	}

	/// An exact result in another width.
	fn fit(&mut self, value: &Word, to: Number) -> Word {
		let Machine::Integer(bits) = value.machine else {
			unreachable!("an integer")
		};
		self.resize(value, Number { bits, signed: true }, to)
	}

	pub fn is_in(&mut self, value: &Bounded, target: Range) -> Word {
		let room = room([value.range, target]);
		let exact = Exact {
			word: self.resize(&value.word, value.number(), room),
			range: value.range,
		};
		self.within(&exact, target)
	}

	fn within(&mut self, exact: &Exact, target: Range) -> Word {
		let mut within = Word::boolean(true);
		for (possible, test, end) in [
			(exact.range.minimum < target.minimum, "sge", target.minimum),
			(exact.range.maximum > target.maximum, "sle", target.maximum),
		] {
			if possible {
				let test = self.result(BOOLEAN, format_args!("icmp {test} {}, {end}", exact.word));
				within = match within.name.as_str() {
					"true" => test,
					_ => self.combine("and", &within, &test),
				};
			}
		}
		within
	}

	/// The nearest integer of the destination.
	fn clamp(&mut self, operation: &Operation, target: Range) -> Word {
		let Exact { mut word, range } = self.exact(operation, target);
		let machine = word.machine;
		for (possible, function, end) in [
			(range.minimum < target.minimum, "smax", target.minimum),
			(range.maximum > target.maximum, "smin", target.maximum),
		] {
			if possible {
				let call =
					format!("call {machine} @llvm.{function}.{machine}({word}, {machine} {end})");
				word = self.result(machine, call);
			}
		}
		self.fit(&word, Number::of(target))
	}

	/// `minimum + (result − minimum) mod size`, with a remainder that is never negative.
	fn wrap(&mut self, operation: &Operation, target: Range) -> Word {
		let size = target.maximum - target.minimum + 1;
		let Exact { word, range } = match operation.operator {
			// Its exact result has no limit.
			Operator::Power => self.power_modulo(operation, size),
			_ => self.exact(operation, target),
		};
		let distance = Range::wide(
			range.minimum.saturating_sub(target.minimum),
			range.maximum.saturating_sub(target.minimum),
		);
		let room = room([range, distance, target, single(size)]);
		let word = self.fit(&word, room);
		let machine = room.machine();
		let minimum = Word::new(machine, target.minimum);
		let distance = self.combine("sub", &word, &minimum);
		let size = Word::new(machine, size);
		let remainder = self.floor_division(Operator::FloorRemainder, &distance, &size);
		let result = self.combine("add", &minimum, &remainder);
		self.fit(&result, Number::of(target))
	}

	fn power_modulo(&mut self, operation: &Operation, size: Integer) -> Exact {
		let size_word = Bounded::constant(size);
		let arguments = [&operation.left, &operation.right, &size_word].map(|side| self.lend(side));
		Exact {
			word: self.compute_wide(&runtime::POWER_MODULO, &arguments),
			range: Range::wide(Integer::ZERO, size - 1),
		}
	}

	/// The address of an integer, for the runtime.
	pub fn lend(&mut self, value: &Bounded) -> Word {
		let word = self.resize(&value.word, value.number(), WIDE);
		let slot = self.wide_slot();
		self.store(&word, &slot);
		slot
	}

	fn wide_slot(&mut self) -> Word {
		self.temporary(&fa_ir::Type::Integer(WIDE.range()))
	}

	/// Calls a runtime function that writes an integer at its last address.
	pub fn compute_wide(&mut self, function: &runtime::Function, arguments: &[Word]) -> Word {
		let slot = self.wide_slot();
		self.call(function, &[arguments, std::slice::from_ref(&slot)].concat());
		self.load(WIDE.machine(), &slot)
	}

	/// Ends the program. A function of its own holds the slots, so that a check adds nothing to the
	/// frame.
	fn stop_overflow(
		&mut self,
		operation: &Operation,
		type_name: &str,
		location: &Location,
		file: &str,
	) -> Result<()> {
		let Operation {
			operator,
			left,
			right,
		} = operation;
		let operator = Word::new(OPERATOR, *operator as u32);
		let type_name = self.module.literal(type_name);
		let location = self.module.location(location, file);
		self.call_type_function(
			TypeFunction::StopOverflow([left.number(), right.number()]),
			&[&operator, &left.word, &right.word, &type_name, &location],
		)
	}

	/// The body of `TypeFunction::StopOverflow`, with its parameters as the result.
	pub fn stop_overflow_parts(&mut self, sides: [Number; 2]) -> String {
		let operator = Word::new(OPERATOR, "%.operator");
		let [left, right] = [("%.left", sides[0]), ("%.right", sides[1])];
		let sides = [left, right].map(|(name, number)| Bounded {
			word: Word::new(number.machine(), name),
			range: number.range(),
		});
		let [type_name, location] = ["%.type", "%.location"].map(Word::pointer);
		let [left, right] = sides.each_ref().map(|side| self.lend(side));
		let arguments = [
			operator.clone(),
			left,
			right,
			type_name.clone(),
			location.clone(),
		];
		self.call(&runtime::STOP_OVERFLOW, &arguments);
		self.close("unreachable");
		let [left, right] = sides.map(|side| side.word);
		list(&[operator, left, right, type_name, location]).to_string()
	}

	/// Goes on when the condition holds. Otherwise writes `failure`, which ends the program.
	pub fn require(
		&mut self,
		condition: Word,
		failure: impl FnOnce(&mut Self) -> Result<()>,
	) -> Result<()> {
		let (valid, invalid) = (self.label(), self.label());
		self.branch(&condition, &valid, &invalid);
		self.place(&invalid);
		failure(self)?;
		self.close("unreachable");
		self.place(&valid);
		Ok(())
	}
}

/// A signed machine type for every integer of these ranges.
fn room(ranges: impl IntoIterator<Item = Range>) -> Number {
	let range = hull(ranges.into_iter().chain([single(Integer::MINUS_ONE)]));
	if range.maximum == Integer::MAX {
		return Number {
			bits: 512,
			signed: true,
		};
	}
	Number::of(range)
}

fn single(value: Integer) -> Range {
	Range::wide(value, value)
}

/// The smallest range that includes others.
pub fn hull(ranges: impl IntoIterator<Item = Range>) -> Range {
	(ranges.into_iter())
		.reduce(|left, right| {
			Range::wide(
				left.minimum.min(right.minimum),
				left.maximum.max(right.maximum),
			)
		})
		.expect("a range")
}
