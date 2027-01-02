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
	Function, Integer, Kind, Label, LengthUse, LocalId, Location, Operand, Overflow, PathStep,
	Place, Program, Range, Statement, Type, UnaryOperator, Value,
};
use fa_operations::integers::{self, Operator};
use fa_operations::{big_integers, fields, floats, text};

mod evaluation;
mod observers;
mod places;
mod strings;
mod tasks;

pub use evaluation::{Evaluated, Evaluation, Failure, evaluate, evaluate_test};
use observers::{Graph, Source, Subscription};
use places::{Locals, Reference, Selected};
use tasks::{Scheduler, Task};

const STEP_LIMIT: &str = "compile-time evaluation step limit exceeded";
const OUT_OF_MEMORY: &str = "out of memory";
const STACK_OVERFLOW: &str = "stack overflow";

const OUTSIDE_PROOF: &str = "Integer outside the proven range";

const MAXIMUM_DEPTH: usize = 20_000;
// A level of depth costs at most 11,500 bytes of stack, as measured on x86-64 debug frames: the
// refresh of a derived value cancels a task of its last run, whose arguments are destroyed before
// its first turn. A call with its body costs 4,208. The rest leaves room for other platforms and
// builds.
const STACK_SIZE: usize = MAXIMUM_DEPTH * 14_000;
/// The bytes of live strings, records, big integers and locals a run may hold. With the stack above, the interpreter
/// stays under 512 MB of address space.
const MAXIMUM_MEMORY: usize = 128 << 20;

/// Writing this many bytes takes about as long as a statement.
const STEP_BYTES: usize = 64;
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
	/// The entry, or one of the tests, gives a value to the compiler.
	Evaluation(Option<usize>),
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
		Entry::Evaluation(None) => (program.entry, &[][..]),
		Entry::Evaluation(Some(index)) => (program.tests[index].function, &[][..]),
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
					steps: matches!(entry, Entry::Evaluation(_)).then(|| Cell::new(100_000_000)),
					has_lost_observer: Cell::new(false),
					has_shared: Cell::new(false),
				};
				let shared = Rc::new(Shared {
					program,
					run: &run,
					modules: RefCell::default(),
					tasks: RefCell::default(),
					graph: RefCell::default(),
					depth: Cell::new(0),
				});
				let outcome = shared.run_root(function);
				// The activations that still wait and what the run shares refer to each other.
				let is_left = shared.tasks.take().has_waiting();
				drop(shared);
				let result = match outcome? {
					Flow::Throw(error) => {
						let _ = run.write(Builtin::ConsoleError, format_args!("error: {error}"));
						Err(1)
					}
					Flow::Return(value) => Ok(read(value.as_ref())),
					_ => Ok(read(None)),
				};
				// A task that waits for itself keeps its values, and so do two shared values that
				// hold each other.
				debug_assert!(
					is_left || run.has_shared.get() || run.meter.used.get() == 0,
					"bytes that nothing can reach"
				);
				result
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
	/// Whether the program made a shared value.
	has_shared: Cell<bool>,
	/// Whether an observer that has code was dropped without its end.
	has_lost_observer: Cell<bool>,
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

	fn internal_error(&self, reason: impl Display) -> i32 {
		let message = format_args!("internal error: {reason}");
		let _ = self.write(Builtin::ConsoleError, message);
		70
	}

	/// Counts the bytes of a value, then lets `make` allocate it; stops when the live values
	/// would take too much memory.
	fn hold<T>(&self, bytes: usize, make: impl FnOnce() -> T) -> Result<Metered<'_, T>, i32> {
		self.take_steps(bytes / STEP_BYTES)?;
		let held = self.meter.hold(bytes, make);
		held.ok_or_else(|| self.stop(OUT_OF_MEMORY))
	}

	/// Counts the work of code that the compiler runs.
	fn take_steps(&self, count: usize) -> Result<(), i32> {
		if let Some(steps) = &self.steps {
			let left = steps.get().checked_sub(count);
			steps.set(left.ok_or_else(|| self.stop(STEP_LIMIT))?);
		}
		Ok(())
	}

	/// Check the allocation before Rc::make_mut invokes the infallible Clone.
	fn make_mut<'a, 'run, T: Clone>(
		&self,
		shared: &'a mut Rc<Metered<'run, T>>,
	) -> Result<&'a mut Metered<'run, T>, i32> {
		if Rc::strong_count(shared) > 1 && !shared.meter.can_hold(shared.bytes) {
			return Err(self.stop(OUT_OF_MEMORY));
		}
		if Rc::strong_count(shared) > 1 {
			self.take_steps(shared.bytes / STEP_BYTES)?;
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

/// Compares the values, whatever their size.
impl<T: Ord> Ord for Metered<'_, T> {
	fn cmp(&self, other: &Self) -> Ordering {
		self.value.cmp(&other.value)
	}
}

impl<T: Ord> PartialOrd for Metered<'_, T> {
	fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
		Some(self.cmp(other))
	}
}

impl<T: Ord> PartialEq for Metered<'_, T> {
	fn eq(&self, other: &Self) -> bool {
		self.cmp(other).is_eq()
	}
}

impl<T: Ord> Eq for Metered<'_, T> {}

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

/// What a pool knows of the slots that items left.
#[derive(Clone, Default)]
struct Holes {
	/// Those without an item. The one freed last comes last.
	free: Vec<usize>,
	/// How many items left each slot. Nothing left those after them.
	departures: Vec<usize>,
}

