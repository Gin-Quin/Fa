//! The `fa` command. `design/driver.md` specifies it.

mod arguments;
mod commands;

use std::env;
use std::process;

use crate::commands::Failure;

fn main() {
	let arguments: Vec<String> = env::args().skip(1).collect();
	let status = match arguments::parse(&arguments) {
		Ok(command) => commands::run(command).unwrap_or_else(Failure::report),
		Err(message) => Failure::Message(message).report(),
	};
	process::exit(status);
}
