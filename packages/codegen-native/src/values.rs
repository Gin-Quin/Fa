//! The operations of the IR: the right side of a declaration or of an assignment.

use fa_ir::{
	BinaryOperator, Callee, Integer, Kind, Operand, Overflow, Place, TaskType, Type, UnaryOperator,
	Value,
};
use fa_operations::integers::Operator;

use crate::comparison::Equality;
use crate::floats::is_float;
use crate::function::Body;
use crate::integers::{Bounded, Operation};
use crate::layout::{Layout, field_offset, integers};
use crate::llvm::Word;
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
				Type::Cell(cell) => {
					let contents = &cell.contents.value_type;
					let place = self.writer.create_cell(cell, &start)?;
					self.store_operand(&operands[0], contents, &place)?;
					match cell.worker {
						Some(_) => self.writer.open_worker(cell, &start),
						None => Ok(()),
					}
				}
				Type::Tagged(member) => (operands.iter().zip(member.data()))
					.try_for_each(|(operand, data)| self.store_operand(operand, data, &start)),
				Type::Array(..) => self.create_array(record.value_type, operands, &start),
				table => self.create_table(table, operands, &start),
			};
		}
		match value {
			Value::Use(operand) => self.store_operand(operand, to, target),
			Value::Call(call) if let Some(change) = call.array_change() => {
				self.change_array(&change, Some((to, target)))
			}
			Value::Call(call) if let Callee::Builtin(_) = call.callee => {
				self.task_call(call, Some((to, target)))
			}
			Value::Start(start) => {
				let handle = self.start(start, false)?;
				let function = self.writer.module.program.function(start.function);
				let handle_type = Type::Task(Box::new(TaskType {
					result: function.result.clone(),
					errors: function.errors.clone(),
				}));
				(self.writer).store_as(handle, &handle_type, to, target)
			}
			Value::Call(call) => {
				let from = self.result_type(call);
				if from != to && Layout::of(from).scalar.is_some() {
					let result = self.call(call, None)?.expect("a result");
					return self.writer.store_as(result, from, to, target);
				}
				self.store_new(from, to, target, |body, place| {
					body.call(call, Some(place)).map(|_| ())
				})
			}
			Value::Observer => {
				let observer = self.writer.compute(&runtime::OBSERVER_CREATE, &[]);
				(self.writer).store_as(observer, &Type::Observer, to, target)
			}
			Value::Source(path) => self.source(path.as_ref(), to, target),
			Value::SourceAmong(places) => self.source_among(places, to, target),
			Value::Closure(id, captures) => {
				let function = self.writer.select(to, Kind::Function, target);
				self.create_closure(*id, captures, &function, false)?;
				Ok(())
			}
			Value::Select(selected) => self.select(selected.as_deref(), to, target),
			Value::Module(id) => {
				let from = &self.writer.module.program.modules[id.index()];
				let place = self.writer.module.module_value(*id);
				(self.writer).transfer(Transfer::Copy, from, &place, to, target)
			}
			Value::Arguments => {
				let (array, _) = to.array().expect("validated destination");
				let arguments = self.writer.select(to, array.kind(), target);
				// The argument of a test program selects the test.
				if self.writer.module.program.tests.is_empty() {
					self.writer.call(&runtime::ARGUMENTS, &[arguments]);
				} else {
					let size = Layout::of(array.value_type).size;
					self.writer.clear(&arguments, size);
				}
				Ok(())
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
				operator: UnaryOperator::FlagNames,
				operand,
				..
			} => self.flag_names(operand, to, target),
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
			Value::Unary {
				operator: UnaryOperator::ParseFloat,
				operand,
				..
			} => self.parse_float(operand, to, target),
			Value::Unary {
				operator: UnaryOperator::ParseInteger,
				operand,
				..
			} => self.parse_integer(operand, to, target),
			Value::Binary {
				operator: BinaryOperator::FilledBytes,
				left,
				right,
				..
			} => self.fill_bytes(left, right, to, target),
			Value::Unary {
				operator: UnaryOperator::Negate,
				operand,
				overflow: Overflow::None,
			} => {
				let operation = self.negation(operand)?;
				self.store_tested(&operation, to, target)
			}
			Value::Binary {
				operator,
				left,
				right,
				overflow: Overflow::None,
			} => {
				let operation = self.operation(*operator, left, right)?;
				self.store_tested(&operation, to, target)
			}
			_ => {
				let (result, from) = self.compute(to, value)?;
				self.writer.store_as(result, &from, to, target)
			}
		}
	}

	/// The result of an operation, or `none` when it does not fit.
	fn store_tested(&mut self, operation: &Operation, to: &Type, target: &Word) -> Result<()> {
		let range = to.integer_range().expect("validated destination");
		let (result, fits) = self.writer.tested(operation, range);
		self.writer.choose(fits, |writer, fits| {
			if fits {
				writer.store_as(result.clone(), &Type::Integer(range), to, target)
			} else {
				writer.store_empty(&Type::None, to, target)
			}
		})
	}

	/// Gives a new value of `from` to a place of type `to`. `write` writes it at the address that it
	/// receives.
	pub fn store_new(
		&mut self,
		from: &Type,
		to: &Type,
		target: &Word,
		write: impl FnOnce(&mut Self, &Word) -> Result<()>,
	) -> Result<()> {
		if from == to {
			return write(self, target);
		}
		let value = self.writer.temporary(from);
		write(self, &value)?;
		self.writer.hand_over(from, &value, to, target)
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
				UnaryOperator::Length(_) if self.is_text(operand) => self.text_length(operand),
				UnaryOperator::Length(reason) => self.length(operand, *reason),
				UnaryOperator::DecodeUtf8Lossy => {
					let (bytes, _) = self.sequence(operand)?;
					let text = (self.writer).compute(&runtime::DECODE_UTF8_LOSSY, &[bytes]);
					Ok((text, Type::String))
				}
				UnaryOperator::Negate if is_float(&self.operand_type(operand)) => {
					self.negate_float(operand, to)
				}
				UnaryOperator::Negate if self.is_big(operand) => self.negate_big(operand),
				UnaryOperator::Negate => {
					let operation = self.negation(operand)?;
					self.settle(&operation, to, overflow)
				}
				UnaryOperator::BitNot => {
					let ones = Bounded::constant(Integer::MINUS_ONE);
					let sides = [self.integer(operand)?, ones];
					self.bits(BinaryOperator::BitXor, sides, to, overflow)
				}
				UnaryOperator::ToFloat => self.convert_to_float(operand, to),
				UnaryOperator::ToPercentage => self.convert_to_percentage(operand, to),
				UnaryOperator::ToBigInt => self.convert_to_big(operand),
				UnaryOperator::ToInteger if self.is_big(operand) => {
					self.convert_from_big(operand, to)
				}
				UnaryOperator::ToInteger => self.convert_to_integer(operand, to),
				UnaryOperator::FloatFunction(function) => {
					self.float_function(*function, operand, to)
				}
				UnaryOperator::FlagBits => {
					let Bounded { word, range } = self.integer(operand)?;
					Ok((word, Type::Integer(range)))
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

	/// Adds a string at the end of the one in a place.
	pub fn grow(&mut self, place: &Place, added: &Operand) -> Result<()> {
		let added = self.read(added, &Type::String)?;
		let (address, _) = self.designate(place)?;
		(self.writer).call(&runtime::TEXT_APPEND, &[address, added]);
		Ok(())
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
			// The string that nothing reads later grows in its own block.
			Concatenate if self.gives(left) && self.operand_type(left) == Type::String => {
				self.grow(left.place().expect("a given value"), right)?;
				Ok((self.take(left, &Type::String)?, Type::String))
			}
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
			KeyIndex => self.key_index(left, right),
			IsLive => self.is_live(left, right),
			SlotOf => self.slot_of(left, right),
			Departures => self.departures(left, right),
			Equal | NotEqual | Less | LessOrEqual | Greater | GreaterOrEqual => {
				Ok((self.compare(operator, left, right)?, Type::Boolean))
			}
			FlagUnion | FlagDifference | FlagSubset => {
				let set = self.operand_type(left);
				let sides = [self.read(left, &set)?, self.read(right, &set)?];
				let result = self.writer.sets(operator, sides);
				let value_type = match operator {
					FlagSubset => Type::Boolean,
					_ => set,
				};
				Ok((result, value_type))
			}
			BitAnd | BitOr | BitXor | ShiftLeft | ShiftRight => {
				let sides = [self.integer(left)?, self.integer(right)?];
				self.bits(operator, sides, to, overflow)
			}
			UnitAt | CodeUnitAt | CodePointAt => self.text_at(operator, left, right),
			Includes | StartsWith | EndsWith => self.text_holds(operator, left, right),
			_ if is_float(&self.operand_type(left)) => {
				self.float_operation(operator, left, right, to)
			}
			_ if let Some(operator) = operator.arithmetic()
				&& self.is_big(left) =>
			{
				self.compute_big(operator, left, right)
			}
			_ => {
				let operation = self.operation(operator, left, right)?;
				self.settle(&operation, to, overflow)
			}
		}
	}

	fn operation(
		&mut self,
		operator: BinaryOperator,
		left: &Operand,
		right: &Operand,
	) -> Result<Operation> {
		let Some(operator) = operator.arithmetic() else {
			return unsupported(format_args!("the operation {operator:?}"));
		};
		Ok(Operation {
			operator,
			left: self.integer(left)?,
			right: self.integer(right)?,
		})
	}

	fn negation(&mut self, operand: &Operand) -> Result<Operation> {
		Ok(Operation {
			operator: Operator::Subtract,
			left: Bounded::constant(Integer::ZERO),
			right: self.integer(operand)?,
		})
	}

	fn settle(
		&mut self,
		operation: &Operation,
		to: &Type,
		overflow: &Overflow,
	) -> Result<(Word, Type)> {
		let range = to.integer_range().expect("validated destination");
		let file = &self.function.file;
		let result = self.writer.settle(operation, range, overflow, file)?;
		Ok((result, Type::Integer(range)))
	}

	/// An operation on bits gives a whole word. Only that of an `Int53` can be outside its range.
	fn bits(
		&mut self,
		operator: BinaryOperator,
		sides: [Bounded; 2],
		to: &Type,
		overflow: &Overflow,
	) -> Result<(Word, Type)> {
		let range = to.integer_range().expect("validated destination");
		let result = Operation {
			operator: Operator::Add,
			left: self.writer.bits(operator, sides, range),
			right: Bounded::constant(Integer::ZERO),
		};
		self.settle(&result, to, overflow)
	}

	/// An operand that is stored as an integer, with every value of its type.
	pub fn integer(&mut self, operand: &Operand) -> Result<Bounded> {
		let value_type = self.operand_type(operand);
		let Some(range) = integers(&value_type) else {
			return unsupported(format_args!("arithmetic on {value_type}"));
		};
		let word = self.read(operand, &value_type)?;
		Ok(Bounded { word, range })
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
		let (first, one) = self.lend(left)?;
		let (second, other) = self.lend(right)?;
		let equal = self
			.writer
			.equal(Equality::Values, (&one, &first), (&other, &second))?;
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
		let (address, stored) = self.lend(operand)?;
		self.writer.print(context, &stored, &address)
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
