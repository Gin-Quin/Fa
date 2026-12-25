//! The interpreter of Fa: it runs the intermediate representation, and every other engine
//! must behave like it. `design/intermediate-representation.md` gives the meaning of a program.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt::{self, Display, Write as _};
use std::io::{BufWriter, Write};
use std::ops::{Deref, DerefMut};
use std::panic::resume_unwind;
use std::rc::Rc;
use std::thread;

use fa_ir::{
	ArrayChange, BigInt, BinaryOperator, Block, Builtin, Call, Callee, Constant, FieldOrigin,
	Function, Integer, Kind, Label, LocalId, Location, Operand, Overflow, PathStep, Place, Program,
	Range, Statement, Type, UnaryOperator, Value,
};

use num_integer::Integer as _;
use num_traits::ToPrimitive;

mod evaluation;
mod strings;

pub use evaluation::{Evaluated, evaluate};

const OUTSIDE_PROOF: &str = "Integer outside the proven range";

const MAXIMUM_DEPTH: usize = 20_000;
// A level of depth costs at most 4,160 bytes of stack, a call with its body, as measured on x86-64
// debug frames with objdump; twice that leaves room for other platforms and builds.
const STACK_SIZE: usize = MAXIMUM_DEPTH * 4_160 * 2;
/// The bytes of live strings, records, big integers and locals a run may hold. With the stack above, the interpreter
/// stays under 512 MB of address space.
const MAXIMUM_MEMORY: usize = 128 << 20;
/// The bytes of a code unit of a string.
const UNIT: usize = size_of::<u16>();

/// Runs a program that passed `fa_ir::validate`, and gives its exit status. It never flushes the
/// writers: the caller gives writers that need no flush, or flushes them itself.
pub fn run(
	program: &Program,
	standard_output: &mut (dyn Write + Send),
	standard_error: &mut (dyn Write + Send),
) -> i32 {
	run_with_arguments(program, &[], standard_output, standard_error)
}

/// The caller supplies only the arguments following the program name.
pub fn run_with_arguments(
	program: &Program,
	arguments: &[String],
	standard_output: &mut (dyn Write + Send),
	standard_error: &mut (dyn Write + Send),
) -> i32 {
	execute(
		program,
		Entry::Program(arguments),
		standard_output,
		standard_error,
		|value| value.map_or(0, |status| i32::from(status.integer().as_u8())),
	)
	.unwrap_or_else(|status| status)
}

/// Run one of the checked test entries with its own stack, locals and memory meter.
pub fn run_test(
	program: &Program,
	index: usize,
	standard_output: &mut (dyn Write + Send),
	standard_error: &mut (dyn Write + Send),
) -> i32 {
	execute(
		program,
		Entry::Test(index),
		standard_output,
		standard_error,
		|_| 0,
	)
	.unwrap_or_else(|status| status)
}

enum Entry<'a> {
	Program(&'a [String]),
	Test(usize),
	Evaluation,
}

fn execute<T: Send>(
	program: &Program,
	entry: Entry,
	standard_output: &mut (dyn Write + Send),
	standard_error: &mut (dyn Write + Send),
	read: impl FnOnce(Option<&Datum>) -> T + Send,
) -> Result<T, i32> {
	let (function, arguments) = match entry {
		Entry::Program(arguments) => (program.entry, arguments),
		Entry::Test(index) => (program.tests[index].function, &[][..]),
		Entry::Evaluation => (program.entry, &[][..]),
	};
	let worker = thread::Builder::new().stack_size(STACK_SIZE);
	let result = thread::scope(|scope| {
		worker
			.spawn_scoped(scope, || {
				let run = Run {
					standard_output: RefCell::new(&mut *standard_output),
					standard_error: RefCell::new(&mut *standard_error),
					meter: Meter::default(),
					arguments,
					testing: matches!(entry, Entry::Test(_)),
					steps: matches!(entry, Entry::Evaluation).then(|| Cell::new(100_000_000)),
				};
				let mut entry = Frame {
					program,
					run: &run,
					function: program.function(function),
					depth: 0,
					children: Vec::new(),
					locals: vec![None; program.function(function).locals.len()],
					references: HashMap::new(),
					captures: RefCell::default(),
					lent: Vec::new(),
					scope: 0,
					exposed: Vec::new(),
					modules: HashMap::new(),
				};
				match entry.execute() {
					Ok(Flow::Throw(error)) => {
						let _ = run.write(Builtin::ConsoleError, format_args!("error: {error}"));
						Err(1)
					}
					Ok(Flow::Return(value)) => Ok(read(value.as_ref())),
					Ok(_) => Ok(read(None)),
					Err(status) => Err(status),
				}
			})
			.map(thread::ScopedJoinHandle::join)
	});
	match result {
		Ok(Ok(status)) => status,
		Ok(Err(payload)) => resume_unwind(payload),
		Err(_) => {
			let _ = writeln!(standard_error, "error: cannot start the interpreter thread");
			Err(1)
		}
	}
}

/// What the frames of a run share: the writers and the memory meter.
struct Run<'writer> {
	arguments: &'writer [String],
	standard_output: RefCell<&'writer mut (dyn Write + Send)>,
	standard_error: RefCell<&'writer mut (dyn Write + Send)>,
	meter: Meter,
	testing: bool,
	steps: Option<Cell<usize>>,
}

impl Run<'_> {
	/// Writes one line without building it, so that a long string is never copied.
	fn write(&self, destination: Builtin, line: impl Display) -> Result<(), i32> {
		let mut writer = match destination {
			Builtin::ConsoleLog => self.standard_output.borrow_mut(),
			Builtin::ConsoleError => self.standard_error.borrow_mut(),
			_ => unreachable!("console destination"),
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
	) -> Result<&'a mut Metered<'run, T>, i32> {
		if Rc::strong_count(shared) > 1 && !shared.meter.can_hold(shared.bytes) {
			return Err(self.stop("out of memory"));
		}
		Ok(Rc::make_mut(shared))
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

	fn resize(&self, before: usize, after: usize) -> bool {
		if !self.can_hold(after.saturating_sub(before)) {
			return false;
		}
		self.used.set(self.used.get() - before + after);
		true
	}

	/// Counts the bytes of a value, then lets `make` allocate it; gives nothing when the count
	/// would go above the limit.
	fn hold<T>(&self, bytes: usize, make: impl FnOnce() -> T) -> Option<Metered<'_, T>> {
		self.resize(0, bytes).then(|| Metered {
			value: make(),
			bytes,
			meter: self,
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
		self.meter.resize(self.bytes, 0);
	}
}

/// A configuration record may carry a mark for each setting filled in by
/// the checker. The marks share the record's lifetime and copy on write.
#[derive(Clone)]
struct Slots<'run> {
	values: Vec<Datum<'run>>,
	defaults: Option<Box<[bool]>>,
}

/// A list can be much deeper than the host stack. Drain the children of
/// a uniquely held node before releasing it. Shared nodes remain untouched
/// until their last holder goes away.
impl Drop for Slots<'_> {
	fn drop(&mut self) {
		let mut pending = std::mem::take(&mut self.values);
		while let Some(mut item) = pending.pop() {
			if let Datum::Record(_, fields) | Datum::Closure(_, fields) = &mut item
				&& let Some(node) = Rc::get_mut(fields)
			{
				pending.append(&mut node.value.values);
			}
		}
	}
}

impl Slots<'_> {
	fn is_default(&self, index: usize) -> bool {
		self.defaults
			.as_ref()
			.is_some_and(|defaults| defaults[index])
	}
}

impl<'run> Deref for Slots<'run> {
	type Target = Vec<Datum<'run>>;
	fn deref(&self) -> &Self::Target {
		&self.values
	}
}

impl DerefMut for Slots<'_> {
	fn deref_mut(&mut self) -> &mut Self::Target {
		&mut self.values
	}
}

/// The last place a binary64 value entered determines its printed form.
#[derive(Clone, Copy)]
enum FloatFormat {
	Double,
	Single,
	Percentage,
}

/// A value while the program runs. A string is shared by its holders, never copied.
#[derive(Clone)]
enum Datum<'run> {
	Selection(Option<Rc<[PathStep]>>),
	/// A borrowed closure environment never exposes a loan as Fa data.
	Live(Rc<Loan<'run>>),
	Forward(usize, Rc<Datum<'run>>),
	/// The last typed store selects the numeric kind or the enumeration.
	Integer(Integer, Option<&'run Type>),
	Flags(u128, &'run [String]),
	Big(Rc<Metered<'run, BigInt>>),
	/// An unchecked JavaScript Integer outside the exactly representable interval.
	Rounded(f64),
	Float(f64, FloatFormat),
	Boolean(bool),
	/// The UTF-16 code units of a string, which may hold a lone surrogate.
	Text(Rc<Metered<'run, Vec<u16>>>),
	Record(&'run Type, Rc<Metered<'run, Slots<'run>>>),
	Closure(fa_ir::FunctionId, Rc<Metered<'run, Slots<'run>>>),
	None,
}

impl PartialEq for Datum<'_> {
	fn eq(&self, other: &Self) -> bool {
		self.equal(other, false)
	}
}

impl Datum<'_> {
	fn pair(&self) -> (&Self, &Self) {
		let Self::Record(_, fields) = self else {
			unreachable!("validated map entry")
		};
		(&fields.value[0], &fields.value[1])
	}

	fn key(&self, shape: &Type) -> &Self {
		if matches!(shape, Type::Map(_)) {
			self.pair().0
		} else {
			self
		}
	}

	fn key_index(&self, shape: &Type, entries: &[Self]) -> Option<usize> {
		entries
			.iter()
			.position(|entry| self.equal(entry.key(shape), true))
	}

	/// Set items and map keys compare by SameValueZero at every depth.
	/// A map value inherits the mode of the enclosing comparison.
	fn equal(&self, other: &Self, key: bool) -> bool {
		let mut pending = Vec::new();
		let mut pair = (self, other);
		loop {
			if !pair.0.equal_node(pair.1, key, &mut pending) {
				return false;
			}
			let Some(next) = pending.pop() else {
				return true;
			};
			pair = next;
		}
	}

	fn equal_node<'a>(
		&'a self,
		other: &'a Self,
		key: bool,
		pending: &mut Vec<(&'a Self, &'a Self)>,
	) -> bool {
		match (self, other) {
			(
				Self::Integer(_, Some(Type::Enumeration(_))),
				Self::Integer(_, Some(Type::Integer(_))),
			)
			| (
				Self::Integer(_, Some(Type::Integer(_))),
				Self::Integer(_, Some(Type::Enumeration(_))),
			) => false,
			(Self::Integer(left, _), Self::Integer(right, _)) => left == right,
			(Self::Flags(left, a), Self::Flags(right, b)) => a == b && left == right,
			(Self::Big(left), Self::Big(right)) => left.value == right.value,
			(Self::Rounded(left), Self::Rounded(right)) => left == right,
			(Self::Rounded(number), Self::Integer(exact, _))
			| (Self::Integer(exact, _), Self::Rounded(number)) => rounded_integer(*number) == *exact,
			(Self::Float(left, _), Self::Float(right, _)) => {
				left == right || key && left.is_nan() && right.is_nan()
			}
			(Self::Boolean(left), Self::Boolean(right)) => left == right,
			(Self::Text(left), Self::Text(right)) => left.value == right.value,
			(Self::None, Self::None) => true,
			(Self::Record(left, first), Self::Record(right, second))
				if self.kind() == other.kind() =>
			{
				if matches!(left, Type::Array(_) | Type::Bytes) {
					if first.value.len() != second.value.len() {
						return false;
					}
					pending.extend(first.value.iter().zip(second.value.iter()).rev());
					return true;
				}
				if left.key().is_some() {
					return first.value.len() == second.value.len()
						&& first.value.iter().all(|entry| {
							entry.key(left).key_index(right, &second.value).is_some_and(
								|position| {
									if matches!(left, Type::Map(_)) {
										pending.push((
											entry.pair().1,
											second.value[position].pair().1,
										));
									}
									true
								},
							)
						});
				}
				let (left, right, first, second) = if left.accepts_for_equality(right) {
					(left, right, first, second)
				} else {
					(right, left, second, first)
				};
				let fields = left.fields().unwrap();
				let given = right.fields().unwrap();
				for (index, field) in fields.iter().enumerate().rev() {
					if !field.is_private() {
						let position = field.position_in(given, index).expect("validated field");
						pending.push((&first.value[index], &second.value[position]));
					}
				}
				true
			}
			_ => false,
		}
	}
}

/// The console and the messages write UTF-8, so a lone surrogate prints as U+FFFD.
impl Display for Datum<'_> {
	fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
		self.print(formatter)
	}
}

/// Where a value prints: a new string keeps every code unit, a writer of UTF-8 replaces each lone
/// surrogate with U+FFFD.
trait Printer: fmt::Write {
	fn write_units(&mut self, units: &[u16]) -> fmt::Result;
}

impl Printer for fmt::Formatter<'_> {
	fn write_units(&mut self, units: &[u16]) -> fmt::Result {
		char::decode_utf16(units.iter().copied()).try_for_each(|character| {
			self.write_char(character.unwrap_or(char::REPLACEMENT_CHARACTER))
		})
	}
}

