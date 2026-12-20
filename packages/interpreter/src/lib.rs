//! The interpreter of Fa: it runs the intermediate representation, and every other engine
//! must behave like it. `design/intermediate-representation.md` gives the meaning of a program.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::fmt::{self, Display};
use std::io::{BufWriter, Write};
use std::panic::resume_unwind;
use std::rc::Rc;
use std::thread;

use fa_ir::{
	BinaryOperator, Block, Builtin, Call, Callee, Constant, Function, Label, LocalId, Location,
	Operand, Overflow, Program, Statement, Type, UnaryOperator, Value,
};

const MAXIMUM_DEPTH: usize = 20_000;
// A level of depth costs at most 4,160 bytes of stack, a call with its body, as measured on x86-64
// debug frames with objdump; twice that leaves room for other platforms and builds.
const STACK_SIZE: usize = MAXIMUM_DEPTH * 4_160 * 2;
/// The bytes of live strings and locals a run may hold. With the stack above, the interpreter
/// stays under 512 MB of address space.
const MAXIMUM_MEMORY: usize = 128 << 20;

/// Runs a program that passed `fa_ir::validate`, and gives its exit status. It never flushes the
/// writers: the caller gives writers that need no flush, or flushes them itself.
pub fn run(
	program: &Program,
	standard_output: &mut (dyn Write + Send),
	standard_error: &mut (dyn Write + Send),
) -> i32 {
	let worker = thread::Builder::new().stack_size(STACK_SIZE);
	let result = thread::scope(|scope| {
		worker
			.spawn_scoped(scope, || {
				let run = Run {
					standard_output: RefCell::new(&mut *standard_output),
					standard_error: RefCell::new(&mut *standard_error),
					meter: Meter::default(),
				};
				let entry = Frame {
					program,
					run: &run,
					function: program.function(program.entry),
					depth: 0,
					locals: Vec::new(),
				};
				entry.execute().map_or_else(|status| status, |_| 0)
			})
			.map(thread::ScopedJoinHandle::join)
	});
	match result {
		Ok(Ok(status)) => status,
		Ok(Err(payload)) => resume_unwind(payload),
		Err(_) => {
			let _ = writeln!(standard_error, "error: cannot start the interpreter thread");
			1
		}
	}
}

/// What the frames of a run share: the writers and the meter of the strings.
struct Run<'writer> {
	standard_output: RefCell<&'writer mut (dyn Write + Send)>,
	standard_error: RefCell<&'writer mut (dyn Write + Send)>,
	meter: Meter,
}

impl Run<'_> {
	/// Writes one line without building it, so that a long string is never copied.
	fn write(&self, destination: Builtin, line: impl Display) -> Result<(), i32> {
		let mut writer = match destination {
			Builtin::ConsoleLog => self.standard_output.borrow_mut(),
			Builtin::ConsoleError => self.standard_error.borrow_mut(),
		};
		let mut writer = BufWriter::new(&mut **writer);
		writeln!(writer, "{line}")
			.and_then(|()| writer.flush())
			.map_err(|_| 1)
	}

	/// A stop exits with 101 even when its message cannot be written.
	fn stop(&self, message: impl Display) -> i32 {
		let _ = self.write(Builtin::ConsoleError, format_args!("stop: {message}"));
		101
	}

	/// Counts the bytes of a value, then lets `make` allocate it; stops when the live values
	/// would take too much memory.
	fn hold<T>(&self, bytes: usize, make: impl FnOnce() -> T) -> Result<Metered<'_, T>, i32> {
		let held = self.meter.hold(bytes, make);
		held.ok_or_else(|| self.stop("out of memory"))
	}
}

/// Counts the bytes of the live heap values of a run.
#[derive(Default)]
struct Meter {
	used: Cell<usize>,
}

