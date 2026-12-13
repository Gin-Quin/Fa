//! Fixtures whose defect showed at one optimization level only: run at -O0
//! and -O3 with the leak check on every LLVM target (the programs suite runs
//! each at one level), compared with their `-- prints:` lines.
use std::path::Path;

use fa_codegen_llvm::{OptLevel, Options, Target};

#[path = "support/long_turns.rs"]
mod long_turns;

#[test]
fn fixtures_print_the_same_at_both_levels() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
	for fixture in [
		"tests/programs/decimal-templates.fa",
		// an observer's conditional copy of a `mutates` parameter
		"../analyzer/tests/cases/advanced/11-reactivity/observer-parameter-copy.fa",
		// a read of an element that failed, computed again when it is created
		"../analyzer/tests/cases/advanced/11-reactivity/derived-failed-read.fa",
		// the element a push creates, through a field, a growing array, a parameter
		"../analyzer/tests/cases/advanced/11-reactivity/created-element-receivers.fa",
		// an index counted from the end: the end of the array, every element
		"../analyzer/tests/cases/advanced/11-reactivity/index-from-end.fa",
		// a derived value read as an argument
		"../cli/tests/programs/derived-arguments.fa",
		// module storage and reverse destruction after detached tasks finish
		"../cli/tests/programs/detached-module-values.fa",
		"../cli/tests/programs/detached-module-drop.foreign.fa",
		"../cli/tests/programs/detached-module-none.fa",
		"../cli/tests/programs/detached-module-wake.fa",
		// a callback's borrowed environment read after its caller suspended
		"tests/programs/async-borrowed-callbacks.fa",
		// a temporary moved into a started call whose parameter owns it
		"tests/programs/async-started-call-owns-temporary.foreign.fa",
		// a `state` value written by a started block, a callback and a local function
		"../cli/tests/programs/captures.fa",
		// tasks and resources held by collection literals and variadic parameters
		"../cli/tests/programs/unique-items-map-literal.fa",
		"../cli/tests/programs/unique-items-variadic.fa",
		"../cli/tests/programs/unique-items-variadic-resources.foreign.fa",
		// the values an iterator's `map` makes, taken by `toArray` or a `for` loop
		"../cli/tests/programs/iterator-map-taken.fa",
		"../cli/tests/programs/iterator-for-resources.foreign.fa",
		// what an iterator chain drops, and what a failed `map` or `toArray` made
		"../cli/tests/programs/iterator-chain-drops.foreign.fa",
		"../cli/tests/programs/map-failure-drops.foreign.fa",
		"../cli/tests/programs/temporary-loop-results.foreign.fa",
		// values that are not data inside printed values: constant markers
		"../cli/tests/programs/print-not-data.foreign.fa",
		// objects read from a union box print in declaration order
		"../cli/tests/programs/boxed-object-print.fa",
		"../cli/tests/programs/union-object-projection.fa",
		// generic instances over a resource and a task
		"../cli/tests/programs/unique-items-generic-instances.foreign.fa",
		// items a built-in lends to its callback, and borrowed arguments converted
		"../cli/tests/programs/lent-items.fa",
		"../cli/tests/programs/lent-items-resources.foreign.fa",
		"../cli/tests/programs/borrowed-conversions.foreign.fa",
		// union arguments a started task borrows, and `reduce`'s accumulator
		"../cli/tests/programs/started-borrowed-unions.foreign.fa",
		"../cli/tests/programs/reduce-given-accumulator.foreign.fa",
		// writable views kept by started and returned tasks through suspension
		"../cli/tests/programs/started-wider-object.fa",
		"../cli/tests/programs/started-writable-views.fa",
		"../cli/tests/programs/started-shared-views.fa",
		"../cli/tests/programs/started-variadic-writes.fa",
		"../cli/tests/programs/started-variadic-drops.foreign.fa",
		// the entries `deleteWhere` removes, and the accumulators `reduce` replaces
		"../cli/tests/programs/delete-where-resources.foreign.fa",
		"../cli/tests/programs/reduce-replaced-accumulator.foreign.fa",
		"../cli/tests/programs/reduce-consumed-initial.foreign.fa",
		// a lambda argument reading next to what the same call consumes
		"../cli/tests/programs/call-argument-captures.foreign.fa",
		// the variadic argument a started task borrows
		"../cli/tests/programs/started-borrowed-variadic.foreign.fa",
		// the items a callee changes through a variadic parameter, written back
		"../cli/tests/programs/variadic-item-changes.fa",
		"../cli/tests/programs/variadic-item-changes-resources.foreign.fa",
		// a call through a function value with a variadic parameter
		"../cli/tests/programs/variadic-value-calls.foreign.fa",
		// literal and static patterns compared with `==` (a static `NaN` never matches)
		"../cli/tests/programs/static-patterns.fa",
		// callbacks declaring fewer parameters than their type, in generic instances (wasm -O0)
		"../cli/tests/programs/generic-instance-callbacks.fa",
		// `every` and `some` of sets and maps stopping at the deciding entry
		"../cli/tests/programs/every-some-early.fa",
		// reference parameters captured by local functions, in generic instances
		"../cli/tests/programs/generic-instance-reference-parameters.fa",
		// named local functions with type parameters, inside generic functions
		"../cli/tests/programs/generic-local-function-bindings.fa",
		// owned values given to borrowing parameters, destroyed by their owners
		"../cli/tests/programs/owned-argument-borrowed-parameter.foreign.fa",
		// a method's `self` lent however the method is called
		"../cli/tests/programs/declared-signature-borrows.foreign.fa",
		// who owns an argument, read in the call's record: lent through a
		// function value, a temporary task lent, a task a built-in stores
		"../cli/tests/programs/argument-owner-record.foreign.fa",
		"../cli/tests/programs/argument-owner-record-tasks.fa",
		"../cli/tests/programs/argument-owner-record-receiver.foreign.fa",
		// a task local or holder given up on some paths only, cancelled on the others
		"../cli/tests/programs/js-task-one-path-move.fa",
		// the temporaries of a `while let` head when the loop ends at `none`
		"tests/programs/while-let-head-temporaries.fa",
	] {
		let source = manifest.join(fixture);
		let name = source.file_stem().unwrap().to_string_lossy().into_owned();
		let expected: String = std::fs::read_to_string(&source)
			.expect("the fixture")
			.lines()
			.filter_map(|line| line.strip_prefix("-- prints: "))
			.map(|line| format!("{line}\n"))
			.collect();
		let output = Path::new(env!("CARGO_TARGET_TMPDIR")).join("both-levels");
		for target in [Target::Native, Target::NativeFreestanding, Target::Wasm] {
			for opt_level in [OptLevel::O0, OptLevel::O3] {
				let case = format!("{name}-{}-{opt_level:?}", target.name());
				let options = Options {
					opt_level,
					leak_check: true,
					..Options::default()
				};
				let artifact =
					fa_codegen_llvm::compile_file(&source, target, &options, &output.join(&case))
						.unwrap_or_else(|error| panic!("{case}: {error}"));
				let result = fa_codegen_llvm::run(&artifact, &[]).unwrap();
				assert!(result.status.success(), "{case}: {result:?}");
				assert_eq!(String::from_utf8_lossy(&result.stdout), expected, "{case}");
				let stderr = String::from_utf8_lossy(&result.stderr);
				assert!(
					long_turns::stderr_is_expected(&stderr, options.dev()),
					"{case}: {result:?}"
				);
			}
		}
	}
}
