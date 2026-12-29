//! The functions that cross the boundary with C, on Bun: `design/foreign-code.md`. JavaScript has
//! no address for its values: C receives a copy in a block of memory, and what it changes there
//! comes back after the call.

use fa_ir::{
	Field, Foreign, ForeignCode, Function, FunctionId, Libraries, Ownership, Passing, Program,
	Range, Type,
};

use crate::names::Names;
use crate::printer::{member, property};

pub const NAMES: [&str; 15] = [
	"$c",
	"$callbacks",
	"$functions",
	"$link",
	"$load",
	"$memory",
	"$toC",
	"$fromC",
	"CFunction",
	"dlopen",
	"JSCallback",
	"toArrayBuffer",
	"DataView",
	"TextDecoder",
	"TextEncoder",
];

/// `$link` finds a function by its name among the libraries that the process holds, as a linker
/// does. The program looks for it at its first call.
const LINK: &str = r#"import { CFunction, dlopen, JSCallback, toArrayBuffer } from "bun:ffi";

const $functions = [];
const $callbacks = [];
const $c = dlopen(process.platform === "darwin" ? "libSystem.B.dylib" : "libc.so.6", {
	dlopen: { args: ["ptr", "i32"], returns: "ptr" },
	dlsym: { args: ["i64", "ptr"], returns: "ptr" }
}).symbols;

function $link(name, returns, ...args) {
	const ptr = $c.dlsym(process.platform === "darwin" ? -2 : 0, $toC(name));
	if (ptr === null) {
		console.error(`stop: no library has the C function "${name}". Name its library in \`build.link\` of \`package.fa\`, and its folder in \`build.libraryPaths\``);
		process.exit(101);
	}
	return CFunction({ ptr, args, returns });
}

function $toC(text) {
	return new TextEncoder().encode(text + "\0");
}

function $fromC(pointer) {
	return new TextDecoder("utf-8", { ignoreBOM: true }).decode(toArrayBuffer(pointer));
}

function $memory(pointer, size) {
	return new DataView(size === 0 ? new ArrayBuffer(0) : toArrayBuffer(pointer, 0, size));
}
"#;

/// A library that is not found can be a part of the one of the system, like that of the
/// mathematical functions.
const LOAD: &str = r#"
function $load(names, folders) {
	const [end, flags] = process.platform === "darwin" ? [".dylib", 10] : [".so", 258];
	for (const name of names) {
		const file = `lib${name}${end}`;
		const paths = [...folders.map(folder => `${folder}/${file}`), file];
		paths.some(path => $c.dlopen($toC(path), flags) !== null);
	}
}
"#;

/// What the functions of the module need.
pub fn start(program: &Program) -> Option<String> {
	if !program.calls_c() {
		return None;
	}
	let mut text = LINK.to_owned();
	let Libraries { names, folders } = &program.libraries;
	if !names.is_empty() {
		text += &format!("\n$load({names:?}, {folders:?});\n{LOAD}");
	}
	Some(text)
}

/// The text of a foreign function.
pub fn function(program: &Program, names: &Names, id: FunctionId) -> Option<String> {
	let function = program.function(id);
	let foreign = function.foreign()?;
	let values: Vec<_> = (0..function.parameter_count)
		.map(|index| format!("value{index}"))
		.collect();
	let lines = match &foreign.code {
		ForeignCode::Symbol(symbol) => call(program, names, id, foreign, symbol),
		ForeignCode::Text => vec!["return $fromC(value0);".to_owned()],
		ForeignCode::Offset(item) => {
			vec![format!(
				"return value0 + {} * value1;",
				Layout::of(item).size
			)]
		}
		ForeignCode::Read => vec![
			memory(&function.result, ""),
			format!("return {};", read(&function.result, "memory", At::START)),
		],
		ForeignCode::Write => {
			let value_type = &function.parameters()[1].value_type;
			let mut lines = vec![memory(value_type, "")];
			write(value_type, "memory", At::START, "value1", &mut lines);
			lines
		}
		ForeignCode::Copy => match function.result.sequence_item() {
			Some(item) => vec![
				memory(item, "value1 * "),
				format!("return {};", items(item, "memory", "value1")),
			],
			None => {
				vec!["return new Uint8Array($memory(value0, value1).buffer).slice();".to_owned()]
			}
		},
	};
	Some(format!(
		"function {}({}) {{\n\t{}\n}}\n",
		names.function(id),
		values.join(", "),
		lines.join("\n\t")
	))
}

/// A view of the values behind the first parameter.
fn memory(value_type: &Type, count: &str) -> String {
	let size = Layout::of(value_type).size;
	format!("const memory = $memory(value0, {count}{size});")
}

