//! Let the compiler inspect an exported value while the interpreter's
//! storage is alive. Arrays and records may share arbitrarily large parts.

use std::io::{self, Write};

use fa_ir::{BigInt, Integer, Program, Type};

use crate::{Datum, Entry, OUT_OF_MEMORY, STACK_OVERFLOW, STEP_LIMIT, execute};

/// Evaluate a program checked by `fa_ir::validate_for_evaluation`.
pub fn evaluate<T: Send>(
	program: &Program,
	errors: &mut (dyn Write + Send),
	read: impl FnOnce(Evaluated<'_>) -> T + Send,
) -> Result<T, i32> {
	execute(
		program,
		Entry::Evaluation(None),
		&mut io::sink(),
		errors,
		|value| read(Evaluated(value.expect("validated evaluation result"))),
	)
}

/// Why the code that the compiler runs gives no value, with the message.
pub enum Failure {
	Thrown(String),
	Stopped(String),
	/// It takes too many steps, too many nested calls or too much memory.
	Limit(&'static str),
}

/// Runs a test of a program that computes values for the compiler. `read` receives nothing when
/// the function gives no value.
pub fn evaluate_test<T: Send>(
	program: &Program,
	index: usize,
	read: impl FnOnce(Option<Evaluated<'_>>) -> T + Send,
) -> Result<T, Failure> {
	let mut errors = Vec::new();
	let entry = Entry::Evaluation(Some(index));
	let read = |value: Option<&Datum>| read(value.map(|value| Evaluated(value)));
	execute(program, entry, &mut io::sink(), &mut errors, read).map_err(|_| {
		let message = String::from_utf8_lossy(&errors);
		// The place of a stop is on a second line.
		let message = message.trim_end().replace("\n  at ", " at ");
		if let Some(error) = message.strip_prefix("error: ") {
			return Failure::Thrown(error.to_owned());
		}
		let message = message
			.strip_prefix("stop: ")
			.unwrap_or(&message)
			.to_owned();
		let limits = [
			(STEP_LIMIT, "100 million steps"),
			(OUT_OF_MEMORY, "the memory that it can use"),
			(STACK_OVERFLOW, "the number of nested calls"),
		];
		match limits.iter().find(|(limit, _)| *limit == message) {
			Some((_, limit)) => Failure::Limit(limit),
			None => Failure::Stopped(message),
		}
	})
}

/// A value that the compiler keeps, whatever its type.
pub enum Evaluation<'a> {
	None,
	Boolean(bool),
	Integer(Integer),
	BigInteger(&'a BigInt),
	Float(f64),
	Text(&'a [u16]),
	Flags(u128),
	/// The items of a collection of this type.
	Items(&'a Type, Vec<Evaluated<'a>>),
	/// The fields of an object, and whether the program writes each one.
	Fields(Vec<(&'a str, Evaluated<'a>, bool)>),
	/// A member of a named union, by its name in the IR.
	Member(&'a str, Option<Evaluated<'a>>),
}

/// A borrowed value of the exported configuration.
#[derive(Clone, Copy)]
pub struct Evaluated<'a>(&'a (dyn Export + 'a));

/// Hides the lifetime of the run, which a value cannot shorten: it can designate a storage.
trait Export {
	fn evaluation(&self) -> Option<Evaluation<'_>>;
}

impl Export for Datum<'_> {
	fn evaluation(&self) -> Option<Evaluation<'_>> {
		Some(match self {
			Datum::None => Evaluation::None,
			Datum::Boolean(value) => Evaluation::Boolean(*value),
			Datum::Integer(number, _) => Evaluation::Integer(*number),
			Datum::Big(number) => Evaluation::BigInteger(&number.value),
			Datum::Float(number, _) => Evaluation::Float(*number),
			Datum::Text(text) => Evaluation::Text(&text.value),
			Datum::Flags(bits, _) => Evaluation::Flags(*bits),
			Datum::Record(ty, items) => {
				let written = &items.value;
				let live = written.iter().filter(|item| !matches!(item, Datum::Free));
				let mut items = live.map(|item| Evaluated(item));
				match ty {
					Type::Record(fields) => {
						let fields = fields.iter().zip(items).enumerate();
						let fields = fields.map(|(index, (field, item))| {
							(field.name.as_str(), item, !written.is_default(index))
						});
						Evaluation::Fields(fields.collect())
					}
					Type::Tagged(member) => Evaluation::Member(&member.tag, items.next()),
					_ => Evaluation::Items(ty, items.collect()),
				}
			}
			_ => return None,
		})
	}
}

impl<'a> Evaluated<'a> {
	/// Gives nothing for what is not data.
	pub fn evaluation(self) -> Option<Evaluation<'a>> {
		self.0.evaluation()
	}

	/// Fields supplied by the program, excluding implicit configuration defaults.
	pub fn fields(self) -> Option<impl Iterator<Item = (&'a str, Self)>> {
		let Evaluation::Fields(fields) = self.evaluation()? else {
			return None;
		};
		let written = fields.into_iter().filter(|(.., is_written)| *is_written);
		Some(written.map(|(name, value, _)| (name, value)))
	}

	pub fn items(self) -> Option<impl Iterator<Item = Self>> {
		match self.evaluation()? {
			Evaluation::Items(Type::Array(..), items) => Some(items.into_iter()),
			_ => None,
		}
	}

	pub fn text(self) -> Option<String> {
		match self.evaluation()? {
			Evaluation::Text(text) => Some(String::from_utf16_lossy(text)),
			_ => None,
		}
	}

	pub fn integer(self) -> Option<Integer> {
		match self.evaluation()? {
			Evaluation::Integer(value) => Some(value),
			_ => None,
		}
	}

	pub fn boolean(self) -> Option<bool> {
		match self.evaluation()? {
			Evaluation::Boolean(value) => Some(value),
			_ => None,
		}
	}

	pub fn is_none(self) -> bool {
		matches!(self.evaluation(), Some(Evaluation::None))
	}
}