/// The code units of a string that `to_text` makes.
struct Units(Vec<u16>);

impl fmt::Write for Units {
	fn write_str(&mut self, text: &str) -> fmt::Result {
		self.0.extend(text.encode_utf16());
		Ok(())
	}
}

impl Printer for Units {
	fn write_units(&mut self, units: &[u16]) -> fmt::Result {
		self.0.extend_from_slice(units);
		Ok(())
	}
}

/// An empty search matches every boundary, including the end.
/// Sliding by a single code unit also finds overlapping matches.
fn text_position(text: &[u16], search: &[u16], last: bool) -> Option<usize> {
	if search.is_empty() {
		return Some(if last { text.len() } else { 0 });
	}
	let mut windows = text.windows(search.len());
	if last {
		windows.rposition(|units| units == search)
	} else {
		windows.position(|units| units == search)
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

/// The first of the roundings of a `Float32` to 1, 2, … 9 significant digits that reads back as
/// the same `Float32`, printed as that `Float64` prints: the helper `$float32Text` of JavaScript.
fn float32_text(value: f64) -> String {
	let mut digits = 1;
	while digits < 9 && to_precision(value, digits) as f32 as f64 != value {
		digits += 1;
	}
	float_text(to_precision(value, digits))
}

/// `Number(value.toPrecision(digits))` of JavaScript: the value rounded to `digits` significant
/// digits, ties away from zero. `{:.112e}` writes every digit of a binary32 value. A binary64
/// value has at most as many significant decimal digits as (2^53 - 1) * 5^1074.
fn to_precision(value: f64, digits: usize) -> f64 {
	if !value.is_finite() || value == 0.0 {
		return value;
	}
	let places = if value as f32 as f64 == value {
		112
	} else {
		767
	};
	let exact = format!("{:.places$e}", value.abs());
	let (mantissa, exponent) = exact.split_once('e').expect("an exponent");
	let mantissa = mantissa.replace('.', "");
	let kept: u64 = mantissa[..digits].parse().expect("digits");
	let rounded = kept + u64::from(mantissa.as_bytes()[digits] >= b'5');
	let exponent: i32 = exponent.parse().expect("an exponent");
	let decimal = format!("{rounded}e{}", exponent + 1 - digits as i32);
	decimal.parse::<f64>().expect("a decimal").copysign(value)
}

/// Count the code units of a printed form before allocating. A record can repeat a shared string
/// many times, so its text can exceed the memory limit even when the record fits.
#[derive(Default)]
struct TextLength(usize);

impl fmt::Write for TextLength {
	fn write_str(&mut self, text: &str) -> fmt::Result {
		self.count(text.encode_utf16().count())
	}
}

impl Printer for TextLength {
	fn write_units(&mut self, units: &[u16]) -> fmt::Result {
		self.count(units.len())
	}
}

impl TextLength {
	fn count(&mut self, units: usize) -> fmt::Result {
		self.0 += units;
		if self.0 > MAXIMUM_MEMORY / UNIT {
			return Err(fmt::Error);
		}
		Ok(())
	}
}

fn selected_flags(bits: u128, paths: &[String]) -> impl Iterator<Item = &str> {
	paths
		.iter()
		.enumerate()
		.filter_map(move |(bit, path)| (bits & (1 << bit) != 0).then_some(path.as_str()))
}

/// Consecutive paths share their open groups. Close the ones that ended
/// before this path and write only the names that changed.
fn print_flags(bits: u128, paths: &[String], output: &mut dyn Printer) -> fmt::Result {
	if bits == 0 {
		return output.write_str("{}");
	}
	output.write_str("{ ")?;
	let mut previous = "";
	for path in selected_flags(bits, paths) {
		let common = previous
			.split('.')
			.zip(path.split('.'))
			.take_while(|(a, b)| a == b)
			.count();
		if !previous.is_empty() {
			for _ in previous.matches('.').skip(common) {
				output.write_str(" }")?;
			}
			output.write_str(", ")?;
		}
		let mut parts = path.split('.');
		let leaf = parts.next_back().expect("a flag name");
		for group in parts.skip(common) {
			write!(output, "{group} {{ ")?;
		}
		output.write_str(leaf)?;
		previous = path;
	}
	for _ in previous.split('.') {
		output.write_str(" }")?;
	}
	Ok(())
}

impl Datum<'_> {
	fn number(&self) -> f64 {
		match self {
			Self::Integer(number, _) => number.as_f64(),
			Self::Rounded(number) | Self::Float(number, _) => *number,
			_ => unreachable!("validated number"),
		}
	}

	fn integer(&self) -> Integer {
		match self {
			Self::Integer(number, _) => *number,
			Self::Rounded(number) => rounded_integer(*number),
			_ => unreachable!("validated integer"),
		}
	}

	fn kind(&self) -> Kind<'_> {
		match self {
			Self::Integer(_, Some(ty)) => ty.kind().expect("integer storage"),
			Self::Integer(n, None) if !Range::INT53.contains(*n) => Kind::Wide,
			Self::Flags(_, paths) if paths.len() > 32 => Kind::Wide,
			Self::Big(_) => Kind::Wide,
			Self::Integer(..) | Self::Flags(..) | Self::Rounded(_) | Self::Float(..) => {
				Kind::Number
			}
			Self::Boolean(_) => Kind::Boolean,
			Self::Text(_) => Kind::String,
			Self::Record(shape, _) => shape.kind().expect("record kind"),
			Self::Forward(..) | Self::Closure(..) => Kind::Function,
			Self::Live(_) => unreachable!("captured slot before parameter binding"),
			Self::Selection(_) => Kind::Selection,
			Self::None => Kind::None,
		}
	}

	/// A transparent tag keeps the enclosing context, including quotes for
	/// strings inside a record.
	fn displayed(&self) -> &Self {
		let mut value = self;
		while let Self::Record(Type::Tagged(member), record) = value
			&& member.is_transparent()
		{
			value = &record.value[0];
		}
		value
	}

	fn print(&self, output: &mut dyn Printer) -> fmt::Result {
		let value = self.displayed();
		match value {
			Self::Flags(bits, paths) => print_flags(*bits, paths, output),
			Self::Integer(number, Some(ty)) if let Some(member) = ty.member(*number) => {
				output.write_str(&member.name)
			}
			Self::Integer(number, _) => write!(output, "{number}"),
			Self::Big(number) => write!(output, "{}", number.value),
			Self::Float(number, FloatFormat::Double) | Self::Rounded(number) => {
				output.write_str(&float_text(*number))
			}
			Self::Float(number, FloatFormat::Percentage) => {
				write!(output, "{}%", float_text(to_precision(*number * 100.0, 15)))
			}
			Self::Float(number, FloatFormat::Single) => output.write_str(&float32_text(*number)),
			Self::Boolean(boolean) => write!(output, "{boolean}"),
			Self::Text(text) => output.write_units(&text.value),
			Self::Record(..) => value.show(output),
			Self::Forward(..) | Self::Closure(..) => output.write_str("<function>"),
			Self::Live(_) => unreachable!("captured slot before parameter binding"),
			Self::Selection(_) => output.write_str("<selection>"),
			Self::None => output.write_str("none"),
		}
	}

	/// Strings take quotes in records and diagnostics.
	fn quoted(&self) -> impl Display {
		fmt::from_fn(move |output| self.print_quoted(output))
	}

	/// The escaped characters are ASCII, so the units between them keep every surrogate pair.
	fn print_quoted(&self, output: &mut dyn Printer) -> fmt::Result {
		let Self::Text(text) = self.displayed() else {
			return self.print(output);
		};
		output.write_char('"')?;
		let mut start = 0;
		for (index, unit) in text.value.iter().enumerate() {
			if let Some(escaped) = char::from_u32(u32::from(*unit)).and_then(fa_operations::escape)
			{
				output.write_units(&text.value[start..index])?;
				output.write_str(escaped)?;
				start = index + 1;
			}
		}
		output.write_units(&text.value[start..])?;
		output.write_char('"')
	}

	fn show(&self, output: &mut dyn Printer) -> fmt::Result {
		enum Part<'a, 'run> {
			Text(&'a str),
			Value(&'a Datum<'run>),
		}
		let mut pending = vec![Part::Value(self)];
		while let Some(part) = pending.pop() {
			let value = match part {
				Part::Text(text) => {
					output.write_str(text)?;
					continue;
				}
				Part::Value(value) => value.displayed(),
			};
			let Self::Record(shape, record) = value else {
				value.print_quoted(output)?;
				continue;
			};
			if let Type::Tagged(member) = shape {
				output.write_str(fa_ir::tag_label(&member.tag))?;
				if let Some(data) = record.value.first() {
					if data.kind() == Kind::Object {
						output.write_char(' ')?;
					} else {
						output.write_char('(')?;
						pending.push(Part::Text(")"));
					}
					pending.push(Part::Value(data));
				}
				continue;
			}
			if shape.record().is_some_and(fa_ir::Record::is_range)
				&& let [start, end, Self::Boolean(inclusive)] = record.value.as_slice()
			{
				if !matches!(start, Self::None) {
					start.print(output)?;
				}
				output.write_str("..")?;
				if !matches!(end, Self::None) {
					if *inclusive {
						output.write_str("=")?;
					}
					end.print(output)?;
				}
				continue;
			}
			let (open, close, names) = match shape {
				Type::Array(_) | Type::Set(_) | Type::Map(_) | Type::Bytes => ("[", "]", None),
				Type::Record(fields) if fields.iter().all(fa_ir::Field::is_private) => {
					output.write_str("{}")?;
					continue;
				}
				Type::Record(fields) if fa_ir::is_tuple(fa_ir::field_names(fields)) => {
					("(", ")", None)
				}
				_ => ("{ ", " }", shape.fields()),
			};
			output.write_str(open)?;
			pending.push(Part::Text(close));
			let mut last = true;
			for (index, value) in record.value.iter().enumerate().rev() {
				if names.is_some_and(|fields| fields[index].is_private()) {
					continue;
				}
				if !last {
					pending.push(Part::Text(", "));
				}
				last = false;
				pending.push(Part::Value(value));
				if let Some(fields) = names {
					pending.push(Part::Text(" = "));
					pending.push(Part::Text(&fields[index].name));
				}
			}
		}
		Ok(())
	}

	fn compare(&self, other: &Self, test: fn(Ordering) -> bool) -> bool {
		self.order(other).is_some_and(test)
	}

	fn order(&self, other: &Self) -> Option<Ordering> {
		match (self, other) {
			(Self::Integer(left, _), Self::Integer(right, _)) => left.partial_cmp(right),
			(Self::Big(left), Self::Big(right)) => left.value.partial_cmp(&right.value),
			(Self::Rounded(left), Self::Rounded(right)) => left.partial_cmp(right),
			(Self::Rounded(left), Self::Integer(right, _)) => {
				rounded_integer(*left).partial_cmp(right)
			}
			(Self::Integer(left, _), Self::Rounded(right)) => {
				left.partial_cmp(&rounded_integer(*right))
			}
			(Self::Float(left, _), Self::Float(right, _)) => left.partial_cmp(right),
			(Self::Text(left), Self::Text(right)) => Some(left.value.cmp(&right.value)),
			_ => unreachable!("validated ordering comparison"),
		}
	}

	/// Stable ordering keeps signed zeros equivalent and groups NaNs last.
	fn natural_order(&self, other: &Self) -> Ordering {
		self.order(other).unwrap_or_else(|| {
			let nan =
				|value: &Self| matches!(value, Self::Float(n, _) | Self::Rounded(n) if n.is_nan());
			nan(self).cmp(&nan(other))
		})
	}
}

struct Captured<'run> {
	value: Datum<'run>,
	changed: bool,
}

