//! Generated independent UTF-16 oracle, shared with the bounded program runner.

use super::*;

/// Lead-deferred written-origin work, never an unreported disagreement ratchet.
const DEFERRED_CASE_CLASSES: &[(&str, &str)] = &[
	(
		"field-enumeration-",
		"design/tasks/Complete static type field enumeration.md",
	),
	(
		"field-order-",
		"design/tasks/Complete static type field enumeration.md",
	),
];

fn required_class(path: &Path, include_deferred: bool) -> bool {
	include_deferred
		|| !DEFERRED_CASE_CLASSES.iter().any(|(prefix, _)| {
			path.file_name()
				.and_then(|name| name.to_str())
				.is_some_and(|name| name.starts_with(prefix))
		})
}

fn disagreement(expected: &Expected, outcome: &Outcome) -> Option<String> {
	if outcome.exit != expected.exit || !outcome.stderr.is_empty() && outcome.build_failed {
		return Some(format!("exit {}: {}", outcome.exit, outcome.stderr));
	}
	for message in &expected.stderr {
		if !outcome.stderr.contains(message) {
			return Some(format!("missing stderr {message:?}: {}", outcome.stderr));
		}
	}
	let actual: Vec<_> = outcome.stdout.lines().collect();
	if actual.len() != expected.stdout.len() {
		return Some(format!(
			"expected {} lines, got {}: {}",
			expected.stdout.len(),
			actual.len(),
			outcome.stderr
		));
	}
	for (line, (want, got)) in expected.stdout.iter().zip(actual).enumerate() {
		for (field, (want, got)) in want.split('|').zip(got.split('|')).enumerate() {
			if want != got {
				return Some(format!(
					"line {}, field {}: expected {want:?}, got {got:?}",
					line + 1,
					field + 1
				));
			}
		}
		if want != got {
			return Some(format!("line {}: differing field counts", line + 1));
		}
	}
	None
}

fn full_requirements(bun: bool, llvm: bool, filtered: bool) -> Result<(), &'static str> {
	if !bun {
		return Err("full string differential requires Bun");
	}
	if !llvm {
		return Err("full string differential requires LLVM");
	}
	if filtered {
		return Err("unset FA_PROGRAMS for the full string differential");
	}
	Ok(())
}

#[test]
fn full_tier_requires_both_engines_and_an_unfiltered_corpus() {
	assert!(full_requirements(true, true, false).is_ok());
	assert!(full_requirements(false, true, false).is_err());
	assert!(full_requirements(true, false, false).is_err());
	assert!(full_requirements(true, true, true).is_err());
}

#[test]
fn generated_string_differential() {
	let full = std::env::var("FA_STRINGS_DIFFERENTIAL_FULL").is_ok_and(|value| value == "1");
	let bun = fa::find_bun();
	if full {
		full_requirements(
			bun.is_some(),
			fa_codegen_llvm::llvm_available(),
			std::env::var_os("FA_PROGRAMS").is_some_and(|filter| !filter.is_empty()),
		)
		.unwrap();
	}
	let Some(bun) = bun else {
		eprintln!("string differential: Bun is required for the independent oracle");
		return;
	};
	let scratch = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
		.join(format!("strings-differential-{}", std::process::id()));
	fs::create_dir_all(&scratch).expect("a scratch directory");
	let generated = scratch.join("corpus");
	let mut generator = Command::new("python3");
	generator
		.arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/strings-differential/generate.py"))
		.arg(&generated)
		.arg(bun);
	if full {
		generator.arg("--full");
	}
	let output = generator
		.output()
		.expect("Python runs the deterministic generator");
	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	let programs = fa_files(&generated);
	let include_deferred =
		std::env::var("FA_STRINGS_DIFFERENTIAL_DEFERRED").is_ok_and(|value| value == "1");
	if !include_deferred {
		for &(prefix, todo) in DEFERRED_CASE_CLASSES {
			let count = programs
				.iter()
				.filter(|path| {
					path.file_name()
						.and_then(|name| name.to_str())
						.is_some_and(|name| name.starts_with(prefix))
				})
				.count();
			if count > 0 {
				eprintln!("string differential deferred: {prefix} ({count} shards; {todo})");
			}
		}
	}
	let shards: Vec<_> = programs
		.iter()
		.filter(|path| selected(path) && required_class(path, include_deferred))
		.collect();
	if full {
		assert!(
			!shards.is_empty(),
			"full string differential has no required shards"
		);
	}
	let queue = Mutex::new(shards.iter().enumerate());
	let completed = std::sync::atomic::AtomicUsize::new(0);
	let failures = Mutex::new(Vec::new());
	let started = Instant::now();
	std::thread::scope(|scope| {
		for _ in 0..WORKERS {
			scope.spawn(|| {
				loop {
					let Some((index, program)) = queue.lock().unwrap().next() else {
						break;
					};
					let found = run_shard(index, program, &scratch, full);
					eprintln!(
						"string differential: {} ({} disagreements)",
						program.display(),
						found.len()
					);
					failures.lock().unwrap().extend(found);
					completed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
				}
			});
		}
	});
	assert_eq!(
		completed.into_inner(),
		shards.len(),
		"incomplete string differential"
	);
	let mut failures = failures.into_inner().unwrap();
	failures.sort();
	eprintln!(
		"string differential {} tier: {} shards in {:.2}s, {} disagreements",
		if full { "full" } else { "quick" },
		shards.len(),
		started.elapsed().as_secs_f64(),
		failures.len()
	);
	assert!(failures.is_empty(), "{}", failures.join("\n\n"));
	fs::remove_dir_all(scratch).expect("remove successful generated corpus");
}