impl Meter {
	/// Counts the bytes of a value, then lets `make` allocate it; gives nothing when the count
	/// would go above the limit.
	fn hold<T>(&self, bytes: usize, make: impl FnOnce() -> T) -> Option<Metered<'_, T>> {
		let used = self.used.get() + bytes;
		(used <= MAXIMUM_MEMORY).then(|| {
			self.used.set(used);
			Metered {
				value: make(),
				bytes,
				meter: self,
			}
		})
	}
}

/// A heap value of the program: its bytes stay counted until its last holder drops it.
struct Metered<'run, T> {
	value: T,
	bytes: usize,
	meter: &'run Meter,
}

impl<T> Drop for Metered<'_, T> {
	fn drop(&mut self) {
		self.meter.used.set(self.meter.used.get() - self.bytes);
	}
}

impl<T: PartialEq> PartialEq for Metered<'_, T> {
	fn eq(&self, other: &Self) -> bool {
		self.value == other.value
	}
}

/// A value while the program runs. A string is shared by its holders, never copied.
#[derive(Clone, PartialEq)]
enum Datum<'run> {
	Integer(i128),
	Boolean(bool),
	Text(Rc<Metered<'run, String>>),
}

impl Display for Datum<'_> {
	fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Datum::Integer(number) => number.fmt(formatter),
			Datum::Boolean(boolean) => boolean.fmt(formatter),
			Datum::Text(text) => formatter.write_str(&text.value),
		}
	}
}

struct Frame<'run, 'writer> {
	program: &'run Program,
	run: &'run Run<'writer>,
	function: &'run Function,
	depth: usize,
	locals: Vec<Option<Datum<'run>>>,
}

enum Flow<'run> {
	Completed,
	Break(Label),
	Continue(Label),
	Return(Option<Datum<'run>>),
}