/// The defining activation owns the slot. Only nonescaping callbacks
/// may refer to it. Removing the activation removes its slots too.
type SlotId = (usize, LocalId);

/// The storage that a capture reads and writes through.
#[derive(Clone, Copy, PartialEq)]
enum Lender {
	Slot(SlotId),
	/// The functions that name a module value share it with the closures.
	Module(fa_ir::ModuleId),
}

/// The slot that an activation keeps for a lender.
struct Lent<'run> {
	lender: Lender,
	value_type: &'run Type,
	/// Whether one of the captures below it can write.
	writes: bool,
}

/// A borrowed capture designates a place of its lender. An activation keeps one
/// slot for each lender, where all the captures below it meet.
struct Loan<'run> {
	lender: Lender,
	value_type: &'run Type,
	reference: Reference<'run>,
}

#[derive(Clone)]
struct Reference<'run> {
	place: Place,
	/// Dense table positions can shift when a different key is removed.
	/// Array indices, by contrast, stay fixed for the life of a borrow.
	keys: Vec<(usize, Datum<'run>)>,
}

/// A single module environment follows execution down the call stack.
/// Before a call the frame publishes its slots. Afterwards it refreshes
/// them, including when a handler will see the callee's failure.
struct Frame<'run, 'writer> {
	children: Vec<Metered<'run, (fa_ir::FunctionId, Datum<'run>)>>,
	captures: RefCell<HashMap<SlotId, Captured<'run>>>,
	/// The slots of the captures follow the locals of the function.
	lent: Vec<Lent<'run>>,
	scope: usize,
	exposed: Vec<(fa_ir::ModuleId, fa_ir::LocalId)>,
	modules: HashMap<fa_ir::ModuleId, Datum<'run>>,
	program: &'run Program,
	run: &'run Run<'writer>,
	function: &'run Function,
	depth: usize,
	locals: Vec<Option<Datum<'run>>>,
	/// A borrowed place keeps its root slot and its already evaluated indices.
	references: HashMap<LocalId, Reference<'run>>,
}

