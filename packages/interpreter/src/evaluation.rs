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
pub struct Evaluated<'a>(&'a (dyn Export + 'a));

/// Hides the lifetime of the run, which a value cannot shorten: it can designate a storage.
trait Export {
	fn exported(&self) -> Exported<'_>;
}

enum Exported<'a> {
	Fields(Vec<(&'a str, Evaluated<'a>)>),
	Items(Vec<Evaluated<'a>>),
	Text(&'a [u16]),
	Integer(Integer),
	Boolean(bool),
	None,
	Other,
}

impl Export for Datum<'_> {
	fn exported(&self) -> Exported<'_> {
		match self {
			Datum::Record(Type::Record(fields), items) => {
				let written = (fields.iter().zip(items.value.iter()).enumerate())
					.filter(|(index, _)| !items.value.is_default(*index))
					.map(|(_, (field, item))| (field.name.as_str(), Evaluated(item)));
				Exported::Fields(written.collect())
			}
			Datum::Record(Type::Array(..), items) => {
				Exported::Items(items.value.iter().map(|item| Evaluated(item)).collect())
			}
			Datum::Text(text) => Exported::Text(&text.value),
			Datum::Integer(n, _) => Exported::Integer(*n),
			Datum::Boolean(value) => Exported::Boolean(*value),
			Datum::None => Exported::None,
			_ => Exported::Other,
		}
	}
}

impl<'a> Evaluated<'a> {
	/// Fields supplied by the program, excluding implicit configuration defaults.
	pub fn fields(self) -> Option<impl Iterator<Item = (&'a str, Self)>> {
		match self.0.exported() {
			Exported::Fields(fields) => Some(fields.into_iter()),
			_ => None,
		}
	}

	pub fn items(self) -> Option<impl Iterator<Item = Self>> {
		match self.0.exported() {
			Exported::Items(items) => Some(items.into_iter()),
			_ => None,
		}
	}

	pub fn text(self) -> Option<String> {
		match self.0.exported() {
			Exported::Text(text) => Some(String::from_utf16_lossy(text)),
			_ => None,
		}
	}

	pub fn integer(self) -> Option<Integer> {
		match self.0.exported() {
			Exported::Integer(value) => Some(value),
			_ => None,
		}
	}

	pub fn boolean(self) -> Option<bool> {
		match self.0.exported() {
			Exported::Boolean(value) => Some(value),
			_ => None,
		}
	}

	pub fn is_none(self) -> bool {
		matches!(self.0.exported(), Exported::None)
	}
}