/// A configuration record may carry a mark for each setting filled in by
/// the checker. The marks share the record's lifetime and copy on write.
#[derive(Clone)]
struct Slots<'run> {
	values: Vec<Datum<'run>>,
	defaults: Option<Box<[bool]>>,
	/// The items of a variadic parameter that changes them are places lent one by one.
	gathered: bool,
	holes: Holes,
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
	/// A free slot of a pool, which no operation gives.
	Free,
	Selection(Option<Rc<Selected<'run>>>),
	/// The place that a borrowing local, capture or gathered item designates. Reading it never
	/// exposes the loan as Fa data.
	Live(Rc<Reference<'run>>),
	/// The handle of a task.
	Task(Rc<Task<'run>>),
	/// The place of the contents, which each copy of the handle shares.
	Cell(&'run Type, Rc<Reference<'run>>),
	Observer(Rc<Subscription<'run>>),
	Source(Rc<Metered<'run, Rc<Source<'run>>>>),
	/// A callback, with the locals of the activation that receives its extra failures.
	Forward(*const Locals<'run>, Rc<Datum<'run>>),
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

/// Two values to compare, and whether an enumeration equals the integer of its member.
type Pair<'a, 'run> = (&'a Datum<'run>, &'a Datum<'run>, bool);

/// A type that holds both numeric kinds keeps an enumeration and an integer apart.
fn compares_members(left: &Type, right: &Type) -> bool {
	!left.both_numeric_kinds() && !right.both_numeric_kinds()
}

impl<'run> Datum<'run> {
	fn pair(&self) -> (&Self, &Self) {
		let Self::Record(_, fields) = self else {
			unreachable!("validated map entry")
		};
		(&fields.value[0], &fields.value[1])
	}

	fn is_gathered(&self) -> bool {
		matches!(self, Self::Record(_, items) if items.value.gathered)
	}

	fn key(&self, shape: &Type) -> &Self {
		if matches!(shape, Type::Map(_)) {
			self.pair().0
		} else {
			self
		}
	}

	fn key_index(&self, shape: &Type, entries: &[Self]) -> Option<usize> {
		(entries.iter()).position(|entry| Self::equal((self, entry.key(shape), false), true))
	}

	/// Set items and map keys compare by SameValueZero at every depth.
	/// A map value inherits the mode of the enclosing comparison.
	fn equal<'a>(mut pair: Pair<'a, 'run>, key: bool) -> bool {
		let mut pending = Vec::new();
		loop {
			if !Self::equal_node(pair, key, &mut pending) {
				return false;
			}
			let Some(next) = pending.pop() else {
				return true;
			};
			pair = next;
		}
	}

	/// Whether each item has an equal one of its own in the other pool. The search starts after the
	/// last one found, so pools filled in the same order compare in one pass.
	fn equal_pools(first: &Slots<'run>, second: &Slots<'run>, members: bool, key: bool) -> bool {
		let items = |slots: &Slots<'run>| {
			let live = slots.iter().filter(|item| !matches!(item, Self::Free));
			live.cloned().collect::<Vec<_>>()
		};
		let [first, mut second] = [items(first), items(second)];
		first.len() == second.len()
			&& first.iter().enumerate().all(|(position, item)| {
				let mut left = position..second.len();
				let found = left.find(|&other| Self::equal((item, &second[other], members), key));
				found.is_some_and(|found| {
					second[position..=found].rotate_right(1);
					true
				})
			})
	}

	fn equal_node<'a>(
		(one, other, members): Pair<'a, 'run>,
		key: bool,
		pending: &mut Vec<Pair<'a, 'run>>,
	) -> bool {
		match (one, other) {
			(Self::Integer(left, a), Self::Integer(right, b)) => {
				let [named, other_named] =
					[a, b].map(|storage| matches!(storage, Some(Type::Enumeration(_))));
				left == right && (members || named == other_named)
			}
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
				if one.kind() == other.kind() =>
			{
				if left.is_pool() {
					let types = [left, right].map(|shape| shape.sequence_item().unwrap_or(shape));
					let members = compares_members(types[0], types[1]);
					return Self::equal_pools(&first.value, &second.value, members, key);
				}
				if matches!(left, Type::Array(..) | Type::Bytes) {
					if first.value.len() != second.value.len() {
						return false;
					}
					// A byte is always an integer.
					let [item, other_item] =
						[left, right].map(|shape| shape.sequence_item().unwrap_or(shape));
					let members = compares_members(item, other_item);
					let pairs = first.value.iter().zip(second.value.iter()).rev();
					pending.extend(pairs.map(|(item, other)| (item, other, members)));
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
											false,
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
						pending.push((
							&first.value[index],
							&second.value[position],
							compares_members(&field.value_type, &given[position].value_type),
						));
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
	fields::selected(bits, paths.iter().map(String::as_str))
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
			Self::Task(_) => Kind::Task,
			Self::Cell(..) => Kind::Cell,
			Self::Observer(_) => Kind::Observer,
			Self::Source(_) => Kind::Source,
			Self::Live(_) | Self::Free => unreachable!("read through or skipped"),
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
			Self::Flags(bits, paths) => fields::print(selected_flags(*bits, paths), output),
			Self::Integer(number, Some(ty)) if let Some(member) = ty.member(*number) => {
				output.write_str(&member.name)
			}
			Self::Integer(number, _) => write!(output, "{number}"),
			Self::Big(number) => write!(output, "{}", number.value),
			Self::Float(number, FloatFormat::Double) | Self::Rounded(number) => {
				output.write_str(&floats::text(*number))
			}
			Self::Float(number, FloatFormat::Percentage) => {
				output.write_str(&floats::percentage_text(*number))
			}
			Self::Float(number, FloatFormat::Single) => {
				output.write_str(&floats::single_text(*number))
			}
			Self::Boolean(boolean) => write!(output, "{boolean}"),
			Self::Text(text) => output.write_units(&text.value),
			Self::Record(..) => value.show(output),
			Self::Forward(..) | Self::Closure(..) => output.write_str("<function>"),
			Self::Task(_) => output.write_str("<Task>"),
			Self::Cell(..) => output.write_str("<shared>"),
			Self::Observer(_) => output.write_str("<Subscription>"),
			Self::Source(_) => output.write_str("<source>"),
			Self::Live(_) | Self::Free => unreachable!("read through or skipped"),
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
			if let Some(escaped) = char::from_u32(u32::from(*unit)).and_then(text::escape) {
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
				Type::Array(..) | Type::Set(_) | Type::Map(_) | Type::Bytes => ("[", "]", None),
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
				if matches!(value, Self::Free) {
					continue;
				}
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

/// What the activations of a run share.
struct Shared<'run> {
	program: &'run Program,
	run: &'run Run<'run>,
	/// The local of the entry that holds each module value.
	modules: RefCell<HashMap<fa_ir::ModuleId, Rc<Reference<'run>>>>,
	tasks: RefCell<Scheduler<'run>>,
	graph: RefCell<Graph<'run>>,
	/// The blocks open on the stack of the thread, in every task that it holds.
	depth: Cell<usize>,
}

/// A value to destroy, with its destructor.
type Child<'run> = Metered<'run, (fa_ir::FunctionId, Datum<'run>)>;

type Target<'run> = (
	fa_ir::FunctionId,
	Vec<Option<Datum<'run>>>,
	Option<*const Locals<'run>>,
);

/// The run of one call.
struct Frame<'run> {
	shared: Rc<Shared<'run>>,
	run: &'run Run<'run>,
	function: &'run Function,
	locals: Rc<Locals<'run>>,
	children: Vec<Child<'run>>,
	/// Where the body waits: the statement of each open block and the branch that it took, the
	/// innermost first. It is empty while the body runs.
	position: Vec<usize>,
	/// The call that waits.
	callee: Option<Box<Frame<'run>>>,
	/// The locals of the activation that receives every failure of this forwarded callback.
	forward: Option<*const Locals<'run>>,
	/// How the outer block of the entry ends, while its cleanup waits.
	ending: Option<Flow<'run>>,
	/// The locals are counted as long as the frame lives: deep calls of a function with many
	/// locals run out of memory, never out of the memory of the machine.
	_memory: Metered<'run, ()>,
}

/// A closure can borrow the locals that hold it. They end here all the same.
impl Drop for Frame<'_> {
	fn drop(&mut self) {
		self.locals.take();
	}
}

/// How a block ends. A call ends as its body does: it completes, returns or fails.
enum Flow<'run> {
	Completed,
	Break(Label),
	Continue(Label),
	Return(Option<Datum<'run>>),
	/// A failure, with its error: it ends each block up to the innermost handler.
	Throw(Datum<'run>),
	Forward(*const Locals<'run>, Datum<'run>),
	/// The end of a cancelled task: it leaves every block, and no handler receives it.
	Cancelled,
	/// The body gives the thread back. Each block notes where it stands and goes on from there
	/// when the task is resumed.
	Waits,
}

impl<'run> Shared<'run> {
	fn destroy(
		self: &Rc<Self>,
		destructor: fa_ir::FunctionId,
		value: Datum<'run>,
	) -> Result<(), i32> {
		self.destroy_children(vec![self.child(destructor, value)?])
	}

	/// Calls each destructor, then those of the children that it schedules. They stay on a list,
	/// and no activation outlives the visit to one node.
	fn destroy_children(self: &Rc<Self>, mut children: Vec<Child<'run>>) -> Result<(), i32> {
		while let Some(next) = children.pop() {
			let (destructor, value) = next.value.clone();
			let mut frame = Frame::new(self, destructor, vec![Some(value)])?;
			frame.children = children;
			frame.body()?;
			children = std::mem::take(&mut frame.children);
		}
		Ok(())
	}

	fn child(&self, destructor: fa_ir::FunctionId, value: Datum<'run>) -> Result<Child<'run>, i32> {
		let bytes = size_of::<(fa_ir::FunctionId, Datum)>();
		self.run.hold(bytes, || (destructor, value))
	}
}

impl<'run> Frame<'run> {
	fn new(
		shared: &Rc<Shared<'run>>,
		function: fa_ir::FunctionId,
		mut arguments: Vec<Option<Datum<'run>>>,
	) -> Result<Box<Self>, i32> {
		let function = shared.program.function(function);
		let bytes = function.locals.len() * size_of::<Option<Datum>>();
		let memory = shared.run.hold(bytes, || ())?;
		arguments.resize(function.locals.len(), None);
		let frame = Box::new(Frame {
			shared: shared.clone(),
			run: shared.run,
			function,
			locals: Rc::new(RefCell::new(arguments)),
			children: Vec::new(),
			position: Vec::new(),
			callee: None,
			forward: None,
			ending: None,
			_memory: memory,
		});
		frame.verify_arguments()?;
		Ok(frame)
	}

	/// Runs the body, then the destructors of the children that it schedules.
	fn execute(&mut self) -> Result<Flow<'run>, i32> {
		let flow = self.body()?;
		if !matches!(flow, Flow::Waits) {
			(self.shared).destroy_children(std::mem::take(&mut self.children))?;
		}
		Ok(flow)
	}

	/// The flow that ends the body: it completes, returns or fails, never breaks.
	fn body(&mut self) -> Result<Flow<'run>, i32> {
		match self.block(&self.function.body)? {
			Flow::Throw(error) => {
				let errors = self.function.errors.as_ref().expect("validated failure");
				Ok(Flow::Throw(self.project(error, errors)?))
			}
			flow => Ok(flow),
		}
	}

	fn verify_arguments(&self) -> Result<(), i32> {
		for (index, parameter) in self.function.parameters().iter().enumerate() {
			let value = self.locals.borrow()[index]
				.clone()
				.expect("assigned argument");
			let lent = matches!(value, Datum::Live(_)) || value.is_gathered();
			let value = self.project(value, &parameter.value_type)?;
			if !lent {
				self.locals.borrow_mut()[index] = Some(value);
			}
		}
		Ok(())
	}

	/// Project by name and verify the retained fields. An unchanged record
	/// already satisfies its type, since its fields were checked on entry.
	fn project(&self, value: Datum<'run>, expected: &'run Type) -> Result<Datum<'run>, i32> {
		if let Datum::Live(reference) = &value {
			return self.project(self.follow(reference)?, expected);
		}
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
				if shape == *source && !record.value.gathered {
					return Ok(value);
				}
				if !shape.accepts(source) {
					return Err(self.outside(&value, expected));
				}
				if let Type::Array(item, _) = shape {
					let items = record.value.iter().map(|value| match value {
						Datum::Free => Ok((Datum::Free, false)),
						_ => Ok((self.project(value.clone(), item)?, false)),
					});
					let mut items = self.stored(None, items)?;
					let slots = &mut Rc::get_mut(&mut items).expect("a new array").value;
					slots.holes.clone_from(&record.value.holes);
					return Ok(Datum::Record(shape, items));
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
			(Datum::Cell(given, _), Some(target)) if *given == target => (),
			(Datum::Selection(_), Some(Type::Selection(_)))
			| (Datum::Forward(..) | Datum::Closure(..), Some(Type::Function(_)))
			| (Datum::Task(_), Some(Type::Task(_)))
			| (Datum::Observer(_), Some(Type::Observer))
			| (Datum::Source(_), Some(Type::Source))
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
		(self.run).internal_error(format_args!("{reason} (function {name} of {file})"))
	}

	/// A block opens one level of depth, the body of a function included.
	fn block(&mut self, block: &Block) -> Result<Flow<'run>, i32> {
		let depth = self.shared.depth.get();
		if depth == MAXIMUM_DEPTH {
			return Err(self.run.stop(STACK_OVERFLOW));
		}
		// An empty loop still takes one step per iteration.
		self.run.take_steps(block.statements.len().max(1))?;
		self.shared.depth.set(depth + 1);
		let start = self.position.pop().unwrap_or(0);
		let mut registered = start;
		let mut end = self.ending.take();
		if end.is_none() {
			for (index, statement) in (start..).zip(&block.statements[start..]) {
				if matches!(statement, Statement::Defer { .. } | Statement::DeferDrain) {
					registered = index + 1;
					continue;
				}
				let flow = self.statement(statement)?;
				if let Flow::Completed = flow {
					continue;
				}
				// A block that waits has not ended: nothing is destroyed.
				if let Flow::Waits = flow {
					self.position.push(index);
					registered = 0;
				}
				end = Some(flow);
				break;
			}
		}
		let mut flow = end.unwrap_or(Flow::Completed);
		if registered != 0 {
			flow = self.cleanup(&block.statements[..registered], flow)?;
		}
		self.shared.depth.set(depth);
		Ok(flow)
	}

	/// Gives the flow that ends the block, unless the cleanup has to wait.
	fn cleanup(&mut self, statements: &[Statement], flow: Flow<'run>) -> Result<Flow<'run>, i32> {
		for (index, statement) in statements.iter().enumerate().rev() {
			match statement {
				Statement::Defer { local, destructor } => {
					self.drop_local(*local, Some(*destructor), true)?;
				}
				Statement::DeferDrain => {
					self.shared.run_pending()?;
					if self.waits_for_detached_tasks() {
						self.position.push(index + 1);
						self.ending = Some(flow);
						return Ok(Flow::Waits);
					}
				}
				_ => {}
			}
		}
		Ok(flow)
	}

	/// Only a call or a nested block can wait. The large temporaries of the other statements stay
	/// off the recursive path.
	fn statement(&mut self, statement: &Statement) -> Result<Flow<'run>, i32> {
		if let Some(call) = statement.call() {
			let flow = self.call(call)?;
			return self.receive(statement, flow);
		}
		match statement {
			Statement::If { .. } | Statement::Loop { .. } | Statement::Catch { .. } => {
				self.nested(statement)
			}
			Statement::Finalize { place, destructor } => self.finalize(place, *destructor),
			Statement::Drop {
				local,
				destructor,
				conditional,
			} => self.drop_local(*local, *destructor, *conditional),
			_ => self.step(statement),
		}
	}

	fn nested(&mut self, statement: &Statement) -> Result<Flow<'run>, i32> {
		match statement {
			Statement::If {
				condition,
				then_block,
				else_block,
			} => {
				let holds = match self.position.pop() {
					Some(branch) => branch == 0,
					None => boolean(&self.read(condition)?),
				};
				let flow = self.block(if holds { then_block } else { else_block });
				self.branch(flow, usize::from(!holds))
			}
			Statement::Loop { label, body, .. } => loop {
				match self.block(body)? {
					Flow::Completed => {}
					Flow::Continue(target) if target == *label => {}
					Flow::Break(target) if target == *label => return Ok(Flow::Completed),
					flow => return Ok(flow),
				}
			},
			Statement::Catch {
				body,
				error,
				handler,
			} => {
				if self.position.pop().unwrap_or(0) == 0 {
					let flow = self.block(body);
					let Ok(Flow::Throw(value)) = flow else {
						return self.branch(flow, 0);
					};
					let error_type = &self.function.local(*error).value_type;
					self.set(*error, Some(self.project(value, error_type)?));
				}
				let flow = self.block(handler);
				self.branch(flow, 1)
			}
			_ => unreachable!("a statement without blocks"),
		}
	}

	/// Notes which block of a statement waits.
	fn branch(&mut self, flow: Result<Flow<'run>, i32>, branch: usize) -> Result<Flow<'run>, i32> {
		if let Ok(Flow::Waits) = flow {
			self.position.push(branch);
		}
		flow
	}

	/// A failed call leaves its destination untouched. Its arguments can
	/// already have transferred ownership to the callee.
	fn receive(&self, statement: &Statement, flow: Flow<'run>) -> Result<Flow<'run>, i32> {
		let value = match flow {
			Flow::Return(Some(value)) => value,
			Flow::Return(None) => return Ok(Flow::Completed),
			flow => return Ok(flow),
		};
		match statement {
			Statement::Declare { local, .. } => self.keep(&Place::from(*local), value)?,
			Statement::Assign { place, .. } => self.keep(place, value)?,
			_ => {}
		}
		Ok(Flow::Completed)
	}

	fn keep(&self, place: &Place, value: Datum<'run>) -> Result<(), i32> {
		let target = place.value_type(self.function).expect("validated place");
		self.commit(place, self.project(value, target)?)
	}

	/// Runs a statement without a call or a block of its own.
	fn step(&mut self, statement: &Statement) -> Result<Flow<'run>, i32> {
		match statement {
			Statement::Read(path) => self.read_source(path)?,
			Statement::Change(path) => self.change_source(path)?,
			Statement::Declare { local, value: None } => self.set(*local, None),
			Statement::Declare {
				local,
				value: Some(Value::Module(id)),
			} if self.function.local(*local).ownership == fa_ir::Ownership::Mutable => {
				self.set(*local, Some(Datum::Live(self.module(*id)?)));
			}
			Statement::Declare {
				local,
				value: Some(value),
			} => {
				self.store(&Place::from(*local), value)?;
				if self.function.local(*local).is_static {
					let value = self.load(&Place::from(*local))?;
					self.set(*local, Some(Datum::Live(Rc::new(Reference::to(value)))));
				}
			}
			Statement::Assign { place, value } => self.store(place, value)?,
			Statement::Start(start) => {
				match start.is_action {
					true => self.send(start)?,
					false => self.start(start, true)?,
				};
				self.release_moves(&start.arguments)?;
			}
			Statement::Expose { local, module } => self.expose(*local, *module)?,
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
				if present {
					self.borrow(*local, place)?;
				} else {
					self.clear_reference(*local)?;
				}
			}
			Statement::ClearReference(local) => self.clear_reference(*local)?,
			Statement::Resolve {
				local,
				owner,
				selection,
				..
			} => self.resolve_selection(*local, owner, selection)?,
			Statement::Defer { .. } | Statement::DeferDrain => {
				unreachable!("registered by the enclosing block")
			}
			Statement::Finalize { .. }
			| Statement::Drop { .. }
			| Statement::Call(_)
			| Statement::If { .. }
			| Statement::Loop { .. }
			| Statement::Catch { .. } => unreachable!("handled above"),
			Statement::DeferChild { place, destructor } => {
				let child = self.load(place)?;
				if !matches!(child, Datum::None) {
					self.children.push(self.shared.child(*destructor, child)?);
				}
			}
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
		}
		Ok(Flow::Completed)
	}

	fn finalize(&self, place: &Place, destructor: fa_ir::FunctionId) -> Result<Flow<'run>, i32> {
		if place.path.is_empty()
			&& self.function.local(place.local).ownership == fa_ir::Ownership::Owned
		{
			return self.drop_local(place.local, Some(destructor), true);
		}
		let value = self.load(place)?;
		if !matches!(value, Datum::None) {
			self.shared.destroy(destructor, value)?;
		}
		Ok(Flow::Completed)
	}

	fn drop_local(
		&self,
		local: LocalId,
		destructor: Option<fa_ir::FunctionId>,
		conditional: bool,
	) -> Result<Flow<'run>, i32> {
		if conditional && !self.is_assigned(local) {
			return Ok(Flow::Completed);
		}
		if let Some(id) = destructor {
			self.shared.destroy(id, self.load(&local.into())?)?;
		}
		self.set(local, None);
		Ok(Flow::Completed)
	}

	fn store(&self, place: &Place, value: &Value) -> Result<(), i32> {
		let target = place.value_type(self.function).expect("validated place");
		let result = match value {
			Value::Start(start) if start.is_action => Datum::Task(self.send(start)?),
			Value::Start(start) => Datum::Task(self.start(start, false)?),
			Value::Use(operand) if self.is_view(place) => {
				self.project(self.read(operand)?, target)?
			}
			value => self.evaluate(target, value)?,
		};
		self.release_moves(value.inputs())?;
		self.commit(place, result)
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
			return Err(self.outside_items(index, length, container, items));
		}
		Ok(index.as_usize())
	}

	fn outside_items(
		&self,
		index: impl Display,
		length: usize,
		container: &str,
		items: &str,
	) -> i32 {
		self.internal_error(format_args!(
			"index {index} is outside {container} of {length} {items}"
		))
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
				Datum::Forward(Rc::as_ptr(&self.locals), Rc::new(self.load(place)?))
			}
			Operand::Place(place)
			| Operand::Copy(place)
			| Operand::Move(place)
			| Operand::Borrow(place) => self.load(place)?,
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
			.ok_or_else(|| self.run.stop(OUT_OF_MEMORY))?;
		let count = values.len();
		let mut fields = self.run.hold(bytes, || Slots {
			values: Vec::with_capacity(count),
			defaults: None,
			gathered: false,
			holes: Holes::default(),
		})?;
		for (index, value) in values.enumerate() {
			let (value, defaulted) = value?;
			if defaulted {
				if fields.value.defaults.is_none() {
					if !fields.meter.resize(bytes, bytes + count) {
						return Err(self.run.stop(OUT_OF_MEMORY));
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
			let (field, defaulted) = self.load_field(place)?;
			return Ok((self.project(field, target)?, defaulted));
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
			.map_err(|_| self.run.stop(OUT_OF_MEMORY))?;
		self.text(length.0, || {
			let mut text = Units(Vec::with_capacity(length.0));
			shown.print(&mut text).unwrap();
			text.0
		})
	}

	fn call(&mut self, call: &Call) -> Result<Flow<'run>, i32> {
		let mut frame = match (self.callee.take(), call.callee) {
			(Some(waiting), _) => waiting,
			(None, Callee::Builtin(builtin)) if builtin.is_async() => {
				return self.wait(builtin, call);
			}
			(None, Callee::Builtin(builtin)) if builtin.observes() => {
				self.observer_operation(builtin, call)?;
				return Ok(Flow::Completed);
			}
			(None, Callee::Builtin(builtin)) => return self.operate(builtin, call),
			(None, callee) => {
				let (function, captures, forward) = self.target(callee)?;
				let mut frame = self.activate(function, captures, &call.arguments)?;
				frame.forward = forward;
				self.release_moves(&call.arguments)?;
				frame
			}
		};
		let outcome = if call.blocks {
			self.without_waiting(|| frame.execute())?
		} else {
			frame.execute()?
		};
		Ok(match (outcome, frame.forward) {
			(Flow::Waits, _) => {
				self.callee = Some(frame);
				Flow::Waits
			}
			(Flow::Throw(error), Some(scope)) => Flow::Forward(scope, error),
			(Flow::Forward(scope, error), _) if scope == Rc::as_ptr(&self.locals) => {
				Flow::Throw(error)
			}
			(outcome, _) => outcome,
		})
	}

	/// The function that runs, the values that a closure supplies before the arguments, and the
	/// receiver of the extra failures of a forwarded callback.
	fn target(&self, callee: Callee) -> Result<Target<'run>, i32> {
		let local = match callee {
			Callee::Function(function) => return Ok((function, Vec::new(), None)),
			Callee::Indirect(local) => local,
			Callee::Builtin(_) => unreachable!("handled by the call"),
		};
		let mut callback = self.load(&local.into())?;
		let mut forward = None;
		if let Datum::Forward(scope, value) = callback {
			forward = Some(scope);
			callback = Rc::unwrap_or_clone(value);
		}
		let Datum::Closure(function, captures) = callback else {
			unreachable!("validated indirect call")
		};
		let captures = captures.value.iter().cloned().map(Some).collect();
		Ok((function, captures, forward))
	}

	/// The activation of a call, before its body runs.
	fn activate(
		&self,
		function: fa_ir::FunctionId,
		mut values: Vec<Option<Datum<'run>>>,
		arguments: &[Operand],
	) -> Result<Box<Self>, i32> {
		let callee = self.shared.program.function(function);
		for argument in arguments {
			let parameter = &callee.locals[values.len()];
			let is_place =
				parameter.ownership == fa_ir::Ownership::Mutable || parameter.is_followed;
			let value = self.argument(argument, &parameter.value_type, is_place)?;
			values.push(Some(match argument {
				Operand::Constant(_) if is_place => Datum::Live(Rc::new(Reference::to(value))),
				_ => value,
			}));
		}
		Frame::new(&self.shared, function, values)
	}

	fn operate(&self, builtin: Builtin, call: &Call) -> Result<Flow<'run>, i32> {
		if let Some(change) = call.array_change() {
			let result = self.change_array(change)?;
			self.release_moves(&call.arguments)?;
			return Ok(result);
		}
		if !matches!(builtin, Builtin::ConsoleLog | Builtin::ConsoleError) {
			return match builtin {
				Builtin::WorkerRead => Ok(Flow::Return(Some(self.read_worker(call)?))),
				_ => self.task_operation(builtin, call),
			};
		}
		let arguments = call.arguments.iter().map(|argument| self.read(argument));
		let arguments = arguments.collect::<Result<Vec<_>, i32>>()?;
		let line = fmt::from_fn(|formatter| {
			for (index, argument) in arguments.iter().enumerate() {
				let separator = if index == 0 { "" } else { " " };
				write!(formatter, "{separator}{argument}")?;
			}
			Ok(())
		});
		self.run.write(builtin, line)?;
		Ok(Flow::Completed)
	}

	/// The contract of the parameter says whether it reads a value or shares a place.
	fn argument(
		&self,
		argument: &Operand,
		value_type: &'run Type,
		is_place: bool,
	) -> Result<Datum<'run>, i32> {
		match argument {
			Operand::Gather(parts) => self.gather(parts, value_type, is_place),
			Operand::Borrow(place) | Operand::Place(place) if is_place => {
				self.lend(place, value_type)
			}
			_ => self.read(argument),
		}
	}

	/// A variadic list borrows its arguments in order. Projection happens
	/// separately for each item, so a spread can contain wider records.
	fn gather(
		&self,
		parts: &[fa_ir::VariadicItem],
		ty: &'run Type,
		is_place: bool,
	) -> Result<Datum<'run>, i32> {
		let (list, item) = ty.array().expect("checked variadic type");
		let mut values = Vec::new();
		for part in parts {
			let value = self.load(&part.place)?;
			let mut push = |place: &Place, value| {
				values.push(if is_place {
					self.lend(place, item)?
				} else {
					self.project(value, item)?
				});
				Ok::<_, i32>(())
			};
			if !part.spread {
				push(&part.place, value)?;
				continue;
			}
			let Datum::Record(_, fields) = value else {
				return Err(self.outside(&value, ty));
			};
			let slots = fields.value.iter().enumerate();
			for (index, value) in slots.filter(|(_, value)| !matches!(value, Datum::Free)) {
				let mut place = part.place.clone();
				let index = Constant::Integer((index as i64).into());
				place.path.push(PathStep::Index(Operand::Constant(index)));
				push(&place, value.clone())?;
			}
		}
		let values = values.into_iter().map(|value| Ok((value, false)));
		let mut items = self.stored(None, values)?;
		Rc::get_mut(&mut items).expect("a new list").value.gathered = is_place;
		Ok(Datum::Record(list.value_type, items))
	}

	fn change_array(&self, change: ArrayChange) -> Result<Flow<'run>, i32> {
		use Builtin::*;
		let ArrayChange {
			method,
			place,
			indices,
			value,
		} = change;
		if method == ArrayReserve {
			return Ok(Flow::Completed);
		}
		let (shape, item) = place
			.value_type(self.function)
			.and_then(Type::sequence)
			.expect("validated array");
		let (reference, length) = self.designate(place, |array| {
			Ok(self.aggregate(array, shape.value_type)?.1.len())
		})?;
		if matches!(method, ArraySort | ArrayReverse | ArraySwap) {
			let part = reference.view.clone().unwrap_or(0..length);
			let bounds = match indices {
				[left, right] => Some((
					self.array_index(left, part.len(), false)?,
					self.array_index(right, part.len(), false)?,
				)),
				_ => None,
			};
			return self.change_items(&reference, |items| {
				let items = &mut items.value[part];
				match (method, bounds) {
					(_, Some((left, right))) => items.swap(left, right),
					(ArrayReverse, _) => items.reverse(),
					_ => items.sort_by(Datum::natural_order),
				}
				Ok(Flow::Completed)
			});
		}
		if reference.view.is_some() {
			return Err(self.internal_error("a mutable view changed length"));
		}
		if method == ArrayAppend {
			let source = self.read(value.expect("validated change"))?;
			return self.append(&reference, &source, item, shape.value_type.is_pool());
		}
		if shape.value_type.is_pool() {
			let value = value.map(|operand| self.read_as(operand, item));
			let slot = indices
				.first()
				.map(|slot| self.array_index(slot, length, false));
			return self.change_pool(&reference, method, slot.transpose()?, value.transpose()?);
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
		self.change_items(&reference, |items| {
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
				return Err(self.run.stop(OUT_OF_MEMORY));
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
		})
	}

	/// Adds the items of a collection to an array or a pool.
	fn append(
		&self,
		reference: &places::Reference<'run>,
		source: &Datum<'run>,
		item: &'run Type,
		is_pool: bool,
	) -> Result<Flow<'run>, i32> {
		let Datum::Record(_, source) = source else {
			unreachable!("validated change");
		};
		let given = source.value.iter();
		let given = given.filter(|value| !matches!(value, Datum::Free));
		let given = given.map(|value| self.project(value.clone(), item));
		let given = given.collect::<Result<Vec<_>, i32>>()?;
		if is_pool {
			for value in given {
				self.change_pool(reference, Builtin::PoolAdd, None, Some(value))?;
			}
			return Ok(Flow::Completed);
		}
		self.change_items(reference, |items| {
			let bytes = (items.value.len() + given.len()) * size_of::<Datum>();
			if !items.meter.resize(items.bytes, bytes) {
				return Err(self.run.stop(OUT_OF_MEMORY));
			}
			items.bytes = bytes;
			items.value.extend(given);
			Ok(Flow::Completed)
		})
	}

	/// Fills a slot of a pool, or frees one.
	fn change_pool(
		&self,
		reference: &places::Reference<'run>,
		method: Builtin,
		slot: Option<usize>,
		value: Option<Datum<'run>>,
	) -> Result<Flow<'run>, i32> {
		self.change_items(reference, |items| {
			let Some(value) = value else {
				let slot = slot.expect("validated change");
				let removed = std::mem::replace(&mut items.value[slot], Datum::Free);
				if matches!(removed, Datum::Free) {
					return Err(self.internal_error("the slot is already free"));
				}
				let holes = &mut items.value.holes;
				holes.free.push(slot);
				let count = holes.departures.len().max(slot + 1);
				holes.departures.resize(count, 0);
				holes.departures[slot] += 1;
				return Ok(match method {
					Builtin::ArrayTake => Flow::Return(Some(removed)),
					_ => Flow::Completed,
				});
			};
			let slot = items.value.holes.free.pop().unwrap_or(items.value.len());
			if slot == items.value.len() {
				let bytes = items.bytes + size_of::<Datum>();
				if !items.meter.resize(items.bytes, bytes) {
					return Err(self.run.stop(OUT_OF_MEMORY));
				}
				items.bytes = bytes;
				items.value.push(value);
			} else {
				items.value[slot] = value;
			}
			let slot = Datum::Integer((slot as i128).into(), None);
			Ok(Flow::Return(Some(slot)))
		})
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
			Value::Observer => self.observer()?,
			Value::Source(Option::None) => self.new_source()?,
			Value::Source(Some(path)) => self.part_of_source(path)?,
			Value::SourceAmong(places) => self.source_among(places)?,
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
				let reference = self.module(*id)?;
				self.project(self.follow(&reference)?, target)?
			}
			Value::Closure(id, captures) => {
				let parameters = self.shared.program.function(*id).parameters();
				let captured = captures.iter().zip(parameters).map(|(operand, parameter)| {
					let mut value = self.read_as(operand, &parameter.value_type)?;
					if let Operand::Borrow(place) = operand {
						value = self.lend(place, &parameter.value_type)?;
					}
					Ok((value, false))
				});
				Closure(*id, self.stored(Option::None, captured)?)
			}
			Value::Slice(operands) => self.slice(target, operands)?,
			Value::Transform(operation, operands) => {
				self.transform(target, *operation, operands)?
			}
			Value::Record(_)
				if let Some(cell @ Type::Cell(_)) =
					target.contents().map(|cell| cell.value_type) =>
			{
				let (shape, operands) = value.constructor(target).expect("validated constructor");
				let contents = self.read_as(&operands[0], &shape.fields[0].value_type)?;
				self.run.has_shared.set(true);
				let contents = Rc::new(Reference::to(contents));
				self.shared.open_worker(cell, &contents);
				Cell(cell, contents)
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
			Value::Call(_) | Value::Start(_) => unreachable!("handled by the statement"),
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
				(Length(reason), Record(_, items)) => {
					let free = match reason {
						LengthUse::Walk => 0,
						_ => items.value.holes.free.len(),
					};
					let count = items.value.len() - free;
					self.integer_result(target, (count as i128).into(), overflow)?
				}
				(Length(_), Text(text)) => {
					self.integer_result(target, (text.value.len() as i128).into(), overflow)?
				}
				(Not, Boolean(value)) => Boolean(!value),
				(ToFloat, Big(number)) => {
					self.float_result(target, big_integers::to_float(&number.value))?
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
				(ToBigInt, Integer(value, _)) => {
					self.big_value(128, || big_integers::from_integer(value))?
				}
				(ToBigInt, Rounded(_)) => return Err(self.run.stop(OUTSIDE_PROOF)),
				(ToInteger, Big(number)) => {
					let Some(value) = big_integers::to_integer(&number.value) else {
						return Err(self.outside(&Big(number), target));
					};
					self.project(Integer(value, Option::None), target)?
				}
				(ToInteger, Float(value, _)) => {
					if !value.is_finite() || value.fract() != 0.0 {
						return Err(self.internal_error(format_args!(
							"{} is not a finite whole number",
							floats::text(value)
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
				if *operator == IsLive {
					let Record(_, slots) = self.read(left)? else {
						unreachable!("validated pool")
					};
					let slot = self.array_index(right, slots.value.len(), false)?;
					return Ok(Boolean(!matches!(slots.value[slot], Free)));
				}
				if *operator == Departures {
					let Record(_, slots) = self.read(left)? else {
						unreachable!("validated pool")
					};
					let slot = self.array_index(right, slots.value.len(), false)?;
					let count = slots.value.holes.departures.get(slot).copied();
					let count = count.unwrap_or_default() as i128;
					return self.integer_result(target, count.into(), overflow);
				}
				if *operator == SlotOf {
					let [pool, item] = [left, right].map(|side| side.place().expect("validated"));
					return self.integer_result(target, self.slot_of(pool, item)?.into(), overflow);
				}
				let operands = [left, right];
				let (left, right) = (self.read(left)?, self.read(right)?);
				match (operator, left, right) {
					(FlagUnion, Flags(left, paths), Flags(right, _)) => Flags(left | right, paths),
					(FlagDifference, Flags(left, paths), Flags(right, _)) => {
						Flags(left & !right, paths)
					}
					(FlagSubset, Flags(left, _), Flags(right, _)) => Boolean(left & right == left),
					(Equal | NotEqual, left, right) => {
						let members =
							!(operands.iter()).any(|side| self.has_both_numeric_kinds(side));
						let equal = Datum::equal((&left, &right, members), false);
						Boolean(equal == (*operator == Equal))
					}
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
							.map_err(|_| self.run.stop(OUT_OF_MEMORY))?;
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
						Boolean(text::position(&text.value, &search.value, false).is_some())
					}
					(IndexOf | LastIndexOf, Text(text), Text(search)) => {
						match text::position(&text.value, &search.value, *operator == LastIndexOf) {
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
	fn parse_number(&self, operator: UnaryOperator, units: &[u16]) -> Result<Datum<'run>, i32> {
		if units.iter().any(|&unit| unit > 127) {
			return Ok(Datum::None);
		}
		let bytes = self.run.hold(units.len(), || {
			units.iter().map(|&u| u as u8).collect::<Vec<_>>()
		})?;
		let text = std::str::from_utf8(&bytes.value).expect("ASCII");
		if operator == UnaryOperator::ParseFloat {
			return Ok(match floats::parse(text) {
				Some(value) => Datum::Float(value, FloatFormat::Double),
				None => Datum::None,
			});
		}
		if !big_integers::is_decimal(text) {
			return Ok(Datum::None);
		}
		// Each decimal digit needs at most four bits.
		self.big_value(4 * text.len() as u64, || big_integers::parse(text))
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
		if let Some(reason) = operator.invalid_big_operand(right) {
			return Err(self.internal_error(reason));
		}
		let operator = (operator.arithmetic()).expect("validated big integer arithmetic");
		let bits = big_integers::largest_size(operator, left, right);
		self.big_value(bits, || big_integers::compute(operator, left, right))
	}

	fn has_both_numeric_kinds(&self, operand: &Operand) -> bool {
		let place = operand.place();
		let value_type = place.and_then(|place| place.value_type(self.function));
		value_type.is_some_and(Type::both_numeric_kinds)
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
		let exact = |operator: Operator| {
			(operator.exact(left, right)).map_err(|beyond| self.overflow(beyond, overflow))
		};
		Ok(match operator {
			Add => exact(Operator::Add)?,
			Subtract => exact(Operator::Subtract)?,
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
			Multiply if *overflow == Overflow::Wrap => {
				integers::modular_product(left, right, range.maximum - range.minimum + 1)
			}
			Power if *overflow == Overflow::Wrap => {
				integers::modular_power(left, right, range.maximum - range.minimum + 1)
			}
			// For a clamp or an optional result, the side of any overflow
			// beyond all supported ranges is enough to decide the result.
			Multiply if matches!(overflow, Overflow::Saturate | Overflow::None) => {
				left.saturating_mul(right)
			}
			Power if matches!(overflow, Overflow::Saturate | Overflow::None) => {
				integers::saturating_power(left, right)
			}
			Multiply => exact(Operator::Multiply)?,
			FloorDivide => exact(Operator::FloorDivide)?,
			FloorRemainder => exact(Operator::FloorRemainder)?,
			Power => exact(Operator::Power)?,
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
		FloorRemainder => floats::floor_division(left, right).1,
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
		FloorDivide => integers::floor_divide(left, right).as_f64(),
		FloorRemainder => (left - integers::floor_divide(left, right) * right).as_f64(),
		Power => {
			let exponent = right.min(1024 + right % 2);
			number_operation(operator, left.as_f64(), exponent.as_f64())
		}
		_ => unreachable!("integer arithmetic"),
	}
}

fn float_operation(operator: BinaryOperator, left: f64, right: f64) -> f64 {
	use BinaryOperator::*;
	match operator {
		Add => left + right,
		Subtract => left - right,
		Multiply => left * right,
		Divide => left / right,
		FloorDivide => floats::floor_division(left, right).0,
		FloorRemainder => floats::floor_division(left, right).1,
		Power => floats::power(left, right, f64::powf),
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
fn float_function<'run>(function: fa_ir::FloatFunction, value: f64) -> Datum<'run> {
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

fn boolean(value: &Datum) -> bool {
	let Datum::Boolean(value) = value else {
		unreachable!()
	};
	*value
}
