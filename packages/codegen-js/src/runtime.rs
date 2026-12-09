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
mod tests;
