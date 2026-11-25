// A per-node table of the analysis read through `self.a` and through a local binding,
// in unmarked functions.
#![deny(deprecated, unfulfilled_lint_expectations)]

use fa_analyzer::analysis::Analysis;

struct Engine<'a> {
	a: &'a Analysis,
}

impl Engine<'_> {
	fn loops(&self) -> usize {
		self.a.loop_results.len()
	}
}

fn loops(analysis: &Analysis) -> usize {
	let tables = analysis;
	let results = &tables.loop_results;
	results.len()
}

fn main() {
	let _ = (Engine::loops, loops);
}
