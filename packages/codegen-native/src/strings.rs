//! The string operations of the IR, on the blocks of the runtime. A position counts UTF-16 code
//! units.

use fa_ir::{BinaryOperator, Operand, Range, StringOperation, Type};

use crate::calls::Ending;
use crate::function::Body;
use crate::integers::hull;
use crate::llvm::{BOOLEAN, Word};
use crate::runtime::{self, Function, WORD};
use crate::unsupported::{Result, unsupported};

/// The two lengths in the header of a block.
const BYTES: u64 = 8;
const UNITS: u64 = 16;

/// How the runtime gives a position and a length.
static POSITION: Type = Type::Integer(Range::NATIVE_INTEGER);

impl<'a> Body<'_, 'a> {
	pub fn is_text(&self, operand: &Operand) -> bool {
		self.operand_type(operand) == Type::String
	}

	fn text(&mut self, operand: &Operand) -> Result<Word> {
		self.read(operand, &Type::String)
	}

	/// The number of code units.
	pub fn text_length(&mut self, text: &Operand) -> Result<(Word, Type)> {
		self.header_part(text, UNITS)
	}

	fn header_part(&mut self, text: &Operand, part: u64) -> Result<(Word, Type)> {
		let text = self.text(text)?;
		let place = self.writer.offset(&text, part);
		Ok((self.writer.load(WORD, &place), POSITION.clone()))
	}

	pub fn text_slice(&mut self, [text, start, end]: &[Operand; 3]) -> Result<(Word, Type)> {
		let arguments = [self.text(text)?, self.index(start)?, self.index(end)?];
		let slice = self.writer.compute(&runtime::TEXT_SLICE, &arguments);
		Ok((slice, Type::String))
	}

	/// A string that holds a part of the one at an address. The current block releases it.
	pub fn text_view(
		&mut self,
		text: &Word,
		value_type: &'a Type,
		[start, end]: [&Operand; 2],
	) -> Result<Word> {
		let text = self.load(text, value_type, value_type)?;
		let arguments = [text, self.index(start)?, self.index(end)?];
		let part = self.writer.compute(&runtime::TEXT_SLICE, &arguments);
		let slot = self.writer.temporary(value_type);
		self.writer.store(&part, &slot);
		self.at_exit(Ending::Release(value_type, slot.clone()));
		Ok(slot)
	}

	/// Reads a string at a proven position.
	pub fn text_at(
		&mut self,
		operator: BinaryOperator,
		text: &Operand,
		position: &Operand,
	) -> Result<(Word, Type)> {
		let (text, position) = (self.text(text)?, self.index(position)?);
		let writer = &mut self.writer;
		Ok(match operator {
			BinaryOperator::UnitAt => {
				let end = writer.result(WORD, format_args!("add {position}, 1"));
				let unit = writer.compute(&runtime::TEXT_SLICE, &[text, position, end]);
				(unit, Type::String)
			}
			BinaryOperator::CodeUnitAt => {
				let unit = writer.compute(&runtime::TEXT_CODE_UNIT_AT, &[text, position]);
				(unit, Type::Integer(Range::UINT32))
			}
			_ => {
				let point = writer.compute(&runtime::TEXT_CODE_POINT_AT, &[text, position]);
				(point, Type::String)
			}
		})
	}

	/// Whether a string holds another one: anywhere, at its start or at its end.
	pub fn text_holds(
		&mut self,
		operator: BinaryOperator,
		text: &Operand,
		search: &Operand,
	) -> Result<(Word, Type)> {
		let function = match operator {
			BinaryOperator::StartsWith => &runtime::TEXT_STARTS_WITH,
			BinaryOperator::EndsWith => &runtime::TEXT_ENDS_WITH,
			_ => return Ok((self.search(text, search, false)?.1, Type::Boolean)),
		};
		let sides = [self.text(text)?, self.text(search)?];
		Ok((self.writer.compute(function, &sides), Type::Boolean))
	}

	/// Gives the position of the first or the last match, or `none`.
	pub fn find_text(
		&mut self,
		operator: BinaryOperator,
		[text, search]: [&Operand; 2],
		to: &Type,
		target: &Word,
	) -> Result<()> {
		let last = operator == BinaryOperator::LastIndexOf;
		let (position, found) = self.search(text, search, last)?;
		self.writer.choose(found, |writer, found| {
			if found {
				writer.store_as(position.clone(), &POSITION, to, target)
			} else {
				writer.store_empty(&Type::None, to, target)
			}
		})
	}

	/// The position of a match, and whether there is one.
	fn search(&mut self, text: &Operand, search: &Operand, last: bool) -> Result<(Word, Word)> {
		let arguments = [self.text(text)?, self.text(search)?, Word::boolean(last)];
		let writer = &mut self.writer;
		let position = writer.compute(&runtime::TEXT_POSITION, &arguments);
		let found = writer.result(BOOLEAN, format_args!("icmp sge {position}, 0"));
		Ok((position, found))
	}

	pub fn transform(
		&mut self,
		operation: StringOperation,
		operands: &[Operand],
		to: &Type,
		target: &Word,
	) -> Result<()> {
		if operation == StringOperation::Utf8Length {
			// A lone surrogate takes as many bytes as the character that replaces it.
			let (bytes, from) = self.header_part(&operands[0], BYTES)?;
			return self.writer.store_as(bytes, &from, to, target);
		}
		let from = operation.result();
		if operation == StringOperation::Join {
			let separator = self.text(&operands[1])?;
			let text = self.with_adjacent_items(&operands[0], |body, texts| {
				(body.writer).compute(&runtime::TEXT_JOIN, &[texts, separator])
			})?;
			return self.writer.store_as(text, &from, to, target);
		}
		let (function, flags) = runtime_function(operation);
		let mut arguments = (operands.iter())
			.map(|operand| match self.operand_type(operand) {
				Type::String => self.text(operand),
				_ => self.size(operand),
			})
			.collect::<Result<Vec<_>>>()?;
		arguments.extend(flags.iter().map(|&flag| Word::boolean(flag)));
		if function.result.is_some() {
			let result = self.writer.compute(function, &arguments);
			return self.writer.store_as(result, &from, to, target);
		}
		self.store_new(&from, to, target, |body, place| {
			arguments.push(place.clone());
			body.writer.call(function, &arguments);
			Ok(())
		})
	}

	/// An integer as a size: zero when it is negative, and a size that no memory has when it is
	/// too large.
	fn size(&mut self, operand: &Operand) -> Result<Word> {
		let from = self.operand_type(operand);
		let Some(range) = from.integer_range() else {
			return unsupported(format_args!("a size of type {from}"));
		};
		let size = self.read(operand, &from)?;
		let writer = &mut self.writer;
		let wide = Type::Integer(hull([range, Range::NATIVE_INTEGER]));
		let mut size = writer.convert(size, &from, &wide)?;
		let machine = size.machine;
		for (limit, bound) in [("smax", 0), ("smin", i64::MAX)] {
			let call = format!("call {machine} @llvm.{limit}.{machine}({size}, {machine} {bound})");
			size = writer.result(machine, call);
		}
		writer.convert(size, &wide, &POSITION)
	}
}

