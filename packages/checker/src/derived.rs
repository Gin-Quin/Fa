//! The functions that the compiler writes in Fa, one for each type that needs it. The library
//! calls them with `@derivedRead<Value>(…)` and `@derivedWrite<Value>(…)`.
//!
//! The text of a function depends on the shape of its type, and its generic parameters receive the
//! types inside it. The check gives the texts that it misses to the driver, which adds them to a
//! file of the library, and starts again: see `design/derived-code.md`.

mod reading;
mod writing;

use fa_parser::SourceSpan;
use rustc_hash::FxHashMap;

use crate::check::Checker;
use crate::checked::{EnumerationId, Field, Type};
use crate::codes;
use crate::generics::Argument;
use crate::identity::identity;
use crate::names::Home;
use crate::scopes::Body;
use crate::syntax;
use crate::values::Value;

/// What the function does with a value of its type.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Derived {
	Read,
	Write,
}

/// The body of a function, and the types that it names `P0`, `P1`, …
#[derive(Default)]
struct Code {
	text: String,
	parts: Vec<Type>,
	/// The types whose functions the text calls.
	called: Vec<Type>,
}

impl Code {
	/// The name of this type in the text.
	fn part(&mut self, ty: Type) -> String {
		let known = self.parts.iter().position(|&part| part == ty);
		let position = known.unwrap_or_else(|| {
			self.parts.push(ty);
			self.parts.len() - 1
		});
		format!("P{position}")
	}

	/// The name of this type in a call of its function.
	fn called(&mut self, ty: Type) -> String {
		self.called.push(ty);
		self.part(ty)
	}

	fn line(&mut self, line: &str) {
		self.text += line;
		self.text.push('\n');
	}

	/// The function and its name, which the text gives.
	fn function(&self, kind: Derived) -> (String, String) {
		let parts = (0..self.parts.len()).map(|position| format!(", P{position}"));
		let parts: String = parts.collect();
		let signature = match kind {
			Derived::Read => {
				format!("<Value{parts}>(reader: Reader): Value throws JsonProblem mutates reader")
			}
			Derived::Write => {
				format!("<Value{parts}>(writer: Writer, value: Value) mutates writer")
			}
		};
		let name = format!("derived{:x}", identity((&signature, &self.text)));
		let text = format!("\nfunction {name} = {signature} => {{\n{}}}\n", self.text);
		(name, text)
	}
}

/// The name of a function, and the types that its generic parameters receive.
type Function = (String, Vec<Type>);

#[derive(Default)]
pub(crate) struct Functions {
	/// A type without a function has the reason.
	known: FxHashMap<(Derived, Type), Result<Function, String>>,
	/// Those to add to the program: their names and texts.
	pub(crate) missing: Vec<(String, String)>,
}

impl<'tree> Checker<'tree> {
	/// The value of a call of a derived function, or nothing when the code calls something else.
	pub(crate) fn derived_call(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
	) -> Option<Option<Value>> {
		let (name, ty, arguments) = syntax::derived_call(self.tree, index)?;
		let span = self.span(index);
		if !self.modules.is_library(self.modules.file()) {
			let message = format!("Only the standard library can write `{name}`");
			self.error(codes::MISPLACED_MARK, message, span);
			return Some(None);
		}
		self.compile_time.is_used = true;
		let ty = self.written_type(ty, false);
		Some(ty.and_then(|ty| match name {
			"@derivedDefault" => self.field_default(body, ty, *arguments.first()?, span),
			"@derivedRead" => self.call_derived(body, Derived::Read, ty, arguments, span),
			_ => self.call_derived(body, Derived::Write, ty, arguments, span),
		}))
	}

	/// The value that an object receives for a field that its literal leaves out.
	fn field_default(
		&mut self,
		body: &mut Body<'tree>,
		ty: Type,
		name: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let (Type::Object(id), Some(name)) = (ty, syntax::identifier(self.tree, name)) else {
			return None;
		};
		let (_, field) = Field::find(self.types.fields(id), self.text(name))?;
		let (default, value_type) = (field.default?, field.value_type);
		self.initial_value(body, default, value_type, span)
	}

	/// The file of the library has the function once the driver added its text.
	fn call_derived(
		&mut self,
		body: &mut Body<'tree>,
		kind: Derived,
		ty: Type,
		arguments: &'tree [usize],
		span: SourceSpan,
	) -> Option<Value> {
		let is_abstract = |ty| self.abstract_parameter(ty).is_some();
		if self.types.contains_type([ty], is_abstract) {
			return None;
		}
		let (name, parts) = self.derived_function(kind, ty, ty, span)?;
		let types = std::iter::once(ty).chain(parts);
		let types = types.map(Argument::Type).collect();
		self.library_call(body, &name, types, arguments, span)
	}

