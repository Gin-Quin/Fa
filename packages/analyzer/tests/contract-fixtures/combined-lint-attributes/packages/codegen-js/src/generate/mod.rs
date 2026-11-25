#[allow(dead_code, deprecated)]
fn hidden() {}

#[expect(dead_code, deprecated, reason = "raw: 3")]
fn reordered() {}

#[cfg_attr(test, allow(
	unfulfilled_lint_expectations
))]
fn split() {}
