// A `View` variant matched in a pattern, through an alias, in an unmarked function.
#![deny(deprecated, unfulfilled_lint_expectations)]

use fa_analyzer::syntax::View as Shape;

fn is_fallback(view: &Shape) -> bool {
	matches!(view, Shape::Fallback { .. })
}

fn main() {
	let _ = is_fallback;
}
