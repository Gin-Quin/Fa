//! Host tools shared by the command and the native backend.

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;

/// Installed `bin/fa` and `libexec/fa-native` share a private tool directory.
/// Select the directory before looking for a particular file so a partial
/// installation never mixes bundled tools with those of the developer.
pub fn bundled_tools() -> Option<PathBuf> {
	let executable = env::current_exe().ok()?;
	let directory = executable.parent()?;
	if directory.ends_with("libexec") {
		return Some(directory.to_owned());
	}
	let tools = directory.parent()?.join("libexec");
	(directory.ends_with("bin") && tools.is_dir()).then_some(tools)
}

/// The JavaScript runtime used to run wasm programs.
pub fn javascript_runtime() -> Option<OsString> {
	if let Some(runtime) = env::var_os("FA_JS_RUNTIME") {
		return Some(runtime);
	}
	if let Some(tools) = bundled_tools() {
		let bun = tools.join("bun");
		return bun.is_file().then(|| bun.into_os_string());
	}
	let path = env::var_os("PATH").unwrap_or_default();
	for name in ["node", "bun"] {
		if env::split_paths(&path).any(|directory| directory.join(name).is_file()) {
			return Some(name.into());
		}
	}
	let bun = env::var_os("HOME").map(|home| PathBuf::from(home).join(".bun/bin/bun"));
	bun.filter(|path| path.is_file())
		.map(PathBuf::into_os_string)
}
