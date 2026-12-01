//! Runs the cases of a harness a few at a time, shared by the harnesses that
//! compile and run many programs (`packages/codegen-llvm/tests`, the
//! multi-file cases of `packages/cli/tests/packages.rs`), which include this
//! file with `#[path]`.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};

/// The cases running, all tests of the binary together (libtest runs them
/// in parallel): their compilations' memory adds up.
static RUNNING: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

/// How many cases run at once: `FA_LLVM_TEST_COMPILATIONS`, else 4.
pub fn workers() -> usize {
	std::env::var("FA_LLVM_TEST_COMPILATIONS")
		.ok()
		.and_then(|value| value.parse::<usize>().ok())
		.filter(|&value| value > 0)
		.unwrap_or(4)
}

/// Runs `check` on every case, [`workers`] at once in the whole binary, and
/// returns the failures in the order of the cases. A panic of `check` fails
/// the test once the other cases have run.
pub fn run_cases<Case: Sync>(
	cases: &[Case],
	check: impl Fn(&Case) -> Result<(), String> + Sync,
) -> Vec<String> {
	let limit = workers();
	let next = AtomicUsize::new(0);
	let failures = Mutex::new(Vec::new());
	std::thread::scope(|scope| {
		for _ in 0..limit.min(cases.len()) {
			scope.spawn(|| {
				loop {
					let index = next.fetch_add(1, Ordering::Relaxed);
					let Some(case) = cases.get(index) else {
						break;
					};
					let _slot = Slot::take(limit);
					if let Err(failure) = check(case) {
						failures.lock().unwrap().push((index, failure));
					}
				}
			});
		}
	});
	let mut failures = failures.into_inner().unwrap();
	failures.sort_by_key(|(index, _)| *index);
	failures.into_iter().map(|(_, failure)| failure).collect()
}

/// One of the running cases, given back when dropped (even by a panic).
struct Slot;

impl Slot {
	fn take(limit: usize) -> Slot {
		let (running, changed) = &RUNNING;
		let mut count = running.lock().unwrap_or_else(|poison| poison.into_inner());
		while *count >= limit {
			count = changed
				.wait(count)
				.unwrap_or_else(|poison| poison.into_inner());
		}
		*count += 1;
		Slot
	}
}

impl Drop for Slot {
	fn drop(&mut self) {
		let (running, changed) = &RUNNING;
		*running.lock().unwrap_or_else(|poison| poison.into_inner()) -= 1;
		changed.notify_one();
	}
}
