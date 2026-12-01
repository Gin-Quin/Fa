//! The same arithmetic is evaluated by the compile-time interpreter and by
//! Bun (the CLI corpus), then by every LLVM target with checks on and off.
//! The compilations run a few at a time (`FA_LLVM_TEST_COMPILATIONS`, 4 by
//! default).
use std::path::{Path, PathBuf};

use fa_codegen_llvm::{OptLevel, Options, Target};

#[path = "../../analyzer/tests/support/workers.rs"]
mod workers;

/// A program compiled for a target, and what it prints.
struct Case {
	source: PathBuf,
	target: Target,
	opt_level: OptLevel,
	overflow_checks: bool,
	output: PathBuf,
	expected: String,
}

#[test]
fn division_boundaries_at_every_width_and_optimization_level() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
	let programs = manifest.join("../cli/tests/programs");
	let output = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fa-division-boundaries");
	let mut cases = Vec::new();
	for name in [
		"Int8",
		"Int16",
		"Int32",
		"Int64",
		"Int128",
		"UInt8",
		"UInt16",
		"UInt32",
		"UInt64",
		"UInt128",
		"Integer",
		"IntegerNative",
		"Byte",
		"BigInt",
	] {
		let source = if name == "IntegerNative" {
			manifest.join("tests/programs/division-boundaries-integer-native.fa")
		} else {
			programs.join(format!("division-boundaries-{}.fa", name.to_lowercase()))
		};
		let printed_name = if name == "IntegerNative" {
			"Integer native"
		} else {
			name
		};
		for target in [Target::Native, Target::NativeFreestanding, Target::Wasm] {
			for opt_level in [OptLevel::O0, OptLevel::O3] {
				for overflow_checks in [false, true] {
					let case = format!("{name}-{}-{opt_level:?}-{overflow_checks}", target.name());
					cases.push(Case {
						source: source.clone(),
						target,
						opt_level,
						overflow_checks,
						output: output.join(case),
						expected: format!("division {printed_name} ok\n"),
					});
				}
			}
		}
	}
	assert_programs(&cases);
}

#[test]
fn minimum_signed_quotients_wrap_when_checks_are_disabled() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let programs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../cli/tests/programs");
	let output = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fa-division-minimum-wrapping");
	let mut cases = Vec::new();
	for (name, minimum) in [
		("Int8", "-128"),
		("Int16", "-32768"),
		("Int32", "-2147483648"),
		("Int64", "-9223372036854775808"),
		("Int128", "-170141183460469231731687303715884105728"),
	] {
		for form in ["literal", "dynamic"] {
			let source = programs.join(format!(
				"division-minimum-{}-{form}.fa",
				name.to_lowercase()
			));
			for target in [Target::Native, Target::NativeFreestanding, Target::Wasm] {
				for opt_level in [OptLevel::O0, OptLevel::O3] {
					let case = format!("{name}-{form}-{}-{opt_level:?}", target.name());
					cases.push(Case {
						source: source.clone(),
						target,
						opt_level,
						overflow_checks: false,
						output: output.join(case),
						expected: format!("before overflow\n{minimum}\n"),
					});
				}
			}
		}
	}
	assert_programs(&cases);
}

/// Compiles and runs every case; fails with all the cases that failed.
fn assert_programs(cases: &[Case]) {
	let failures = workers::run_cases(cases, assert_program);
	assert!(
		failures.is_empty(),
		"{} of {} cases failed:\n{}",
		failures.len(),
		cases.len(),
		failures.join("\n")
	);
}

fn assert_program(case: &Case) -> Result<(), String> {
	let name = case.output.display();
	eprintln!("division boundary {name}");
	let artifact = fa_codegen_llvm::compile_file(
		&case.source,
		case.target,
		&Options {
			opt_level: case.opt_level,
			overflow_checks: case.overflow_checks,
			leak_check: true,
			asynchronous: Some(false),
			object_cache: Some(std::path::Path::new(concat!(
				env!("CARGO_TARGET_TMPDIR"),
				"/fa-objects"
			))),
			..Options::default()
		},
		&case.output,
	)
	.map_err(|error| format!("{name}: {error}"))?;
	let result =
		fa_codegen_llvm::run(&artifact, &[]).map_err(|error| format!("{name}: {error}"))?;
	if result.status.success()
		&& result.stdout == case.expected.as_bytes()
		&& result.stderr.is_empty()
	{
		Ok(())
	} else {
		Err(format!(
			"{name}: expected {:?} on the standard output and nothing on the error output: {result:?}",
			case.expected
		))
	}
}
