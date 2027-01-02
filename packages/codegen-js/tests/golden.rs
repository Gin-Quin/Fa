//! Each program of `tests/programs/` beside the JavaScript expected for it. With
//! `UPDATE_GOLDEN=1`, the test writes the generated JavaScript instead: read every changed file.

mod support;

use std::env;
use std::fs;
use std::path::Path;

use fa_codegen_js::Style;
use fa_conformance::difference;

fn folder() -> &'static Path {
	Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/programs"))
}

#[test]
fn every_program_generates_exactly_the_javascript_beside_it() {
	let mut programs = support::programs(folder());
	assert!(!programs.is_empty(), "no program in {}", folder().display());
	// These goldens also pin evaluation order in programs shared with the interpreter.
	let levels = fa_conformance::ir_levels();
	for name in [
		"ownership",
		"conditional-cleanup",
		"borrowed-places",
		"reborrow",
		"optional-place",
		"selection",
		"children",
		"defer",
		"mutable-capture",
		"check-before-conditional",
		"call-before-short-circuit",
		"call-before-loop",
		"narrow-branches",
		"wide-integers",
		"wide-overflow",
		"bits",
		"bit-overflow",
		"release-arithmetic",
		"rounded-arithmetic",
		"to-integer",
		"arbitrary-integers",
		"integer-policies",
		"integer-representations",
		"parse-numbers",
		"wide-fields",
		"narrow-result",
		"narrow-product",
		"narrow-unchecked",
		"float-arithmetic",
		"float-comparisons",
		"float-loop",
		"float-printing",
		"float-floor-division",
		"float-power",
		"float-functions",
		"float-extrema",
		"float-square-root",
		"float32-arithmetic",
		"float32-printing",
		"percentages",
		"optional-equality",
		"optional-loop",
		"optional-printing",
		"optional-result",
		"record-fields",
		"record-copies",
		"record-calls",
		"record-loop",
		"record-literals",
		"record-optionals",
		"record-optional-paths",
		"record-sharing-changes",
		"record-sharing-references",
		"record-sharing-returns",
		"record-sharing-views",
		"record-sharing-literals",
		"record-narrowing",
		"record-structural-calls",
		"record-structural-equality",
		"record-nested-narrowing",
		"record-optional-shapes",
		"record-tuple-narrowing",
		"record-narrow-literal",
		"record-equality",
		"record-optional-equality",
		"record-printing",
		"record-strings",
		"optional-fallbacks",
		"optional-reads",
		"optional-read-copies",
		"boolean-conditionals",
		"record-update-order",
		"error-bindings",
		"record-fallback-copies",
		"negated-comparisons",
		"record-shorthand-fields",
		"tuple-copies",
		"tuple-sharing",
		"tuple-equality",
		"tuple-printing",
		"bytes",
		"utf8",
		"array-copies",
		"array-equality",
		"array-loop",
		"array-printing",
		"array-views",
		"array-stack",
		"array-positions",
		"array-optional-stack",
		"array-slices",
		"array-mutations",
		"array-order",
		"array-reordering",
		"array-append",
		"union-kinds",
		"union-scalars",
		"union-records",
		"union-views",
		"union-fold",
		"enumeration-values",
		"enumeration-printing",
		"flags",
		"enumeration-union",
		"tagged-shapes",
		"tagged-data",
		"tagged-objects",
		"tagged-mixed",
		"error-caught-in-one-function",
		"error-caught-by-callers",
		"error-record-data",
		"error-thrown-again",
		"error-changes-before-failure",
		"error-jumps",
		"error-retry-loop",
		"error-handler-value",
		"error-leaves-the-entry-with-a-string",
		"error-leaves-the-entry-with-an-integer",
		"error-leaves-the-entry-with-a-record",
		"error-does-not-catch-a-stop",
		"error-does-not-catch-a-stack-overflow",
		"error-from-a-never-function",
		"string-lengths",
		"string-code-units",
		"string-search",
		"text-operations",
		"string-units-rejoined",
		"string-surrogate-halves",
		"string-slices",
		"string-lone-surrogate-order",
		"string-code-points",
		"string-cut-surrogates",
		"string-lone-surrogate-output",
		"string-lone-surrogate-to-text",
		"blocking",
		"callbacks",
		"cancel-before-first-turn",
		"detached",
		"entry-fails",
		"first",
		"lent-items",
		"unions",
		"sources-among",
		"followed-parameters",
		"large-types",
		"observed-workers",
	] {
		let file = format!("{name}.ir");
		let path = levels
			.iter()
			.map(|level| level.join(&file))
			.find(|path| path.is_file())
			.unwrap_or_else(|| panic!("missing shared program {file}"));
		programs.push((folder().join(file), fs::read_to_string(path).unwrap()));
	}
	let update = env::var_os("UPDATE_GOLDEN").is_some_and(|value| value == "1");
	let mut failures = Vec::new();
	for (path, text) in programs {
		let golden = path.with_extension("js");
		let generated = match support::javascript(&text, Style::Presented) {
			Ok(generated) => generated,
			Err(message) => {
				failures.push(format!("{}: {message}", path.display()));
				continue;
			}
		};
		if update {
			fs::write(&golden, &generated)
				.unwrap_or_else(|error| panic!("{}: {error}", golden.display()));
			continue;
		}
		let expected = fs::read_to_string(&golden).unwrap_or_default();
		if generated != expected {
			let difference = difference(&expected, &generated);
			failures.push(format!(
				"{} (- expected, + generated):\n{difference}",
				golden.display()
			));
		}
	}
	assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

#[test]
fn every_program_runs_as_it_announces_in_both_styles() {
	let mut failures = Vec::new();
	for (path, text) in support::programs(folder()) {
		if let Err(message) = support::run_in_both_styles(&path, &text) {
			failures.push(format!("{}: {message}", path.display()));
		}
	}
	assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

#[test]
fn a_local_borrow_keeps_a_direct_place_without_a_runtime_cell() {
	let program = include_str!("../../../conformance/ir/level-3/ownership.ir");
	for style in [Style::Direct, Style::Presented] {
		let source = support::javascript(program, style).unwrap();
		assert!(!source.contains("get value()"), "{source}");
		assert!(source.contains("items[$index$2$0] = 8;"), "{source}");
	}
}
