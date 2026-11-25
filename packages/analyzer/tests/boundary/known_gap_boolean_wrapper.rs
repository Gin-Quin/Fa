// What the boundary does not see, kept as its written record (design/resolved-forms.md §5.1):
// a marked function that answers a `bool` hands a raw fact to an unmarked caller, which compiles.
#![deny(deprecated, unfulfilled_lint_expectations)]

use fa_analyzer::syntax::View;

#[expect(deprecated, reason = "raw: 3")]
fn is_fallback(view: &View) -> bool {
	matches!(view, View::Fallback { .. })
}

fn unmarked_caller(view: &View) -> bool {
	is_fallback(view)
}

fn main() {
	let _ = unmarked_caller;
}
