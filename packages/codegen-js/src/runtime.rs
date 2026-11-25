//! The JavaScript runtime of Fa, embedded from `packages/codegen-js/runtime/`.
//!
//! Each runtime file is an ES2022 module (the Bun tests import them as
//! such). Inside a file, every helper starts with a marker line
//!
//! ```js
//! // @fa-helper faFloorDivide deps: DivisionByZero
//! ```
//!
//! and ends where the next marker starts (or at the end of the file). The
//! text before the first marker (the file's comment and its `import` lines)
//! belongs to no helper. A helper is one exported function or class (plus its
//! private module-level state and functions, like a cache), and has no
//! top-level side effect, so any subset of the helpers is a valid program
//! prefix. A helper's top-level declarations start at the start of a line:
//! their names ([`Helper::bindings`]) are reserved for the program
//! (`names::is_reserved`), which shares its module when it is inlined.
//!
//! [`collect_helpers`] resolves the dependencies of a list of helpers and
//! returns their code, deduplicated, with every dependency before its
//! dependents (a class must be declared before a class extending it).

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// The runtime files, in canonical order: helpers are emitted in this order,
/// then in their order inside the file, unless a dependency comes later.
pub const RUNTIME_FILES: &[(&str, &str)] = &[
	("stops.js", include_str!("../runtime/stops.js")),
	("errors.js", include_str!("../runtime/errors.js")),
	("integers.js", include_str!("../runtime/integers.js")),
	("floats.js", include_str!("../runtime/floats.js")),
	("strings.js", include_str!("../runtime/strings.js")),
	("collections.js", include_str!("../runtime/collections.js")),
	("fields.js", include_str!("../runtime/fields.js")),
	("equality.js", include_str!("../runtime/equality.js")),
	("format.js", include_str!("../runtime/format.js")),
	("copy.js", include_str!("../runtime/copy.js")),
	("references.js", include_str!("../runtime/references.js")),
	("relations.js", include_str!("../runtime/relations.js")),
	("reactive.js", include_str!("../runtime/reactive.js")),
	("foreign.js", include_str!("../runtime/foreign.js")),
	("concurrency.js", include_str!("../runtime/concurrency.js")),
	("system.js", include_str!("../runtime/system.js")),
	("net.js", include_str!("../runtime/net.js")),
	("main.js", include_str!("../runtime/main.js")),
	("tasks.js", include_str!("../runtime/tasks.js")),
	("workers.js", include_str!("../runtime/workers.js")),
	("hot.js", include_str!("../runtime/hot.js")),
];

const MARKER: &str = "// @fa-helper ";
const DEPENDENCIES: &str = " deps:";

/// One helper of the runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Helper {
	/// The name the helper exports (`faFloorDivide`, `FaError`).
	pub name: &'static str,
	/// The runtime file that defines it (`integers.js`).
	pub file: &'static str,
	/// The helpers it uses, as written in its marker.
	pub dependencies: Vec<&'static str>,
	/// The names its code declares at the top level: its own and its
	/// private ones (`faJsonConvert`).
	pub bindings: Vec<&'static str>,
	/// Its code, from the line after its marker to the next marker, with
	/// `export` declarations.
	pub code: &'static str,
}

struct Registry {
	helpers: Vec<Helper>,
	by_name: HashMap<&'static str, usize>,
	/// The top-level bindings of every helper.
	bindings: HashSet<&'static str>,
}

fn registry() -> &'static Registry {
	static REGISTRY: OnceLock<Registry> = OnceLock::new();
	REGISTRY.get_or_init(|| {
		let helpers: Vec<Helper> = RUNTIME_FILES
			.iter()
			.flat_map(|(file, source)| parse_helpers(file, source))
			.collect();
		let mut by_name = HashMap::with_capacity(helpers.len());
		for (index, helper) in helpers.iter().enumerate() {
			if by_name.insert(helper.name, index).is_some() {
				panic!("the runtime helper `{}` is defined twice", helper.name);
			}
		}
		let bindings = helpers
			.iter()
			.flat_map(|helper| helper.bindings.iter().copied())
			.collect();
		Registry {
			helpers,
			by_name,
			bindings,
		}
	})
}

impl Helper {
	fn new(
		name: &'static str,
		file: &'static str,
		dependencies: Vec<&'static str>,
		code: &'static str,
	) -> Self {
		let code = code.trim_end();
		let bindings = code.lines().filter_map(declared_name).collect();
		Helper {
			name,
			file,
			dependencies,
			bindings,
			code,
		}
	}
}

