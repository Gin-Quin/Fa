//! The registry of diagnostic codes (decision A6 of `design/analyzer-design.md`).
//!
//! One canonical code per condition, owned by the brief of its area, plus the
//! aliases under which the other briefs name the same condition. The codes
//! are statics, one file per brief so that engineers don't conflict. These
//! tables are the source of truth: a new code is added by hand to the file of
//! its area, and a test checks that every code the documentation or the
//! sources name is defined here.
//!
//! ```
//! use fa_analyzer::diagnostics::codes;
//!
//! let code = codes::lookup("EF015").unwrap(); // an alias
//! assert_eq!(code.id, "E-ERR-3");
//! assert!(std::ptr::eq(code, &codes::values::E_ERR_3));
//! ```

use rustc_hash::FxHashMap;
use std::sync::OnceLock;

use crate::diagnostics::CodeInfo;

/// Declares code statics and the `ALL` list of a registry file.
///
/// `NAME = "ID", Severity, ["ALIAS", …], "summary";`
macro_rules! codes {
	($($name:ident = $id:literal, $severity:ident, [$($alias:literal),* $(,)?], $summary:literal;)*) => {
		$(
			#[doc = concat!("`", $id, "`: ", $summary)]
			pub static $name: crate::diagnostics::CodeInfo = crate::diagnostics::CodeInfo {
				id: $id,
				aliases: &[$($alias),*],
				severity: $severity,
				summary: $summary,
			};
		)*

		/// Every code of this file.
		pub static ALL: &[&crate::diagnostics::CodeInfo] = &[$(&$name),*];
	};
}

pub mod advanced;
pub mod analyzer;
pub mod types;
pub mod values;

/// The code lists of every registry file.
pub fn registries() -> [&'static [&'static CodeInfo]; 4] {
	[values::ALL, types::ALL, advanced::ALL, analyzer::ALL]
}

/// Every code of the registry.
pub fn all() -> impl Iterator<Item = &'static CodeInfo> {
	registries().into_iter().flatten().copied()
}

/// The code whose id or one of whose aliases is `name`.
pub fn lookup(name: &str) -> Option<&'static CodeInfo> {
	static INDEX: OnceLock<FxHashMap<&'static str, &'static CodeInfo>> = OnceLock::new();
	let index = INDEX.get_or_init(|| {
		let mut index = FxHashMap::default();
		for code in all() {
			index.insert(code.id, code);
			for &alias in code.aliases {
				index.insert(alias, code);
			}
		}
		index
	});
	index.get(name).copied()
}

#[cfg(test)]
mod tests;
