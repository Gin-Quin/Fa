//! A large program without an earlier check. Several checks read the bodies of some files each,
//! at the same time, as if an earlier check knew those of the others. The check of the whole
//! program then takes the functions from these parts, like those of an earlier check. When a
//! part cannot finish, the whole program is checked at once.
//! `design/incremental-compilation.md` gives the rules.

use std::ops::Range;

use fa_parallel::{cores, in_parallel};
use fa_parser::ParsedFiles;

use crate::Recheck;
use crate::checked::Program;
use crate::memory::Memory;

/// Each part reads the declarations of the whole program: a part with less text than this
/// would cost more than it saves.
const PART_SIZE: usize = 128 * 1024;

/// How many parts a check should have on this computer.
pub(crate) fn advised(files: &ParsedFiles) -> usize {
	cores().min(files.tree.source.len() / PART_SIZE)
}

/// Gives what the parts found, or the files that they ask for.
pub(crate) fn check(
	sizes: impl Iterator<Item = usize>,
	parts: usize,
	check: impl Fn(Range<usize>) -> Option<Result<Recheck, Vec<usize>>> + Sync,
) -> Result<Option<(Memory, Vec<Program>)>, Vec<usize>> {
	let mut missing = Vec::new();
	let mut found = Vec::new();
	for part in in_parallel(split(sizes, parts), check) {
		match part {
			Some(Err(files)) => missing.extend(files),
			Some(Ok(part)) => found.push(part.memory.zip(part.checked.program)),
			None => found.push(None),
		}
	}
	if missing.is_empty() {
		let found: Option<(Vec<_>, Vec<_>)> = found.into_iter().collect();
		return Ok(
			found.and_then(|(memories, programs)| Some((Memory::joined(memories)?, programs)))
		);
	}
	missing.sort_unstable();
	missing.dedup();
	Err(missing)
}

/// Groups of neighbors with about the same amount of text.
fn split(sizes: impl Iterator<Item = usize>, parts: usize) -> Vec<Range<usize>> {
	let mut total = 0;
	let mut starts = Vec::new();
	for size in sizes {
		starts.push(total);
		total += size;
	}
	let bound = |part| starts.partition_point(|start| start * parts < part * total);
	let ranges = (0..parts).map(|part| bound(part)..bound(part + 1));
	ranges.filter(|range| !range.is_empty()).collect()
}

#[cfg(test)]
mod tests {
	use super::split;

	#[test]
	fn the_parts_cover_the_files_and_have_about_the_same_text() {
		let parts = |sizes: &[usize], count| split(sizes.iter().copied(), count);
		assert_eq!(parts(&[1, 1, 1, 1], 2), [0..2, 2..4]);
		assert_eq!(parts(&[9, 1, 1, 1], 2), [0..1, 1..4]);
		assert_eq!(parts(&[1, 2], 8), [0..1, 1..2]);
	}
}
