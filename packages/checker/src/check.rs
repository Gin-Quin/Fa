//! The walk over one file: the state shared by every body, the diagnostics, the types written
//! in the source and the checked program at the end.

use fa_parser::{Diagnostic, Name, Node, SourceSpan, TypedSyntaxTree};

use crate::checked::{Body as CheckedBody, Local, Program, Target, Type};
use crate::codes;
use crate::functions::FunctionEntry;
use crate::scopes::{Body, LocalState};
use crate::syntax::{self, Later, View};
use crate::{Checked, statements};

pub struct Checker<'tree> {
	pub tree: &'tree TypedSyntaxTree,
	pub target: Target,
	pub diagnostics: Vec<Diagnostic>,
	pub functions: Vec<FunctionEntry<'tree>>,
	/// The names of the values declared at the top level, which a function can't read yet.
	pub top_level_values: Vec<&'tree str>,
}

/// The names of the standard library and of the types of later levels: using one is not a typo.
const LATER_NAMES: &[&str] = &[
	"Array",
	"BigInt",
	"Byte",
	"Float",
	"Float32",
	"Float64",
	"Int8",
	"Int16",
	"Int32",
	"Int64",
	"Int128",
	"Map",
	"Math",
	"Never",
	"None",
	"Optional",
	"Percentage",
	"Set",
	"Tuple",
	"UInt8",
	"UInt16",
	"UInt32",
	"UInt64",
	"UInt128",
];

pub fn check(tree: &TypedSyntaxTree, target: Target) -> Checked {
	let mut checker = Checker {
		tree,
		target,
		diagnostics: Vec::new(),
		functions: Vec::new(),
		top_level_values: Vec::new(),
	};
	let statements = match syntax::node(tree, tree.root) {
		Node::Module { statements } => statements.as_slice(),
		_ => &[],
	};
	checker.collect_signatures(statements);
	checker.check_functions();
	let entry = statements::top_level(&mut checker, statements);
	checker.finish(entry)
}

impl<'tree> Checker<'tree> {
	pub fn text(&self, name: Name) -> &'tree str {
		self.tree.name(name)
	}

	pub fn span(&self, index: usize) -> SourceSpan {
		syntax::span(self.tree, index)
	}

	pub fn error(&mut self, code: &'static str, message: impl Into<String>, span: SourceSpan) {
		self.diagnostics
			.push(Diagnostic::error(message, span).with_code(code));
	}

	pub fn warning(&mut self, code: &'static str, message: impl Into<String>, span: SourceSpan) {
		self.diagnostics
			.push(Diagnostic::warning(message, span).with_code(code));
	}

	pub fn later(&mut self, later: Later, span: SourceSpan) {
		let Later { construct, level } = later;
		self.error(
			codes::LATER_LEVEL,
			format!("{construct} is not available yet (language level {level})"),
			span,
		);
	}

	/// Reports a name that nothing declares, unless it names a part of a later level.
	pub fn undeclared(&mut self, name: &str, span: SourceSpan) {
		if LATER_NAMES.contains(&name) {
			self.later(
				Later {
					construct: "the standard library and its types",
					level: 1,
				},
				span,
			);
		} else {
			self.error(
				codes::UNDECLARED,
				format!("`{name}` is not declared: declare it with `let` or `mutable` first"),
				span,
			);
		}
	}

	/// The type written at `index`. `Void` is accepted only where `allow_void` says so.
	pub fn written_type(&mut self, index: usize, allow_void: bool) -> Option<Type> {
		let span = self.span(index);
		let name = match syntax::view(self.tree, index) {
			View::Name(name) => self.text(name),
			View::Invalid => return None,
			View::Later(later) => {
				self.later(later, span);
				return None;
			}
			_ => {
				self.later(
					Later {
						construct: "this type",
						level: 1,
					},
					span,
				);
				return None;
			}
		};
		match name {
			"Integer" => Some(Type::Integer),
			"Boolean" => Some(Type::Boolean),
			"String" => Some(Type::String),
			"Void" if allow_void => Some(Type::Void),
			"Void" => {
				self.error(
					codes::VOID_VALUE,
					"`Void` is the type of no value: a value can't have it",
					span,
				);
				None
			}
			_ if LATER_NAMES.contains(&name) => {
				self.later(
					Later {
						construct: "this type",
						level: 1,
					},
					span,
				);
				None
			}
			_ => {
				self.error(
					codes::UNKNOWN_TYPE,
					format!("`{name}` is not a type: use `Integer`, `Boolean` or `String`"),
					span,
				);
				None
			}
		}
	}

	/// Reports the parameters and the local values that are never read.
	pub fn report_unused(&mut self, body: &Body<'tree>) {
		let unused: Vec<(String, SourceSpan)> = body
			.unused()
			.map(|local| (local.name.to_string(), local.name_span))
			.collect();
		for (name, span) in unused {
			self.warning(
				codes::UNUSED_VALUE,
				format!("`{name}` is never used: remove it, or start its name with `_`"),
				span,
			);
		}
	}

	fn finish(mut self, entry: Option<CheckedBody>) -> Checked {
		self.diagnostics = without_parser_overlaps(self.diagnostics, self.tree);
		self.diagnostics
			.sort_by_key(|diagnostic| (diagnostic.span.start, diagnostic.span.end));
		let has_errors = self.tree.has_errors()
			|| self
				.diagnostics
				.iter()
				.any(|diagnostic| diagnostic.is_error());
		let functions: Option<Vec<_>> = self
			.functions
			.iter_mut()
			.map(|function| function.checked.take())
			.collect();
		let program = match (has_errors, functions, entry) {
			(false, Some(functions), Some(entry)) => Some(Program {
				target: self.target,
				functions,
				entry,
			}),
			_ => None,
		};
		Checked {
			program,
			diagnostics: self.diagnostics,
		}
	}
}

/// The checked body, when every local has a type.
pub fn checked_body(body: Body<'_>, block: crate::checked::Block) -> Option<CheckedBody> {
	let locals = body
		.locals
		.into_iter()
		.map(
			|LocalState {
			     name, value_type, ..
			 }| {
				value_type.map(|value_type| Local {
					name: name.to_string(),
					value_type,
				})
			},
		)
		.collect::<Option<Vec<_>>>()?;
	Some(CheckedBody { locals, block })
}

/// A diagnostic of the checker on code that the parser already reported is a consequence of
/// that error: it is left out.
fn without_parser_overlaps(
	diagnostics: Vec<Diagnostic>,
	tree: &TypedSyntaxTree,
) -> Vec<Diagnostic> {
	let parser_errors: Vec<SourceSpan> = tree
		.diagnostics
		.iter()
		.filter(|diagnostic| diagnostic.is_error())
		.map(|diagnostic| diagnostic.span)
		.collect();
	diagnostics
		.into_iter()
		.filter(|diagnostic| {
			!parser_errors.iter().any(|parser_error| {
				diagnostic.span.start < parser_error.end.max(parser_error.start + 1)
					&& parser_error.start < diagnostic.span.end.max(diagnostic.span.start + 1)
			})
		})
		.collect()
}
