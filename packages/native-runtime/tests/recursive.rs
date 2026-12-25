//! Operations on chains that are longer than the stack allows. The runtime has one operation under
//! way at a time, so that this test has its own process.

use std::ptr::null_mut;

use fa_native_runtime::memory::fa_allocate;
use fa_native_runtime::output::{fa_print_integer, fa_print_literal, fa_printed_text};
use fa_native_runtime::recursive::{
	fa_recursive_equal, fa_recursive_hash, fa_recursive_print, fa_recursive_release,
	fa_recursive_transfer,
};
use fa_native_runtime::text::{Text, fa_text_equal, fa_text_release};

/// A node of a chain, as a program stores it. The functions follow those of generated code.
struct Node {
	item: i64,
	next: *mut Node,
}

const SIZE: usize = size_of::<Node>();

fn chain(length: i64) -> *mut u8 {
	let first = (0..length).fold(null_mut(), |next, item| {
		let block = fa_allocate(SIZE).cast::<Node>();
		unsafe { block.write(Node { item, next }) };
		block
	});
	first.cast()
}

fn node<'block>(block: *const u8) -> &'block mut Node {
	unsafe { &mut *block.cast_mut().cast::<Node>() }
}

unsafe extern "C" fn release(block: *mut u8) {
	unsafe { fa_recursive_release(node(block).next.cast(), release) };
}

unsafe extern "C" fn copy(source: *mut u8, target: *mut u8) {
	let Node { item, next } = *node(source);
	let mut copied = null_mut();
	if !next.is_null() {
		copied = fa_allocate(SIZE);
		unsafe { fa_recursive_transfer(next.cast(), copied, copy) };
	}
	let next = copied.cast();
	unsafe { target.cast::<Node>().write(Node { item, next }) };
}

unsafe extern "C" fn equal(left: *const u8, right: *const u8) -> bool {
	let [left, right] = [left, right].map(node);
	if left.next.is_null() || right.next.is_null() {
		return left.item == right.item && left.next == right.next;
	}
	// The rest of the chain waits, so its answer cannot hide this one.
	let rest = unsafe { fa_recursive_equal(left.next.cast(), right.next.cast(), equal) };
	rest && left.item == right.item
}

unsafe extern "C" fn hash(block: *const u8) -> u64 {
	let node = node(block);
	if !node.next.is_null() {
		assert_eq!(unsafe { fa_recursive_hash(node.next.cast(), hash) }, 0);
	}
	node.item as u64
}

unsafe extern "C" fn print(block: *const u8) {
	let node = node(block);
	print_literal("(");
	fa_print_integer(node.item);
	print_literal(" ");
	if !node.next.is_null() {
		unsafe { fa_recursive_print(node.next.cast(), print) };
	}
	print_literal(")");
}

fn print_literal(text: &str) {
	unsafe { fa_print_literal(text.as_ptr(), text.len()) };
}

fn printed(list: *const u8) -> Text {
	unsafe { fa_recursive_print(list, print) };
	fa_printed_text()
}

fn check_equal(left: Text, right: Text) {
	unsafe {
		assert!(fa_text_equal(left, right));
		fa_text_release(left);
		fa_text_release(right);
	}
}

#[test]
fn a_chain_does_not_use_the_stack() {
	let short = chain(3);
	print_literal("(2 (1 (0 )))");
	check_equal(fa_printed_text(), printed(short));
	let list = chain(1_000_000);
	let other = fa_allocate(SIZE);
	unsafe {
		fa_recursive_transfer(list, other, copy);
		assert!(fa_recursive_equal(list, other, equal));
		assert_eq!(
			fa_recursive_hash(list, hash),
			fa_recursive_hash(other, hash)
		);
		check_equal(printed(list), printed(other));
		(*node(other).next).item = 0;
		assert!(!fa_recursive_equal(list, other, equal));
		assert_ne!(
			fa_recursive_hash(list, hash),
			fa_recursive_hash(other, hash)
		);
		for list in [short, list, other, null_mut()] {
			fa_recursive_release(list, release);
		}
	}
}