/// How a block ends. A call ends as its body does: it completes, returns or fails.
enum Flow<'run> {
	Completed,
	Break(Label),
	Continue(Label),
	Return(Option<Datum<'run>>),
	/// A failure, with its error: it ends each block up to the innermost handler.
	Throw(Datum<'run>),
	Forward(usize, Datum<'run>),
}

impl<'run, 'writer> Frame<'run, 'writer> {
	fn publish(&mut self) {
		// An earlier argument can create a closure before a later one
		// replaces a captured slot or moves one of its fields.
		for (&(scope, id), slot) in self.captures.get_mut().iter_mut() {
			if scope == self.scope
				&& let Some(value) = &self.locals[id.index()]
			{
				slot.value = value.clone();
			}
		}
		let values = self.locals.iter().skip(self.function.locals.len());
		for (lent, value) in self.lent.iter().zip(values) {
			if let Lender::Slot(id) = &lent.lender
				&& lent.writes
			{
				let slot = self.captures.get_mut().get_mut(id).expect("live capture");
				slot.value = value.clone().expect("borrowed capture");
				slot.changed = true;
			}
		}
		for &(id, slot) in &self.exposed {
			if let Some(value) = &self.locals[slot.index()] {
				self.modules.insert(id, value.clone());
			}
		}
	}

	fn refresh(&mut self) {
		for (&(scope, local), slot) in self.captures.get_mut().iter_mut() {
			if scope == self.scope && slot.changed {
				self.locals[local.index()] = Some(slot.value.clone());
				slot.changed = false;
			}
		}
		let locals = self.locals.iter_mut().skip(self.function.locals.len());
		for (lent, local) in self.lent.iter().zip(locals) {
			if let Lender::Slot(id) = &lent.lender {
				*local = Some(self.captures.get_mut()[id].value.clone());
			}
		}
		for &(id, slot) in &self.exposed {
			if let Some(value) = self.modules.get(&id) {
				self.locals[slot.index()] = Some(value.clone());
			}
		}
	}

	fn slot_type(&self, slot: LocalId) -> &'run Type {
		let locals = &self.function.locals;
		locals.get(slot.index()).map_or_else(
			|| self.lent[slot.index() - locals.len()].value_type,
			|local| &local.value_type,
		)
	}

	/// Lend the storage behind a place, or its value when it designates nothing.
	fn lend(&self, place: &Place) -> Result<Datum<'run>, i32> {
		if self.absent(place.local) {
			return Ok(Datum::None);
		}
		let reference = self.designate(self.frozen(place)?)?;
		let slot = reference.place.local;
		let lender = if let Some((id, _)) = self.exposed.iter().find(|(_, local)| *local == slot) {
			Lender::Module(*id)
		} else if let Some(index) = slot.index().checked_sub(self.function.locals.len()) {
			self.lent[index].lender
		} else {
			let id = (self.scope, slot);
			let captured = Captured {
				value: self.locals[slot.index()].clone().expect("captured value"),
				changed: false,
			};
			self.captures.borrow_mut().insert(id, captured);
			Lender::Slot(id)
		};
		Ok(Datum::Live(Rc::new(Loan {
			lender,
			value_type: self.slot_type(slot),
			reference,
		})))
	}

	fn accept(&mut self, parameter: LocalId, loan: &Loan<'run>, writes: bool) {
		let known = self.lent.iter().position(|lent| lent.lender == loan.lender);
		let index = known.unwrap_or(self.lent.len());
		let slot = LocalId((self.function.locals.len() + index) as u32);
		if known.is_none() {
			let value = match loan.lender {
				Lender::Slot(id) => self.captures.get_mut()[&id].value.clone(),
				Lender::Module(id) => {
					self.exposed.push((id, slot));
					self.modules[&id].clone()
				}
			};
			self.lent.push(Lent {
				lender: loan.lender,
				value_type: loan.value_type,
				writes: false,
			});
			self.locals.push(Some(value));
		}
		self.lent[index].writes |= writes;
		let mut reference = loan.reference.clone();
		reference.place.local = slot;
		self.references.insert(parameter, reference);
	}

	/// The flow that ends the body: it completes, returns or fails, never breaks.
	fn execute(&mut self) -> Result<Flow<'run>, i32> {
		// The locals are counted as long as the frame lives: deep calls of a function with many
		// locals run out of memory, never out of the memory of the machine.
		let bytes = self.function.locals.len() * size_of::<Option<Datum>>();
		let _locals = self.run.hold(bytes, || ())?;
		match self.block(&self.function.body)? {
			Flow::Throw(error) => {
				let errors = self.function.errors.as_ref().expect("validated failure");
				Ok(Flow::Throw(self.project(error, errors)?))
			}
			flow => Ok(flow),
		}
	}

	fn verify_arguments(&mut self) -> Result<(), i32> {
		self.locals.resize(self.function.locals.len(), None);
		for (index, parameter) in self.function.parameters().iter().enumerate() {
			let value = self.locals[index].take().expect("assigned argument");
			if let Datum::Live(loan) = value {
				let writes = parameter.ownership == fa_ir::Ownership::Mutable;
				self.accept(LocalId(index as u32), &loan, writes);
			} else {
				self.locals[index] = Some(self.project(value, &parameter.value_type)?);
			}
		}
		Ok(())
	}

	/// Project by name and verify the retained fields. An unchanged record
	/// already satisfies its type, since its fields were checked on entry.
	fn project(&self, value: Datum<'run>, expected: &'run Type) -> Result<Datum<'run>, i32> {
		let mut member = expected.alternative(value.kind());
		if let Datum::Integer(n, _) = &value {
			if member.is_none() {
				member = expected.numeric();
			} else if expected.both_integer_kinds()
				&& matches!(member, Some(Type::Integer(range)) if !range.contains(*n))
			{
				member = expected
					.alternatives()
					.iter()
					.find(|ty| matches!(ty, Type::Integer(range) if range.contains(*n)));
			}
		}
		match (&value, member) {
			(Datum::Record(source, record), Some(shape)) => {
				if shape == *source {
					return Ok(value);
				}
				if !shape.accepts(source) {
					return Err(self.outside(&value, expected));
				}
				if let Type::Array(item) = shape {
					return self.record(
						shape,
						record
							.value
							.iter()
							.map(|value| self.project(value.clone(), item)),
					);
				}
				let fields = shape.fields().unwrap();
				let given = source.fields().unwrap();
				return self.record_fields(
					shape,
					fields.iter().enumerate().map(|(index, field)| {
						let position = field.position_in(given, index).expect("accepted field");
						let field =
							self.project(record.value[position].clone(), &field.value_type)?;
						Ok((field, record.value.is_default(position)))
					}),
				);
			}
			(Datum::Integer(number, _), Some(Type::Fields(paths)))
				if *number >= 0 && *number < (Integer::ONE << paths.len()) =>
			{
				return Ok(Datum::Flags(number.as_u128(), paths));
			}
			(Datum::Flags(_, paths), Some(Type::Fields(expected))) if *paths == expected => (),
			(Datum::Rounded(_), Some(Type::Integer(Range::INT53))) => return Ok(value),
			(Datum::Rounded(_), _) => return Err(self.run.stop(OUTSIDE_PROOF)),
			(Datum::Integer(number, _), Some(Type::Integer(range))) if range.contains(*number) => {
				return Ok(Datum::Integer(*number, member));
			}
			(Datum::Integer(number, _), Some(target)) if target.member(*number).is_some() => {
				return Ok(Datum::Integer(*number, Some(target)));
			}
			(Datum::Float(number, _), Some(Type::Float32))
				if fa_ir::Float64::new(*number).is_binary32() =>
			{
				return Ok(Datum::Float(*number, FloatFormat::Single));
			}
			(Datum::Float(number, _), Some(Type::Percentage)) => {
				return Ok(Datum::Float(*number, FloatFormat::Percentage));
			}
			(Datum::Float(number, _), Some(Type::Float64)) => {
				return Ok(Datum::Float(*number, FloatFormat::Double));
			}
			(Datum::Selection(_), Some(Type::Selection(_)))
			| (Datum::Forward(..) | Datum::Closure(..), Some(Type::Function(_)))
			| (Datum::Big(_), Some(Type::BigInt))
			| (Datum::Boolean(_), Some(Type::Boolean))
			| (Datum::Text(_), Some(Type::String))
			| (Datum::None, Some(Type::None)) => (),
			_ => return Err(self.outside(&value, expected)),
		}
		Ok(value)
	}

	fn outside(&self, value: &Datum, expected: &Type) -> i32 {
		self.internal_error(format_args!("{} is outside {expected}", value.quoted()))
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
		// An empty loop still takes one step per iteration.
		if let Some(steps) = &self.run.steps {
			let next = steps
				.get()
				.checked_sub(block.statements.len().max(1))
				.ok_or_else(|| self.run.stop("compile-time evaluation step limit exceeded"))?;
			steps.set(next);
		}
		self.depth += 1;
		let mut flow = Flow::Completed;
		let mut deferred = 0;
		for (index, statement) in block.statements.iter().enumerate() {
			if matches!(statement, Statement::Defer { .. }) {
				deferred = index + 1;
				continue;
			}
			flow = self.statement(statement)?;
			if !matches!(flow, Flow::Completed) {
				break;
			}
		}
		if deferred != 0 {
			self.cleanup(&block.statements[..deferred])?;
		}
		self.depth -= 1;
		Ok(flow)
	}

	fn cleanup(&mut self, statements: &[Statement]) -> Result<(), i32> {
		for statement in statements.iter().rev() {
			if let Statement::Defer { local, destructor } = statement {
				self.drop_local(*local, Some(*destructor), true)?;
			}
		}
		Ok(())
	}

	fn statement(&mut self, statement: &Statement) -> Result<Flow<'run>, i32> {
		match statement {
			Statement::Declare { local, value: None } => self.locals[local.index()] = None,
			Statement::Declare {
				local,
				value: Some(value),
			} => {
				if let Value::Module(id) = value
					&& self.function.local(*local).ownership == fa_ir::Ownership::Mutable
				{
					// A capture can already have given its slot to this module value.
					if let Some(&(_, slot)) = self.exposed.iter().find(|(known, _)| known == id) {
						let (place, keys) = (slot.into(), Vec::new());
						self.references.insert(*local, Reference { place, keys });
						return Ok(Flow::Completed);
					}
					self.exposed.push((*id, *local));
				}
				return self.store(&Place::from(*local), value);
			}
			Statement::Assign { place, value } => return self.store(place, value),
			Statement::Call(call) => {
				if let failure @ (Flow::Throw(_) | Flow::Forward(..)) = self.call(call)? {
					return Ok(failure);
				}
			}
			_ => return self.control(statement),
		}
		Ok(Flow::Completed)
	}

	/// Keep the large branch and handler temporaries off the recursive
	/// call path. The nesting limit counts blocks, including function bodies.
	fn control(&mut self, statement: &Statement) -> Result<Flow<'run>, i32> {
		match statement {
			Statement::Expose { local, module } => self.exposed.push((*module, *local)),
			Statement::Borrow {
				local,
				place,
				guard,
			}
			| Statement::Reborrow {
				local,
				place,
				guard,
			} => {
				let present = match guard {
					Some(guard) => boolean(&self.read(guard)?),
					None => true,
				};
				if !present || (place.path.is_empty() && self.absent(place.local)) {
					self.clear_reference(*local)?;
				} else {
					self.borrow(*local, place)?;
				}
			}
			Statement::ClearReference(local) => self.clear_reference(*local)?,
			Statement::Resolve {
				local,
				owner,
				selection,
				..
			} => self.resolve_selection(*local, owner, selection)?,
			Statement::Defer { .. } => unreachable!("registered by the enclosing block"),
			Statement::DeferChild { place, destructor } => {
				let child = self.value(place, |_, _| {})?;
				if !matches!(child, Datum::None) {
					let task = self.run.hold(size_of::<(fa_ir::FunctionId, Datum)>(), || {
						(*destructor, child.clone())
					})?;
					self.children.push(task);
				}
			}
			Statement::Finalize { place, destructor } => {
				if place.path.is_empty()
					&& self.function.local(place.local).ownership == fa_ir::Ownership::Owned
				{
					self.drop_local(place.local, Some(*destructor), true)?;
				} else if !matches!(self.value(place, |_, _| {})?, Datum::None) {
					self.call(&Call {
						callee: Callee::Function(*destructor),
						arguments: vec![Operand::Borrow(place.clone())],
					})?;
				}
			}
			Statement::Drop {
				local,
				destructor,
				conditional,
			} => self.drop_local(*local, *destructor, *conditional)?,
			Statement::Declare { .. } | Statement::Assign { .. } | Statement::Call(_) => {
				unreachable!("handled before control flow")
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
				let value = value
					.as_ref()
					.map(|operand| self.read_as(operand, &self.function.result));
				let value = value.transpose()?;
				self.release_moves(statement.inputs())?;
				return Ok(Flow::Return(value));
			}
			Statement::Stop { reason, location } => return Err(self.stop(reason, location)),
			Statement::AssertionFailed(assertion) => return self.assertion_failed(assertion),
			Statement::Throw(operand) => {
				let error = self.read(operand)?;
				self.release_moves(statement.inputs())?;
				return Ok(Flow::Throw(error));
			}
			Statement::Catch {
				body,
				error,
				handler,
			} => {
				let flow = self.block(body)?;
				let Flow::Throw(value) = flow else {
					return Ok(flow);
				};
				let error_type = &self.function.local(*error).value_type;
				self.locals[error.index()] = Some(self.project(value, error_type)?);
				return self.block(handler);
			}
		}
		Ok(Flow::Completed)
	}

	fn drop_local(
		&mut self,
		local: LocalId,
		destructor: Option<fa_ir::FunctionId>,
		conditional: bool,
	) -> Result<(), i32> {
		if conditional && self.locals[local.index()].is_none() {
			return Ok(());
		}
		if let Some(id) = destructor {
			self.call(&Call {
				callee: Callee::Function(id),
				arguments: vec![Operand::Borrow(local.into())],
			})?;
		}
		self.locals[local.index()] = None;
		Ok(())
	}

	/// An absent designation has no storage. A place containing `none`
	/// still has a path and can be assigned a value.
	fn absent(&self, local: LocalId) -> bool {
		self.function.is_reference(local) && !self.references.contains_key(&local)
	}

	fn clear_reference(&mut self, local: LocalId) -> Result<(), i32> {
		let declared = &self.function.local(local).value_type;
		if !declared.has_none() {
			return Err(self.outside(&Datum::None, declared));
		}
		self.references.remove(&local);
		self.locals[local.index()] = Some(Datum::None);
		Ok(())
	}

	fn selection(&self, source: &fa_ir::Selected) -> Result<Datum<'run>, i32> {
		if self.absent(source.place.local)
			|| source
				.guard
				.as_ref()
				.map(|guard| self.read(guard))
				.transpose()?
				.as_ref()
				.is_some_and(|v| !boolean(v))
		{
			return Ok(Datum::Selection(None));
		}
		let owner = self.frozen(&source.owner)?;
		let selected = self.frozen(&source.place)?;
		if owner.local != selected.local || !selected.path.starts_with(&owner.path) {
			return Err(self.internal_error("selection outside its owner"));
		}
		self.value(&selected, |_, _| {})?;
		Ok(Datum::Selection(Some(Rc::from(
			&selected.path[owner.path.len()..],
		))))
	}

	fn resolve_selection(
		&mut self,
		local: LocalId,
		owner: &Place,
		selection: &Operand,
	) -> Result<(), i32> {
		let Datum::Selection(path) = self.read(selection)? else {
			unreachable!("validated selection")
		};
		if let Some(path) = path {
			let mut place = owner.clone();
			place.path.extend_from_slice(&path);
			self.borrow(local, &place)
		} else {
			self.clear_reference(local)
		}
	}

	fn frozen(&self, place: &Place) -> Result<Place, i32> {
		let reference = self.references.get(&place.local);
		let mut owner = if let Some(reference) = reference {
			let mut owner = reference.place.clone();
			for (i, key) in &reference.keys {
				let prefix = Place {
					local: owner.local,
					path: owner.path[..*i].to_vec(),
				};
				let table = self.value(&prefix, |_, _| {})?;
				let Datum::Record(shape, data) = table else {
					unreachable!("table owner")
				};
				let index = key
					.key_index(shape, &data.value)
					.ok_or_else(|| self.internal_error("missing borrowed key"))?;
				owner.path[*i] =
					PathStep::Index(Operand::Constant(Constant::Integer((index as i64).into())));
			}
			owner
		} else {
			place.local.into()
		};
		for (i, mut step) in place.path.iter().cloned().enumerate() {
			if let PathStep::Position(position) = &mut step
				&& i == 0
				&& reference.is_some()
			{
				*position = self.owner_position(place.local, &owner, *position);
			}
			if let PathStep::View(bounds) = &mut step {
				for index in bounds.iter_mut() {
					*index = Operand::Constant(Constant::Integer(self.read(index)?.integer()));
				}
			}
			if let PathStep::Index(index) | PathStep::Byte(index) = &mut step {
				*index = Operand::Constant(Constant::Integer(self.read(index)?.integer()));
			}
			owner.path.push(step);
		}
		Ok(owner)
	}

	fn borrow(&mut self, local: LocalId, place: &Place) -> Result<(), i32> {
		if self.absent(place.local) {
			return self.clear_reference(local);
		}
		let owner = self.frozen(place)?;
		// Check the promised bounds and member even for an unused alias.
		let datum = self.value(&owner, |_, _| {})?;
		let declared = &self.function.local(local).value_type;
		if matches!(datum, Datum::None) && !declared.has_none() {
			return Err(self.outside(datum, declared));
		}
		let reference = self.designate(owner)?;
		self.references.insert(local, reference);
		Ok(())
	}

	/// A reference can have the type of one alternative of its place. That
	/// alternative starts at another position among those of the place.
	fn owner_position(&self, reference: LocalId, owner: &Place, position: usize) -> usize {
		let (selected, field) = self
			.slot_type(reference)
			.field_step(position)
			.expect("validated path");
		owner
			.resolve_from(self.slot_type(owner.local), |_, _| {})
			.expect("validated path")
			.records()
			.find(|record| record.value_type.kind() == selected.value_type.kind())
			.expect("validated alternative")
			.offset
			+ field
	}

	/// Remember the keys on the way: the position of an entry can change.
	fn designate(&self, owner: Place) -> Result<Reference<'run>, i32> {
		let mut keys = Vec::new();
		let mut ty = self.slot_type(owner.local);
		for (i, step) in owner.path.iter().enumerate() {
			let (shape, selected) = step.resolve(ty).expect("checked path");
			if let PathStep::Index(operand) = step
				&& matches!(shape.value_type, Type::Map(_) | Type::Set(_))
			{
				let prefix = Place {
					local: owner.local,
					path: owner.path[..i].to_vec(),
				};
				let entries = self.aggregate(self.value(&prefix, |_, _| {})?, shape.value_type)?;
				let index = self.array_index(operand, entries.len(), false)?;
				keys.push((i, entries[index].key(shape.value_type).clone()));
			}
			ty = selected;
		}
		Ok(Reference { place: owner, keys })
	}

	fn release_moves(&mut self, inputs: &[Operand]) -> Result<(), i32> {
		for operand in inputs {
			if let Operand::Move(place) = operand {
				if place.path.is_empty() {
					self.locals[place.local.index()] = None;
				} else {
					// The hole is invisible to Fa reads. The enclosing
					// destructor skips it until the field is initialized.
					let (_, positions) = self.positions(place)?;
					*self.destination(place, positions)? = Datum::None;
				}
			}
		}
		Ok(())
	}

	/// A failed call leaves its destination untouched. Its arguments can
	/// already have transferred ownership to the callee.
	fn store(&mut self, place: &Place, value: &Value) -> Result<Flow<'run>, i32> {
		let target = place.value_type(self.function).expect("validated place");
		let value = match value {
			Value::Call(call) => match self.call(call)? {
				Flow::Return(Some(value)) => self.project(value, target)?,
				failure => return Ok(failure),
			},
			value => {
				let result = self.evaluate(target, value)?;
				self.release_moves(value.inputs())?;
				result
			}
		};
		self.commit(place, value)
	}

	fn commit(&mut self, place: &Place, value: Datum<'run>) -> Result<Flow<'run>, i32> {
		if place.path.is_empty()
			&& !self.function.is_reference(place.local)
			&& !self.references.contains_key(&place.local)
		{
			self.locals[place.local.index()] = Some(value);
		} else {
			let (_, positions) = self.positions(place)?;
			*self.destination(place, positions)? = value;
		}
		Ok(Flow::Completed)
	}

	/// Verify the entire path before detaching shared storage.
	fn positions(&self, place: &Place) -> Result<(&Datum<'run>, Vec<usize>), i32> {
		let mut positions = Vec::with_capacity(place.path.len());
		let value = self.value(place, |_, index| positions.push(index))?;
		Ok((value, positions))
	}

	fn destination(
		&mut self,
		place: &Place,
		positions: Vec<usize>,
	) -> Result<&mut Datum<'run>, i32> {
		if self.absent(place.local) {
			return Err(self.internal_error("write through an absent reference"));
		}
		let root = self
			.references
			.get(&place.local)
			.map_or(place, |r| &r.place);
		let mut destination = self.locals[root.local.index()]
			.as_mut()
			.expect("verified path");
		for index in positions {
			let Datum::Record(_, record) = destination else {
				unreachable!("verified path")
			};
			let slots = &mut self.run.make_mut(record)?.value;
			if let Some(defaults) = &mut slots.defaults {
				defaults[index] = false;
			}
			destination = &mut slots[index];
		}
		Ok(destination)
	}

	/// Verify the alternative and bounds at every step, for reads and writes alike.
	fn value(
		&self,
		place: &Place,
		mut visit: impl FnMut(&Slots, usize),
	) -> Result<&Datum<'run>, i32> {
		self.locate(place, &mut visit).map(|(value, _)| value)
	}

	fn locate(
		&self,
		place: &Place,
		mut visit: impl FnMut(&Slots, usize),
	) -> Result<(&Datum<'run>, Option<std::ops::Range<usize>>), i32> {
		let mut view: Option<std::ops::Range<usize>> = None;
		let reference = self.references.get(&place.local);
		let owner = reference.map(|r| &r.place);
		let local = owner.unwrap_or(place).local.index();
		let mut value = self.locals[local].as_ref().expect("assigned before read");
		let mut value_type = self.slot_type(LocalId(local as u32));
		let prefix = owner.map_or(&[][..], |place| place.path.as_slice());
		for (i, step) in prefix.iter().chain(&place.path).enumerate() {
			if i == prefix.len() {
				value_type = self.slot_type(place.local);
			}
			let (shape, selected) = step.resolve(value_type).expect("validated path");
			let (record, index) = match step {
				PathStep::Shared { tags, name } => {
					let Kind::Tagged(tag) = value.kind() else {
						return Err(self.outside(value, value_type));
					};
					if !tags.iter().any(|allowed| allowed == tag) {
						return Err(self.outside(value, value_type));
					}
					let carrier = value_type.tagged(tag).expect("validated tag");
					let payload = self.aggregate(value, carrier.value_type)?;
					visit(payload, 0);
					let data = &payload[0];
					let (object, index) = value_type
						.tagged_field(tag, name)
						.expect("validated shared field");
					(self.aggregate(data, object.value_type)?, index)
				}
				PathStep::Position(position) => (
					self.aggregate(value, shape.value_type)?,
					position - shape.offset,
				),
				PathStep::AsArray | PathStep::AsSet | PathStep::AsMap => {
					self.aggregate(value, selected)?;
					value_type = selected;
					continue;
				}
				PathStep::View(bounds) => {
					let size = match value {
						Datum::Text(text) => text.value.len(),
						Datum::Record(_, items) => items.value.len(),
						_ => return Err(self.outside(value, selected)),
					};
					let range = view.unwrap_or(0..size);
					let start = self.array_index(&bounds[0], range.len(), true)?;
					let end = self.array_index(&bounds[1], range.len(), true)?;
					if start > end {
						return Err(self.internal_error("reversed view bounds"));
					}
					view = Some(range.start + start..range.start + end);
					value_type = selected;
					continue;
				}
				PathStep::Index(operand) | PathStep::Byte(operand) => {
					let record = self.aggregate(value, shape.value_type)?;
					let index = if let Some(range) = view.take() {
						range.start + self.array_index(operand, range.len(), false)?
					} else if let Some((_, key)) =
						reference.and_then(|r| r.keys.iter().find(|(position, _)| *position == i))
					{
						key.key_index(shape.value_type, record)
							.ok_or_else(|| self.internal_error("missing borrowed key"))?
					} else {
						self.array_index(operand, record.len(), false)?
					};
					(record, index)
				}
			};
			visit(record, index);
			value = &record[index];
			value_type = selected;
		}
		Ok((value, view))
	}

	fn aggregate<'a>(
		&self,
		value: &'a Datum<'run>,
		expected: &Type,
	) -> Result<&'a Slots<'run>, i32> {
		match value {
			Datum::Record(actual, record) if actual.kind() == expected.kind() => Ok(&record.value),
			_ => Err(self.outside(value, expected)),
		}
	}

	fn array_index(&self, operand: &Operand, length: usize, allow_end: bool) -> Result<usize, i32> {
		self.index(self.read(operand)?, length, allow_end, "an array", "items")
	}

	/// Verify a proven index into an array or a string, given as `container` and `items`.
	fn index(
		&self,
		index: Datum,
		length: usize,
		allow_end: bool,
		container: &str,
		items: &str,
	) -> Result<usize, i32> {
		let index = index.integer();
		if index < 0 || index >= (length + usize::from(allow_end)) as i128 {
			return Err(self.internal_error(format_args!(
				"index {index} is outside {container} of {length} {items}"
			)));
		}
		Ok(index.as_usize())
	}

	/// Reading a place shares its value; reading a string constant creates a string.
	fn read(&self, operand: &Operand) -> Result<Datum<'run>, i32> {
		Ok(match operand {
			Operand::Constant(Constant::Integer(number)) => Datum::Integer(*number, None),
			Operand::Constant(Constant::BigInt(number)) => {
				self.big_value(number.bits(), || number.clone())?
			}
			Operand::Constant(Constant::Float64(number)) => {
				Datum::Float(number.value(), FloatFormat::Double)
			}
			Operand::Constant(Constant::Boolean(boolean)) => Datum::Boolean(*boolean),
			Operand::Constant(Constant::None) => Datum::None,
			Operand::Constant(Constant::String(string)) => {
				return self.text(string.encode_utf16().count(), || {
					string.encode_utf16().collect()
				});
			}
			Operand::Gather(_) => unreachable!("validated variadic argument"),
			Operand::Forward(place) => {
				Datum::Forward(self.scope, Rc::new(self.value(place, |_, _| {})?.clone()))
			}
			Operand::Place(place)
			| Operand::Copy(place)
			| Operand::Move(place)
			| Operand::Borrow(place) => {
				let (value, view) = self.locate(place, |_, _| {})?;
				if let Some(range) = view {
					match value {
						Datum::Text(text) => {
							self.text(range.len(), || text.value[range].to_vec())?
						}
						Datum::Record(shape, items) => {
							self.record(shape, items.value[range].iter().cloned().map(Ok))?
						}
						_ => unreachable!("checked view"),
					}
				} else {
					value.clone()
				}
			}
		})
	}

	/// Creates a string of `length` code units.
	fn text(&self, length: usize, make: impl FnOnce() -> Vec<u16>) -> Result<Datum<'run>, i32> {
		Ok(Datum::Text(Rc::new(
			self.run.hold(length.saturating_mul(UNIT), make)?,
		)))
	}

	fn record(
		&self,
		shape: &'run Type,
		values: impl ExactSizeIterator<Item = Result<Datum<'run>, i32>>,
	) -> Result<Datum<'run>, i32> {
		self.record_fields(shape, values.map(|value| Ok((value?, false))))
	}

	fn record_fields(
		&self,
		shape: &'run Type,
		values: impl ExactSizeIterator<Item = Result<(Datum<'run>, bool), i32>>,
	) -> Result<Datum<'run>, i32> {
		Ok(Datum::Record(shape, self.stored(Some(shape), values)?))
	}

	fn stored(
		&self,
		shape: Option<&Type>,
		values: impl ExactSizeIterator<Item = Result<(Datum<'run>, bool), i32>>,
	) -> Result<Rc<Metered<'run, Slots<'run>>>, i32> {
		let bytes = values
			.len()
			.checked_mul(size_of::<Datum>())
			.ok_or_else(|| self.run.stop("out of memory"))?;
		let count = values.len();
		let mut fields = self.run.hold(bytes, || Slots {
			values: Vec::with_capacity(count),
			defaults: None,
		})?;
		for (index, value) in values.enumerate() {
			let (value, defaulted) = value?;
			if defaulted {
				if fields.value.defaults.is_none() {
					if !fields.meter.resize(bytes, bytes + count) {
						return Err(self.run.stop("out of memory"));
					}
					fields.bytes += count;
				}
				let marks = fields
					.value
					.defaults
					.get_or_insert_with(|| vec![false; count].into_boxed_slice());
				marks[index] = true;
			}
			if let Some(shape) = shape.filter(|ty| ty.key().is_some())
				&& let Some(index) = value.key(shape).key_index(shape, &fields.value)
			{
				if matches!(shape, Type::Map(_)) {
					fields.value[index] = value;
				}
			} else {
				fields.value.push(value);
			}
		}
		Ok(Rc::new(fields))
	}

	fn read_as(&self, operand: &Operand, target: &'run Type) -> Result<Datum<'run>, i32> {
		self.project(self.read(operand)?, target)
	}

	fn read_field(
		&self,
		operand: &Operand,
		target: &'run Type,
		origin: FieldOrigin,
	) -> Result<(Datum<'run>, bool), i32> {
		if let (FieldOrigin::Spread, Some(place)) = (origin, operand.place()) {
			let mut defaulted = false;
			let field = self.value(place, |slots, index| defaulted = slots.is_default(index))?;
			return Ok((self.project(field.clone(), target)?, defaulted));
		}
		Ok((
			self.read_as(operand, target)?,
			origin == FieldOrigin::Default,
		))
	}

	fn to_text(&self, shown: &Datum) -> Result<Datum<'run>, i32> {
		let mut length = TextLength::default();
		shown
			.print(&mut length)
			.map_err(|_| self.run.stop("out of memory"))?;
		self.text(length.0, || {
			let mut text = Units(Vec::with_capacity(length.0));
			shown.print(&mut text).unwrap();
			text.0
		})
	}

	fn call(&mut self, call: &Call) -> Result<Flow<'run>, i32> {
		if let Some(change) = call.array_change() {
			let result = self.change_array(change)?;
			self.release_moves(&call.arguments)?;
			return Ok(result);
		}
		let mut arguments = Vec::new();
		let mut forward = None;
		let callee = match call.callee {
			Callee::Indirect(local) => {
				let mut callback = self.value(&local.into(), |_, _| {})?;
				if let Datum::Forward(scope, value) = callback {
					forward = Some(*scope);
					callback = value;
				}
				let Datum::Closure(function, captures) = callback else {
					unreachable!("validated indirect call")
				};
				arguments.extend(captures.value.iter().cloned().map(Some));
				Callee::Function(*function)
			}
			other => other,
		};
		for argument in &call.arguments {
			let value = if let (Callee::Function(id), Operand::Gather(parts)) = (callee, argument) {
				let parameter = &self.program.function(id).locals[arguments.len()];
				self.gather(parts, &parameter.value_type)?
			} else {
				self.read(argument)?
			};
			arguments.push(Some(value));
		}
		self.release_moves(&call.arguments)?;
		match callee {
			Callee::Indirect(_) => unreachable!("resolved indirect call"),
			Callee::Function(identifier) => {
				let function = self.program.function(identifier);
				let mut frame = self.activation(function, arguments);
				frame.verify_arguments()?;
				let outcome = frame.execute()?;
				if !frame.children.is_empty() {
					frame.drain()?;
				}
				self.receive(&mut frame);
				self.write_back(function, &call.arguments, frame.locals)?;
				Ok(match (forward, outcome) {
					(Some(scope), Flow::Throw(error)) => Flow::Forward(scope, error),
					(_, Flow::Forward(scope, error)) if self.scope == scope => Flow::Throw(error),
					(_, outcome) => outcome,
				})
			}
			Callee::Builtin(destination) => {
				let line = fmt::from_fn(|formatter| {
					for (index, argument) in arguments.iter().flatten().enumerate() {
						let separator = if index == 0 { "" } else { " " };
						write!(formatter, "{separator}{argument}")?;
					}
					Ok(())
				});
				self.run.write(destination, line)?;
				Ok(Flow::Completed)
			}
		}
	}

	fn activation(&mut self, function: &'run Function, locals: Vec<Option<Datum<'run>>>) -> Self {
		self.publish();
		Frame {
			locals,
			references: HashMap::new(),
			children: Vec::new(),
			captures: std::mem::take(&mut self.captures),
			lent: Vec::new(),
			scope: self.scope + 1,
			exposed: Vec::new(),
			modules: std::mem::take(&mut self.modules),
			program: self.program,
			run: self.run,
			function,
			depth: self.depth,
		}
	}

	fn receive(&mut self, frame: &mut Self) {
		frame.publish();
		self.captures = std::mem::take(&mut frame.captures);
		self.captures
			.get_mut()
			.retain(|(scope, _), _| *scope <= self.scope);
		self.modules = std::mem::take(&mut frame.modules);
		self.refresh();
	}

	/// Siblings stay on the explicit stack while a child schedules its
	/// own children. No activation outlives the visit to one node.
	fn drain(&mut self) -> Result<(), i32> {
		while let Some(next) = self.children.pop() {
			let (id, value) = &next.value;
			let mut frame = self.activation(self.program.function(*id), vec![Some(value.clone())]);
			frame.children = std::mem::take(&mut self.children);
			frame.verify_arguments()?;
			frame.execute()?;
			self.receive(&mut frame);
			self.children = frame.children;
		}
		Ok(())
	}

	/// A variadic list borrows its arguments in order. Projection happens
	/// separately for each item, so a spread can contain wider records.
	fn gather(&self, parts: &[fa_ir::VariadicItem], ty: &'run Type) -> Result<Datum<'run>, i32> {
		let (_, item) = ty.array().expect("checked variadic type");
		let mut values = Vec::new();
		for part in parts {
			let value = self.read(&Operand::Place(part.place.clone()))?;
			if part.spread {
				let Datum::Record(_, fields) = value else {
					return Err(self.outside(&value, ty));
				};
				values.extend(fields.value.iter().cloned());
			} else {
				values.push(value);
			}
		}
		self.record(
			ty,
			values.into_iter().map(|value| self.project(value, item)),
		)
	}

	fn write_back(
		&mut self,
		function: &Function,
		arguments: &[Operand],
		mut locals: Vec<Option<Datum<'run>>>,
	) -> Result<(), i32> {
		let offset = function.parameter_count - arguments.len();
		// Changes are visible to the caller even on the way to a handler.
		let mut changes = Vec::new();
		for (position, argument) in arguments.iter().enumerate() {
			let slot = offset + position;
			if function.locals[slot].ownership == fa_ir::Ownership::Mutable {
				let value = locals[slot].take().expect("borrowed parameter");
				if let Operand::Gather(parts) = argument {
					let Datum::Record(_, items) = value else {
						return Err(self.internal_error("expected a variadic list"));
					};
					let mut updated = items.value.iter();
					for part in parts {
						let mut positions = Vec::new();
						let (original, view) =
							self.locate(&part.place, |_, i| positions.push(i))?;
						let mut next = |old: &Datum<'run>, path| {
							let new = updated.next().ok_or_else(|| {
								self.internal_error("the variadic list changed length")
							})?;
							changes.push((&part.place, path, self.merge_view(old, new.clone())?));
							Ok::<_, i32>(())
						};
						if part.spread {
							let Datum::Record(_, fields) = original else {
								return Err(self.internal_error("expected a spread collection"));
							};
							for i in view.unwrap_or(0..fields.value.len()) {
								let mut path = positions.clone();
								path.push(i);
								next(&fields.value[i], path)?;
							}
						} else {
							next(original, positions)?;
						}
					}
					if updated.next().is_some() {
						return Err(self.internal_error("the variadic list changed length"));
					}
					continue;
				}
				let place = argument.place().expect("mutable argument");
				let original = self.read(argument)?;
				let value = self.merge_view(&original, value)?;
				let mut positions = Vec::new();
				let (_, view) = self.locate(place, |_, i| positions.push(i))?;
				if let Some(range) = view {
					let Datum::Record(_, items) = value else {
						return Err(self.internal_error("expected a mutable array view"));
					};
					if items.value.len() != range.len() {
						return Err(self.internal_error("a mutable view changed length"));
					}
					for (i, item) in range.zip(items.value.iter()) {
						let mut position = positions.clone();
						position.push(i);
						changes.push((place, position, item.clone()));
					}
				} else {
					changes.push((place, positions, value));
				}
			}
		}
		for (place, indices, value) in changes {
			*self.destination(place, indices)? = value;
		}
		Ok(())
	}

	fn merge_view(&self, original: &Datum<'run>, value: Datum<'run>) -> Result<Datum<'run>, i32> {
		if let (Datum::Record(full, original), Datum::Record(shape, updated)) = (original, &value)
			&& full != shape
			&& let (Some(fields), Some(view)) = (full.fields(), shape.fields())
		{
			// A narrower item type allows changes of the items, never of the array itself.
			if let Type::Array(_) = full {
				if original.value.len() != updated.value.len() {
					return Err(self.internal_error("a narrower view changed an array's length"));
				}
				let items = original.value.iter().zip(updated.value.iter());
				return self.record(
					full,
					items.map(|(old, new)| self.merge_view(old, new.clone())),
				);
			}
			return self.record_fields(
				full,
				fields.iter().enumerate().map(|(index, field)| {
					let old = &original.value[index];
					if let Some(position) = field.position_in(view, index) {
						let data = self.merge_view(old, updated.value[position].clone())?;
						Ok((data, updated.value.is_default(position)))
					} else {
						Ok((old.clone(), original.value.is_default(index)))
					}
				}),
			);
		}
		Ok(value)
	}

	fn change_array(&mut self, change: ArrayChange) -> Result<Flow<'run>, i32> {
		use Builtin::*;
		let ArrayChange {
			method,
			place,
			indices,
			value,
		} = change;
		let (shape, item) = place
			.value_type(self.function)
			.and_then(Type::sequence)
			.expect("validated array");
		let (array, positions) = self.positions(place)?;
		let length = self.aggregate(array, shape.value_type)?.len();
		if matches!(method, ArraySort | ArrayReverse) {
			if length > 1 {
				let run = self.run;
				let Datum::Record(_, record) = self.destination(place, positions)? else {
					unreachable!("verified array")
				};
				let items = &mut run.make_mut(record)?.value;
				if method == ArrayReverse {
					items.reverse();
				} else {
					items.sort_by(Datum::natural_order);
				}
			}
			return Ok(Flow::Completed);
		}
		if let [left, right] = indices {
			let left = self.array_index(left, length, false)?;
			let right = self.array_index(right, length, false)?;
			let run = self.run;
			let Datum::Record(_, record) = self.destination(place, positions)? else {
				unreachable!("verified array")
			};
			run.make_mut(record)?.value.swap(left, right);
			return Ok(Flow::Completed);
		}
		let index = match indices.first() {
			Some(index) => self.array_index(index, length, method == ArrayInsert)?,
			None if matches!(method, ArrayPush | TablePut) => length,
			None if length == 0 => return Ok(Flow::Return(Some(Datum::None))),
			None => length - 1,
		};
		let value = value
			.map(|operand| self.read_as(operand, item))
			.transpose()?;
		let run = self.run;
		let Datum::Record(_, record) = self.destination(place, positions)? else {
			unreachable!("verified array")
		};
		let items = run.make_mut(record)?;
		if method == TablePut
			&& let Some(entry) = &value
			&& let Some(index) = entry
				.key(shape.value_type)
				.key_index(shape.value_type, &items.value)
		{
			if matches!(shape.value_type, Type::Map(_)) {
				items.value[index] = entry.clone();
			}
			return Ok(Flow::Return(Some(Datum::Boolean(false))));
		}
		let count = if value.is_some() {
			length + 1
		} else {
			length - 1
		};
		let bytes = count * size_of::<Datum>();
		if !items.meter.resize(items.bytes, bytes) {
			return Err(run.stop("out of memory"));
		}
		items.bytes = bytes;
		if let Some(value) = value {
			items.value.insert(index, value);
			if method == TablePut {
				return Ok(Flow::Return(Some(Datum::Boolean(true))));
			}
		} else {
			let removed = items.value.remove(index);
			// Release unused storage geometrically as the live slot count falls.
			if items.value.capacity() > 2 * count {
				items.value.shrink_to_fit();
			}
			if method != ArrayDelete {
				return Ok(Flow::Return(Some(removed)));
			}
		}
		Ok(Flow::Completed)
	}

	/// The lowering promises half-open, ordered bounds on the saved sequence.
	fn slice(&self, target: &'run Type, operands: &[Operand; 3]) -> Result<Datum<'run>, i32> {
		let [sequence, start, end] = operands;
		let sequence = self.read(sequence)?;
		let (length, kind, units) = match &sequence {
			Datum::Text(text) => (text.value.len(), "a string", "code units"),
			Datum::Record(_, items) => (items.value.len(), "an array", "items"),
			_ => unreachable!("validated slice"),
		};
		let start = self.index(self.read(start)?, length, true, kind, units)?;
		let end = self.index(self.read(end)?, length, true, kind, units)?;
		if start > end {
			return Err(self.internal_error(format_args!("slice start {start} exceeds end {end}")));
		}
		match sequence {
			Datum::Text(text) => self.text(end - start, || text.value[start..end].to_vec()),
			Datum::Record(shape, items) => {
				let slice = self.record(shape, items.value[start..end].iter().cloned().map(Ok))?;
				self.project(slice, target)
			}
			_ => unreachable!("validated slice"),
		}
	}

	fn evaluate(&self, target: &'run Type, value: &Value) -> Result<Datum<'run>, i32> {
		use BinaryOperator::*;
		use Datum::*;
		use UnaryOperator::*;

		Ok(match value {
			Value::Select(Option::None) => Datum::Selection(Option::None),
			Value::Select(Some(source)) => self.selection(source)?,
			Value::Is(operand, member) => {
				Boolean(Some(self.read(operand)?.kind()) == member.kind())
			}
			Value::Use(operand) => self.read_as(operand, target)?,
			Value::Arguments => {
				let (array, _) = target.array().expect("validated arguments");
				self.record(
					array.value_type,
					self.run.arguments.iter().map(|text| {
						self.text(text.encode_utf16().count(), || {
							text.encode_utf16().collect()
						})
					}),
				)?
			}
			Value::Module(id) => {
				let value = self
					.exposed
					.iter()
					.find(|(key, _)| key == id)
					.and_then(|(_, local)| self.locals[local.index()].as_ref())
					.or_else(|| self.modules.get(id))
					.ok_or_else(|| self.run.stop("uninitialized module value"))?;
				self.project(value.clone(), target)?
			}
			Value::Closure(id, captures) => {
				let parameters = self.program.function(*id).parameters();
				let captured = captures.iter().zip(parameters).map(|(operand, parameter)| {
					let mut value = self.read_as(operand, &parameter.value_type)?;
					if let Operand::Borrow(place) = operand {
						value = self.lend(place)?;
					}
					Ok((value, false))
				});
				Closure(*id, self.stored(Option::None, captured)?)
			}
			Value::Slice(operands) => self.slice(target, operands)?,
			Value::Transform(operation, operands) => {
				self.transform(target, *operation, operands)?
			}
			Value::Array(_) | Value::Record(_) | Value::Tag(..) => {
				let (shape, operands) = value.constructor(target).expect("validated constructor");
				self.record_fields(
					shape.value_type,
					operands
						.iter()
						.zip(shape.slots(operands.len()))
						.enumerate()
						.map(|(index, (operand, (_, target)))| {
							let origin = match value {
								Value::Record(fields) => fields.origin(index),
								_ => FieldOrigin::Written,
							};
							self.read_field(operand, target, origin)
						}),
				)?
			}
			Value::Call(_) => unreachable!("a call is stored by `store`"),
			Value::Unary {
				operator,
				operand,
				overflow,
			} => match (operator, self.read(operand)?) {
				(Negate, value) if *overflow == Overflow::Round => self.rounded(-value.number())?,
				(Negate, Rounded(_)) => return Err(self.run.stop(OUTSIDE_PROOF)),
				(Negate, Integer(value, _)) => self.integer_result(target, -value, overflow)?,
				(BitNot, value) => {
					let Type::Integer(range) = target else {
						unreachable!("validated bit operation")
					};
					let value = self.exact_operand(value, overflow)?;
					self.integer_result(target, word(!value, *range), overflow)?
				}
				(Negate, Float(value, _)) => self.float_result(target, -value)?,
				(Negate, Big(value)) => self.big_value(value.value.bits(), || -&value.value)?,
				(EncodeUtf8, Text(text)) => self.encode_utf8(&text.value)?,
				(DecodeUtf8 | DecodeUtf8Lossy, Record(_, items)) => {
					self.decode_utf8(target, &items.value, *operator == DecodeUtf8Lossy)?
				}
				(ToBytes, Record(_, items)) => Record(&Type::Bytes, items),
				(BytesToArray, Record(_, items)) => {
					let (array, _) = target.array().expect("validated byte array");
					Record(array.value_type, items)
				}
				(Length, Record(_, items)) => {
					self.integer_result(target, (items.value.len() as i128).into(), overflow)?
				}
				(Length, Text(text)) => {
					self.integer_result(target, (text.value.len() as i128).into(), overflow)?
				}
				(Not, Boolean(value)) => Boolean(!value),
				(ToFloat, Big(number)) => {
					self.float_result(target, number.value.to_f64().expect("rounded number"))?
				}
				(ToFloat, value) => self.float_result(target, value.number())?,
				(ToPercentage, value) => self.float_result(target, value.number() / 100.0)?,
				(FlagBits, Flags(bits, _)) => self.integer_result(target, bits.into(), overflow)?,
				(FlagNames, Flags(bits, paths)) => {
					let names = selected_flags(bits, paths).collect::<Vec<_>>();
					let (array, _) = target.array().expect("validated array result");
					self.record(
						array.value_type,
						names
							.into_iter()
							.map(|name| self.text(name.len(), || name.encode_utf16().collect())),
					)?
				}
				(ToBigInt, Integer(value, _)) => self.big_value(128, || {
					if value < 0 {
						BigInt::from(value.as_i128())
					} else {
						BigInt::from(value.as_u128())
					}
				})?,
				(ToBigInt, Rounded(_)) => return Err(self.run.stop(OUTSIDE_PROOF)),
				(ToInteger, Big(number)) => {
					let Some(value) = number
						.value
						.to_i128()
						.map(fa_ir::Integer::new)
						.or_else(|| number.value.to_u128().map(fa_ir::Integer::from))
					else {
						return Err(self.outside(&Big(number), target));
					};
					self.project(Integer(value, Option::None), target)?
				}
				(ToInteger, Float(value, _)) => {
					if !value.is_finite() || value.fract() != 0.0 {
						return Err(self.internal_error(format_args!(
							"{} is not a finite whole number",
							float_text(value)
						)));
					}
					self.project(Integer(rounded_integer(value), Option::None), target)?
				}
				(ParseInteger | ParseFloat, Text(text)) => {
					self.parse_number(*operator, &text.value)?
				}
				(ToText, text @ Text(_)) => text,
				(ToText, value) => self.to_text(&value)?,
				(FloatFunction(function), Float(value, _)) => {
					match float_function(*function, value) {
						Float(result, _) => self.float_result(target, result)?,
						test => test,
					}
				}
				_ => unreachable!("validated unary operation"),
			},
			Value::Binary {
				operator,
				left,
				right,
				overflow,
			} => {
				let wide = *overflow == Overflow::Round && (self.wide(left) || self.wide(right));
				if *operator == KeyIndex {
					let Record(shape, entries) = self.read(left)? else {
						unreachable!("validated table")
					};
					let key = self.read_as(right, shape.key().expect("validated key"))?;
					let position = key
						.key_index(shape, &entries.value)
						.map_or(-1, |i| i as i128);
					return self.integer_result(target, position.into(), overflow);
				}
				let (left, right) = (self.read(left)?, self.read(right)?);
				match (operator, left, right) {
					(FlagUnion, Flags(left, paths), Flags(right, _)) => Flags(left | right, paths),
					(FlagDifference, Flags(left, paths), Flags(right, _)) => {
						Flags(left & !right, paths)
					}
					(FlagSubset, Flags(left, _), Flags(right, _)) => Boolean(left & right == left),
					(Equal, left, right) => Boolean(left == right),
					(NotEqual, left, right) => Boolean(left != right),
					(Less, left, right) => Boolean(left.compare(&right, Ordering::is_lt)),
					(LessOrEqual, left, right) => Boolean(left.compare(&right, Ordering::is_le)),
					(Greater, left, right) => Boolean(left.compare(&right, Ordering::is_gt)),
					(GreaterOrEqual, left, right) => Boolean(left.compare(&right, Ordering::is_ge)),
					(Concatenate, Text(left), Text(right)) => {
						let (left, right) = (left.value.as_slice(), right.value.as_slice());
						self.text(left.len() + right.len(), || [left, right].concat())?
					}
					(FilledBytes, length, value) => {
						let length = usize::try_from(length.integer())
							.map_err(|_| self.run.stop("out of memory"))?;
						let (shape, byte) = target.bytes().expect("validated bytes");
						let value = self.project(value, byte)?;
						self.record(shape.value_type, (0..length).map(|_| Ok(value.clone())))?
					}
					(StartsWith, Text(text), Text(search)) => {
						Boolean(text.value.starts_with(&search.value))
					}
					(EndsWith, Text(text), Text(search)) => {
						Boolean(text.value.ends_with(&search.value))
					}
					(Includes, Text(text), Text(search)) => {
						Boolean(text_position(&text.value, &search.value, false).is_some())
					}
					(IndexOf | LastIndexOf, Text(text), Text(search)) => {
						match text_position(&text.value, &search.value, *operator == LastIndexOf) {
							Some(index) => {
								self.integer_result(target, (index as i128).into(), overflow)?
							}
							Option::None => Datum::None,
						}
					}
					(CodeUnitAt, Text(text), index) => {
						let index =
							self.index(index, text.value.len(), false, "a string", "code units")?;
						self.integer_result(
							target,
							fa_ir::Integer::from(text.value[index]),
							overflow,
						)?
					}
					(UnitAt | CodePointAt, Text(text), index) => {
						let units = text.value.as_slice();
						let start =
							self.index(index, units.len(), false, "a string", "code units")?;
						let pair = *operator == CodePointAt
							&& matches!(
								units.get(start..start + 2),
								Some([0xD800..=0xDBFF, 0xDC00..=0xDFFF])
							);
						let length = if pair { 2 } else { 1 };
						self.text(length, || units[start..start + length].to_vec())?
					}
					(_, Big(left), Big(right)) => {
						self.big_operation(*operator, &left.value, &right.value)?
					}
					(_, Float(left, _), Float(right, _)) => {
						self.float_result(target, float_operation(*operator, left, right))?
					}
					(_, left, right) => {
						let Some(range) = target.integer_range() else {
							unreachable!("validated integer arithmetic");
						};
						if let Some(reason) = operator.invalid_right_operand(right.integer()) {
							return Err(self.internal_error(reason));
						}
						if *overflow == Overflow::Round && !wide {
							self.rounded(number_operation(
								*operator,
								left.number(),
								right.number(),
							))?
						} else {
							let left = self.exact_operand(left, overflow)?;
							let right = self.exact_operand(right, overflow)?;
							if wide {
								return self.rounded(wide_operation(*operator, left, right));
							}
							let result =
								self.integer_operation(*operator, left, right, range, overflow)?;
							self.integer_result(target, result, overflow)?
						}
					}
				}
			}
		})
	}

	/// Match the complete ASCII token before delegating the conversion.
	/// In particular the host float parser also accepts `inf` and signed NaNs.
	fn parse_number(&self, operator: UnaryOperator, units: &[u16]) -> Result<Datum<'run>, i32> {
		if units.iter().any(|&unit| unit > 127) {
			return Ok(Datum::None);
		}
		let bytes = self.run.hold(units.len(), || {
			units.iter().map(|&u| u as u8).collect::<Vec<_>>()
		})?;
		let text = std::str::from_utf8(&bytes.value).expect("ASCII");
		if operator == UnaryOperator::ParseFloat {
			if !matches!(text, "Infinity" | "-Infinity" | "+Infinity" | "NaN")
				&& !text
					.bytes()
					.all(|b| matches!(b, b'0'..=b'9' | b'.' | b'+' | b'-' | b'e' | b'E'))
			{
				return Ok(Datum::None);
			}
			return Ok(match text.parse::<f64>() {
				Ok(value) => Datum::Float(value, FloatFormat::Double),
				Err(_) => Datum::None,
			});
		}
		let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
		if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
			return Ok(Datum::None);
		}
		// Each decimal digit needs at most four bits.
		self.big_value(4 * digits.len() as u64, || {
			BigInt::parse_bytes(text.as_bytes(), 10).expect("validated decimal digits")
		})
	}

	/// Reserve the result before allocating limbs. Reads and copies share it.
	fn big_value(&self, bits: u64, make: impl FnOnce() -> BigInt) -> Result<Datum<'run>, i32> {
		let bytes = bits
			.div_ceil(64)
			.saturating_mul(8)
			.saturating_add(size_of::<BigInt>() as u64);
		let bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
		Ok(Datum::Big(Rc::new(self.run.hold(bytes, make)?)))
	}

	fn big_operation(
		&self,
		operator: BinaryOperator,
		left: &BigInt,
		right: &BigInt,
	) -> Result<Datum<'run>, i32> {
		use BinaryOperator::*;
		if let Some(reason) = operator.invalid_big_operand(right) {
			return Err(self.internal_error(reason));
		}
		let bits = left.bits().max(right.bits()) + 1;
		match operator {
			Add => self.big_value(bits, || left + right),
			Subtract => self.big_value(bits, || left - right),
			Multiply => self.big_value(left.bits() + right.bits(), || left * right),
			FloorDivide => self.big_value(left.bits() + 1, || left.div_floor(right)),
			FloorRemainder => self.big_value(right.bits(), || left.mod_floor(right)),
			Power => {
				// Huge exponents are still cheap for zero and ±1.
				let exponent = if left.bits() <= 1 {
					if *right == BigInt::ZERO {
						0
					} else if right.is_odd() {
						1
					} else {
						2
					}
				} else {
					right
						.to_u32()
						.ok_or_else(|| self.run.stop("out of memory"))?
				};
				let bits = left.bits().saturating_mul(exponent.into()).max(1);
				self.big_value(bits, || left.pow(exponent))
			}
			_ => unreachable!("validated big integer arithmetic"),
		}
	}

	fn wide(&self, operand: &Operand) -> bool {
		match operand {
			Operand::Constant(Constant::Integer(number)) => !Range::INT53.contains(*number),
			Operand::Place(place) => {
				matches!(place.value_type(self.function), Some(Type::Integer(range)) if range.wide)
			}
			_ => false,
		}
	}

	/// An unchecked number may participate in a modular or wide operation if
	/// the exact integer fits. A checker proof assumes the entire safe bound.
	fn exact_operand(&self, value: Datum, overflow: &Overflow) -> Result<Integer, i32> {
		let integer = value.integer();
		if matches!(value, Datum::Rounded(_))
			&& (matches!(
				overflow,
				Overflow::Impossible | Overflow::Stop { .. } | Overflow::None | Overflow::Saturate
			) || integer < Range::INT128.minimum
				|| integer > Range::UINT128.maximum)
		{
			return Err(self.run.stop(OUTSIDE_PROOF));
		}
		Ok(integer)
	}

	fn rounded(&self, number: f64) -> Result<Datum<'run>, i32> {
		if !number.is_finite() {
			return Err(self.run.stop(OUTSIDE_PROOF));
		}
		if number.abs() <= Range::INT53.maximum.as_f64() {
			Ok(Datum::Integer(Integer::new(number as i128), None))
		} else {
			Ok(Datum::Rounded(number))
		}
	}

	fn integer_operation(
		&self,
		operator: BinaryOperator,
		left: Integer,
		right: Integer,
		range: Range,
		overflow: &Overflow,
	) -> Result<Integer, i32> {
		use BinaryOperator::*;
		Ok(match operator {
			Add => left + right,
			Subtract => left - right,
			BitAnd => word(left & right, range),
			BitOr => word(left | right, range),
			BitXor => word(left ^ right, range),
			ShiftLeft | ShiftRight => {
				let width = range.bit_width().expect("validated bit operation");
				if right < 0 || right >= i128::from(width) {
					return Err(self.internal_error(format_args!("shift outside 0..{width}")));
				}
				if operator == ShiftLeft {
					word(left << right.as_u32(), range)
				} else {
					word(left, range) >> right.as_u32()
				}
			}
			Multiply | Power if *overflow == Overflow::Wrap => {
				modular_product(operator, left, right, range.maximum - range.minimum + 1)
			}
			// For a clamp or an optional result, the side of any overflow
			// beyond all supported ranges is enough to decide the result.
			Multiply if matches!(overflow, Overflow::Saturate | Overflow::None) => {
				left.saturating_mul(right)
			}
			// The product of two UInt128s can use all 256 unsigned bits.
			Multiply => left.checked_mul(right).ok_or_else(|| {
				self.overflow(left.unsigned_abs() * right.unsigned_abs(), overflow)
			})?,
			FloorDivide => floor_divide(left, right),
			FloorRemainder => left - floor_divide(left, right) * right,
			Power => {
				// From 128 on only 0 and ±1 can fit, and only parity matters.
				let bounded = right.min(128 + right % 2).as_u32();
				if matches!(overflow, Overflow::Saturate | Overflow::None) {
					return Ok(left.saturating_pow(bounded));
				}
				left.checked_pow(bounded)
					.filter(|power| {
						Range::INT128.contains(*power) || Range::UINT128.contains(*power)
					})
					.ok_or_else(|| self.overflow(format_args!("{left} ** {right}"), overflow))?
			}
			_ => unreachable!("validated integer arithmetic"),
		})
	}

	/// Every float operation computes in binary64; a `Float32` destination rounds the result to
	/// the nearest binary32 value, ties to even.
	fn float_result(&self, target: &'run Type, result: f64) -> Result<Datum<'run>, i32> {
		let result = match target.float() {
			Some(Type::Float32) => result as f32 as f64,
			_ => result,
		};
		self.project(Datum::Float(result, FloatFormat::Double), target)
	}

	/// Without `or stop`, verify the result like any other value.
	fn integer_result(
		&self,
		target: &'run Type,
		result: Integer,
		overflow: &Overflow,
	) -> Result<Datum<'run>, i32> {
		let result = match (overflow, target.integer_range()) {
			(Overflow::None, Some(range)) if !range.contains(result) => return Ok(Datum::None),
			(Overflow::Saturate, Some(range)) => result.clamp(range.minimum, range.maximum),
			(Overflow::Wrap, Some(range)) => {
				let width = range.maximum - range.minimum + 1;
				range.minimum + (result - range.minimum).rem_euclid(width)
			}
			(Overflow::Stop { .. }, Some(range)) if !range.contains(result) => {
				return Err(self.overflow(result, overflow));
			}
			_ => result,
		};
		self.project(Datum::Integer(result, None), target)
	}

	fn overflow(&self, result: impl Display, overflow: &Overflow) -> i32 {
		match overflow {
			Overflow::Stop {
				type_name,
				location,
			} => self.stop(
				format_args!("integer overflow: {result} doesn't fit in {type_name}"),
				location,
			),
			Overflow::Impossible
			| Overflow::Wrap
			| Overflow::Round
			| Overflow::Saturate
			| Overflow::None => self.internal_error(format_args!("{result} is outside every integer type")),
		}
	}

	fn assertion_failed(&self, assertion: &fa_ir::Assertion) -> Result<Flow<'run>, i32> {
		let values = assertion
			.values()
			.map(|(label, operand)| Ok((label, self.read(operand)?)))
			.collect::<Result<Vec<_>, i32>>()?;
		let reason = fmt::from_fn(|output| {
			write!(output, "assertion failed: {}", assertion.text)?;
			for (label, value) in &values {
				write!(output, "\n  {label}: {}", value.quoted())?;
			}
			Ok(())
		});
		let status = self.stop(reason, &assertion.location);
		Err(if self.run.testing { 1 } else { status })
	}

	fn stop(&self, reason: impl Display, location: &Location) -> i32 {
		self.run.stop(format_args!(
			"{reason}\n  at {}",
			location.in_file(&self.function.file)
		))
	}
}

