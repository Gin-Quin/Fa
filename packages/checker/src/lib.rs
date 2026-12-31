//! The checker of Fa: it resolves the names, gives every expression its type and reports what
//! is wrong. `design/checker.md` describes it.

mod access;
mod arithmetic;
mod array_methods;
mod arrays;
mod big_integers;
mod bits;
mod branches;
mod bytes;
mod callbacks;
mod cells;
mod check;
pub mod checked;
pub mod codes;
mod comparisons;
mod compile_time;
mod components;
pub mod configuration;
mod constants;
mod construction;
mod contracts;
mod derived;
mod destructuring;
mod entry;
mod enumerations;
mod errors;
mod expressions;
mod facts;
mod field_facts;
mod fields;
mod function_names;
mod functions;
mod generics;
mod graph;
mod identity;
mod indices;
mod integer_methods;
mod integer_set;
mod integer_unions;
mod intervals;
mod iteration;
mod iterators;
mod list_items;
mod literal_parts;
mod logic;
mod math;
mod members;
mod membership;
mod memory;
mod modules;
mod named_unions;
mod names;
mod object_unions;
mod objects;
mod observers;
mod parallel;
mod parsing;
mod parts;
mod pools;
mod portable;
mod ranges;
mod record_stores;
mod references;
mod refinements;
mod relations;
mod scopes;
mod slices;
mod startup;
mod statements;
mod strings;
mod syntax;
mod table_methods;
mod tables;
mod tasks;
mod testing;
mod tuples;
mod type_difference;
mod type_functions;
mod unwritten_changes;
mod values;
mod when;

pub use check::{
	check, check_after, check_file, check_in_parts, check_loaded_modules, check_modules,
	is_test_file,
};
pub use checked::{Program, Target};
pub use compile_time::{
	Answer, Answers, Asked, Data, MAXIMUM_NESTING, MAXIMUM_VALUES, Read, too_large,
};
pub use fa_parser::{Diagnostic, Severity, SourceMap, SourceSpan};
pub use graph::cycles;
pub use identity::identity;
pub use memory::Memory;
pub use modules::named_files;
pub use syntax::exported_component;

/// What the checker found in a syntax tree.
#[derive(Clone, Debug)]
pub struct Checked {
	/// The checked program, when neither the parser nor the checker reported an error.
	pub program: Option<Program>,
	/// The errors and the warnings of the checker, in the order of the source. The diagnostics
	/// of the parser stay in the syntax tree.
	pub diagnostics: Vec<Diagnostic>,
}

/// A check after an earlier one: see [`check_after`].
pub struct Recheck {
	pub checked: Checked,
	/// The programs that hold the reused functions, when one build checked its files in parts.
	pub parts: Vec<Program>,
	/// What the next check can use, when there is no error.
	pub memory: Option<Memory>,
	/// The files whose bodies were checked, by their positions in the codebase.
	pub read: Vec<usize>,
	/// The values that the check needs first. It starts again with them.
	pub asked: Option<Asked>,
}
