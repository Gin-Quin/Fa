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
	BinaryOperator, Block, Builtin, Call, Callee, Constant, Function, Label, Location, Operand,
	Overflow, Place, Program, Statement, Type, UnaryOperator, Value,
};

const MAXIMUM_DEPTH: usize = 20_000;
// A level of depth costs at most 4,160 bytes of stack, a call with its body, as measured on x86-64
// debug frames with objdump; twice that leaves room for other platforms and builds.
const STACK_SIZE: usize = MAXIMUM_DEPTH * 4_160 * 2;
/// The bytes of live strings, records and locals a run may hold. With the stack above, the interpreter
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

/// What the frames of a run share: the writers and the memory meter.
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

	/// Check the allocation before Rc::make_mut invokes the infallible Clone.
	fn make_mut<'a, 'run, T: Clone>(
		&self,
		shared: &'a mut Rc<Metered<'run, T>>,
	) -> Result<&'a mut T, i32> {
		if Rc::strong_count(shared) > 1 && !shared.meter.can_hold(shared.bytes) {
			return Err(self.stop("out of memory"));
		}
		Ok(&mut Rc::make_mut(shared).value)
	}
}

/// Counts the bytes of the live heap values of a run.
#[derive(Default)]
struct Meter {
	used: Cell<usize>,
}

impl Meter {
	fn can_hold(&self, bytes: usize) -> bool {
		bytes <= MAXIMUM_MEMORY - self.used.get()
	}

	/// Counts the bytes of a value, then lets `make` allocate it; gives nothing when the count
	/// would go above the limit.
	fn hold<T>(&self, bytes: usize, make: impl FnOnce() -> T) -> Option<Metered<'_, T>> {
		self.can_hold(bytes).then(|| {
			self.used.set(self.used.get() + bytes);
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

impl<T: Clone> Clone for Metered<'_, T> {
	fn clone(&self) -> Self {
		self.meter
			.hold(self.bytes, || self.value.clone())
			.expect("space checked before Rc::make_mut")
	}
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
	Float64(f64),
	Boolean(bool),
	Text(Rc<Metered<'run, String>>),
	Record(Rc<Metered<'run, Vec<Datum<'run>>>>),
	None,
}

impl Display for Datum<'_> {
	fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Datum::Integer(number) => number.fmt(formatter),
			Datum::Float64(number) => formatter.write_str(&float_text(*number)),
			Datum::Boolean(boolean) => boolean.fmt(formatter),
			Datum::Text(text) => formatter.write_str(&text.value),
			Datum::Record(_) => formatter.write_str("record"),
			Datum::None => formatter.write_str("none"),
		}
	}
}

/// JavaScript uses fixed notation in [1e-6, 1e21) and prints both zeros alike.
fn float_text(value: f64) -> String {
	if value == 0.0 {
		return "0".into();
	}
	if !value.is_finite() {
		return fa_ir::Float64::new(value).to_string();
	}
	let fixed = (1e-6..1e21).contains(&value.abs());
	let mut text = if fixed {
		value.to_string()
	} else {
		format!("{value:e}")
	};
	// Rust's shortest conversion rounds ties up. At the same precision, explicit
	// rounding picks the even digit. Keep it only if it still rounds back.
	if let Some((_, fraction)) = text.split_once('.') {
		let precision = fraction.find('e').unwrap_or(fraction.len());
		let rounded = if fixed {
			format!("{value:.precision$}")
		} else {
			format!("{value:.precision$e}")
		};
		if rounded.parse() == Ok(value) {
			text = rounded;
		}
	}
	if value.abs() >= 1e21 {
		text = text.replace('e', "e+");
	}
	text
}

/// Count the formatted bytes before allocating. A record can repeat a shared string
/// many times, so its text can exceed the memory limit even when the record fits.
#[derive(Default)]
struct TextLength(usize);

impl fmt::Write for TextLength {
	fn write_str(&mut self, text: &str) -> fmt::Result {
		self.0 += text.len();
		if self.0 > MAXIMUM_MEMORY {
			return Err(fmt::Error);
		}
		Ok(())
	}
}

