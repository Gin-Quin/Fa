//! JavaScript names of Fa symbols.
//!
//! A Fa name keeps its spelling in JavaScript, except when that would change
//! its meaning:
//!
//! - a JavaScript reserved word, a global the generated code uses (`Math`,
//!   `BigInt`, `process`…) or a top-level binding of the runtime (a helper,
//!   or its private state: `faJsonConvert`) gets a `$` suffix (`class$`);
//! - a name declared while another name with the same spelling is visible
//!   (Fa shadowing, which JavaScript would turn into a temporal dead zone
//!   error: `let x = x + 1` in an inner block) gets a numbered suffix (`x$1`).
//!
//! Fa identifiers never contain `$`, so the suffixed names and the
//! compiler's temporaries (`$t0`) never collide with user names.

use std::collections::HashSet;

/// JavaScript reserved words, strict-mode and module restrictions included,
/// and the globals the generated code relies on.
const RESERVED: &[&str] = &[
	// keywords and reserved words
	"arguments",
	"await",
	"break",
	"case",
	"catch",
	"class",
	"const",
	"continue",
	"debugger",
	"default",
	"delete",
	"do",
	"else",
	"enum",
	"eval",
	"export",
	"extends",
	"false",
	"finally",
	"for",
	"function",
	"if",
	"implements",
	"import",
	"in",
	"instanceof",
	"interface",
	"let",
	"new",
	"null",
	"package",
	"private",
	"protected",
	"public",
	"return",
	"static",
	"super",
	"switch",
	"this",
	"throw",
	"true",
	"try",
	"typeof",
	"var",
	"void",
	"while",
	"with",
	"yield",
	// globals used by the generated code and the runtime (the test
	// `runtime_globals_are_reserved` checks the runtime's)
	"Array",
	"ArrayBuffer",
	"Atomics",
	"BigInt",
	"Buffer",
	"BigInt64Array",
	"BigUint64Array",
	"Boolean",
	"Bun",
	"DataView",
	"Deno",
	"Error",
	"File",
	"Float32Array",
	"Float64Array",
	"Infinity",
	"Int16Array",
	"Int32Array",
	"Int8Array",
	"Intl",
	"JSON",
	"Map",
	"Math",
	"MessageChannel",
	"NaN",
	"Number",
	"Object",
	"Promise",
	"Proxy",
	"Reflect",
	"RangeError",
	"Set",
	"SharedArrayBuffer",
	"String",
	"Symbol",
	"TextDecoder",
	"TextEncoder",
	"TypeError",
	"SyntaxError",
	"URL",
	"Uint16Array",
	"Uint32Array",
	"Uint8Array",
	"WeakMap",
	"Worker",
	"clearTimeout",
	"console",
	"fetch",
	"globalThis",
	"performance",
	"process",
	"queueMicrotask",
	"setImmediate",
	"setTimeout",
	"structuredClone",
	"undefined",
];

/// The properties of `Object.prototype`: a field of that name would be
/// read through the prototype, or set it (`__proto__`), so its JavaScript
/// property gets a `$` suffix (`constructor$`). The printers and JSON strip
/// the suffix back (`format.js`, `system.js`).
const OBJECT_PROPERTIES: &[&str] = &[
	"__defineGetter__",
	"__defineSetter__",
	"__lookupGetter__",
	"__lookupSetter__",
	"__proto__",
	"constructor",
	"hasOwnProperty",
	"isPrototypeOf",
	"propertyIsEnumerable",
	"toLocaleString",
	"toString",
	"valueOf",
];

/// Whether a field name is a property of `Object.prototype`.
pub fn is_object_property(name: &str) -> bool {
	OBJECT_PROPERTIES.contains(&name)
}

/// Whether a name can't be used as is.
pub fn is_reserved(name: &str) -> bool {
	RESERVED.contains(&name) || crate::runtime::is_binding(name)
}

/// The names visible at a point of the generated code, by scope.
#[derive(Debug, Default)]
pub struct Scopes {
	scopes: Vec<HashSet<String>>,
}

/// Normalize synthesized type spellings into one JavaScript identifier.
pub(crate) fn identifier(wanted: &str) -> String {
	// Synthesized names may include a displayed type (`Wrapper<String>`).
	// Keep them readable while ensuring the spelling is one JS identifier.
	let mut base: String = wanted
		.chars()
		.map(|character| {
			if character.is_ascii_alphanumeric() || matches!(character, '_' | '$') {
				character
			} else {
				'_'
			}
		})
		.collect();
	if !base.starts_with(|character: char| {
		character.is_ascii_alphabetic() || matches!(character, '_' | '$')
	}) {
		base.insert(0, '$');
	}
	base
}

impl Scopes {
	/// One open scope: the module.
	pub fn new() -> Self {
		Self {
			scopes: vec![HashSet::new()],
		}
	}

	/// Opens a scope.
	pub fn push(&mut self) {
		self.scopes.push(HashSet::new());
	}

	/// Closes the innermost scope.
	pub fn pop(&mut self) {
		if self.scopes.len() > 1 {
			self.scopes.pop();
		}
	}

	/// Whether a name is visible in an open scope.
	pub fn is_visible(&self, name: &str) -> bool {
		self.scopes.iter().any(|scope| scope.contains(name))
	}

	/// Declares a name in the module scope (a module-level constant made
	/// while generating an inner scope).
	pub fn declare_global(&mut self, wanted: &str) -> String {
		let base = identifier(wanted);
		let mut name = base.clone();
		let mut index = 1;
		while self.is_visible(&name) || is_reserved(&name) {
			name = format!("{base}${index}");
			index += 1;
		}
		self.scopes[0].insert(name.clone());
		name
	}

	/// Declares a name in the innermost scope: the Fa spelling (as an
	/// identifier: the anonymous export is named after its file), or a
	/// suffixed one when it is reserved or already visible.
	pub fn declare(&mut self, wanted: &str) -> String {
		let base = if wanted.is_empty() {
			"$unnamed".to_string()
		} else if is_reserved(wanted) {
			format!("{wanted}$")
		} else {
			identifier(wanted)
		};
		let mut name = base.clone();
		let mut index = 1;
		while self.is_visible(&name) {
			name = format!("{base}${index}");
			index += 1;
		}
		self.scopes
			.last_mut()
			.expect("the module scope")
			.insert(name.clone());
		name
	}
}

#[cfg(test)]
mod tests;