/// Compare with every possible exact Fa integer without rounding that integer
/// first. Use just-outside sentinels for numbers beyond even the widest range.
fn rounded_integer(number: f64) -> Integer {
	if number >= 2.0_f64.powi(128) {
		Range::UINT128.maximum + 1
	} else if number < -2.0_f64.powi(127) {
		Range::INT128.minimum - 1
	} else if number >= 0.0 {
		Integer::from(number as u128)
	} else {
		Integer::new(number as i128)
	}
}

/// At most 128 squarings. A product fits 256 bits for each ordinary
/// width, even UInt128. A hull that spans Int128 and UInt128 can be
/// wider, so double and add residues if the product would overflow.
fn modular_product(
	operator: BinaryOperator,
	left: Integer,
	mut right: Integer,
	width: Integer,
) -> Integer {
	let mut base = left.rem_euclid(width);
	let multiply = |mut a: Integer, mut b: Integer| {
		if let Some(product) = a.as_u256().checked_mul(b.as_u256()) {
			return (product % width.as_u256()).as_i256();
		}
		let mut result = Integer::ZERO;
		while b > 0 {
			if b % 2 == 1 {
				result = (result + a) % width;
			}
			a = (a + a) % width;
			b >>= 1;
		}
		result
	};
	if operator == BinaryOperator::Multiply {
		return multiply(base, right.rem_euclid(width));
	}
	let mut result = Integer::ONE;
	while right > 0 {
		if right % 2 == 1 {
			result = multiply(result, base);
		}
		right /= 2;
		base = multiply(base, base);
	}
	result
}