/// The name a top-level declaration line declares (`function faRound(…`,
/// `export const faSegmenter = …`, `let faLaterChannel;`).
fn declared_name(line: &'static str) -> Option<&'static str> {
	let line = line.strip_prefix("export ").unwrap_or(line);
	let line = line.strip_prefix("async ").unwrap_or(line);
	let rest = ["function* ", "function ", "class ", "const ", "let "]
		.iter()
		.find_map(|keyword| line.strip_prefix(keyword))?;
	let end = rest
		.find(|character: char| !(character.is_ascii_alphanumeric() || "_$".contains(character)))
		.unwrap_or(rest.len());
	Some(&rest[..end])
}

/// Splits a runtime file into its helpers, at the marker lines.
fn parse_helpers(file: &'static str, source: &'static str) -> Vec<Helper> {
	let mut helpers = Vec::new();
	// (name, dependencies, start of the code)
	let mut current: Option<(&'static str, Vec<&'static str>, usize)> = None;
	let mut offset = 0;
	for line in source.split_inclusive('\n') {
		if let Some(marker) = line.trim_end().strip_prefix(MARKER) {
			if let Some((name, dependencies, start)) = current.take() {
				helpers.push(Helper::new(
					name,
					file,
					dependencies,
					&source[start..offset],
				));
			}
			let (name, dependencies) = match marker.split_once(DEPENDENCIES) {
				Some((name, dependencies)) => {
					(name.trim(), dependencies.split_whitespace().collect())
				}
				None => (marker.trim(), Vec::new()),
			};
			current = Some((name, dependencies, offset + line.len()));
		}
		offset += line.len();
	}
	if let Some((name, dependencies, start)) = current {
		helpers.push(Helper::new(name, file, dependencies, &source[start..]));
	}
	helpers
}

/// Every helper of the runtime, in canonical order.
pub fn helpers() -> &'static [Helper] {
	&registry().helpers
}

/// The helper with this name.
pub fn helper(name: &str) -> Option<&'static Helper> {
	let registry = registry();
	registry
		.by_name
		.get(name)
		.map(|&index| &registry.helpers[index])
}

/// Whether a helper declares this name at the top level of its code.
pub fn is_binding(name: &str) -> bool {
	registry().bindings.contains(name)
}

/// The code of a helper (with its `export`), without its dependencies.
pub fn runtime_helper(name: &str) -> Option<&'static str> {
	helper(name).map(|helper| helper.code)
}

/// The direct dependencies of a helper.
pub fn helper_dependencies(name: &str) -> Option<&'static [&'static str]> {
	helper(name).map(|helper| helper.dependencies.as_slice())
}

/// The helpers needed by `names` (the helpers themselves and their
/// dependencies, transitively), each once, every dependency before its
/// dependents, and otherwise in canonical order whatever the order of `names`.
///
/// Panics on an unknown helper name: the backend only asks for helpers it
/// knows.
pub fn resolve_helpers<I, S>(names: I) -> Vec<&'static Helper>
where
	I: IntoIterator<Item = S>,
	S: AsRef<str>,
{
	let registry = registry();
	let mut roots: Vec<usize> = names
		.into_iter()
		.map(|name| {
			let name = name.as_ref();
			*registry
				.by_name
				.get(name)
				.unwrap_or_else(|| panic!("unknown runtime helper `{name}`"))
		})
		.collect();
	roots.sort_unstable();
	roots.dedup();

	// Depth-first, post-order: a helper is emitted after its dependencies. A
	// cycle (two functions calling each other) is fine: functions are hoisted.
	let mut visited = vec![false; registry.helpers.len()];
	let mut order = Vec::new();
	for root in roots {
		visit(registry, root, &mut visited, &mut order);
	}
	order
		.into_iter()
		.map(|index| &registry.helpers[index])
		.collect()
}

fn visit(registry: &Registry, index: usize, visited: &mut [bool], order: &mut Vec<usize>) {
	if visited[index] {
		return;
	}
	visited[index] = true;
	let mut dependencies: Vec<usize> = registry.helpers[index]
		.dependencies
		.iter()
		.map(|name| {
			*registry.by_name.get(name).unwrap_or_else(|| {
				panic!(
					"the runtime helper `{}` depends on `{name}`, which doesn't exist",
					registry.helpers[index].name
				)
			})
		})
		.collect();
	dependencies.sort_unstable();
	for dependency in dependencies {
		visit(registry, dependency, visited, order);
	}
	order.push(index);
}

/// The code of the helpers needed by `names` (see [`resolve_helpers`]), as
/// one JavaScript chunk that keeps the `export`s: a valid ES module, to write
/// as the runtime module of a program (`runtime.js`), which its modules
/// import, so that its classes (`FaError`...) are shared by all of them.
pub fn collect_helpers<I, S>(names: I) -> String
where
	I: IntoIterator<Item = S>,
	S: AsRef<str>,
{
	let mut chunk = String::new();
	for helper in resolve_helpers(names) {
		chunk.push_str(helper.code);
		chunk.push_str("\n\n");
	}
	chunk.truncate(chunk.trim_end().len());
	if !chunk.is_empty() {
		chunk.push('\n');
	}
	chunk
}

/// Like [`collect_helpers`], without the `export` keywords: a chunk to inline
/// at the start of a single-module program.
pub fn collect_helpers_inline<I, S>(names: I) -> String
where
	I: IntoIterator<Item = S>,
	S: AsRef<str>,
{
	collect_helpers(names)
		.split_inclusive('\n')
		.map(|line| line.strip_prefix("export ").unwrap_or(line))
		.collect()
}

#[cfg(test)]
mod tests {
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
			!before.is_some_and(is_identifier_character)
				&& !after.is_some_and(is_identifier_character)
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
}
