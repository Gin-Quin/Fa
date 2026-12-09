//! The standard error a program run by a harness may print, shared with
//! `#[path]` by `both_levels.rs` and `inline_array_matrix.rs`.

/// Nothing, or at the dev profile only the long-turn warnings of the event
/// loop: they measure elapsed time, so a loaded machine (or wasm's compiler)
/// prints them for a task that doesn't keep the thread. Leaks and every other
/// line stay fatal.
pub fn stderr_is_expected(stderr: &str, dev: bool) -> bool {
	stderr.is_empty()
		|| dev
			&& stderr.lines().all(|line| {
				let Some(rest) = line.strip_prefix("warning: a task kept the thread for ") else {
					return false;
				};
				let Some((milliseconds, site)) = rest.split_once(" ms (") else {
					return false;
				};
				milliseconds.bytes().all(|byte| byte.is_ascii_digit())
					&& milliseconds.parse::<u64>().is_ok_and(|value| value >= 50)
					&& site
						.strip_suffix("): await Task.yield() or move the work to a worker")
						.is_some_and(|site| !site.is_empty())
			})
}
