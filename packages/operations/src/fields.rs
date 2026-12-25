//! The values of a `Fields` type: a set of dotted paths, one bit each.

use core::fmt::{self, Write};

/// The paths of the bits that are set, bit zero first.
pub fn selected<'a>(
	bits: u128,
	paths: impl IntoIterator<Item = &'a str>,
) -> impl Iterator<Item = &'a str> {
	(paths.into_iter().enumerate())
		.filter_map(move |(bit, path)| (bits & (1 << bit) != 0).then_some(path))
}

/// Writes the selected paths, grouped by the names they start with: `{ read, nested { x, y } }`.
///
/// Consecutive paths share their open groups. Close the ones that ended before a path and write
/// only the names that changed.
pub fn print<'a>(
	selected: impl Iterator<Item = &'a str>,
	output: &mut (impl Write + ?Sized),
) -> fmt::Result {
	let mut previous: Option<&str> = None;
	for path in selected {
		let mut common = 0;
		if let Some(previous) = previous {
			common = (previous.split('.').zip(path.split('.')))
				.take_while(|(left, right)| left == right)
				.count();
			for _ in previous.matches('.').skip(common) {
				output.write_str(" }")?;
			}
		}
		output.write_str(if previous.is_some() { ", " } else { "{ " })?;
		let mut names = path.split('.');
		let leaf = names.next_back().expect("a path has a name");
		for group in names.skip(common) {
			output.write_str(group)?;
			output.write_str(" { ")?;
		}
		output.write_str(leaf)?;
		previous = Some(path);
	}
	let Some(last) = previous else {
		return output.write_str("{}");
	};
	last.split('.').try_for_each(|_| output.write_str(" }"))
}

#[cfg(test)]
mod tests {
	extern crate std;

	use super::*;
	use std::string::String;

	#[test]
	fn paths_group_by_the_names_they_share() {
		let paths = ["a", "b.c", "b.d.e", "b.d.f", "g.d.e"];
		for (bits, expected) in [
			(0, "{}"),
			(1, "{ a }"),
			(0b00110, "{ b { c, d { e } } }"),
			(0b11000, "{ b { d { f } }, g { d { e } } }"),
			(0b11111, "{ a, b { c, d { e, f } }, g { d { e } } }"),
		] {
			let mut text = String::new();
			print(selected(bits, paths), &mut text).unwrap();
			assert_eq!(text, expected);
		}
	}
}
