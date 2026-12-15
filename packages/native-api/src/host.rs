//! Host tools shared by the command and the native backend.

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::LazyLock;

/// Installed `bin/fa` and `libexec/fa-native` share a private tool directory.
/// Select the directory before looking for a particular file so a partial
/// installation never mixes bundled tools with those of the developer.
pub fn bundled_tools() -> Option<PathBuf> {
	static TOOLS: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
		let resolve = |path: PathBuf| path.canonicalize().unwrap_or(path);
		let executable = resolve(env::current_exe().ok()?);
		let root = executable.parent()?.parent()?;
		let running = |name| resolve(root.join(name)) == executable;
		// A shared prefix can have unrelated tools. A broken or inaccessible
		// entry still identifies the installation and must not enable PATH.
		let present = |name| match root.join(name).symlink_metadata() {
			Ok(entry) => entry.is_file() || entry.is_symlink(),
			Err(error) => error.kind() != std::io::ErrorKind::NotFound,
		};
		(present("bin/fa")
			&& (present("libexec/fa-native") || present("libexec/bun"))
			&& (running("bin/fa") || running("libexec/fa-native")))
		.then(|| resolve(root.join("libexec")))
	});
	TOOLS.clone()
}

/// The JavaScript runtime used to run wasm programs.
pub fn javascript_runtime() -> Result<Option<OsString>, &'static str> {
	if let Some(runtime) = env::var_os("FA_JS_RUNTIME") {
		return Ok(Some(runtime));
	}
	if let Some(tools) = bundled_tools() {
		let bun = tools.join("bun");
		return bun.is_file().then(|| Some(bun.into_os_string())).ok_or(
			"Bundled Bun is missing. Restore `libexec/bun` or set `FA_JS_RUNTIME` to a Node or Bun executable.",
		);
	}
	Ok(development_runtime())
}

fn development_runtime() -> Option<OsString> {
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
