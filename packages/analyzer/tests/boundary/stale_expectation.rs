// A mark left on a function that no longer reads anything raw.
#![deny(deprecated, unfulfilled_lint_expectations)]

#[expect(deprecated, reason = "raw: 3")]
fn reads_nothing_raw() -> bool {
	true
}

fn main() {
	let _ = reads_nothing_raw;
}
