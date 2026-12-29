//! Reads the files and the folders that a check asks for, inside the folder of its package.

use std::io;
use std::path::{Component, Path, PathBuf};
use std::{fs, iter};

use fa_checker::{Answer, Data, Read};

/// The size of a file that the compiler can keep in the program.
const MAXIMUM_SIZE: u64 = 64 << 20;

/// The path of the source, and the folder that it can't leave.
pub(crate) fn read(source: &Path, root: &Path, read: &Read) -> Answer {
	let failure =
		|code, reason| Answer::Failure(code, format!("Cannot read `{}`: {reason}", read.path));
	let outside = || failure("META008", "it is outside the package".to_owned());
	let written = Path::new(&read.path);
	let Some(path) = inside(source, root, written) else {
		return outside();
	};
	let found = [&path, root].map(|path| real(path).canonicalize());
	match &found {
		[Ok(path), Ok(root)] if !path.starts_with(root) => return outside(),
		_ => {}
	}
	let data = match read.is_directory {
		true => entries(&path, &read.path).map(Data::Items),
		false => text(&path).map(Data::String),
	};
	data.map_or_else(|error| failure("META009", error.to_string()), Answer::Value)
}

/// The text of a file, which a pipe or a device is not.
fn text(path: &Path) -> io::Result<String> {
	let found = fs::metadata(path)?;
	if !found.is_file() {
		return Err(io::Error::other("it is not a file"));
	}
	if found.len() > MAXIMUM_SIZE {
		return Err(io::Error::other("it holds more than 64 MB"));
	}
	fs::read_to_string(path)
}

/// The path without its `..`, which could leave the root before the name of a missing file.
fn inside(source: &Path, root: &Path, written: &Path) -> Option<PathBuf> {
	let folder = source.parent()?.strip_prefix(root).ok()?;
	let mut path = PathBuf::new();
	for component in folder.components().chain(written.components()) {
		match component {
			Component::Normal(name) => path.push(name),
			Component::ParentDir if path.pop() => {}
			Component::CurDir => {}
			_ => return None,
		}
	}
	Some(real(root).join(path))
}

fn real(path: &Path) -> &Path {
	match path.as_os_str().is_empty() {
		true => Path::new("."),
		false => path,
	}
}

/// The entries of a folder, sorted by name, with the paths that read them from the same source.
fn entries(path: &Path, written: &str) -> io::Result<Vec<Data>> {
	let mut names = Vec::new();
	for entry in fs::read_dir(path)? {
		let name = entry?.file_name();
		let name = name.into_string().map_err(|name| {
			let message = format!("the name {name:?} is not valid UTF-8");
			io::Error::new(io::ErrorKind::InvalidData, message)
		})?;
		names.push(name);
	}
	names.sort();
	let entry = |name: String| {
		// A link to a missing file is not a folder.
		let is_directory = path.join(&name).is_dir();
		let path = [written.trim_end_matches('/'), &name];
		let path = path.into_iter().filter(|part| !part.is_empty());
		let path = path.collect::<Vec<_>>().join("/");
		let fields = [("name", name), ("path", path)];
		let fields = fields.map(|(field, text)| (field.to_owned(), Data::String(text)));
		let is_directory = ("isDirectory".to_owned(), Data::Boolean(is_directory));
		Data::Fields(fields.into_iter().chain(iter::once(is_directory)).collect())
	};
	Ok(names.into_iter().map(entry).collect())
}