	/// The call of a generic function of the file that holds those of the compiler. The driver
	/// loads this file once the check misses it.
	pub(crate) fn library_call(
		&mut self,
		body: &mut Body<'tree>,
		name: &str,
		generics: Vec<Argument>,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let Some(scope) = self.modules.derived_scope() else {
			self.derived.missing.push(Default::default());
			return None;
		};
		let template = self.names.template(Home::Scope(scope), name)?;
		let function = self.library_instance(template, generics, span)?;
		self.user_call(body, function, None, arguments, span)
	}

	/// The function of this type, which is `whole` or a part of it. The first call asks for its text
	/// and for those that it calls.
	fn derived_function(
		&mut self,
		kind: Derived,
		ty: Type,
		whole: Type,
		span: SourceSpan,
	) -> Option<Function> {
		if let Some(known) = self.derived.known.get(&(kind, ty)) {
			let known = known.clone();
			return known
				.map_err(|reason| self.refuse(kind, ty, whole, &reason, span))
				.ok();
		}
		let mut code = Code::default();
		let written = match kind {
			_ if self.types.destructor(ty).is_some() => {
				Err(format!("{} is a resource, not data", self.describe(ty)))
			}
			Derived::Read => self.reading(&mut code, ty),
			Derived::Write => self.writing(&mut code, ty),
		};
		if let Err(reason) = written {
			self.refuse(kind, ty, whole, &reason, span);
			self.derived.known.insert((kind, ty), Err(reason));
			return None;
		}
		let (name, text) = code.function(kind);
		let function = (name.clone(), code.parts);
		self.derived.known.insert((kind, ty), Ok(function.clone()));
		let scope = self.modules.derived_scope().map(Home::Scope);
		if scope.is_none_or(|scope| self.names.template(scope, &name).is_none()) {
			self.derived.missing.push((name, text));
		}
		for ty in code.called {
			self.derived_function(kind, ty, whole, span);
		}
		Some(function)
	}

	fn refuse(&mut self, kind: Derived, ty: Type, whole: Type, reason: &str, span: SourceSpan) {
		// The call of the program reported it for the whole type.
		if self.modules.derived_scope() == Some(self.modules.current) {
			return;
		}
		let what = match kind {
			Derived::Read => "read",
			Derived::Write => "written",
		};
		let place = match ty == whole {
			true => String::new(),
			false => format!(", inside {}", self.describe(whole)),
		};
		let message = format!("This type can't be {what} as JSON: {reason}{place}");
		// The program chose the type, in a call of the library.
		let span = self.asked_at(span);
		self.error(codes::NOT_JSON, message, span);
	}

	/// Why the keys of a map can't be the names of the fields of an object.
	fn check_key(&self, key: Type) -> Result<(), String> {
		let is_text =
			|ty: &Type| matches!(ty, Type::String | Type::Literal(_) | Type::Enumeration(_));
		let is_number = |ty: &Type| matches!(ty, Type::Integer(_) | Type::BigInt);
		let keys = self.types.members(&key);
		if keys.iter().all(is_text) || keys.iter().all(is_number) {
			return Ok(());
		}
		Err(format!(
			"the keys of a JSON object are texts or integers, and those of this map are {}",
			self.describe(key)
		))
	}

	fn enumeration_names(&self, id: EnumerationId) -> Vec<String> {
		let members = self.types.enumeration_members(id);
		members.map(|member| member.name.clone()).collect()
	}
}

/// The literal of a text in Fa.
fn quoted(text: &str) -> String {
	let mut quoted = String::from("\"");
	for character in text.chars() {
		match character {
			'"' | '\\' => quoted.extend(['\\', character]),
			'{' | '}' => quoted.extend([character, character]),
			_ if character.is_control() => {
				quoted += &format!("\\u{{{:x}}}", u32::from(character));
			}
			_ => quoted.push(character),
		}
	}
	quoted + "\""
}

/// `a`, `a or b`, `a, b or c`.
fn listed(items: &[String]) -> String {
	match items {
		[] => String::new(),
		[item] => item.clone(),
		[items @ .., last] => format!("{} or {last}", items.join(", ")),
	}
}