fn run_shard(index: usize, program: &Path, scratch: &Path, full: bool) -> Vec<String> {
	let mut failures = Vec::new();
	let mut expected = expectations(&fs::read_to_string(program).expect("generated source"));
	for target in ["bun", "node", "web"] {
		expected.target = target;
		let outcome = limited(|| {
			run(
				program,
				&expected,
				scratch,
				index * 3
					+ match target {
						"bun" => 0,
						"node" => 1,
						_ => 2,
					},
			)
		});
		if let Some(reason) = disagreement(&expected, &outcome) {
			failures.push(format!("{} on {target}: {reason}", program.display()));
		}
	}
	if fa_codegen_llvm::llvm_available() {
		use fa_codegen_llvm::{OptLevel, Options, Target};
		for target in [Target::Native, Target::Wasm, Target::NativeFreestanding] {
			if expected
				.skip_targets
				.iter()
				.any(|skip| skip == target.name())
			{
				continue;
			}
			let levels: &[_] = if full {
				&[OptLevel::O0, OptLevel::O3]
			} else {
				&[OptLevel::O0]
			};
			for &opt_level in levels {
				let options = Options {
					opt_level,
					leak_check: true,
					object_cache: Some(std::path::Path::new(concat!(
						env!("CARGO_TARGET_TMPDIR"),
						"/fa-objects"
					))),
					..Options::default()
				};
				let destination = scratch.join(format!("{index}-{}-{opt_level:?}", target.name()));
				let compiled = limited(|| {
					std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
						fa_codegen_llvm::compile_file(
							&crate::package_paths::from_package(program),
							target,
							&options,
							&destination,
						)
					}))
				});
				let artifact = match compiled {
					Ok(Ok(artifact)) => artifact,
					Ok(Err(error)) => {
						failures.push(format!(
							"{} on {target:?}/{opt_level:?}: {error}",
							program.display()
						));
						continue;
					}
					Err(_) => {
						failures.push(format!(
							"{} on {target:?}/{opt_level:?}: compiler panicked",
							program.display()
						));
						continue;
					}
				};
				let mut command = if let Some(loader) = &artifact.loader {
					let mut command =
						Command::new(fa_codegen_llvm::javascript_runtime().expect("a wasm runner"));
					command.arg(loader);
					command
				} else {
					Command::new(&artifact.output)
				};
				let outcome = limited(|| {
					execute(
						&mut command,
						scratch,
						&format!("native-run-{index}-{}-{opt_level:?}", target.name()),
					)
				});
				if let Some(reason) = disagreement(&expected, &outcome) {
					failures.push(format!(
						"{} on {target:?}/{opt_level:?}: {reason}",
						program.display()
					));
				}
			}
		}
	}
	failures
}