/// Interpret the low bits using the signedness and width of the receiver.
fn word(value: Integer, range: Range) -> Integer {
	let modulus = Integer::ONE << range.bit_width().expect("validated bit operation");
	let bits = value & (modulus - 1);
	if range.minimum < 0 && bits >= modulus / 2 {
		bits - modulus
	} else {
		bits
	}
}

/// The binary64 operations of unchecked JavaScript integers. Use the same
/// sequence of multiplications as the emitted power helper.
fn number_operation(operator: BinaryOperator, mut left: f64, mut right: f64) -> f64 {
	use BinaryOperator::*;
	match operator {
		FloorDivide => (left / right).floor(),
		FloorRemainder => float_floor_division(left, right).1,
		Power => {
			let mut result = 1.0;
			while right > 0.0 {
				if right % 2.0 == 1.0 {
					result *= left;
				}
				right = (right / 2.0).floor();
				left *= left;
			}
			result
		}
		_ => float_operation(operator, left, right),
	}
}

/// Preserve both wide operands through cancellation. Decimal conversion also
/// rounds a 256-bit product once, avoiding a rounding of each 128-bit half.
fn wide_operation(operator: BinaryOperator, left: Integer, right: Integer) -> f64 {
	use BinaryOperator::*;
	match operator {
		Add => (left + right).to_string().parse().expect("integer"),
		Subtract => (left - right).to_string().parse().expect("integer"),
		Multiply => {
			let product = left.unsigned_abs() * right.unsigned_abs();
			let magnitude: f64 = product.to_string().parse().expect("integer");
			if (left < 0) != (right < 0) {
				-magnitude
			} else {
				magnitude
			}
		}
		FloorDivide => floor_divide(left, right).as_f64(),
		FloorRemainder => (left - floor_divide(left, right) * right).as_f64(),
		Power => {
			let exponent = right.min(1024 + right % 2);
			number_operation(operator, left.as_f64(), exponent.as_f64())
		}
		_ => unreachable!("integer arithmetic"),
	}
}

