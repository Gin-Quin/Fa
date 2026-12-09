use super::*;

#[test]
fn reserved_names_get_a_suffix() {
	let mut scopes = Scopes::new();
	assert_eq!(scopes.declare("count"), "count");
	assert_eq!(scopes.declare("class"), "class$");
	assert_eq!(scopes.declare("Math"), "Math$");
	assert_eq!(scopes.declare("faFormat"), "faFormat$");
}

/// The identifiers of JavaScript code, without its comments and strings
/// (nor the properties after a `.`).
fn test_identifiers(code: &str) -> HashSet<String> {
	let mut names = HashSet::new();
	let bytes = code.as_bytes();
	let mut index = 0;
	let mut previous = b' ';
	while index < bytes.len() {
		let byte = bytes[index];
		if code[index..].starts_with("//") {
			index = code[index..]
				.find('\n')
				.map_or(bytes.len(), |end| index + end);
		} else if code[index..].starts_with("/*") {
			index = code[index + 2..]
				.find("*/")
				.map_or(bytes.len(), |end| index + end + 4);
		} else if matches!(byte, b'"' | b'\'' | b'`') {
			index += 1;
			while index < bytes.len() && bytes[index] != byte {
				index += if bytes[index] == b'\\' { 2 } else { 1 };
			}
			index += 1;
			previous = byte;
		} else if byte.is_ascii_alphabetic() || byte == b'_' || byte == b'$' {
			let start = index;
			while index < bytes.len()
				&& (bytes[index].is_ascii_alphanumeric() || matches!(bytes[index], b'_' | b'$'))
			{
				index += 1;
			}
			if previous != b'.' {
				names.insert(code[start..index].to_string());
			}
			previous = b'a';
		} else {
			if !byte.is_ascii_whitespace() {
				previous = byte;
			}
			index += 1;
		}
	}
	names
}

/// The output of a script run by Bun; `None` when Bun is missing.
fn test_bun_output(script: &str) -> Option<String> {
	let bun = std::env::var("HOME")
		.map(|home| std::path::PathBuf::from(home).join(".bun/bin/bun"))
		.ok()
		.filter(|path| path.exists())
		.unwrap_or_else(|| std::path::PathBuf::from("bun"));
	// a file, not `bun -e`, which also exposes the `node:` modules
	let name = format!("fa-names-{}-{}.js", std::process::id(), script.len());
	let file = std::env::temp_dir().join(name);
	std::fs::write(&file, script).ok()?;
	let output = std::process::Command::new(bun).arg(&file).output();
	let _ = std::fs::remove_file(&file);
	let output = output.ok()?;
	Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Every global of Bun that the runtime names is reserved, so that a
/// module-level value never shadows it (backends review, finding 12).
#[test]
fn runtime_globals_are_reserved() {
	let Some(output) =
		test_bun_output("console.log(Object.getOwnPropertyNames(globalThis).join(' '))")
	else {
		eprintln!("skipped: Bun is missing");
		return;
	};
	let globals: HashSet<&str> = output.split_whitespace().collect();
	let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime");
	let mut missing = Vec::new();
	for entry in std::fs::read_dir(folder).expect("the runtime") {
		let path = entry.expect("a runtime file").path();
		let name = path.file_name().unwrap().to_string_lossy().into_owned();
		if !name.ends_with(".js") || name.ends_with(".test.js") {
			continue;
		}
		let code = std::fs::read_to_string(&path).expect("a runtime file");
		for identifier in test_identifiers(&code) {
			// `self`: only a parameter of the runtime (and the receiver
			// of every Fa method: reserving it would rename them all)
			if globals.contains(identifier.as_str())
				&& identifier != "self"
				&& !RESERVED.contains(&identifier.as_str())
				&& !missing.contains(&identifier)
			{
				missing.push(identifier);
			}
		}
	}
	missing.sort();
	assert!(missing.is_empty(), "add to `RESERVED`: {missing:?}");
}

/// `OBJECT_PROPERTIES` lists the properties of `Object.prototype`.
#[test]
fn object_properties_are_those_of_bun() {
	let Some(output) = test_bun_output(
		"console.log(Object.getOwnPropertyNames(Object.prototype).sort().join(' '))",
	) else {
		eprintln!("skipped: Bun is missing");
		return;
	};
	let found: Vec<&str> = output.split_whitespace().collect();
	assert_eq!(found, OBJECT_PROPERTIES);
}

#[test]
fn shadowing_gets_a_number() {
	let mut scopes = Scopes::new();
	assert_eq!(scopes.declare("x"), "x");
	scopes.push();
	assert_eq!(scopes.declare("x"), "x$1");
	assert_eq!(scopes.declare("y"), "y");
	scopes.pop();
	scopes.push();
	assert_eq!(scopes.declare("y"), "y");
	scopes.pop();
}
