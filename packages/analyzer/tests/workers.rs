//! The helper that runs the cases of a harness a few at a time
//! (`support/workers.rs`), the only module of its executable that runs
//! cases, so that no harness holds its slots.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

#[path = "support/workers.rs"]
#[allow(
	dead_code,
	reason = "`run_cases` reads the environment: the harnesses call it"
)]
mod support;

/// Panicking cases are failures in the order of the cases, and every other
/// case still runs, with one worker as with several.
#[test]
fn a_panicking_case_is_a_failure_and_the_others_still_run() {
	let cases: Vec<usize> = (0..20).collect();
	for limit in [1, 4] {
		let ran = Mutex::new(Vec::new());
		let failures = support::run_cases_with(limit, &cases, |&case| {
			ran.lock().unwrap().push(case);
			match case {
				0..=3 => panic!("case {case} panics"),
				7 => Err("case 7 fails".to_string()),
				_ => Ok(()),
			}
		});
		let mut ran = ran.into_inner().unwrap();
		ran.sort();
		assert_eq!(ran, cases, "with {limit} workers");
		assert_eq!(
			failures,
			[
				"panicked: case 0 panics",
				"panicked: case 1 panics",
				"panicked: case 2 panics",
				"panicked: case 3 panics",
				"case 7 fails",
			],
			"with {limit} workers"
		);
	}
	// the slots of the panicking cases were given back
	assert!(support::run_cases_with(1, &cases, |_| Ok(())).is_empty());
}

/// Calls running at the same time share the limit.
#[test]
fn the_limit_holds_across_calls() {
	let running = AtomicUsize::new(0);
	let most = AtomicUsize::new(0);
	let cases: Vec<usize> = (0..12).collect();
	let check = |_: &usize| {
		let now = running.fetch_add(1, Ordering::SeqCst) + 1;
		most.fetch_max(now, Ordering::SeqCst);
		std::thread::sleep(Duration::from_millis(10));
		running.fetch_sub(1, Ordering::SeqCst);
		Ok(())
	};
	std::thread::scope(|scope| {
		for _ in 0..3 {
			scope.spawn(|| assert!(support::run_cases_with(2, &cases, check).is_empty()));
		}
	});
	assert_eq!(most.load(Ordering::SeqCst), 2);
}
