//! What the functions of a program share: constants, runtime functions and type functions.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::{self, Display, Formatter, Write};
use std::ops::{Deref, DerefMut};

use fa_ir::{BigInt, Function, FunctionId, Location, ModuleId, Program, Type};

use crate::Overview;
use crate::convention::Convention;
use crate::layout::{Layout, nullable, stored, tag_type};
use crate::llvm::{Code, Machine, Word, escaped, list, quoted};
use crate::runtime::{self, extension};
use crate::type_functions::TypeFunction;
use crate::unsupported::Result;

/// The linkage of a function that one unit contains and that the others call.
pub const HIDDEN: &str = "hidden";
/// The linkage of what each unit contains when it needs it. The linker keeps one of them.
pub const SHARED: &str = "linkonce_odr hidden";

/// The functions of one unit, with what they share: `design/native-code.md`, section 8.
pub struct Module<'a> {
	pub program: &'a Program,
	/// The files whose functions this unit contains. Without files, it contains all of them.
	files: Option<HashSet<&'a str>>,
	pub overview: &'a Overview<'a>,
	/// Each constant once, by its definition.
	constants: HashMap<String, Word>,
	/// The module values, the constants and their places, then the functions, as they are written.
	globals: String,
	functions: String,
	/// The functions that stand elsewhere, by their symbols.
	declarations: BTreeMap<String, String>,
	/// The addresses of the functions of types.
	type_functions: HashMap<TypeFunction, Word>,
	module_values: HashSet<ModuleId>,
	/// The functions that C can call.
	callbacks: HashSet<FunctionId>,
	/// The number of places of constants.
	static_places: usize,
	/// The number of functions that run the rounds of a loop.
	loops: usize,
	has_coroutines: bool,
}

impl<'a> Module<'a> {
	pub fn new(
		program: &'a Program,
		files: Option<HashSet<&'a str>>,
		overview: &'a Overview<'a>,
	) -> Self {
		Self {
			program,
			files,
			overview,
			constants: HashMap::new(),
			globals: String::new(),
			functions: String::new(),
			declarations: BTreeMap::new(),
			type_functions: HashMap::new(),
			module_values: HashSet::new(),
			callbacks: HashSet::new(),
			static_places: 0,
			loops: 0,
			has_coroutines: false,
		}
	}

	pub fn contains(&self, function: &Function) -> bool {
		(self.files.as_ref()).is_none_or(|files| files.contains(&*function.file))
	}

	/// How to call a function of the program, which another unit can contain.
	pub fn convention(&mut self, function: FunctionId) -> Convention {
		self.declared(
			function,
			self.overview.conventions[function.index()].clone(),
		)
	}

	/// How to call the function that destroys the arguments of another one.
	pub fn discard_convention(&mut self, function: FunctionId) -> Convention {
		let convention = &self.overview.conventions[function.index()];
		let name = &self.overview.names[function.index()];
		self.declared(function, convention.discard(name))
	}

	fn declared(&mut self, id: FunctionId, convention: Convention) -> Convention {
		if !self.contains(self.program.function(id)) {
			let declaration = || format!("declare {HIDDEN} {convention}");
			let symbol = convention.symbol.clone();
			self.declarations.entry(symbol).or_insert_with(declaration);
		}
		convention
	}

	/// Declares a function of C. Each call gives its own types.
	pub fn declare_symbol(&mut self, symbol: &str, declaration: String) {
		(self.declarations.entry(symbol.to_owned())).or_insert(declaration);
	}

	/// Whether the unit still needs the function that C calls to reach this one.
	pub fn adds_callback(&mut self, function: FunctionId) -> bool {
		self.callbacks.insert(function)
	}

	/// The place of a module value, which the entry fills.
	pub fn module_value(&mut self, id: ModuleId) -> Word {
		let identity = self.program.identities.modules.get(id.index());
		let name = match identity {
			Some(identity) => format!("module {identity:x}"),
			None => format!("module {}", id.0),
		};
		let address = Word::pointer(quoted("@", &name));
		if self.module_values.insert(id) {
			self.add_place(&address, SHARED, &self.program.modules[id.index()]);
		}
		address
	}

	/// A place that lasts as long as the program, for one operation of a function.
	pub fn static_place(&mut self, value_type: &Type) -> Word {
		let address = Word::pointer(format_args!("@place.{}", self.static_places));
		self.static_places += 1;
		self.add_place(&address, "internal", value_type);
		address
	}

	/// The address of a new function that runs the rounds of a loop.
	pub fn rounds(&mut self) -> Word {
		self.loops += 1;
		Word::pointer(format_args!("@rounds.{}", self.loops))
	}