// Euclidean division rounds down for a positive divisor. Negating
// both operands keeps the quotient.
fn floor_divide(number: Integer, divisor: Integer) -> Integer {
	if divisor < 0 {
		(-number).div_euclid(-divisor)
	} else {
		number.div_euclid(divisor)
	}
}

fn float_operation(operator: BinaryOperator, left: f64, right: f64) -> f64 {
	use BinaryOperator::*;
	match operator {
		Add => left + right,
		Subtract => left - right,
		Multiply => left * right,
		Divide => left / right,
		FloorDivide => float_floor_division(left, right).0,
		FloorRemainder => float_floor_division(left, right).1,
		Power => float_power(left, right),
		Minimum | Maximum if left.is_nan() || right.is_nan() => f64::NAN,
		// With NaN handled above, total order puts -0 before +0.
		Minimum | Maximum => {
			if left.total_cmp(&right).is_lt() == (operator == Minimum) {
				left
			} else {
				right
			}
		}
		_ => unreachable!("validated float arithmetic"),
	}
}

/// The functions of one float. Each result is exact, or correctly rounded for the square root, as
/// in JavaScript; `f64::round` rounds a half away from zero, as `$round` does.
fn float_function(function: fa_ir::FloatFunction, value: f64) -> Datum<'static> {
	use fa_ir::FloatFunction::*;
	Datum::Float(
		match function {
			Floor => value.floor(),
			Ceiling => value.ceil(),
			Truncate => value.trunc(),
			Round => value.round(),
			SquareRoot => value.sqrt(),
			Absolute => value.abs(),
			IsNan => return Datum::Boolean(value.is_nan()),
			IsFinite => return Datum::Boolean(value.is_finite()),
		},
		FloatFormat::Double,
	)
}

