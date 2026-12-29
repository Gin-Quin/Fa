//! Writes the table of the files of `library/`, so that a new file needs no other line.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

fn main() -> io::Result<()> {
	let library =
		PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("Cargo sets it")).join("library");
	println!("cargo::rerun-if-changed={}", library.display());
	let mut files = Vec::new();
	collect(&library, &mut files)?;
	files.sort();
	let entries = files.iter().map(|file| {
		let name = file.strip_prefix(&library).expect("a file of the library");
		format!("\t({name:?}, include_str!({file:?})),\n")
	});
	let table = format!(
		"pub const FILES: &[(&str, &str)] = &[\n{}];\n",
		entries.collect::<String>()
	);
	let output = PathBuf::from(env::var("OUT_DIR").expect("Cargo sets it"));
	fs::write(output.join("files.rs"), table)
}

fn collect(folder: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
	for entry in fs::read_dir(folder)? {
		let path = entry?.path();
		match path.is_dir() {
			true => collect(&path, files)?,
			false => files.push(path),
		}
	}
	Ok(())
}
