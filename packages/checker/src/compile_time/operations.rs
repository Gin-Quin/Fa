//! The operations that only exist while compiling, like `@readFile("notes.txt")`.

use fa_parser::SourceSpan;

use super::{Constant, Data, Read};
use crate::check::Checker;
use crate::checked::Type;
use crate::codes;
use crate::generics::Argument;
use crate::scopes::{Body, ReturnRule};
use crate::syntax::{self, View};
use crate::values::Wants;

impl<'tree> Checker<'tree> {
	/// The value of the call when it names one of them, or else nothing. A declaration of the
	/// program hides them.
	pub(super) fn operation(
		&mut self,
		index: usize,
		wants: Wants,
		key: u64,
	) -> Option<Option<Constant>> {
		let View::Call { callee, arguments } = syntax::view(self.tree, index) else {
			return None;
		};
		let name = self.text(syntax::identifier(self.tree, callee)?);
		if self.modules.has_binding(name) {
			return None;
		}
		if name == "import" {
			self.later(syntax::later("`@import`", 7), self.span(index));
			return Some(None);
		}
		if !matches!(
			name,
			"readFile" | "readDirectory" | "typeToString" | "typeToSchema" | "parseJson"
		) {
			return None;
		}
		self.compile_time.is_used = true;
		let &[argument] = arguments else {
			let message = format!("`@{name}` takes one argument");
			let code = match arguments {
				[] => codes::MISSING_ARGUMENT,
				_ => codes::TOO_MANY_ARGUMENTS,
			};
			self.error(code, message, self.span(index));
			return Some(None);
		};
		Some(match name {
			"typeToString" => self.type_to_string(argument),
			"typeToSchema" => self.type_to_schema(argument),
			"parseJson" => self.parse_json(argument, wants, self.span(index), key),
			_ => self.read_path(argument, name == "readDirectory", key),
		})
	}

	fn read_path(&mut self, index: usize, is_directory: bool, key: u64) -> Option<Constant> {
		let path = self.computed(None, index, Wants::Type(Type::String))?;
		let Data::String(path) = &path.data else {
			return None;
		};
		let ty = match is_directory {
			true => {
				let entry = self.prelude_type("DirectoryEntry", self.span(index))?;
				self.types.array(entry)
			}
			false => Type::String,
		};
		let file = self.tree.source_map.file_index(self.span(index).start);
		let read = Read {
			file: self.modules.position(file),
			path: path.clone(),
			is_directory,
		};
		self.answered(ty, self.span(index), key, |checker| {
			checker.compile_time.reads.push((key, read));
		})
	}

	/// The library has the functions that read the text, with the expected type or with the one
	/// that the text shows.
	fn parse_json(
		&mut self,
		text: usize,
		wants: Wants,
		span: SourceSpan,
		key: u64,
	) -> Option<Constant> {
		let text = self.computed(None, text, Wants::Type(Type::String))?;
		let text = Argument::Constant(text);
		let (name, arguments) = match wants.value() {
			Wants::Type(expected) => ("parsedAs", vec![Argument::Type(expected), text]),
			_ => ("parsed", vec![text]),
		};
		let mut body = Body::new(ReturnRule::Constant);
		let value = self.library_call(&mut body, name, arguments, &[], span)?;
		self.answer(body, value, key)
	}
}
