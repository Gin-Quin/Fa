//! Format the standard input: `cargo run -p fa-formatter --example format < file.fa`, or the files
//! given, each followed by an empty line: `--example format <file>...`. `--no-rewrites` disables the
//! canonical rewrites.

use std::io::Read;

use fa_formatter::{Options, format_with};

fn main() {
	let (flags, paths): (Vec<String>, Vec<String>) = std::env::args()
		.skip(1)
		.partition(|argument| argument.starts_with("--"));
	let options = Options {
		rewrites: !flags.iter().any(|flag| flag == "--no-rewrites"),
		..Options::default()
	};
	if paths.is_empty() {
		let mut source = String::new();
		std::io::stdin()
			.read_to_string(&mut source)
			.expect("the standard input should be readable");
		if !print(&source, &options) {
			std::process::exit(1);
		}
	}
	for path in paths {
		let source = std::fs::read(&path).expect("the file should be readable");
		print(&String::from_utf8_lossy(&source), &options);
		println!();
	}
}

/// Print the formatted source, or its errors. Return whether it has none.
fn print(source: &str, options: &Options) -> bool {
	match format_with(source, options) {
		Ok(formatted) => print!("{formatted}"),
		Err(diagnostics) => {
			for diagnostic in diagnostics {
				println!("{}", diagnostic.message);
			}
			return false;
		}
	}
	true
}
