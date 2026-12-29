//! The part of `std` that is written in Fa, held by the compiler. See `design/components.md`,
//! section 3.15.

include!(concat!(env!("OUT_DIR"), "/files.rs"));

/// The start of the file that holds the functions written by the compiler.
pub const DERIVED: &str = "\
use { Json, JsonProblem, Reader, Writer, schemaOf } = std.json

type Wrapped<Data> = { value: Data }

function parsed = <text: String>(): TypeFromSchema<@schemaOf(text)> => @Json.parse(text)
function parsedAs = <Value, text: String>(): Value => @Json.parse<Value>(text)

export = 0
";

/// The text of a file, named by its path in the library, such as `html/escape.fa`.
pub fn text(path: &str) -> Option<&'static str> {
	let position = FILES.binary_search_by_key(&path, |&(name, _)| name).ok()?;
	Some(FILES[position].1)
}
