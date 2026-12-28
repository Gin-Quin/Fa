//! Other tasks run while a body waits, and can change the module values. The body forgets what it
//! knew of them, and gives none of them to code that waits.

use std::rc::Rc;

use fa_parser::{Name, Node, SourceSpan, TypedSyntaxTree};
use rustc_hash::FxHashSet as HashSet;

use crate::access::Code;
use crate::check::Checker;
use crate::checked::{Builtin, Expression, LocalId, ModuleId, Statement, Type};
use crate::codes;
use crate::facts::Side;
use crate::field_facts::FieldChange;
use crate::iteration::place;
use crate::references::Change;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax::{self, Parameter};
use crate::values::Value;

use super::builtins::call;

/// A use of a module value that is wrong when a function can change the value. The top level
/// finds out once every function is checked.
pub(crate) struct Shared {
	module: ModuleId,
	code: &'static str,
	message: &'static str,
	span: SourceSpan,
}

impl<'tree> Checker<'tree> {
	/// Whether each round of a loop gives their turn to the other tasks. A loop over a module
	/// value that they could change keeps the thread, and so does the top level.
	pub(crate) fn gives_turns(&self, body: &Body) -> bool {
		body.is_async
			&& body.return_rule != ReturnRule::TopLevel
			&& !(body.iterations.iter())
				.any(|iteration| self.changing_module(body, iteration.root).is_some())
	}

	/// The turn that a loop gives at each round.
	pub(crate) fn turn(&self, span: SourceSpan) -> Statement {
		let mut call = call(Builtin::TaskTurn, Vec::new(), Type::Void, span).expression;
		call.wrap_await();
		Statement::Expression(call)
	}

	/// The module value that this local names, when some function can change it.
	fn changing_module(&self, body: &Body, local: LocalId) -> Option<ModuleId> {
		let &(_, module) = body.modules.iter().find(|&&(slot, _)| slot == local)?;
		(self.globals.kind(module) == LocalKind::Mutable).then_some(module)
	}

	/// An `await`, or a new round of a loop that gives turns.
	pub(crate) fn waited(&mut self, body: &mut Body<'tree>, span: SourceSpan) -> Option<()> {
		for (local, _) in body.modules.clone() {
			let Some(module) = self.changing_module(body, local) else {
				continue;
			};
			if body.iterations.iter().any(|loops| loops.root == local) {
				self.refuse_shared(
					body,
					Shared {
						module,
						code: codes::ITERATION_WAIT,
						message: "Other tasks could change this collection while the loop waits. Iterate over a copy (`for item in copy items`) or a local value",
						span,
					},
				)?;
			}
			let name = self.text(self.globals.name_of(module));
			if body.return_rule == ReturnRule::TopLevel && !self.is_named_by_functions(name) {
				continue;
			}
			self.forget(body, local, span)?;
		}
		Some(())
	}

	/// Nothing holds any more of what the body knew of this place.
	fn forget(&self, body: &mut Body<'tree>, local: LocalId, span: SourceSpan) -> Option<()> {
		let ty = body.local(local)?.value_type?;
		body.facts.set_fresh(local, false);
		self.change_references(body, local, local, &[], span, &Change::Replace);
		self.change_fields(body, local, &[], FieldChange::Store(None), span);
		if let Some(range) = self.fact_range(ty)
			&& let Some(slot) = self.length_slot(body, local, &[], ty, span)
		{
			body.facts.assign(slot, Side::within(range));
			self.sync_aliases(body, slot, None);
		}
		Some(())
	}

	/// The awaited call receives these values, then other tasks run.
	pub(crate) fn wait_for_call(
		&mut self,
		body: &mut Body<'tree>,
		values: &[Value],
		span: SourceSpan,
	) -> Option<()> {
		if !body.is_async || body.starting(span).is_some() {
			return Some(());
		}
		for value in values {
			self.lend_to_task(body, &value.expression)?;
		}
		self.waited(body, span)
	}

	/// Code that waits, or that runs later, borrows this value, or the places that a function
	/// captured, whatever their types.
	pub(crate) fn lend_to_task(&mut self, body: &Body<'tree>, value: &Expression) -> Option<()> {
		let mut lent = Vec::new();
		if self.types.is_callback(value.value_type) {
			lent.extend(Code::of(body, &self.types, value).captures());
		} else if !self.is_copied(value.value_type) {
			lent.extend(place(value, None));
		}
		for local in lent {
			let root = body.expand_paths(&self.types, local, &[]).0;
			if let Some(module) = self.changing_module(body, root) {
				self.refuse_shared(
					body,
					Shared {
						module,
						code: codes::ARGUMENT_ALIAS,
						message: "Other tasks could change this module value while the function waits. Give a copy (`copy value`), or read it in the function",
						span: value.span,
					},
				)?;
			}
		}
		Some(())
	}

	/// A function names the value itself. The top level can be the only code that does.
	fn refuse_shared(&mut self, body: &Body, shared: Shared) -> Option<()> {
		if body.return_rule != ReturnRule::TopLevel {
			self.error(shared.code, shared.message, shared.span);
			return None;
		}
		// The call of an `await` has already said it.
		let is_known = self.shared.iter().any(|known| {
			(known.module, known.code) == (shared.module, shared.code)
				&& shared.span.start <= known.span.start
				&& known.span.end <= shared.span.end
		});
		if self.loops.rehearsing.is_none() && !is_known {
			self.shared.push(shared);
		}
		Some(())
	}

	pub(crate) fn check_shared(&mut self) {
		for shared in std::mem::take(&mut self.shared) {
			let mut nodes = self.graph.iter();
			if nodes.any(|node| node.reads.contains(&shared.module)) {
				self.error(shared.code, shared.message, shared.span);
			}
		}
	}

	/// Whether the code of a function of the program can designate this value. Its body can use a
	/// local of the same name instead.
	pub(crate) fn is_named_by_functions(&self, name: &str) -> bool {
		let names = || function_names(self.tree, |name| self.text(name));
		self.function_names.get_or_init(names).contains(name)
	}
}

/// The names that the functions of all the files write, except those of their own values.
fn function_names<'tree>(
	tree: &'tree TypedSyntaxTree,
	text: impl Fn(Name) -> &'tree str,
) -> HashSet<&'tree str> {
	let mut names = HashSet::default();
	let files =
		(tree.nodes.iter().enumerate()).filter(|(_, node)| matches!(node, Node::Module { .. }));
	let mut pending: Vec<(usize, Option<Rc<Vec<&str>>>)> =
		files.map(|(file, _)| (file, None)).collect();
	while let Some((index, mut own)) = pending.pop() {
		match syntax::node(tree, index) {
			Node::ArrowFunction { signature, .. } => {
				let written = signature.parameters.iter();
				let written = written.filter_map(|&index| match syntax::parameter(tree, index) {
					Parameter::Typed { name, .. } | Parameter::Untyped(name) => Some(text(name)),
					_ => None,
				});
				Rc::make_mut(own.get_or_insert_default()).extend(written);
			}
			Node::Start { .. } => {
				own.get_or_insert_default();
			}
			_ => {}
		}
		if let Some(own) = &own
			&& let Some(name) = syntax::identifier(tree, index).map(&text)
			&& !own.contains(&name)
		{
			names.insert(name);
		}
		for child in syntax::scoped_children(tree, index) {
			pending.push((child, own.clone()));
			if let Node::Let { name, .. } | Node::Mutable { name, .. } | Node::Use { name, .. } =
				syntax::node(tree, child)
				&& let Some(own) = &mut own
			{
				Rc::make_mut(own).push(text(*name));
			}
		}
	}
	names
}
