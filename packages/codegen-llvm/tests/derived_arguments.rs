//! A derived value read as an argument, at -O0 and -O3 with the leak check on
//! every LLVM target (the programs suite runs its fixture at -O3 only).
use std::path::Path;

use fa_codegen_llvm::{OptLevel, Options, Target};

#[test]
fn derived_values_read_as_arguments() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let source =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../cli/tests/programs/derived-arguments.fa");
	let expected: String = std::fs::read_to_string(&source)
		.expect("the fixture")
		.lines()
		.filter_map(|line| line.strip_prefix("-- prints: "))
		.map(|line| format!("{line}\n"))
		.collect();
	let output = Path::new(env!("CARGO_TARGET_TMPDIR")).join("derived-arguments");
	for target in [Target::Native, Target::NativeFreestanding, Target::Wasm] {
		for opt_level in [OptLevel::O0, OptLevel::O3] {
			let case = format!("{}-{opt_level:?}", target.name());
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
			assert!(result.stderr.is_empty(), "{case}: {result:?}");
		}
	}
}
