//! Runs the cases of a harness a few at a time, shared by the harnesses that
//! compile and run many programs (`packages/codegen-llvm/tests`, the
//! multi-file cases of `packages/cli/tests/packages.rs`), which include this
//! file with `#[path]`. Tested by `packages/analyzer/tests/workers.rs`.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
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
/// returns the failures in the order of the cases. A case that panics is one
/// more failure: the other cases still run.
pub fn run_cases<Case: Sync>(
	cases: &[Case],
	check: impl Fn(&Case) -> Result<(), String> + Sync,
) -> Vec<String> {
	run_cases_with(workers(), cases, check)
}

/// [`run_cases`] with at most `limit` cases running in the whole binary.
pub fn run_cases_with<Case: Sync>(
	limit: usize,
	cases: &[Case],
	check: impl Fn(&Case) -> Result<(), String> + Sync,
) -> Vec<String> {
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
					let outcome = catch_unwind(AssertUnwindSafe(|| check(case)))
						.unwrap_or_else(|panic| Err(panic_message(panic.as_ref())));
					if let Err(failure) = outcome {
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

/// The message of a caught panic.
fn panic_message(panic: &(dyn Any + Send)) -> String {
	let message = panic
		.downcast_ref::<&str>()
		.map(|message| message.to_string())
		.or_else(|| panic.downcast_ref::<String>().cloned())
		.unwrap_or_else(|| "no message".to_string());
	format!("panicked: {message}")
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
