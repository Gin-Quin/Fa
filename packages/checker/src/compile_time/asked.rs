//! What the check asks for: a program with one entry for each value that is ready, which means
//! that all the code that it can run is checked and pure.

use std::collections::{BTreeSet, HashSet};

use fa_parser::Diagnostic;

use super::Question;
use crate::check::{Checker, checked_body};
use crate::checked::{
	Block, Builtin, Callee, Expression, ExpressionKind, Function, Outside, Program, Test, TestMode,
	Visit,
};
use crate::codes;
use crate::scopes::{Body, LocalKind, ReturnRule};

/// What the driver does before the check starts again.
#[derive(Debug)]
pub struct Asked {
	/// The program to run. Each test gives the value of one question.
	pub program: Option<Program>,
	/// What each answer is for: see [`super::Answers`].
	pub questions: Vec<u64>,
	pub reads: Vec<(u64, Read)>,
	/// The functions to add to the file of [`fa_codebase_parser::DERIVED`]: their names and texts.
	pub functions: Vec<(String, String)>,
}

impl Asked {
	/// What several checks of one program ask for. Gives nothing when one of them needs a run: the
	/// code to run can stand in the bodies of the others.
	pub(crate) fn joined(asked: Vec<Self>) -> Option<Self> {
		let mut joined = asked.into_iter().reduce(|mut joined, other| {
			joined.program = joined.program.or(other.program);
			joined.reads.extend(other.reads);
			joined.functions.extend(other.functions);
			joined
		})?;
		joined.reads.sort_by_key(|(key, _)| *key);
		joined.reads.dedup_by_key(|(key, _)| *key);
		joined.program.is_none().then_some(joined)
	}
}

/// A file or a folder to read.
#[derive(Clone, Debug)]
pub struct Read {
	/// The position in the codebase of the file that reads it: the path starts from its folder.
	pub file: usize,
	pub path: String,
	pub is_directory: bool,
}

impl Checker<'_> {
	/// Gives nothing when no value is ready: then the errors of this check are the answer.
	pub(crate) fn asked(&mut self) -> Option<Asked> {
		let questions = std::mem::take(&mut self.compile_time.questions);
		let mut needed = HashSet::new();
		let mut ready = Vec::new();
		for question in &questions {
			let reached = self.reached(question.function.0 as usize);
			let functions = reached.iter().map(|&function| &self.functions[function]);
			if functions.clone().any(|function| function.checked.is_none()) {
				continue;
			}
			match reached.iter().find_map(|&function| self.impurity(function)) {
				Some(reason) => {
					let message = format!("The compiler can't run this: {reason}");
					self.error(codes::IMPURE, message, question.span);
				}
				None => {
					needed.extend(reached);
					ready.push(question);
				}
			}
		}
		let reads = std::mem::take(&mut self.compile_time.reads);
		let written = std::mem::take(&mut self.derived.missing);
		if ready.is_empty() && !(reads.is_empty() && written.is_empty()) {
			return Some(Asked {
				program: None,
				questions: Vec::new(),
				reads,
				functions: written,
			});
		}
		if ready.is_empty() {
			if !self.diagnostics.iter().any(Diagnostic::is_error) {
				for question in &questions {
					self.needs_itself(question.span);
				}
			}
			return None;
		}
		let mut tests: Vec<_> = ready
			.iter()
			.filter_map(|question| self.entry(question))
			.collect();
		let empty = || checked_body(Body::new(ReturnRule::TopLevel), Block::default());
		let mut entry = empty()?;
		self.startup(&mut entry, &mut tests);
		let functions = self.functions.iter_mut().enumerate();
		let functions = functions.map(|(position, function)| {
			let unused = || Some(Function::unused(position, empty()?));
			match needed.contains(&position) {
				true => function.checked.take(),
				false => unused(),
			}
		});
		let functions: Vec<_> = functions.collect::<Option<_>>()?;
		Some(Asked {
			questions: ready.iter().map(|question| question.key).collect(),
			reads,
			functions: written,
			program: Some(Program {
				target: self.target,
				types: std::mem::take(&mut self.types),
				modules: self.globals.storage(),
				declared: functions.len(),
				executable: functions.len(),
				functions,
				entry,
				tests,
			}),
		})
	}

	fn entry(&self, question: &Question) -> Option<Test> {
		let function = self.functions[question.function.0 as usize]
			.checked
			.as_ref()?;
		let mut body = checked_body(Body::new(ReturnRule::TopLevel), Block::default())?;
		body.errors = function.body.errors;
		body.block.result = Some(Box::new(Expression {
			kind: ExpressionKind::Call {
				callee: Callee::Function(question.function),
				arguments: Vec::new(),
			},
			value_type: function.result,
			span: question.span,
		}));
		Some(Test {
			name: String::new(),
			mode: TestMode::Run,
			span: question.span,
			identity: question.key,
			body,
		})
	}

	/// The functions that this one can run, itself included.
	fn reached(&self, function: usize) -> BTreeSet<usize> {
		let mut reached = BTreeSet::new();
		let mut pending = vec![function];
		while let Some(function) = pending.pop() {
			let Some(node) = self
				.graph
				.get(function)
				.filter(|_| reached.insert(function))
			else {
				continue;
			};
			let lists = [&node.calls, &node.handlers, &node.destroys, &node.ends];
			pending.extend(lists.into_iter().flatten());
			let initializers = node.modules.iter();
			let initializers = initializers.filter_map(|&id| self.globals.module(id).initializer);
			pending.extend(initializers.map(|id| id.0 as usize));
		}
		reached
	}

	/// What the code of a function does beside giving its value.
	fn impurity(&self, function: usize) -> Option<String> {
		let node = &self.graph[function];
		let entry = &self.functions[function];
		let checked = entry.checked.as_ref()?;
		let changing = |&id: &_| self.globals.kind(id) != LocalKind::Let;
		let read = node.reads.iter().copied().find(changing);
		if let Some(name) = read.or(node.writes.first().copied()) {
			let name = self.text(self.globals.name_of(name));
			return Some(format!("it uses `{name}`, which can change"));
		}
		let mut found = None;
		checked.body.block.any(&mut |visit| {
			if let Visit::Expression(expression) = visit {
				found = outside_effect(&expression.kind);
			}
			found.is_some()
		});
		let found = found.or(checked.outside.as_ref().map(|outside| match outside {
			Outside::Element(_) | Outside::Platform(_) => "calls code of the platform",
			Outside::Foreign(_) => "calls C",
		}));
		let found = found.or(checked.body.is_async.then_some("is `async`"))?;
		let subject = match entry.name.is_empty() || entry.name.starts_with('%') {
			true => "it".to_owned(),
			false => format!("`{}`", entry.name),
		};
		Some(format!("{subject} {found}"))
	}
}

fn outside_effect(kind: &ExpressionKind) -> Option<&'static str> {
	match kind {
		ExpressionKind::Call {
			callee: Callee::Builtin(builtin),
			..
		} if !builtin.changes_array() => Some(match builtin {
			Builtin::ConsoleLog | Builtin::ConsoleError => "writes to the console",
			_ => "waits for the clock or for a task",
		}),
		ExpressionKind::Start { .. } => Some("starts a task"),
		ExpressionKind::Watch(_) => Some("starts a `watch` block"),
		ExpressionKind::Arguments => Some("reads the arguments of the program"),
		_ => None,
	}
}