/// The function that gives the result of an operation, with what it takes after the operands.
fn runtime_function(operation: StringOperation) -> (&'static Function, &'static [bool]) {
	use StringOperation::*;
	match operation {
		UpperCase => (&runtime::TEXT_CHANGE_CASE, &[true]),
		LowerCase => (&runtime::TEXT_CHANGE_CASE, &[false]),
		Trim => (&runtime::TEXT_TRIM, &[true, true]),
		TrimStart => (&runtime::TEXT_TRIM, &[true, false]),
		TrimEnd => (&runtime::TEXT_TRIM, &[false, true]),
		WellFormed => (&runtime::TEXT_IS_WELL_FORMED, &[]),
		Replace => (&runtime::TEXT_REPLACE, &[false]),
		ReplaceAll => (&runtime::TEXT_REPLACE, &[true]),
		Repeat => (&runtime::TEXT_REPEAT, &[]),
		PadStart => (&runtime::TEXT_PAD, &[true]),
		PadEnd => (&runtime::TEXT_PAD, &[false]),
		CodePoints => (&runtime::TEXT_CODE_POINTS, &[]),
		Characters => (&runtime::TEXT_CHARACTERS, &[]),
		Split => (&runtime::TEXT_SPLIT, &[]),
		Join | Utf8Length => unreachable!("written apart"),
	}
}