/// The floor quotient and the floor remainder of two floats, by the same binary64 operations as
/// the JavaScript helpers `$floorDivide` and `$floorRemainder`. The quotient comes from the
/// remainder, so that the quotient times the divisor plus the remainder gives the dividend back
/// within rounding; it is then rounded to the integer the subtraction and division left it beside.
fn float_floor_division(left: f64, right: f64) -> (f64, f64) {
	let mut remainder = left % right;
	let mut quotient = (left - remainder) / right;
	if remainder != 0.0 && (remainder < 0.0) != (right < 0.0) {
		remainder += right;
		quotient -= 1.0;
	} else {
		// A zero remainder is the positive zero.
		remainder += 0.0;
	}
	let mut floor = quotient.floor();
	if quotient - floor > 0.5 {
		floor += 1.0;
	}
	(floor, remainder)
}

/// The power of ECMAScript, which differs from C's `pow` when the exponent is NaN or when the base
/// is ±1 and the exponent infinite: both give NaN.
fn float_power(base: f64, exponent: f64) -> f64 {
	if exponent.is_nan() || (base.abs() == 1.0 && exponent.is_infinite()) {
		return f64::NAN;
	}
	base.powf(exponent)
}

fn boolean(value: &Datum) -> bool {
	let Datum::Boolean(value) = value else {
		unreachable!()
	};
	*value
}
