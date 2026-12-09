use std::collections::HashSet;

use super::*;

fn is_identifier_character(character: char) -> bool {
	character.is_ascii_alphanumeric() || character == '_' || character == '$'
}

/// The code without its comments (`//` to the end of the line, `/* */`).
fn strip_comments(code: &str) -> String {
	let mut stripped = String::with_capacity(code.len());
	let mut rest = code;
	while !rest.is_empty() {
		if let Some(after) = rest.strip_prefix("/*") {
			rest = after.split_once("*/").map_or("", |(_, after)| after);
		} else if let Some(after) = rest.strip_prefix("//") {
			rest = after.split_once('\n').map_or("", |(_, after)| after);
			stripped.push('\n');
		} else {
			let character = rest.chars().next().unwrap();
			stripped.push(character);
			rest = &rest[character.len_utf8()..];
		}
	}
	stripped
}

/// Whether `code` mentions the identifier `name` as a whole word.
fn mentions(code: &str, name: &str) -> bool {
	code.match_indices(name).any(|(start, _)| {
		let before = code[..start].chars().next_back();
		let after = code[start + name.len()..].chars().next();
		!before.is_some_and(is_identifier_character) && !after.is_some_and(is_identifier_character)
	})
}

/// The declarations of `code` outside every bracket, found by scanning
/// its tokens (comments, strings and regular expressions skipped),
/// independently of the lines the extraction reads: the name of each, or
/// the line of a declaration the extraction can't read (indented,
/// destructuring, several declarators).
fn test_top_level_declarations(code: &'static str) -> Vec<Result<&'static str, String>> {
	let mut declarations = Vec::new();
	let mut depth = 0i32;
	let mut previous_word = "";
	// the last character outside a word: a `/` after an operator starts
	// a regular expression, after a value it divides
	let mut previous_sign = ';';
	// in a `const`, `let` or `var` declaration, until its `;`
	let mut in_declarators = false;
	let mut rest = code;
	while let Some(character) = rest.chars().next() {
		let offset = code.len() - rest.len();
		let line = || {
			let start = code[..offset].rfind('\n').map_or(0, |index| index + 1);
			code[start..].lines().next().unwrap_or_default()
		};
		let unreadable = || {
			Err(format!(
				"`{}`: write a top-level declaration of the runtime at the start of its line, with one name (`function name(`, `class Name`, `const name = …;`), so that the extraction reads and reserves it",
				line()
			))
		};
		if rest.starts_with("//") {
			rest = rest.split_once('\n').map_or("", |(_, after)| after);
		} else if rest.starts_with("/*") {
			rest = rest[2..].split_once("*/").map_or("", |(_, after)| after);
		} else if character == '/'
			&& (previous_word == "return" || "(,=:[!&|?{};".contains(previous_sign))
		{
			let mut escaped = false;
			let mut in_class = false;
			let end = rest[1..]
				.find(|next: char| {
					let closes = !escaped && !in_class && next == '/';
					if !escaped {
						in_class = (in_class || next == '[') && !(in_class && next == ']');
					}
					escaped = !escaped && next == '\\';
					closes
				})
				.expect("a closed regular expression");
			rest = &rest[end + 2..];
			previous_sign = ')';
		} else if matches!(character, '"' | '\'' | '`') {
			let mut escaped = false;
			let end = rest[1..]
				.find(|next: char| {
					let closes = !escaped && next == character;
					escaped = !escaped && next == '\\';
					closes
				})
				.expect("a closed string");
			rest = &rest[end + 2..];
			previous_sign = ')';
		} else if is_identifier_character(character) {
			let end = rest
				.find(|next: char| !is_identifier_character(next))
				.unwrap_or(rest.len());
			let word = &rest[..end];
			if word == "var" && previous_sign != '.' {
				declarations.push(Err(format!(
					"`{}`: declare with `let` or `const`: a `var` in a block is a module-level binding the extraction doesn't see",
					line()
				)));
			}
			if depth == 0 && matches!(previous_word, "function" | "class" | "const" | "let") {
				in_declarators = !matches!(previous_word, "function" | "class");
				declarations.push(match declared_name(line()) {
					Some(name) if name == word => Ok(word),
					_ => unreadable(),
				});
			}
			previous_word = word;
			previous_sign = ')';
			rest = &rest[end..];
		} else {
			if character == '\\' {
				declarations.push(Err(format!(
					"`{}`: write the identifier without an escape (`\\u…`), so that the extraction reads its name",
					line()
				)));
			}
			if depth == 0 {
				let destructuring = matches!(previous_word, "const" | "let" | "var")
					&& matches!(character, '{' | '[');
				if destructuring || (in_declarators && character == ',') {
					declarations.push(unreadable());
				}
				in_declarators &= character != ';';
			}
			match character {
				'{' | '(' | '[' => depth += 1,
				'}' | ')' | ']' => depth -= 1,
				_ => {}
			}
			if !character.is_whitespace() && character != '*' {
				previous_word = "";
				previous_sign = character;
			}
			rest = &rest[character.len_utf8()..];
		}
	}
	assert_eq!(depth, 0, "unbalanced brackets in:\n{code}");
	declarations
}

/// A standalone program inlines the helpers into its module: every name
/// a helper declares at the top level, private ones included, is
/// reserved, so a Fa name of the same spelling is the one renamed. A
/// declaration the extraction can't read fails, whatever its name.
#[test]
fn every_top_level_binding_of_a_helper_is_reserved() {
	let mut problems = Vec::new();
	let mut private = Vec::new();
	for helper in helpers() {
		for declaration in test_top_level_declarations(helper.code) {
			match declaration {
				Ok(name) if !crate::names::is_reserved(name) => {
					problems.push(format!("`{name}` of `{}` is not reserved", helper.name));
				}
				Ok(name) if name != helper.name => private.push(name),
				Ok(_) => {}
				Err(problem) => problems.push(format!("in `{}`, {problem}", helper.name)),
			}
		}
	}
	assert!(problems.is_empty(), "{problems:#?}");
	assert!(
		private.contains(&"faJsonConvert"),
		"the scan misses private bindings: {private:?}"
	);
}

/// The guard reads the forms the extraction reads, and refuses the
/// others (review of task 43: each refused form escaped it).
#[test]
fn the_guard_refuses_the_declarations_the_extraction_cannot_read() {
	for readable in [
		"function faA(value) {\n\treturn value / 2;\n}",
		"export async function* faB() {}",
		"class FaC extends FaD {\n\tstatic x = /[{]/;\n}",
		"export const faE = Object.freeze({ a: 1, b: [2, 3] });",
		"let faG;\nconst faH = (a, b) => [a, b];",
	] {
		let declarations = test_top_level_declarations(readable);
		assert!(
			!declarations.is_empty() && declarations.iter().all(Result::is_ok),
			"{readable}: {declarations:?}"
		);
	}
	for unreadable in [
		" function faIndented() {}",
		"const { faObject } = { faObject: 1 };",
		"let [faArray] = [1];",
		"const faFirst = 1, faSecond = 2;",
		"let faFirst,\n\tfaSecond;",
		"function faA(x) {\n\tif (x) {\n\t\tvar faHidden = 1;\n\t}\n}",
		"var faVariable = 1;",
		"function fa\\u004Aason() {}",
		"const faJson\\u0043onvert = 1;",
	] {
		let declarations = test_top_level_declarations(unreadable);
		assert!(
			declarations.iter().any(Result::is_err),
			"{unreadable}: {declarations:?}"
		);
	}
}

#[test]
fn every_runtime_file_is_embedded() {
	let directory = concat!(env!("CARGO_MANIFEST_DIR"), "/runtime");
	let mut on_disk: Vec<String> = std::fs::read_dir(directory)
		.unwrap()
		.map(|entry| entry.unwrap().file_name().into_string().unwrap())
		.filter(|name| name.ends_with(".js") && !name.ends_with(".test.js"))
		.collect();
	on_disk.sort();
	let mut embedded: Vec<String> = RUNTIME_FILES
		.iter()
		.map(|(file, _)| file.to_string())
		.collect();
	embedded.sort();
	assert_eq!(on_disk, embedded);
}

#[test]
fn helpers_are_parsed_from_the_markers() {
	assert!(helpers().len() > 100, "only {} helpers", helpers().len());
	let floor = helper("faFloorDivide").unwrap();
	assert_eq!(floor.file, "integers.js");
	assert_eq!(
		floor.dependencies,
		vec!["DivisionByZero", "faFloorQuotient"]
	);
	assert!(floor.code.contains("export function faFloorDivide(a, b) {"));
	assert!(floor.code.ends_with('}'));
	assert!(!floor.code.contains("@fa-helper"));
	assert_eq!(helper_dependencies("faWrap"), Some(&[][..]));
	assert_eq!(runtime_helper("nothing"), None);
}

#[test]
fn each_helper_exports_exactly_itself() {
	for helper in helpers() {
		let exports: Vec<&str> = helper
			.code
			.lines()
			.filter_map(|line| line.strip_prefix("export "))
			.collect();
		assert_eq!(
			exports.len(),
			1,
			"`{}` must export one declaration: {exports:?}",
			helper.name
		);
		let declared = exports[0]
			.strip_prefix("function* ")
			.or_else(|| exports[0].strip_prefix("function "))
			.or_else(|| exports[0].strip_prefix("async function "))
			.or_else(|| exports[0].strip_prefix("class "))
			.or_else(|| exports[0].strip_prefix("const "))
			.or_else(|| exports[0].strip_prefix("let "))
			.unwrap_or_else(|| panic!("`{}` exports `{}`", helper.name, exports[0]));
		let declared: String = declared
			.chars()
			.take_while(|&c| is_identifier_character(c))
			.collect();
		assert_eq!(declared, helper.name);
	}
}

#[test]
fn dependencies_exist_and_are_not_the_helper_itself() {
	for helper in helpers() {
		let mut seen = HashSet::new();
		for dependency in &helper.dependencies {
			assert!(
				self::helper(dependency).is_some(),
				"`{}` depends on unknown `{dependency}`",
				helper.name
			);
			assert_ne!(
				*dependency, helper.name,
				"`{}` depends on itself",
				helper.name
			);
			assert!(
				seen.insert(dependency),
				"`{}` lists `{dependency}` twice",
				helper.name
			);
		}
	}
}

#[test]
fn every_helper_used_in_code_is_a_declared_dependency() {
	let mut missing = Vec::new();
	for helper in helpers() {
		let code = strip_comments(helper.code);
		for other in helpers() {
			if other.name != helper.name
				&& mentions(&code, other.name)
				&& !helper.dependencies.contains(&other.name)
			{
				missing.push(format!("`{}` uses `{}`", helper.name, other.name));
			}
		}
	}
	assert!(missing.is_empty(), "undeclared dependencies: {missing:#?}");
}

#[test]
fn every_declared_dependency_is_used() {
	let mut unused = Vec::new();
	for helper in helpers() {
		let code = strip_comments(helper.code);
		for dependency in &helper.dependencies {
			if !mentions(&code, dependency) {
				unused.push(format!("`{}` declares `{dependency}`", helper.name));
			}
		}
	}
	assert!(unused.is_empty(), "unused dependencies: {unused:#?}");
}

#[test]
fn collecting_resolves_dependencies_transitively() {
	let names: Vec<&str> = resolve_helpers(["faIntegerRound"])
		.iter()
		.map(|h| h.name)
		.collect();
	for required in [
		"faIntegerRound",
		"faFloatToIntegerResult",
		"faRound",
		"ArithmeticError",
		"FaError",
		"faOverflow",
		"faStop",
		"FaStop",
	] {
		assert!(
			names.contains(&required),
			"missing `{required}` in {names:?}"
		);
	}
}

#[test]
fn collecting_puts_dependencies_first_and_deduplicates() {
	let resolved = resolve_helpers([
		"IndexError",
		"faIndex",
		"IndexError",
		"FaError",
		"faNormalizeIndex",
	]);
	let names: Vec<&str> = resolved.iter().map(|h| h.name).collect();
	let unique: HashSet<&str> = names.iter().copied().collect();
	assert_eq!(unique.len(), names.len(), "duplicates in {names:?}");
	for (position, helper) in resolved.iter().enumerate() {
		for dependency in &helper.dependencies {
			let dependency_position = names.iter().position(|name| name == dependency).unwrap();
			// A cycle can only involve functions, which are hoisted; the
			// classes this test reaches have no cycle.
			if !helper.code.contains("function") || helper.code.contains(" extends ") {
				assert!(
					dependency_position < position,
					"`{dependency}` after `{}`",
					helper.name
				);
			}
		}
	}
	let position = |name: &str| names.iter().position(|n| *n == name).unwrap();
	assert!(position("FaError") < position("IndexError"));
	assert!(position("faNormalizeIndex") < position("faIndex"));
}

#[test]
fn collecting_does_not_depend_on_the_order_of_the_names() {
	assert_eq!(
		collect_helpers(["faCharacters", "faFloorModulo", "faFormat"]),
		collect_helpers(["faFormat", "faFloorModulo", "faCharacters", "faFormat"])
	);
}

#[test]
fn collected_chunks_are_separated_and_end_with_a_newline() {
	let chunk = collect_helpers(["faWrap", "faWrapBig"]);
	assert!(chunk.starts_with("/**"));
	assert!(chunk.ends_with("}\n"));
	assert_eq!(chunk.matches("export function").count(), 2);
	assert!(chunk.contains("}\n\n/**"));
	assert_eq!(collect_helpers(Vec::<&str>::new()), "");
}

#[test]
fn inline_chunks_have_no_exports() {
	let chunk = collect_helpers_inline(["faFormat", "faRun", "IndexError"]);
	assert!(!chunk.contains("export "));
	assert!(chunk.contains("\nfunction faFormat(value) {"));
	assert!(chunk.contains("\nclass IndexError extends FaError {"));
}

#[test]
fn module_state_belongs_to_its_helper() {
	let chunk = collect_helpers(["faCharacters"]);
	assert!(chunk.contains("export const faSegmenter = new Intl.Segmenter"));
}

#[test]
#[should_panic(expected = "unknown runtime helper `faNothing`")]
fn collecting_an_unknown_helper_panics() {
	collect_helpers(["faNothing"]);
}
