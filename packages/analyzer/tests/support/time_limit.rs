//! The time limit of a harness that runs programs, shared with `#[path]` by
//! the LLVM programs (`packages/codegen-llvm/tests/programs.rs`) and the CLI
//! harnesses (`packages/cli/tests/`): a full suite on a shared machine slows
//! every program down, so a limit follows the load.

use std::time::Duration;

/// `base` times the load of the machine per core when it is above one.
pub fn time_limit(base: Duration) -> Duration {
	let cores = std::thread::available_parallelism().map_or(1, usize::from) as f64;
	let load = std::fs::read_to_string("/proc/loadavg")
		.ok()
		.and_then(|text| text.split_whitespace().next()?.parse::<f64>().ok())
		.unwrap_or(0.0);
	base.mul_f64((load / cores).max(1.0))
}
