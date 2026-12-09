use rustc_hash::FxHashSet;

use super::*;
use crate::diagnostics::Severity;

#[test]
fn no_id_or_alias_appears_twice() {
	let mut seen = FxHashSet::default();
	for code in all() {
		assert!(seen.insert(code.id), "{} defined twice", code.id);
		for alias in code.aliases {
			assert!(
				seen.insert(*alias),
				"{alias} used twice (alias of {})",
				code.id
			);
		}
	}
}

#[test]
fn every_code_has_a_summary() {
	for code in all() {
		assert!(!code.summary.is_empty(), "{} has no summary", code.id);
	}
}

/// Words shaped like codes that are not codes.
const NOT_CODES: &[&str] = &["INT128", "UINT128", "LEB128"];

/// `E-NUM-10`, `W-ERR-1`: `E-` or `W-`, a word, `-`, a number;
/// `REF013`, `CLI008`: two to five capitals and three digits.
fn is_code(word: &str) -> bool {
	let lettered = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_uppercase());
	let numbered = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
	match word.split('-').collect::<Vec<_>>()[..] {
		["E" | "W", area, number] => lettered(area) && numbered(number),
		[word] => {
			let (letters, digits) = word.split_at(word.len().saturating_sub(3));
			(2..=5).contains(&letters.len()) && lettered(letters) && numbered(digits)
		}
		_ => false,
	}
}

/// Adds the code-shaped words of the Markdown and Rust files under `path`
/// (the registry itself excepted) to `found`, with their file.
fn collect_codes(path: &std::path::Path, found: &mut Vec<(String, String)>) {
	if path.is_dir() {
		for entry in std::fs::read_dir(path).expect("a readable folder") {
			collect_codes(&entry.expect("an entry").path(), found);
		}
		return;
	}
	let is_registry = path
		.parent()
		.is_some_and(|folder| folder.ends_with("diagnostics/codes"));
	let is_text = path
		.extension()
		.is_some_and(|extension| extension == "md" || extension == "rs");
	if is_registry || !is_text {
		return;
	}
	let text = std::fs::read_to_string(path).expect("a text file");
	for word in text.split(|c: char| !c.is_ascii_alphanumeric() && c != '-') {
		if is_code(word) && !NOT_CODES.contains(&word) {
			found.push((word.to_string(), path.display().to_string()));
		}
	}
}

/// Every code the documentation names, and every code the sources of the
/// packages emit or mention, is defined in the registry.
#[test]
fn every_code_named_is_registered() {
	let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
	let mut found = Vec::new();
	collect_codes(&root.join("documentation"), &mut found);
	assert!(
		found.len() > 100,
		"only {} codes in the documentation",
		found.len()
	);
	let documented = found.len();
	for package in std::fs::read_dir(root.join("packages")).expect("the packages") {
		collect_codes(&package.expect("a package").path().join("src"), &mut found);
	}
	let named = found.len() - documented;
	assert!(named > 1000, "only {named} codes in the sources");
	let missing: Vec<_> = found
		.iter()
		.filter(|(code, _)| lookup(code).is_none())
		.collect();
	assert!(missing.is_empty(), "codes not in the registry: {missing:?}");
}

#[test]
fn code_shaped_words() {
	for code in [
		"E-NUM-10", "W-ERR-1", "REF013", "CL005", "CONC018", "TEST004",
	] {
		assert!(is_code(code), "{code}");
	}
	for word in [
		"E-NUM",
		"W001",
		"ABCDEF123",
		"REF01",
		"REF0134",
		"e-num-10",
		"X-NUM-1",
		"Int128",
	] {
		assert!(!is_code(word), "{word}");
	}
}

#[test]
fn codes_live_in_the_file_of_their_brief() {
	let is_values = |id: &str| id.starts_with("E-") || id.starts_with("W-");
	assert!(values::ALL.iter().all(|code| is_values(code.id)));
	assert!(types::ALL.iter().all(|code| !is_values(code.id)));
	assert!(advanced::ALL.iter().all(|code| !is_values(code.id)));
	assert!(analyzer::ALL.iter().all(|code| code.id.starts_with("AN")));
}

#[test]
fn aliases_resolve_to_their_canonical_code() {
	for (alias, canonical) in [
		("EF015", "E-ERR-3"),
		("EF030", "REF013"),
		("E-DECL-16", "REF001"),
		("FN010", "EFF020"),
		("CV001", "E-NUM-11"),
		("CL060", "E-NUM-17"),
		("WEF002", "W-ERR-1"),
		("E-TYPE-2", "TY040"),
		("TY002", "E-TYPE-1"),
		("TEST001", "E-BOOL-1"),
		("TY009", "E-DECL-2"),
		("FN001", "E-DECL-6"),
		("FN014", "E-DO-2"),
		("TY070", "E-DECL-9"),
		("EF041", "EFF008"),
		("EF044", "EFF009"),
		("WEF001", "EFF011"),
		("W-ERR-3", "E-ERR-10"),
		("EF016", "REQ001"),
	] {
		assert_eq!(
			lookup(alias).map(|code| code.id),
			Some(canonical),
			"{alias}"
		);
	}
	assert_eq!(lookup("E-NUM-10").map(|code| code.id), Some("E-NUM-10"));
	assert!(lookup("E-NUM-999").is_none());
}

#[test]
fn severities_follow_the_briefs() {
	assert_eq!(lookup("W-DO-2").unwrap().severity, Severity::Warning);
	assert_eq!(lookup("WTY001").unwrap().severity, Severity::Warning);
	assert_eq!(lookup("EFF011").unwrap().severity, Severity::Error);
	assert_eq!(lookup("W-ERR-3").unwrap().severity, Severity::Error);
	assert_eq!(lookup("MOD013").unwrap().severity, Severity::Warning);
	assert_eq!(lookup("E-NUM-10").unwrap().severity, Severity::Error);
	assert_eq!(lookup("REF001").unwrap().severity, Severity::Error);
}

#[test]
fn the_registry_covers_every_brief() {
	let names: Vec<_> = all()
		.flat_map(|code| std::iter::once(code.id).chain(code.aliases.iter().copied()))
		.collect();
	// A condition can move into another brief's registry when it becomes
	// an alias. Count its public names, regardless of their canonical owner.
	let values = names
		.iter()
		.filter(|name| name.starts_with("E-") || name.starts_with("W-"))
		.count();
	let types = names
		.iter()
		.filter(|name| {
			let name = name.strip_prefix('W').unwrap_or(name);
			["TY", "GN", "TF", "CV", "FN", "EF", "CL"]
				.iter()
				.any(|prefix| name.strip_prefix(prefix).is_some_and(|n| n.len() == 3))
		})
		.count();
	assert!(values > 150, "only {values} values codes and aliases");
	assert!(types > 150, "only {types} types codes and aliases");
	assert!(names.len() - values - types >= 149);
}