impl Datum<'_> {
	fn show(&self, output: &mut fmt::Formatter, value_type: Option<&Type>) -> fmt::Result {
		let Self::Record(record) = self else {
			return self.fmt(output);
		};
		let Some(Type::Record(fields)) = value_type.and_then(Type::present) else {
			unreachable!("validated record")
		};
		if fields.is_empty() {
			return output.write_str("{}");
		}
		let tuple = fa_ir::is_tuple(fa_ir::field_names(fields));
		output.write_str(if tuple { "(" } else { "{ " })?;
		for (index, (field, value)) in fields.iter().zip(&record.value).enumerate() {
			if index > 0 {
				output.write_str(", ")?;
			}
			if !tuple {
				write!(output, "{} = ", field.name)?;
			}
			match value {
				Self::Text(text) => fa_ir::quoted_string(&text.value).fmt(output)?,
				other => other.show(output, Some(&field.value_type))?,
			}
		}
		output.write_str(if tuple { ")" } else { " }" })
	}

	fn compare(&self, other: &Self, test: fn(Ordering) -> bool) -> bool {
		let order = match (self, other) {
			(Self::Integer(left), Self::Integer(right)) => left.partial_cmp(right),
			(Self::Float64(left), Self::Float64(right)) => left.partial_cmp(right),
			(Self::Text(left), Self::Text(right)) => {
				Some(left.value.encode_utf16().cmp(right.value.encode_utf16()))
			}
			_ => unreachable!("validated ordering comparison"),
		};
		order.is_some_and(test)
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
				if let Some(value) = &value {
					self.verify(value, &self.function.result)?;
				}
				Ok(value)
			}
			Flow::Break(_) | Flow::Continue(_) => unreachable!(),
		}
	}

	/// A function of its own, so that its iterators leave the stack before the body runs.
	fn verify_arguments(&self) -> Result<(), i32> {
		for (argument, parameter) in self.locals.iter().zip(self.function.parameters()) {
			self.verify(
				argument.as_ref().expect("assigned argument"),
				&parameter.value_type,
			)?;
		}
		Ok(())
	}

	/// An integer goes where any integer type is expected, and a value of an optional where its
	/// inner type or `None` is: the checker proved that it fits, and the interpreter verifies it.
	fn verify(&self, value: &Datum, expected: &Type) -> Result<(), i32> {
		let fits = match (value, expected.present()) {
			(Datum::None, _) => expected.has_none(),
			(Datum::Record(record), Some(Type::Record(fields))) => {
				for (value, field) in record.value.iter().zip(fields) {
					self.verify(value, &field.value_type)?;
				}
				true
			}
			(Datum::Integer(number), Some(Type::Integer(range))) => range.contains(*number),
			(_, present) => present.is_some(),
		};
		if fits {
			Ok(())
		} else {
			Err(self.internal_error(format_args!("{value} is outside {expected}")))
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
			} => self.store(&Place::from(*local), value)?,
			Statement::Assign { place, value } => self.store(place, value)?,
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

	fn store(&mut self, place: &Place, value: &Value) -> Result<(), i32> {
		let target = place.value_type(self.function).expect("validated place");
		let value = self.evaluate(target, value)?;
		self.verify(&value, target)?;
		let local = place.local.index();
		if place.path.is_empty() {
			self.locals[local] = Some(value);
			return Ok(());
		}
		// The field already holds a value: reading it verifies the records of the path.
		self.value(place)?;
		let mut destination = self.locals[local].as_mut().expect("verified path");
		for &index in &place.path {
			let Datum::Record(record) = destination else {
				unreachable!("verified path")
			};
			destination = &mut self.run.make_mut(record)?[index];
		}
		*destination = value;
		Ok(())
	}

	/// The value of a place. A path crosses an optional record that the checker proved present,
	/// and the interpreter verifies it at each step.
	fn value(&self, place: &Place) -> Result<&Datum<'run>, i32> {
		let local = place.local.index();
		let mut value = self.locals[local].as_ref().expect("assigned before read");
		let mut value_type = &self.function.locals[local].value_type;
		for &index in &place.path {
			let present = value_type.present().expect("validated path");
			let (Datum::Record(record), Type::Record(fields)) = (value, present) else {
				return Err(self.internal_error(format_args!("{value} is outside {present}")));
			};
			value = &record.value[index];
			value_type = &fields[index].value_type;
		}
		Ok(value)
	}

	/// Reading a place shares its value; reading a string constant creates a string.
	fn read(&self, operand: &Operand) -> Result<Datum<'run>, i32> {
		Ok(match operand {
			Operand::Constant(Constant::Integer(number)) => Datum::Integer(*number),
			Operand::Constant(Constant::Float64(number)) => Datum::Float64(number.value()),
			Operand::Constant(Constant::Boolean(boolean)) => Datum::Boolean(*boolean),
			Operand::Constant(Constant::None) => Datum::None,
			Operand::Constant(Constant::String(string)) => {
				return self.text(string.len(), || string.clone());
			}
			Operand::Place(place) => self.value(place)?.clone(),
		})
	}

	/// Creates a string of `length` bytes.
	fn text(&self, length: usize, make: impl FnOnce() -> String) -> Result<Datum<'run>, i32> {
		Ok(Datum::Text(Rc::new(self.run.hold(length, make)?)))
	}

	fn shown(&self, value: &Datum, operand: &Operand) -> impl Display {
		let value_type = match operand {
			Operand::Place(place) => place.value_type(self.function),
			Operand::Constant(_) => None,
		};
		fmt::from_fn(move |output| value.show(output, value_type))
	}

	fn to_text(&self, value: &Datum, operand: &Operand) -> Result<Datum<'run>, i32> {
		use fmt::Write;
		let shown = self.shown(value, operand);
		let mut length = TextLength::default();
		write!(length, "{shown}").map_err(|_| self.run.stop("out of memory"))?;
		self.text(length.0, || {
			let mut text = String::with_capacity(length.0);
			write!(text, "{shown}").unwrap();
			text
		})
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
						let shown = self.shown(argument, &call.arguments[index]);
						write!(formatter, "{separator}{shown}")?;
					}
					Ok(())
				});
				self.run.write(destination, line)?;
				Ok(None)
			}
		}
	}

	fn evaluate(&mut self, target: &Type, value: &Value) -> Result<Datum<'run>, i32> {
		use BinaryOperator::*;
		use Datum::*;
		use UnaryOperator::*;

		Ok(match value {
			Value::Use(operand) => self.read(operand)?,
			Value::Record(operands) => {
				let bytes = operands.len() * size_of::<Datum>();
				let mut fields = self
					.run
					.hold(bytes, || Vec::with_capacity(operands.len()))?;
				for operand in operands {
					fields.value.push(self.read(operand)?);
				}
				Record(Rc::new(fields))
			}
			Value::Call(call) => self.call(call)?.expect("call returns a value"),
			Value::Unary {
				operator,
				operand,
				overflow,
			} => match (operator, self.read(operand)?) {
				(Negate, Integer(value)) => self.integer_result(target, -value, overflow)?,
				(Negate, Float64(value)) => Float64(-value),
				(Not, Boolean(value)) => Boolean(!value),
				(ToFloat, Integer(value)) => Float64(value as f64),
				(ToText, text @ Text(_)) => text,
				(ToText, value) => self.to_text(&value, operand)?,
				_ => unreachable!("validated unary operation"),
			},
			Value::Binary {
				operator,
				left,
				right,
				overflow,
			} => {
				let (left, right) = (self.read(left)?, self.read(right)?);
				match (operator, left, right) {
					(Equal, left, right) => Boolean(left == right),
					(NotEqual, left, right) => Boolean(left != right),
					(Less, left, right) => Boolean(left.compare(&right, Ordering::is_lt)),
					(LessOrEqual, left, right) => Boolean(left.compare(&right, Ordering::is_le)),
					(Greater, left, right) => Boolean(left.compare(&right, Ordering::is_gt)),
					(GreaterOrEqual, left, right) => Boolean(left.compare(&right, Ordering::is_ge)),
					(Concatenate, Text(left), Text(right)) => {
						let (left, right) = (left.value.as_str(), right.value.as_str());
						self.text(left.len() + right.len(), || [left, right].concat())?
					}
					(Add, Float64(left), Float64(right)) => Float64(left + right),
					(Subtract, Float64(left), Float64(right)) => Float64(left - right),
					(Multiply, Float64(left), Float64(right)) => Float64(left * right),
					(Divide, Float64(left), Float64(right)) => Float64(left / right),
					(_, Integer(left), Integer(right)) => {
						let result = self.integer_operation(*operator, left, right, overflow)?;
						self.integer_result(target, result, overflow)?
					}
					_ => unreachable!("validated binary operation"),
				}
			}
		})
	}

	fn integer_operation(
		&self,
		operator: BinaryOperator,
		left: i128,
		right: i128,
		overflow: &Overflow,
	) -> Result<i128, i32> {
		use BinaryOperator::*;
		if let Some(reason) = operator.invalid_right_operand(right) {
			return Err(self.internal_error(reason));
		}
		Ok(match operator {
			Add => left + right,
			Subtract => left - right,
			Multiply => left * right,
			FloorDivide => floor_divide(left, right),
			FloorRemainder => left - floor_divide(left, right) * right,
			Power => {
				// From 128 on only 0 and ±1 can fit, and only parity matters.
				let bounded = right.min(128 + right % 2) as u32;
				left.checked_pow(bounded)
					.ok_or_else(|| self.overflow(format_args!("{left} ** {right}"), overflow))?
			}
			_ => unreachable!("validated integer arithmetic"),
		})
	}

	/// Without `or stop`, the store verifies the result like any other value.
	fn integer_result(
		&self,
		target: &Type,
		result: i128,
		overflow: &Overflow,
	) -> Result<Datum<'run>, i32> {
		if matches!(overflow, Overflow::Stop { .. })
			&& let Type::Integer(range) = target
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

fn boolean(value: &Datum) -> bool {
	let Datum::Boolean(value) = value else {
		unreachable!()
	};
	*value
}