impl<'run> Frame<'run, '_> {
	fn execute(mut self) -> Result<Option<Datum<'run>>, i32> {
		// The locals are counted as long as the frame lives: deep calls of a function with many
		// locals run out of memory, never out of the memory of the machine.
		let bytes = self.function.locals.len() * size_of::<Option<Datum>>();
		let _locals = self.run.hold(bytes, || ())?;
		self.verify_arguments()?;
		self.locals.resize(self.function.locals.len(), None);
		match self.block(&self.function.body)? {
			Flow::Completed => Ok(None),
			Flow::Return(value) => {
				self.verify(&value, self.function.result)?;
				Ok(value)
			}
			Flow::Break(_) | Flow::Continue(_) => unreachable!(),
		}
	}

	/// A function of its own, so that its iterators leave the stack before the body runs.
	fn verify_arguments(&self) -> Result<(), i32> {
		for (argument, parameter) in self.locals.iter().zip(&self.function.locals) {
			self.verify(argument, parameter.value_type)?;
		}
		Ok(())
	}

	/// An integer goes where any integer type is expected: the checker proved that it fits, and
	/// the interpreter verifies it.
	fn verify(&self, value: &Option<Datum>, expected: Type) -> Result<(), i32> {
		match (expected, value) {
			(Type::Integer(range), Some(Datum::Integer(number))) if !range.contains(*number) => {
				Err(self.internal_error(format_args!("{number} is outside {expected}")))
			}
			_ => Ok(()),
		}
	}

	fn internal_error(&self, reason: impl Display) -> i32 {
		let (name, file) = (&self.function.name, &self.function.file);
		let message = format_args!("internal error: {reason} (function {name} of {file})");
		let _ = self.run.write(Builtin::ConsoleError, message);
		70
	}

	/// A block opens one level of depth, the body of a function included.
	fn block(&mut self, block: &Block) -> Result<Flow<'run>, i32> {
		if self.depth == MAXIMUM_DEPTH {
			return Err(self.run.stop("stack overflow"));
		}
		self.depth += 1;
		let mut flow = Flow::Completed;
		for statement in &block.statements {
			flow = self.statement(statement)?;
			if !matches!(flow, Flow::Completed) {
				break;
			}
		}
		self.depth -= 1;
		Ok(flow)
	}

	fn statement(&mut self, statement: &Statement) -> Result<Flow<'run>, i32> {
		match statement {
			Statement::Declare { local, value: None } => self.locals[local.index()] = None,
			Statement::Declare {
				local,
				value: Some(value),
			}
			| Statement::Assign { local, value } => {
				let value = Some(self.evaluate(*local, value)?);
				self.verify(&value, self.function.local(*local).value_type)?;
				self.locals[local.index()] = value;
			}
			Statement::Call(call) => {
				self.call(call)?;
			}
			Statement::If {
				condition,
				then_block,
				else_block,
			} => {
				return self.block(if boolean(&self.read(condition)?) {
					then_block
				} else {
					else_block
				});
			}
			Statement::Loop { label, body } => loop {
				match self.block(body)? {
					Flow::Completed => {}
					Flow::Continue(target) if target == *label => {}
					Flow::Break(target) if target == *label => break,
					flow => return Ok(flow),
				}
			},
			Statement::Break(label) => return Ok(Flow::Break(*label)),
			Statement::Continue(label) => return Ok(Flow::Continue(*label)),
			Statement::Return(value) => {
				let value = value.as_ref().map(|operand| self.read(operand));
				return Ok(Flow::Return(value.transpose()?));
			}
			Statement::Stop { reason, location } => return Err(self.stop(reason, *location)),
		}
		Ok(Flow::Completed)
	}

	/// Reading a local shares its value; reading a string constant creates a string.
	fn read(&self, operand: &Operand) -> Result<Datum<'run>, i32> {
		Ok(match operand {
			Operand::Constant(Constant::Integer(number)) => Datum::Integer(*number),
			Operand::Constant(Constant::Boolean(boolean)) => Datum::Boolean(*boolean),
			Operand::Constant(Constant::String(string)) => {
				return self.text(string.len(), || string.clone());
			}
			Operand::Local(local) => self.locals[local.index()]
				.clone()
				.expect("assigned before read"),
		})
	}

	/// Creates a string of `length` bytes.
	fn text(&self, length: usize, make: impl FnOnce() -> String) -> Result<Datum<'run>, i32> {
		Ok(Datum::Text(Rc::new(self.run.hold(length, make)?)))
	}

	fn call(&mut self, call: &Call) -> Result<Option<Datum<'run>>, i32> {
		let arguments = (call.arguments.iter())
			.map(|operand| self.read(operand).map(Some))
			.collect::<Result<Vec<_>, _>>()?;
		match call.callee {
			Callee::Function(identifier) => Frame {
				locals: arguments,
				program: self.program,
				run: self.run,
				function: self.program.function(identifier),
				depth: self.depth,
			}
			.execute(),
			Callee::Builtin(destination) => {
				let line = fmt::from_fn(|formatter| {
					for (index, argument) in arguments.iter().flatten().enumerate() {
						let separator = if index == 0 { "" } else { " " };
						write!(formatter, "{separator}{argument}")?;
					}
					Ok(())
				});
				self.run.write(destination, line)?;
				Ok(None)
			}
		}
	}

	fn evaluate(&mut self, local: LocalId, value: &Value) -> Result<Datum<'run>, i32> {
		use BinaryOperator::*;
		use Datum::Boolean;
		use UnaryOperator::*;

		Ok(match value {
			Value::Use(operand) => self.read(operand)?,
			Value::Call(call) => self.call(call)?.expect("call returns a value"),
			Value::Unary {
				operator,
				operand,
				overflow,
			} => {
				let operand = self.read(operand)?;
				match operator {
					Negate => self.arithmetic(local, -integer(&operand), overflow)?,
					Not => Boolean(!boolean(&operand)),
					ToText if matches!(operand, Datum::Text(_)) => operand,
					ToText => {
						let text = operand.to_string();
						self.text(text.len(), || text)?
					}
				}
			}
			Value::Binary {
				operator,
				left,
				right,
				overflow,
			} => {
				let (left, right) = (&self.read(left)?, &self.read(right)?);
				if let Datum::Integer(value) = right
					&& let Some(reason) = operator.invalid_right_operand(*value)
				{
					return Err(self.internal_error(reason));
				}
				match operator {
					Add => self.arithmetic(local, integer(left) + integer(right), overflow)?,
					Subtract => self.arithmetic(local, integer(left) - integer(right), overflow)?,
					Multiply => self.arithmetic(local, integer(left) * integer(right), overflow)?,
					FloorDivide => self.arithmetic(
						local,
						floor_divide(integer(left), integer(right)),
						overflow,
					)?,
					FloorRemainder => self.arithmetic(
						local,
						floor_remainder(integer(left), integer(right)),
						overflow,
					)?,
					Power => {
						let (base, exponent) = (integer(left), integer(right));
						// From 128 on only 0 and ±1 can fit, and only parity matters.
						let bounded = exponent.min(128 + exponent % 2) as u32;
						let Some(result) = base.checked_pow(bounded) else {
							return Err(
								self.overflow(format_args!("{base} ** {exponent}"), overflow)
							);
						};
						self.arithmetic(local, result, overflow)?
					}
					Equal => Boolean(left == right),
					NotEqual => Boolean(left != right),
					Less => Boolean(compare(left, right).is_lt()),
					LessOrEqual => Boolean(compare(left, right).is_le()),
					Greater => Boolean(compare(left, right).is_gt()),
					GreaterOrEqual => Boolean(compare(left, right).is_ge()),
					Concatenate => {
						let (left, right) = (string(left), string(right));
						self.text(left.len() + right.len(), || [left, right].concat())?
					}
				}
			}
		})
	}

	/// Without `or stop`, the store verifies the result like any other value.
	fn arithmetic(
		&self,
		local: LocalId,
		result: i128,
		overflow: &Overflow,
	) -> Result<Datum<'run>, i32> {
		if matches!(overflow, Overflow::Stop { .. })
			&& let Type::Integer(range) = self.function.local(local).value_type
			&& !range.contains(result)
		{
			return Err(self.overflow(result, overflow));
		}
		Ok(Datum::Integer(result))
	}

	fn overflow(&self, result: impl Display, overflow: &Overflow) -> i32 {
		match overflow {
			Overflow::Stop {
				type_name,
				location,
			} => self.stop(
				format_args!("integer overflow: {result} doesn't fit in {type_name}"),
				*location,
			),
			Overflow::Impossible => {
				self.internal_error(format_args!("{result} is outside every integer type"))
			}
		}
	}

	fn stop(&self, reason: impl Display, location: Location) -> i32 {
		self.run.stop(format_args!(
			"{reason}\n  at {}:{location}",
			self.function.file
		))
	}
}

// Euclidean division rounds down for a positive divisor. Negating
// both operands keeps the quotient.
fn floor_divide(number: i128, divisor: i128) -> i128 {
	if divisor < 0 {
		(-number).div_euclid(-divisor)
	} else {
		number.div_euclid(divisor)
	}
}

fn floor_remainder(number: i128, divisor: i128) -> i128 {
	number - floor_divide(number, divisor) * divisor
}

fn boolean(value: &Datum) -> bool {
	let Datum::Boolean(value) = value else {
		unreachable!()
	};
	*value
}

fn integer(value: &Datum) -> i128 {
	let Datum::Integer(value) = value else {
		unreachable!()
	};
	*value
}

fn string<'value>(value: &'value Datum) -> &'value str {
	let Datum::Text(text) = value else {
		unreachable!()
	};
	&text.value
}

fn compare(left: &Datum, right: &Datum) -> Ordering {
	match (left, right) {
		(Datum::Integer(left), Datum::Integer(right)) => left.cmp(right),
		_ => (string(left).encode_utf16()).cmp(string(right).encode_utf16()),
	}
}
