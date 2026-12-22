//! A test file declares helpers, then gives each test its own copy of their initial values.
//! The checker visits the initializers once. The facts at the start of one body can never
//! reflect an assignment made by another.

use std::collections::{HashMap, HashSet};

use fa_parser::{Diagnostic, Name, SourceSpan};

use crate::check::{Checker, checked_body};
use crate::checked::{Block, Body as CheckedBody, Test, Type};
use crate::codes;
use crate::scopes::{Body, ReturnRule};
use crate::statements;
use crate::syntax::{self, View, later};
use crate::values::{BlockValue, Wants};

pub fn check<'tree>(
	checker: &mut Checker<'tree>,
	statements: &[usize],
	tests: &mut Vec<Test>,
) -> Option<CheckedBody> {
	let mut body = Body::new(ReturnRule::TopLevel);
	let declarations: Vec<_> = statements
		.iter()
		.copied()
		.filter(|&index| {
			!checker.bind_module(&mut body, index)
				&& matches!(
					syntax::view(checker.tree, index),
					View::Declaration { .. } | View::Destructuring { .. }
				)
		})
		.collect();
	let setup = statements::statements_of(checker, &mut body, &declarations, Wants::Discard);
	if setup.is_some() {
		checker.report_unused(&body);
		// Local declarations in the initializers have already been checked for unused values.
		for local in &mut body.locals {
			local.is_read = true;
		}
	}
	let mut suite = Suite { body, setup, tests };
	suite.group(checker, statements, "");
	suite.setup?;
	// Initializers run at the start of each test, never at the top level.
	Some(CheckedBody {
		locals: vec![],
		modules: vec![],
		block: Block::default(),
		errors: Type::Never,
	})
}

struct Suite<'tree, 'tests> {
	body: Body<'tree>,
	setup: Option<BlockValue>,
	tests: &'tests mut Vec<Test>,
}

impl<'tree> Suite<'tree, '_> {
	fn group(&mut self, checker: &mut Checker<'tree>, statements: &[usize], prefix: &str) {
		let mut names = HashMap::new();
		let mut groups = HashSet::new();
		for &index in statements {
			let span = checker.span(index);
			if syntax::export(checker.tree, index).is_some() {
				checker.error(
					codes::TEST_FILE_STATEMENT,
					"A test file has no export",
					span,
				);
				continue;
			}
			if let Some((name, members)) = syntax::test_group(checker.tree, index) {
				let group = self.group_name(checker, name, &mut groups, prefix.is_empty());
				checker.nested(span, 1, |checker| {
					self.group(checker, members, &format!("{prefix}{group}."));
					Some(())
				});
				continue;
			}
			match syntax::view(checker.tree, index) {
				View::Test { name, mode, body } => {
					let Some(name) = Self::test_name(checker, name, &mut names) else {
						continue;
					};
					if let Some(body) = self.test(checker, body) {
						let name = format!("{prefix}{name}");
						self.tests.push(Test {
							name,
							span,
							mode,
							body,
						});
					}
				}
				View::TypeDeclaration { .. }
				| View::Function { .. }
				| View::Declaration { .. }
				| View::Destructuring { .. } => {
					if !prefix.is_empty() {
						checker.later(later("a helper declared inside a namespace", 2), span);
					}
				}
				View::Later(construct, _) if construct.level > 2 => checker.later(construct, span),
				_ => {
					let message =
						"A test file only declares values, functions, types, test groups and tests";
					checker.error(codes::TEST_FILE_STATEMENT, message, span);
				}
			}
		}
	}

	fn group_name(
		&self,
		checker: &mut Checker<'tree>,
		name: Name,
		groups: &mut HashSet<&'tree str>,
		top_level: bool,
	) -> &'tree str {
		let group = checker.text(name);
		if let Some(later) = checker.refused_name(name, false) {
			checker.later(later, name.span());
		}
		if !groups.insert(group)
			|| (top_level
				&& (self.body.lookup(group).is_some()
					|| checker.function_named(group).is_some()
					|| checker.declared_type(group).is_some()))
		{
			checker.error(
				codes::DECLARED_TWICE,
				format!("Namespace `{group}` is already declared"),
				name.span(),
			);
		}
		group
	}

	fn test_name(
		checker: &mut Checker<'tree>,
		name: usize,
		names: &mut HashMap<&'tree str, SourceSpan>,
	) -> Option<&'tree str> {
		let name_span = checker.span(name);
		let View::String(name) = syntax::view(checker.tree, name) else {
			let message = "A test name must be a string without interpolation";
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
			names.insert(name, name_span);
		}
		Some(name)
	}

	fn test(&self, checker: &mut Checker<'tree>, index: usize) -> Option<CheckedBody> {
		let mut body = self.body.clone();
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
