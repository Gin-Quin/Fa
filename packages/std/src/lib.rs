//! The part of `std` that is written in Fa, held by the compiler. See `design/components.md`,
//! section 3.15.

include!(concat!(env!("OUT_DIR"), "/files.rs"));

/// The text of a file, named by its path in the library, such as `html/escape.fa`.
pub fn text(path: &str) -> Option<&'static str> {
	let position = FILES.binary_search_by_key(&path, |&(name, _)| name).ok()?;
	Some(FILES[position].1)
}
