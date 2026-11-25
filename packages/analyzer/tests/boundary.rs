//! The boundary between the engines and the analyzed tree fires
//! (`design/resolved-forms.md` §5.1, task 1 of §7.3). Each source of
//! `tests/boundary/` starts with the lints the engines deny at their root
//! (`deprecated`, `unfulfilled_lint_expectations`) and is compiled against
//! this crate: a raw item read in an unmarked function, through an alias, a
//! local binding or `self.a`, does not compile, nor does a mark left on a
//! function that reads nothing raw. `known_gap_boolean_wrapper.rs` compiles:
//! it records what the boundary does not see. `TRYBUILD=overwrite` rewrites
//! the expected `.stderr` files (review the diff).
//!
//! Out of the regular suite: `trybuild` builds the analyzer again in its own
//! target directory (about 40 seconds and 556 MB after any edit of the
//! analyzer). The landing runs it: `cargo test -p fa-analyzer --test boundary
//! -- --ignored`.

#[test]
#[ignore = "rebuilds the analyzer: run by the landing, see AGENTS.md"]
fn raw_reads_outside_a_marked_function_do_not_compile() {
	let cases = trybuild::TestCases::new();
	cases.compile_fail("tests/boundary/variant_through_alias.rs");
	cases.compile_fail("tests/boundary/field_through_binding.rs");
	cases.compile_fail("tests/boundary/flag_constant.rs");
	cases.compile_fail("tests/boundary/stale_expectation.rs");
	cases.pass("tests/boundary/known_gap_boolean_wrapper.rs");
}
