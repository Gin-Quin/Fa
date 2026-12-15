//! The JavaScript runtime that runs wasm programs.

use std::ffi::OsString;

use crate::error::Error;

/// The JavaScript runtime used to run wasm programs.
pub fn javascript_runtime() -> Result<OsString, Error> {
	fa_native_api::javascript_runtime()
		.map_err(Error::MissingRuntime)?
		.ok_or_else(|| Error::Tool {
			command: "node".to_string(),
			message: "neither node nor bun was found (set FA_JS_RUNTIME)".to_string(),
		})
}
