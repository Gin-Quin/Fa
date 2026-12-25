//! Integer arithmetic: exact, then compared with the range of the destination.

use fa_ir::{BinaryOperator, Integer, Location, Overflow, Range};

use crate::layout::Number;
use crate::llvm::{BOOLEAN, Machine, Word};
use crate::module::Writer;
use crate::runtime;
use crate::unsupported::{Result, unsupported};

/// An integer in a register, with every value it can have.
#[derive(Clone, Debug)]
pub struct Bounded {
	pub word: Word,
	pub range: Range,
}

/// The widest result that a stop can print from its two words.
const PRINTED: Number = Number {
	bits: 128,
	signed: true,
};

impl Writer<'_, '_> {
	/// The same integer in another width, which can hold it.
	pub fn resize(&mut self, value: Word, from: Number, to: Number) -> Word {
		let instruction = match from.bits.cmp(&to.bits) {
			std::cmp::Ordering::Equal => return value,
			std::cmp::Ordering::Greater => "trunc",
			std::cmp::Ordering::Less if from.signed => "sext",
			std::cmp::Ordering::Less => "zext",
		};
		let machine = to.machine();
		self.result(machine, format_args!("{instruction} {value} to {machine}"))
	}

	pub fn arithmetic(
		&mut self,
		operator: BinaryOperator,
		left: Bounded,
		right: Bounded,
		target: Range,
		overflow: &Overflow,
		file: &str,
	) -> Result<Word> {
		let instruction = match operator {
			BinaryOperator::Add => "add",
			BinaryOperator::Subtract => "sub",
			BinaryOperator::Multiply => "mul",
			_ => return unsupported(format_args!("the operation {operator:?}")),
		};
		let exact = exact_range(operator, left.range, right.range);
		let stored = Number::of(target);
		let (type_name, location) = match overflow {
			// The low bits of a result that fits do not depend on the width of the operation.
			Overflow::Impossible => return Ok(self.operate(instruction, &left, &right, stored)),
			Overflow::Stop {
				type_name,
				location,
			} => (type_name, location),
			_ => return unsupported(format_args!("the overflow policy {overflow:?}")),
		};
		if target.includes(exact) {
			return Ok(self.operate(instruction, &left, &right, stored));
		}
		let wide = Number::of(hull([exact, left.range, right.range, target]));
		if wide.bits > PRINTED.bits || wide.bits == PRINTED.bits && !wide.signed {
			return unsupported("arithmetic on 128-bit integers");
		}
		if target == stored.range()
			&& [&left, &right]
				.iter()
				.all(|side| target.includes(side.range))
		{
			return Ok(self.with_overflow_flag(
				instruction,
				[left, right],
				stored,
				|writer, sides| {
					let [left, right] = sides;
					let exact = writer.operate(instruction, left, right, PRINTED);
					writer.stop_overflow(exact, type_name, location, file);
				},
			));
		}
		let result = self.operate(instruction, &left, &right, wide);
		let fits = self.within(&result, wide, target);
		self.require(fits, |writer| {
			let exact = writer.resize(result.clone(), wide, PRINTED);
			writer.stop_overflow(exact, type_name, location, file);
		});
		Ok(self.resize(result, wide, stored))
	}

	/// The operation in one width, modulo its size.
	fn operate(&mut self, instruction: &str, left: &Bounded, right: &Bounded, at: Number) -> Word {
		let [left, right] =
			[left, right].map(|side| self.resize(side.word.clone(), Number::of(side.range), at));
		self.result(
			at.machine(),
			format_args!("{instruction} {left}, {}", right.name),
		)
	}

	/// The operation of the processor on whole machine integers, which says when it overflows.
	fn with_overflow_flag(
		&mut self,
		instruction: &str,
		sides: [Bounded; 2],
		at: Number,
		stop: impl FnOnce(&mut Self, [&Bounded; 2]),
	) -> Word {
		let machine = at.machine();
		let sign = if at.signed { 's' } else { 'u' };
		let intrinsic = format!("@llvm.{sign}{instruction}.with.overflow.{machine}");
		let [left, right] = (sides.each_ref())
			.map(|side| self.resize(side.word.clone(), Number::of(side.range), at));
		let pair = self.result(
			machine,
			format_args!("call {{ {machine}, i1 }} {intrinsic}({left}, {right})"),
		);
		let part =
			|position: u32| format!("extractvalue {{ {machine}, i1 }} {}, {position}", pair.name);
		let result = self.result(machine, part(0));
		let overflows = self.result(BOOLEAN, part(1));
		let fits = self.result(BOOLEAN, format_args!("xor {overflows}, true"));
		self.require(fits, |writer| stop(writer, sides.each_ref()));
		result
	}

	/// Whether an integer is in a range.
	pub fn within(&mut self, value: &Word, number: Number, range: Range) -> Word {
		let all = number.range();
		let sign = if number.signed { 's' } else { 'u' };
		let mut tests = Vec::new();
		if range.minimum > all.minimum {
			tests.push(format!("icmp {sign}ge {value}, {}", range.minimum));
		}
		if range.maximum < all.maximum {
			tests.push(format!("icmp {sign}le {value}, {}", range.maximum));
		}
		let mut within = Word::boolean(true);
		for test in tests {
			let test = self.result(BOOLEAN, test);
			within = match within.name.as_str() {
				"true" => test,
				_ => self.result(BOOLEAN, format_args!("and {within}, {}", test.name)),
			};
		}
		within
	}

	/// Goes on when the condition holds. Otherwise writes `failure`, which ends the program.
	pub fn require(&mut self, condition: Word, failure: impl FnOnce(&mut Self)) {
		let (valid, invalid) = (self.label(), self.label());
		self.branch(&condition, &valid, &invalid);
		self.place(&invalid);
		failure(self);
		self.close("unreachable");
		self.place(&valid);
	}

	fn stop_overflow(&mut self, exact: Word, type_name: &str, location: &Location, file: &str) {
		const WORD: Machine = Machine::Integer(64);
		let low = self.result(WORD, format_args!("trunc {exact} to i64"));
		let high = self.result(PRINTED.machine(), format_args!("lshr {exact}, 64"));
		let high = self.result(WORD, format_args!("trunc {high} to i64"));
		let type_name = self.module.literal(type_name);
		let location = self.module.location(location, file);
		self.call(&runtime::STOP_OVERFLOW, &[low, high, type_name, location]);
	}
}

/// Every exact result for operands in these ranges: the extremes come from their ends.
fn exact_range(operator: BinaryOperator, left: Range, right: Range) -> Range {
	let apply = |left: Integer, right: Integer| match operator {
		BinaryOperator::Add => left.saturating_add(right),
		BinaryOperator::Subtract => left.saturating_sub(right),
		_ => left.saturating_mul(right),
	};
	hull([left.minimum, left.maximum].into_iter().flat_map(|left| {
		[right.minimum, right.maximum].map(|right| {
			let result = apply(left, right);
			Range::wide(result, result)
		})
	}))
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
