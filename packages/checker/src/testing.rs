//! A test file declares helpers, then gives each test its own copy of their initial values.
//! The checker visits the initializers once. The facts at the start of one body can never
//! reflect an assignment made by another.

use std::collections::HashMap;

use fa_parser::{Diagnostic, SourceSpan};

use crate::check::{Checker, checked_body};
use crate::checked::{Block, Body as CheckedBody, StoredCode, Test, TestMode, Type};
use crate::codes;
use crate::compile_time::Data;
use crate::identity::identity;
use crate::scopes::{Body, ReturnRule};
use crate::statements;
use crate::syntax::{self, View};
use crate::values::{BlockValue, Wants};

pub fn check<'tree>(
	checker: &mut Checker<'tree>,
	statements: &[usize],
	tests: &mut Vec<Test>,
) -> Option<CheckedBody> {
	let mut body = Body::new(ReturnRule::TopLevel);
	let mut declarations = checker.kept(statements);
	declarations.retain(|&index| {
		!checker.is_alias(index)
			&& matches!(
				syntax::view(checker.tree, index),
				View::Declaration { .. } | View::Destructuring { .. } | View::Use { .. }
			)
	});
	let setup = statements::check_statements(checker, &mut body, &declarations, Wants::Discard);
	if setup.is_some() {
		checker.report_unused(&body);
		// Local declarations in the initializers have already been checked for unused values.
		for local in &mut body.locals {
			local.is_read = true;
		}
	}
	let mut suite = Suite { body, setup, tests };
	suite.group(checker, statements, "", &mut HashMap::new());
	suite.setup?;
	// Initializers run at the start of each test, never at the top level.
	Some(CheckedBody {
		is_async: false,
		requirements: Vec::new(),
		returned: None,
		locals: vec![],
		modules: vec![],
		stored_code: StoredCode::default(),
		block: Block::default(),
		errors: Type::Never,
		gives_fresh: false,
		changes: Vec::new(),
		renewed: Default::default(),
	})
}

struct Suite<'tree, 'tests> {
	body: Body<'tree>,
	setup: Option<BlockValue>,
	tests: &'tests mut Vec<Test>,
}

impl<'tree> Suite<'tree, '_> {
	/// `names` are those of the tests found so far in the group.
	fn group(
		&mut self,
		checker: &mut Checker<'tree>,
		statements: &[usize],
		prefix: &str,
		names: &mut HashMap<String, SourceSpan>,
	) {
		for index in checker.kept(statements) {
			let span = checker.span(index);
			if syntax::export(checker.tree, index).is_some() {
				checker.error(
					codes::TEST_FILE_STATEMENT,
					"A test file has no export",
					span,
				);
				continue;
			}
			if let Some((name, members)) = syntax::namespace(checker.tree, index) {
				let group = checker.text(name);
				checker.nested(span, 1, |checker| {
					checker.in_namespace(name, |checker| {
						let prefix = format!("{prefix}{group}.");
						self.group(checker, members, &prefix, &mut HashMap::new())
					})?;
					Some(())
				});
				continue;
			}
			match syntax::view(checker.tree, index) {
				View::Test {
					name: written,
					mode,
					is_compiled,
					body,
				} => {
					let Some(name) = Self::test_name(checker, written, names) else {
						continue;
					};
					if is_compiled {
						let body = compiled(checker, body);
						if let Some(body) = body.filter(|_| mode != TestMode::Skip) {
							checker.compiled_test(index, written, &name, body);
						}
					} else if let Some(body) = self.test(checker, body) {
						let scope = checker.modules.scope_identity(checker.modules.current);
						self.tests.push(Test {
							identity: identity((scope, format!("test {name}"))),
							name: format!("{prefix}{name}"),
							span,
							mode,
							body,
						});
					}
				}
				View::StaticFor(source) => {
					for (turn, bound) in checker.turns(None, &source).unwrap_or_default() {
						checker.in_turn(None, source.body, turn, bound, |checker, _| {
							self.branch(checker, source.body, prefix, names);
						});
					}
				}
				// One of a file is known already: this one depends on the turn around it.
				View::StaticIf {
					condition,
					then_body,
					else_body,
				} => {
					let holds = checker.static_condition(None, condition);
					let kept =
						holds.and_then(|holds| if holds { Some(then_body) } else { else_body });
					if let Some(kept) = kept {
						self.branch(checker, kept, prefix, names);
					}
				}
				View::TypeDeclaration { .. }
				| View::Static { .. }
				| View::Function { .. }
				| View::Declaration { .. }
				| View::Destructuring { .. } => {}
				_ if syntax::alias(checker.tree, index).is_some() => {}
				_ => {
					let message =
						"A test file only declares values, functions, types, test groups and tests";
					checker.error(codes::TEST_FILE_STATEMENT, message, span);
				}
			}
		}
	}

	/// The code of an `@if` or an `@for`.
	fn branch(
		&mut self,
		checker: &mut Checker<'tree>,
		index: usize,
		prefix: &str,
		names: &mut HashMap<String, SourceSpan>,
	) {
		match syntax::view(checker.tree, index) {
			View::Block(statements) => self.group(checker, statements, prefix, names),
			_ => self.group(checker, &[index], prefix, names),
		}
	}

	fn test_name(
		checker: &mut Checker<'tree>,
		name: usize,
		names: &mut HashMap<String, SourceSpan>,
	) -> Option<String> {
		let name_span = checker.span(name);
		let constant = checker.computed(None, name, Wants::Value)?;
		let Data::String(name) = &constant.data else {
			let message = "The name of a test is a string";
			checker.error(codes::INVALID_TEST_NAME, message, name_span);
			return None;
		};
		if let Some(&first) = names.get(name) {
			let message = format!("A test named `{name}` already exists in this namespace");
			checker.diagnostics.push(
				Diagnostic::error(message, name_span)
					.with_code(codes::DUPLICATE_TEST)
					.with_related(first, "The first test is here"),
			);
		} else {
			names.insert(name.clone(), name_span);
		}
		Some(name.clone())
	}

	fn test(&self, checker: &mut Checker<'tree>, index: usize) -> Option<CheckedBody> {
		let mut body = self.body.clone();
		body.is_async = true;
		let test = statements::block(checker, &mut body, index, Wants::Discard)?;
		checker.report_unused(&body);
		let setup = self.setup.as_ref()?;
		let mut block = setup.block.clone();
		if setup.effects.completes {
			block.statements.extend(test.block.statements);
		}
		checked_body(body, block)
	}
}

/// The body of a test that the compiler runs reads the values of the file like a function.
fn compiled<'tree>(checker: &mut Checker<'tree>, index: usize) -> Option<CheckedBody> {
	let mut body = Body::new(ReturnRule::TopLevel);
	let test = statements::block(checker, &mut body, index, Wants::Discard)?;
	checker.report_unused(&body);
	checked_body(body, test.block)
}
