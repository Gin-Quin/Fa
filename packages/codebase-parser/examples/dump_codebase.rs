//! Print the files, the name tables and the problems of codebases, in the text that
//! `compiler/packages/comparison` prints too: the two scans agree when the outputs are equal.
//! `cargo run -p fa-codebase-parser --example dump_codebase -- <kind> <path>...`, where the kind is
//! `package`, `library`, `standalone`, `workspace` or `list`: a file whose lines are `file <package>
//! <path>`, `alias <package> <name> <package>` and `standard <path>`.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use fa_codebase_parser::{Codebase, Entry, discover, scan_workspace};

fn main() {
	let mut arguments = std::env::args().skip(1);
	let kind = arguments.next().unwrap_or_default();
	for path in arguments {
		println!("{kind} {path}");
		let path = Path::new(&path);
		let codebase = match kind.as_str() {
			"package" => Codebase::scan_package(path),
			"library" => Codebase::scan_library(path),
			"standalone" => Codebase::scan_standalone(path).map(|(codebase, entry)| {
				println!("entry {entry}");
				codebase
			}),
			"list" => listed(path),
			_ => {
				workspace(path);
				continue;
			}
		};
		match codebase {
			Ok(codebase) => dump(&codebase),
			Err(_) => println!("unreadable"),
		}
	}
}

fn workspace(path: &Path) {
	let shown = |path: Option<&Path>| path.map_or("none".into(), |path| path.display().to_string());
	let found = discover(path);
	println!("discovered {}", shown(found.package.as_deref()));
	println!("workspace {}", shown(found.workspace.as_deref()));
	match scan_workspace(path) {
		Ok(found) => {
			for path in found.packages {
				println!("package {}", path.display());
			}
			for path in found.nested {
				println!("nested {}", path.display());
			}
		}
		Err(_) => println!("unreadable"),
	}
}

fn listed(path: &Path) -> io::Result<Codebase> {
	let text = std::fs::read_to_string(path)?;
	let mut files = Vec::new();
	let mut standard = Vec::new();
	let mut aliases: Vec<BTreeMap<String, usize>> = Vec::new();
	let number = |text: &str| text.parse::<usize>().unwrap_or(0);
	for line in text.lines() {
		match line.split(' ').collect::<Vec<_>>()[..] {
			["file", package, path] => files.push((number(package), path)),
			["standard", path] => standard.push(path),
			["alias", package, name, target] => {
				let package = number(package);
				aliases.resize(aliases.len().max(package + 1), BTreeMap::new());
				aliases[package].insert(name.into(), number(target));
			}
			_ => {}
		}
	}
	Ok(Codebase::from_packages(files, aliases).with_standard(standard))
}

fn dump(codebase: &Codebase) {
	for (index, file) in codebase.files.iter().enumerate() {
		let kind = format!("{:?} {:?}", file.kind, file.root).to_lowercase();
		println!(
			"file {index} {} {} {} {} {kind} {}",
			file.package, file.path, file.module, file.name, file.folder.0
		);
		for name in ["folder", "root", "library", "deps", "workspace"] {
			if let Some(Entry::Folder(id)) = codebase.lookup(index, name) {
				println!("\t{name} {}", id.0);
			}
		}
		println!("\tsettings {}", position(codebase.settings(index)));
		println!("\tstandard {}", codebase.is_standard(index));
		for name in ["render", "format", "math", &file.name] {
			let suggested = codebase.suggested_path(index, name);
			println!("\t{name} {}", suggested.as_deref().unwrap_or("none"));
		}
	}
	for (index, folder) in codebase.folders.iter().enumerate() {
		println!(
			"folder {index} {} {} {}",
			folder.package, folder.path, folder.name
		);
		for (name, entry) in &folder.entries {
			println!("\t{name} {}", shown(Some(*entry)));
			if let Some((id, file)) = codebase.renderer_named(name) {
				println!("\trenderer {} {file}", id.0);
			}
		}
		for (name, file) in &folder.implementations {
			println!("\timplementation {name} {file}");
		}
	}
	println!("derived {}", position(codebase.derived()));
	println!("relations {}", position(codebase.relations()));
	println!("prelude {}", shown(codebase.prelude("format")));
	for problem in &codebase.diagnostics {
		println!(
			"{} {} {} {}",
			problem.code, problem.file, problem.path, problem.message
		);
		if let Some((folder, file)) = problem.conflict {
			println!("\tconflict {} {file}", folder.0);
		}
	}
}

fn position(position: Option<usize>) -> String {
	position.map_or("none".into(), |position| position.to_string())
}

fn shown(entry: Option<Entry>) -> String {
	match entry {
		Some(Entry::File(file)) => format!("file {file}"),
		Some(Entry::Folder(id)) => format!("folder {}", id.0),
		None => "none".into(),
	}
}
