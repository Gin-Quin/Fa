//! Let the compiler inspect an exported value while the interpreter's
//! storage is alive. Arrays and records may share arbitrarily large parts.

use std::io::{self, Write};

use fa_ir::{Integer, Program, Type};

use crate::{Datum, Entry, execute};

/// Evaluate a program checked by `fa_ir::validate_for_evaluation`.
pub fn evaluate<T: Send>(
	program: &Program,
	errors: &mut (dyn Write + Send),
	read: impl FnOnce(Evaluated<'_>) -> T + Send,
) -> Result<T, i32> {
	execute(
		program,
		Entry::Evaluation,
		&mut io::sink(),
		errors,
		|value| read(Evaluated(value.expect("validated evaluation result"))),
	)
}

/// A borrowed value of the exported configuration.
#[derive(Clone, Copy)]
pub struct Evaluated<'a>(&'a Datum<'a>);

impl<'a> Evaluated<'a> {
	/// Fields supplied by the program, excluding implicit configuration defaults.
	pub fn fields(self) -> Option<impl Iterator<Item = (&'a str, Self)>> {
		let Datum::Record(Type::Record(fields), items) = self.0 else {
			return None;
		};
		Some(
			fields
				.iter()
				.zip(items.value.iter())
				.enumerate()
				.filter(|(index, _)| !items.value.is_default(*index))
				.map(|(_, (field, item))| (field.name.as_str(), Self(item))),
		)
	}

	pub fn items(self) -> Option<impl Iterator<Item = Self>> {
		let Datum::Record(Type::Array(..), items) = self.0 else {
			return None;
		};
		Some(items.value.iter().map(Self))
	}

	pub fn text(self) -> Option<String> {
		match self.0 {
			Datum::Text(text) => Some(String::from_utf16_lossy(&text.value)),
			_ => None,
		}
	}

	pub fn integer(self) -> Option<Integer> {
		match self.0 {
			Datum::Integer(n, _) => Some(*n),
			_ => None,
		}
	}

	pub fn boolean(self) -> Option<bool> {
		match self.0 {
			Datum::Boolean(value) => Some(*value),
			_ => None,
		}
	}

	pub fn is_none(self) -> bool {
		matches!(self.0, Datum::None)
	}
}