/// The call of a C function, between the copies of what it reads and of what it changes.
fn call(
	program: &Program,
	names: &Names,
	id: FunctionId,
	foreign: &Foreign,
	symbol: &str,
) -> Vec<String> {
	let function = program.function(id);
	let mut parameters = function.parameters().iter().enumerate();
	let (mut before, mut after) = (Vec::new(), Vec::new());
	let mut types = vec![format!("{symbol:?}"), returned(&function.result)];
	let mut arguments = Vec::new();
	for passing in &foreign.arguments {
		if let &Passing::Code(callback) = passing {
			types.push("\"ptr\"".to_owned());
			arguments.push(given(program.function(callback), names, callback));
			continue;
		}
		let (index, local) = parameters.next().expect("validated parameters");
		let value_type = &local.value_type;
		let is_changed = local.ownership == Ownership::Mutable;
		let value = match is_changed {
			true => format!("value{index}.value"),
			false => format!("value{index}"),
		};
		if *passing == Passing::Value {
			let scalar = Scalar::of(value_type);
			types.push(format!("{:?}", scalar.name));
			arguments.push(match scalar.is_optional {
				true => format!("{value} ?? null"),
				false => value,
			});
			continue;
		}
		types.push("\"ptr\"".to_owned());
		let block = format!("block{index}");
		let mut create = |size: String| {
			before.push(format!(
				"const {block} = new DataView(new ArrayBuffer({size}));"
			));
			arguments.push(block.clone());
		};
		match (passing, value_type.sequence_item()) {
			(Passing::Text, _) => arguments.push(format!("$toC({value})")),
			(Passing::Items, None) => arguments.push(value),
			(Passing::Items, Some(item)) => {
				let size = Layout::of(item).size;
				create(format!("{value}.length * {size}"));
				let mut lines = Vec::new();
				let at = At::item(size);
				write(item, &block, at, "item", &mut lines);
				before.push(format!(
					"{value}.forEach((item, index) => {{\n\t\t{}\n\t}});",
					lines.join("\n\t\t")
				));
				if is_changed {
					let items = items(item, &block, &format!("{value}.length"));
					after.push(format!("{value} = {items};"));
				}
			}
			_ => {
				create(Layout::of(value_type).size.to_string());
				write(value_type, &block, At::START, &value, &mut before);
				if is_changed {
					assign(value_type, &block, At::START, &value, &mut after);
				}
			}
		}
	}
	let call = format!(
		"($functions[{}] ??= $link({}))({})",
		id.index(),
		types.join(", "),
		arguments.join(", ")
	);
	let result = &function.result;
	let result = result.has_values().then(|| Scalar::of(result));
	let mut lines = before;
	match result {
		None => lines.push(format!("{call};")),
		Some(result) => {
			let is_optional = if result.is_optional {
				" ?? undefined"
			} else {
				""
			};
			if after.is_empty() {
				lines.push(format!("return {call}{is_optional};"));
				return lines;
			}
			lines.push(format!("const result = {call}{is_optional};"));
			after.push("return result;".to_owned());
		}
	}
	lines.extend(after);
	lines
}

/// The address of a function of the program.
fn given(function: &Function, names: &Names, id: FunctionId) -> String {
	let scalars = function
		.parameters()
		.iter()
		.map(|local| Scalar::of(&local.value_type));
	let scalars: Vec<_> = scalars.collect();
	let types: Vec<_> = (scalars.iter().map(|scalar| format!("{:?}", scalar.name))).collect();
	let result = &function.result;
	let name = names.function(id);
	let gives_none = result.has_values() && Scalar::of(result).is_optional;
	let code = match gives_none || scalars.iter().any(|scalar| scalar.is_optional) {
		false => name.to_owned(),
		true => {
			let parameters: Vec<_> = (0..scalars.len())
				.map(|index| format!("value{index}"))
				.collect();
			let arguments =
				parameters
					.iter()
					.zip(&scalars)
					.map(|(name, scalar)| match scalar.is_optional {
						true => format!("{name} ?? undefined"),
						false => name.clone(),
					});
			let arguments = Vec::from_iter(arguments).join(", ");
			let missing = if gives_none { " ?? null" } else { "" };
			format!(
				"({}) => {name}({arguments}){missing}",
				parameters.join(", ")
			)
		}
	};
	format!(
		"($callbacks[{}] ??= new JSCallback({code}, {{ args: [{}], returns: {} }})).ptr",
		id.index(),
		types.join(", "),
		returned(result)
	)
}

fn returned(result: &Type) -> String {
	let name = match result.has_values() {
		true => Scalar::of(result).name,
		false => "void",
	};
	format!("{name:?}")
}

/// What C and a `DataView` call a type.
struct Scalar {
	name: &'static str,
	access: &'static str,
	size: u64,
	/// Whether it is a pointer that can be null.
	is_optional: bool,
}