	fn add_place(&mut self, address: &Word, linkage: &str, value_type: &Type) {
		let (text, alignment) = (stored(value_type), Layout::of(value_type).alignment);
		let definition = format!("global {text} zeroinitializer, align {alignment}");
		writeln!(self.globals, "{} = {linkage} {definition}", address.name).expect("text grows");
	}

	pub fn writer(&mut self) -> Writer<'_, 'a> {
		Writer {
			module: self,
			code: Code::default(),
		}
	}

	pub fn add_function(&mut self, header: impl Display, code: &Code) {
		self.has_coroutines |= code.is_coroutine;
		let attributes = u8::from(code.is_coroutine);
		writeln!(
			self.functions,
			"\ndefine {header} #{attributes} {{\n{code}}}"
		)
		.expect("text grows");
	}

	fn constant(&mut self, definition: String) -> Word {
		if let Some(known) = self.constants.get(&definition) {
			return known.clone();
		}
		let address = Word::pointer(format_args!("@.{}", self.constants.len()));
		writeln!(
			self.globals,
			"{} = private unnamed_addr constant {definition}",
			address.name
		)
		.expect("text grows");
		self.constants.insert(definition, address.clone());
		address
	}

	/// A function value that captured nothing. Several threads can read it.
	pub fn function_value(&mut self, code: &Word) -> Word {
		self.constant(format!(
			"{{ ptr, ptr }} {{ ptr {}, ptr null }}, align 8",
			code.name
		))
	}

	/// The bytes of a text that only the runtime reads, such as the name of a file.
	pub fn bytes(&mut self, text: &str) -> Word {
		self.constant(format!(
			"[{} x i8] c\"{}\"",
			text.len(),
			escaped(text.as_bytes())
		))
	}

	/// A text with its length, `Literal` in the runtime.
	pub fn literal(&mut self, text: &str) -> Word {
		let bytes = self.bytes(text);
		self.constant(format!("{{ ptr, i64 }} {{ {bytes}, i64 {} }}", text.len()))
	}

	/// The place of an operation in the source, `Location` in the runtime.
	pub fn location(&mut self, location: &Location, file: &str) -> Word {
		let file = location.file.as_deref().unwrap_or(file);
		let bytes = self.bytes(file);
		self.constant(format!(
			"{{ ptr, i64, i32, i32 }} {{ {bytes}, i64 {}, i32 {}, i32 {} }}",
			file.len(),
			location.line,
			location.column
		))
	}

	/// What the task of a function gives, `Outcome` in the runtime.
	pub fn outcome(&mut self, size: u64, functions: &[Word; 3]) -> Word {
		let functions = list(functions);
		self.constant(format!(
			"{{ i64, ptr, ptr, ptr }} {{ i64 {size}, {functions} }}"
		))
	}

	/// The place of a `none` that nobody writes, for a reference to nothing.
	pub fn none(&mut self, value_type: &Type) -> Word {
		let layout = Layout::of(value_type);
		let alternatives = value_type.alternatives();
		if nullable(alternatives).is_some() {
			let (size, alignment) = (layout.size, layout.alignment);
			return self.constant(format!("[{size} x i8] zeroinitializer, align {alignment}"));
		}
		let position = alternatives.iter().position(|part| *part == Type::None);
		let tag = Word::new(tag_type(alternatives), position.expect("an optional type"));
		let rest = (layout.size).saturating_sub(Layout::scalar(tag.machine).size);
		self.constant(format!(
			"<{{ {}, [{rest} x i8] }}> <{{ {tag}, [{rest} x i8] zeroinitializer }}>, align {}",
			tag.machine, layout.alignment
		))
	}

	/// A string of the program: a block that no copy counts and that nobody releases.
	pub fn text(&mut self, text: &str) -> Word {
		let length = text.len();
		self.constant(format!(
			"{{ i64, i64, i64, [{length} x i8] }} {{ i64 -1, i64 {length}, i64 {}, [{length} x i8] c\"{}\" }}",
			text.encode_utf16().count(),
			escaped(text.as_bytes())
		))
	}

	/// A big integer of the program, in the form of the runtime: an odd word when it is small.
	pub fn big_integer(&mut self, value: &BigInt) -> Word {
		let small = i64::try_from(value).ok();
		if let Some(double) = small.and_then(|value| value.checked_mul(2)) {
			return Word::pointer(format_args!("inttoptr (i64 {} to ptr)", double + 1));
		}
		let digits: Vec<_> = (value.iter_u32_digits())
			.map(|digit| Word::new(Machine::Integer(32), digit))
			.collect();
		let count = digits.len();
		let sign = if *value < BigInt::ZERO { "-" } else { "" };
		self.constant(format!(
			"{{ i64, i64, [{count} x i32] }} {{ i64 -1, i64 {sign}{count}, [{count} x i32] [{}] }}",
			list(&digits)
		))
	}

