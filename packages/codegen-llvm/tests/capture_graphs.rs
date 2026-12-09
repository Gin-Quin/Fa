//! Finding what a function captures walks the call graph once, whatever
//! its paths and cycles (`find_captures`, `lower/closures.rs`): 24 levels of
//! functions each calling the one below twice, closed into one cycle at
//! module level, or below a self-recursive local function, compile in well
//! under a second in debug (a walk per path took over 8 seconds).
use std::path::Path;
use std::time::{Duration, Instant};

use fa_codegen_llvm::{OptLevel, Options, Target};

#[path = "../../analyzer/tests/support/time_limit.rs"]
mod time_limit;

/// `f0` … `f23`, each calling the one below twice; `f0` calls `f23`.
fn module_level_cycle() -> String {
	let mut source = String::from(
		"function leaf = (n: Integer): Integer => if n == 0 { 1 } else { f23(n - 1) }\n",
	);
	source.push_str("function f0 = (n: Integer): Integer => leaf(n) + leaf(n)\n");
	for level in 1..24 {
		let below = level - 1;
		source.push_str(&format!(
			"function f{level} = (n: Integer): Integer => f{below}(n) + f{below}(n)\n"
		));
	}
	source.push_str("console.log(f2(0))\n");
	source
}

/// The same graph of local functions above a self-recursive one calling a
/// local function that copies (block-local functions can't call each other
/// in a cycle: `FN015`). It reads `count` as it was where `read` was declared.
fn block_local_graph() -> String {
	let mut source = String::from(
		"function run = (): Integer => {\n\tmutable count = 10\n\tfunction read = (): Integer => count\n\tlet kept = [read]\n\tfunction g0 = (n: Integer): Integer => if n == 0 { read() } else { g0(n - 1) }\n",
	);
	for level in 1..24 {
		let below = level - 1;
		source.push_str(&format!(
			"\tfunction g{level} = (n: Integer): Integer => g{below}(n) + g{below}(n)\n"
		));
	}
	source.push_str("\tcount = 20\n\tg3(1) + kept.length\n}\nconsole.log(run())\n");
	source
}

#[test]
fn capture_graphs_compile_in_linear_time() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fa-capture-graphs");
	std::fs::create_dir_all(&directory).unwrap();
	for (name, source, expected) in [
		("module-level-cycle", module_level_cycle(), "8\n"),
		("block-local-graph", block_local_graph(), "81\n"),
	] {
		let file = directory.join(format!("{name}.fa"));
		std::fs::write(&file, source).unwrap();
		// the fastest of three compilations: other work on the machine only
		// slows some of them
		let mut fastest = Duration::MAX;
		let mut artifact = None;
		for attempt in 0..3 {
			let start = Instant::now();
			let built = fa_codegen_llvm::compile_file(
				&file,
				Target::Native,
				&Options {
					opt_level: OptLevel::O0,
					leak_check: true,
					..Options::default()
				},
				&directory.join(format!("{name}-{attempt}")),
			)
			.unwrap_or_else(|error| panic!("{name}: {error}"));
			fastest = fastest.min(start.elapsed());
			artifact = Some(built);
		}
		assert!(
			fastest < time_limit::time_limit(Duration::from_secs(1)),
			"{name}: compiled in {fastest:?}"
		);
		let result = fa_codegen_llvm::run(&artifact.expect("compiled"), &[]).unwrap();
		assert!(result.status.success(), "{name}: {result:?}");
		assert_eq!(String::from_utf8_lossy(&result.stdout), expected, "{name}");
	}
}
