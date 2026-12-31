//! Recursive values. Each one stands in a block of its own, so that its type has a size.
//!
//! A chain of them can be longer than the stack allows. An operation on a block therefore leaves
//! the blocks that it meets inside in a list, which its first call empties.

use alloc::vec::Vec;

use crate::Global;
use crate::hashes::fa_hash_pair;
use crate::memory::fa_release;
use crate::output::{cut_pieces, piece, pieces_length};

/// What the program does with one block. Each function comes with the addresses that it takes.
enum Visit {
	Transfer(TransferContents, *mut u8, *mut u8),
	Release(ReleaseContents, *mut u8),
	Compare(CompareContents, *const u8, *const u8),
	Hash(HashContents, *const u8),
	/// The text of the block stands at a position of the text under construction.
	Print(PrintContents, *const u8, usize),
	/// What follows the text of a block.
	Text(Vec<u8>),
}

type TransferContents = unsafe extern "C" fn(source: *mut u8, target: *mut u8);
type ReleaseContents = unsafe extern "C" fn(block: *mut u8);
type CompareContents = unsafe extern "C" fn(left: *const u8, right: *const u8) -> bool;
type HashContents = unsafe extern "C" fn(block: *const u8) -> u64;
type PrintContents = unsafe extern "C" fn(block: *const u8);

/// An operation under way.
#[derive(Default)]
struct Walk {
	/// The blocks that wait, the next one last.
	blocks: Vec<Visit>,
	/// The answers so far of a comparison and of a hash.
	different: bool,
	hash: u64,
}

static WALK: Global<Option<Walk>> = Global::new();

fn walk<R>(change: impl FnOnce(&mut Walk) -> R) -> R {
	WALK.with(|walk| change(walk.as_mut().expect("an operation is under way")))
}

/// Runs an operation that needs its whole answer at once, even inside another one.
pub(crate) fn apart<R>(operation: impl FnOnce() -> R) -> R {
	if WALK.with(|walk| walk.is_none()) {
		return operation();
	}
	let around = WALK.with(Option::take);
	let answer = operation();
	WALK.with(|walk| *walk = around);
	answer
}

impl Visit {
	/// Visits a block with all those that it leads to and gives the answers. Inside another
	/// operation, the block waits and there is no answer yet.
	///
	/// # Safety
	/// The function accepts the addresses.
	unsafe fn start(self) -> Option<Walk> {
		let mut next = WALK.with(|walk| match walk {
			Some(walk) => {
				walk.blocks.push(self);
				None
			}
			None => {
				*walk = Some(Walk::default());
				Some(self)
			}
		});
		// Inside another operation.
		next.as_ref()?;
		while let Some(visit) = next {
			// SAFETY: the caller promises it, for this block and for those that waited.
			unsafe { visit.run() };
			next = walk(|walk| walk.blocks.pop());
		}
		WALK.with(Option::take)
	}

	unsafe fn run(self) {
		// SAFETY: the caller gives the addresses that the function accepts.
		unsafe {
			match self {
				Self::Transfer(transfer, source, target) => transfer(source, target),
				Self::Release(release, block) => {
					release(block);
					fa_release(block);
				}
				Self::Compare(compare, left, right) => {
					if !compare(left, right) {
						// The other blocks cannot change this answer.
						walk(|walk| {
							walk.different = true;
							walk.blocks.clear();
						});
					}
				}
				Self::Hash(hash, block) => {
					let hash = hash(block);
					walk(|walk| walk.hash = fa_hash_pair(walk.hash, hash));
				}
				Self::Print(print, block, _) => {
					let before = walk(|walk| walk.blocks.len());
					print(block);
					cut_text(before);
				}
				Self::Text(text) => piece(&text),
			}
		}
	}
}

/// The blocks that wait since `before` left their places empty in the text under construction. It
/// now stops at the first one. Each block comes next in the list, then the text up to the next one.
fn cut_text(before: usize) {
	let blocks = walk(|walk| walk.blocks.split_off(before));
	for block in blocks.into_iter().rev() {
		let Visit::Print(_, _, position) = block else {
			unreachable!("printing meets blocks to print")
		};
		let rest = Visit::Text(cut_pieces(position));
		walk(|walk| walk.blocks.extend([rest, block]));
	}
}

/// Writes the contents of a block from those of another place, when the outermost transfer ends at
/// the latest.
///
/// # Safety
/// `transfer` accepts the addresses, which stay valid until then.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_recursive_transfer(
	source: *mut u8,
	target: *mut u8,
	transfer: TransferContents,
) {
	// SAFETY: the caller gives the right addresses.
	unsafe { Visit::Transfer(transfer, source, target).start() };
}

/// Gives back a block and what it holds. A null address owns nothing.
///
/// # Safety
/// `release` accepts the block, which nothing uses afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_recursive_release(block: *mut u8, release: ReleaseContents) {
	if !block.is_null() {
		// SAFETY: the caller gives the block.
		unsafe { Visit::Release(release, block).start() };
	}
}

/// Whether two blocks hold equal values. Inside another comparison, the answer is true as long as
/// nothing differs: a comparison stops at the first difference, whatever its order.
///
/// # Safety
/// `compare` accepts the addresses.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_recursive_equal(
	left: *const u8,
	right: *const u8,
	compare: CompareContents,
) -> bool {
	// SAFETY: the caller gives the right addresses.
	let walk = unsafe { Visit::Compare(compare, left, right).start() };
	walk.is_none_or(|walk| !walk.different)
}

/// The hash of what a block holds. Inside another hash, zero stands for it: the outermost one
/// adds its own.
///
/// # Safety
/// `hash` accepts the block.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_recursive_hash(block: *const u8, hash: HashContents) -> u64 {
	// SAFETY: the caller gives the right address.
	let walk = unsafe { Visit::Hash(hash, block).start() };
	walk.map_or(0, |walk| walk.hash)
}

/// Adds the text of a block to the text under construction, when the outermost printing ends at
/// the latest.
///
/// # Safety
/// `print` accepts the block, which stays valid until then.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_recursive_print(block: *const u8, print: PrintContents) {
	// SAFETY: the caller gives the right address.
	unsafe { Visit::Print(print, block, pieces_length()).start() };
}