impl Scalar {
	fn of(value_type: &Type) -> Self {
		let (name, access, size) = match value_type {
			Type::Float32 => ("f32", "Float32", 4),
			Type::Float64 => ("f64", "Float64", 8),
			Type::Boolean => ("bool", "Uint8", 1),
			Type::Integer(range) => match *range {
				Range::INT8 => ("i8", "Int8", 1),
				Range::INT16 => ("i16", "Int16", 2),
				Range::INT32 => ("i32", "Int32", 4),
				Range::INT64 => ("i64", "BigInt64", 8),
				Range::UINT8 => ("u8", "Uint8", 1),
				Range::UINT16 => ("u16", "Uint16", 2),
				Range::UINT32 => ("u32", "Uint32", 4),
				_ => ("u64", "BigUint64", 8),
			},
			_ => ("ptr", "BigUint64", 8),
		};
		Self {
			name,
			access,
			size,
			is_optional: matches!(value_type, Type::Union(_)),
		}
	}
}

/// The room of a value in the memory of C.
struct Layout {
	size: u64,
	alignment: u64,
}

impl Layout {
	fn of(value_type: &Type) -> Self {
		let Type::Record(fields) = value_type else {
			let Scalar { size, .. } = Scalar::of(value_type);
			return Self {
				size,
				alignment: size,
			};
		};
		let mut layout = Self {
			size: 0,
			alignment: 1,
		};
		for field in fields.iter() {
			layout.add(&field.value_type);
		}
		// A structure without a field takes a byte on native too.
		layout.size = layout.size.next_multiple_of(layout.alignment).max(1);
		layout
	}

	/// Adds a field after the others, and gives its place.
	fn add(&mut self, field: &Type) -> u64 {
		let Self { size, alignment } = Self::of(field);
		let place = self.size.next_multiple_of(alignment);
		self.size = place + size;
		self.alignment = self.alignment.max(alignment);
		place
	}
}

/// A place in a block: a field of a value, which can be an item of an array.
#[derive(Clone, Copy)]
struct At {
	/// The size of an item, or zero.
	item: u64,
	offset: u64,
}

impl At {
	const START: Self = Self { item: 0, offset: 0 };

	fn item(size: u64) -> Self {
		Self {
			item: size,
			offset: 0,
		}
	}

	fn text(self) -> String {
		match self {
			Self { item: 0, offset } => offset.to_string(),
			Self { item, offset: 0 } => format!("index * {item}"),
			Self { item, offset } => format!("index * {item} + {offset}"),
		}
	}
}

/// The places of the fields.
fn places(fields: &[Field], at: At) -> impl Iterator<Item = (&Field, At)> {
	let mut layout = Layout {
		size: 0,
		alignment: 1,
	};
	fields.iter().map(move |field| {
		let offset = at.offset + layout.add(&field.value_type);
		(field, At { offset, ..at })
	})
}

/// A new array of the items of a block.
fn items(item: &Type, block: &str, count: &str) -> String {
	let read = read(item, block, At::item(Layout::of(item).size));
	let read = match item {
		Type::Record(_) => format!("({read})"),
		_ => read,
	};
	format!("Array.from({{ length: {count} }}, (_, index) => {read})")
}

fn read(value_type: &Type, block: &str, at: At) -> String {
	if let Type::Record(fields) = value_type {
		let fields = places(fields, at)
			.map(|(field, at)| property(&field.name, read(&field.value_type, block, at)));
		return format!("{{ {} }}", Vec::from_iter(fields).join(", "));
	}
	let Scalar {
		name,
		access,
		is_optional,
		..
	} = Scalar::of(value_type);
	let value = format!("{block}.get{access}({}, true)", at.text());
	match name {
		"bool" => format!("{value} !== 0"),
		"ptr" if is_optional => format!("Number({value}) || undefined"),
		"ptr" => format!("Number({value})"),
		_ => value,
	}
}

/// Takes back what C can have changed. The object keeps the fields that C doesn't know.
fn assign(value_type: &Type, block: &str, at: At, value: &str, lines: &mut Vec<String>) {
	let Type::Record(fields) = value_type else {
		return lines.push(format!("{value} = {};", read(value_type, block, at)));
	};
	for (field, at) in places(fields, at) {
		let value = format!("{value}{}", member(&field.name));
		assign(&field.value_type, block, at, &value, lines);
	}
}

fn write(value_type: &Type, block: &str, at: At, value: &str, lines: &mut Vec<String>) {
	if let Type::Record(fields) = value_type {
		for (field, at) in places(fields, at) {
			let value = format!("{value}{}", member(&field.name));
			write(&field.value_type, block, at, &value, lines);
		}
		return;
	}
	let Scalar {
		name,
		access,
		is_optional,
		..
	} = Scalar::of(value_type);
	let value = match name {
		"ptr" if is_optional => format!("BigInt({value} ?? 0)"),
		"ptr" => format!("BigInt({value})"),
		_ => value.to_owned(),
	};
	lines.push(format!(
		"{block}.set{access}({}, {value}, true);",
		at.text()
	));
}