	/// The strings of several names, side by side.
	pub fn names(&mut self, names: &[String]) -> Word {
		let texts: Vec<_> = names.iter().map(|name| self.text(name)).collect();
		self.constant(format!("[{} x ptr] [{}]", texts.len(), list(&texts)))
	}
}

impl Display for Module<'_> {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		write!(output, "{}", self.globals)?;
		if !self.globals.is_empty() {
			output.write_str("\n")?;
		}
		for declaration in self.declarations.values() {
			writeln!(output, "{declaration}")?;
		}
		// A large frame touches each of its pages, so that it cannot step over the guard.
		let attributes = r#"nounwind "probe-stack"="inline-asm""#;
		writeln!(
			output,
			"{}\nattributes #0 = {{ {attributes} }}",
			self.functions
		)?;
		if self.has_coroutines {
			writeln!(
				output,
				"attributes #1 = {{ {attributes} presplitcoroutine }}\n\n!0 = !{{}}"
			)?;
		}
		Ok(())
	}
}

/// Writes one function of a module.
pub struct Writer<'module, 'a> {
	pub module: &'module mut Module<'a>,
	code: Code,
}

impl Deref for Writer<'_, '_> {
	type Target = Code;

	fn deref(&self) -> &Code {
		&self.code
	}
}

impl DerefMut for Writer<'_, '_> {
	fn deref_mut(&mut self) -> &mut Code {
		&mut self.code
	}
}

impl<'module, 'a> Writer<'module, 'a> {
	pub fn finish(self, header: impl Display) {
		self.module.add_function(header, &self.code);
	}

	/// Calls a runtime function that gives nothing.
	pub fn call(&mut self, function: &runtime::Function, arguments: &[Word]) {
		self.declare(function);
		let call = call_text(function, arguments);
		self.code.emit(call);
	}

	/// Calls a runtime function for its result.
	pub fn compute(&mut self, function: &runtime::Function, arguments: &[Word]) -> Word {
		self.declare(function);
		let result = function.result.expect("a function with a result");
		self.code.result(result, call_text(function, arguments))
	}

	fn declare(&mut self, function: &runtime::Function) {
		(self.module.declarations)
			.entry(function.name.into())
			.or_insert_with(|| function.to_string());
	}

	/// A slot of the frame for a value of a type.
	pub fn slot(&mut self, name: &str, value_type: &Type) -> Word {
		let alignment = Layout::of(value_type).alignment;
		self.code.slot(name, &stored(value_type), alignment)
	}

	/// A slot of the frame for the address of a place.
	pub fn pointer_slot(&mut self, name: &str) -> Word {
		self.code.slot(name, "ptr", 8)
	}

	pub fn pointer_temporary(&mut self) -> Word {
		self.code.temporary("ptr", 8)
	}

	/// A slot for a value that the source does not name.
	pub fn temporary(&mut self, value_type: &Type) -> Word {
		let alignment = Layout::of(value_type).alignment;
		self.code.temporary(&stored(value_type), alignment)
	}

	/// The address of the function of a type, written on its first use.
	pub fn type_function(&mut self, function: TypeFunction) -> Result<Word> {
		if let Some(address) = self.module.type_functions.get(&function) {
			return Ok(address.clone());
		}
		let address = Word::pointer(function.symbol(&self.module.overview.names));
		// A recursive type calls the function while it is being written.
		(self.module.type_functions).insert(function.clone(), address.clone());
		function.write(self.module, &address.name)?;
		Ok(address)
	}

	/// Calls a function of a type that gives nothing.
	pub fn call_type_function(
		&mut self,
		function: TypeFunction,
		arguments: &[&Word],
	) -> Result<()> {
		if !self.is_closed() {
			let address = self.type_function(function)?.name;
			(self.code).emit(format_args!("call void {address}({})", list(arguments)));
		}
		Ok(())
	}

	/// Calls a function of a type for its result.
	pub fn compute_type_function(
		&mut self,
		function: TypeFunction,
		result: Machine,
		arguments: &[&Word],
	) -> Result<Word> {
		let address = self.type_function(function)?.name;
		let arguments = list(arguments);
		let call = format!("call {}{result} {address}({arguments})", extension(result));
		Ok(self.code.result(result, call))
	}
}

fn call_text(function: &runtime::Function, arguments: &[Word]) -> String {
	let arguments = arguments.iter().map(|word| {
		let machine = word.machine;
		format!("{machine} {}{}", extension(machine), word.name)
	});
	let (result, symbol) = (function.result_text(), function.symbol());
	format!("call {result} {symbol}({})", list(arguments))
}
