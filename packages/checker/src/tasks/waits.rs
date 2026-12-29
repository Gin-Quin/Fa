//! Other tasks and `watch` blocks run while a body waits. The tasks can change the module values,
//! and the blocks what they write. The body forgets what it knew of these places, and gives none
//! of them to code that waits.

use std::collections::BTreeSet;
use std::rc::Rc;

use fa_parser::{Name, Node, SourceSpan, TypedSyntaxTree};
use rustc_hash::FxHashMap as HashMap;

use crate::access::Code;
use crate::check::Checker;
use crate::checked::{Builtin, Expression, ExpressionKind, LocalId, Statement, Type};
use crate::codes;
use crate::facts::Side;
use crate::field_facts::FieldChange;
use crate::iteration::place;
use crate::observers::Reads;
use crate::references::Change;
use crate::scopes::{Body, ReturnRule};
use crate::syntax::{self, Parameter};
use crate::values::Value;

use super::builtins::call;

/// A use of a value that is wrong when a function changes what it is made from. The top level
/// finds out once every function is checked.
pub(crate) struct Shared {
	reads: Reads,
	code: &'static str,
	message: &'static str,
	span: SourceSpan,
}

const CHANGED_BY_BLOCK: &str =
	"A `watch` block could change this value while the function waits. Give a copy (`copy value`)";

impl<'tree> Checker<'tree> {
	/// Whether each round of a loop gives their turn to the other tasks. A loop over a value
	/// that can change meanwhile keeps the thread, and so does the top level.
	pub(crate) fn gives_turns(&self, body: &Body) -> bool {
		body.is_async
			&& body.return_rule != ReturnRule::TopLevel
			&& !(body.iterations.iter()).any(|iteration| {
				self.shared_reads(body, iteration.root).is_some()
					|| self.is_watched(body, iteration.root)
			})
	}

	/// Whether a `watch` block that is alive here can change this value.
	fn is_watched(&self, body: &Body, local: LocalId) -> bool {
		body.watched().any(|write| {
			let changed = write.places(body, &self.types).0;
			changed == local || body.computes_from(local, changed)
		})
	}

	/// The turn that a loop gives at each round.
	pub(crate) fn turn(&self, span: SourceSpan) -> Statement {
		let mut call = call(Builtin::TaskTurn, Vec::new(), Type::Void, span).expression;
		call.wrap(ExpressionKind::Await);
		Statement::Expression(call)
	}

	/// What makes this local another value when some function changes it: the module value that it
	/// names, or those from which it is computed.
	fn shared_reads(&self, body: &Body, local: LocalId) -> Option<Reads> {
		let reads = match body.derived.get(&local) {
			Some(derived) => derived.reads.clone(),
			None => Reads::of(body.module(local)?),
		};
		(reads.reach(|module| self.globals.kind(module).is_mutable())).then_some(reads)
	}

	/// An `await`, or a new round of a loop that gives turns.
	pub(crate) fn waited(&mut self, body: &mut Body<'tree>, span: SourceSpan) -> Option<()> {
		self.wait_with(body, &[], span)
	}

	/// Waits for a call that receives these values. Nothing changes those that it borrows, and its
	/// `await` forgets the others.
	fn wait_with(
		&mut self,
		body: &mut Body<'tree>,
		given: &[LocalId],
		span: SourceSpan,
	) -> Option<()> {
		if (body.iterations.iter()).any(|iteration| self.is_watched(body, iteration.root)) {
			self.error(
				codes::ITERATION_WAIT,
				"A `watch` block can change this collection while the loop waits. Iterate over a copy (`for item in copy items`)",
				span,
			);
			return None;
		}
		let named = body.modules.iter().map(|&(local, _)| local);
		let locals: BTreeSet<_> = named.chain(body.derived.keys().copied()).collect();
		for local in locals {
			let Some(reads) = self.shared_reads(body, local) else {
				continue;
			};
			if body.iterations.iter().any(|loops| loops.root == local) {
				self.refuse_shared(
					body,
					Shared {
						reads: reads.clone(),
						code: codes::ITERATION_WAIT,
						message: "Other tasks could change this collection while the loop waits. Iterate over a copy (`for item in copy items`) or a local value",
						span,
					},
				)?;
			}
			let is_named = |module| {
				let name = self.text(self.globals.name_of(module));
				self.names_in_functions().get(name) == Some(&NamedBy::Functions)
			};
			let is_kept = body.return_rule == ReturnRule::TopLevel
				&& !reads.reach(is_named)
				&& !self.is_watched(body, local);
			if !is_kept && !given.contains(&local) {
				self.forget(body, local, span)?;
			}
		}
		for write in body.watched().cloned().collect::<Vec<_>>() {
			self.write_again(body, &write, span)?;
		}
		Some(())
	}

	/// Nothing holds any more of what the body knew of this place, nor of what it selected there.
	pub(crate) fn forget(&self, body: &mut Body, local: LocalId, span: SourceSpan) -> Option<()> {
		let ty = body.local(local)?.value_type?;
		body.facts.set_fresh(local, false);
		self.change_references(body, local, local, &[], span, &Change::Assign);
		self.change_fields(body, local, &[], FieldChange::Store(None), span);
		if let Some(range) = self.fact_range(ty)
			&& let Some(slot) = self.length_slot(body, local, &[], ty, span)
		{
			body.facts.assign(slot, Side::within(range));
			self.sync_aliases(body, slot, None);
		}
		if let Some(writes) = &mut body.selections {
			writes.push((local, Vec::new(), Change::Assign));
		}
		Some(())
	}

	/// The awaited call receives these values, beside those that its function captured, then other
	/// tasks run.
	pub(crate) fn wait_for_call(
		&mut self,
		body: &mut Body<'tree>,
		function: Option<&Expression>,
		values: &[Value],
		span: SourceSpan,
	) -> Option<()> {
		if !body.is_async || body.starting(span).is_some() {
			return Some(());
		}
		if let Some(function) = function {
			self.lend_to_task(body, function, false)?;
		}
		let mut given = Vec::new();
		for value in values {
			match value.stored {
				Some((local, _)) => {
					self.give_place(body, local, false, CHANGED_BY_BLOCK, value.span())?
				}
				None => self.lend_to_task(body, &value.expression, false)?,
			}
			let owner = place(&value.expression, None);
			given.extend(owner.map(|local| body.expand_paths(&self.types, local, &[]).0));
		}
		self.wait_with(body, &given, span)
	}

	/// Code that waits, or that runs later, borrows this value, or the places that a function
	/// captured, whatever their types.
	pub(crate) fn lend_to_task(
		&mut self,
		body: &Body<'tree>,
		value: &Expression,
		is_captured: bool,
	) -> Option<()> {
		if self.types.is_callback(value.value_type) {
			for local in Code::of(body, &self.types, value).captures() {
				let name = self.written_name(&body.locals[local.0 as usize]);
				let message = format!(
					"The function uses `{name}`, which a `watch` block could change while it waits. Make it use a copy (`copy {name}`)"
				);
				self.give_place(body, local, true, &message, value.span)?;
			}
		} else if !self.is_copied(value.value_type)
			&& let Some(local) = place(value, None)
		{
			self.give_place(body, local, is_captured, CHANGED_BY_BLOCK, value.span)?;
		}
		Some(())
	}

	/// Refuses the place with the message `watched` when a block can change it.
	fn give_place(
		&mut self,
		body: &Body<'tree>,
		local: LocalId,
		is_captured: bool,
		watched: &str,
		span: SourceSpan,
	) -> Option<()> {
		let root = body.expand_paths(&self.types, local, &[]).0;
		if self.is_watched(body, root) {
			self.error(codes::ARGUMENT_ALIAS, watched, span);
			return None;
		}
		// The code that captures a derived value has it up to date at each read.
		if is_captured && body.derived.contains_key(&local) {
			return Some(());
		}
		if let Some(reads) = self.shared_reads(body, root) {
			self.refuse_shared(
				body,
				Shared {
					reads,
					code: codes::ARGUMENT_ALIAS,
					message: "Other tasks could change this value while the function waits. Give a copy (`copy value`), or read the module value in the function",
					span,
				},
			)?;
		}
		Some(())
	}

	/// The top level can be the only code that changes the value.
	fn refuse_shared(&mut self, body: &Body, shared: Shared) -> Option<()> {
		if body.return_rule != ReturnRule::TopLevel {
			self.error(shared.code, shared.message, shared.span);
			return None;
		}
		// The call of an `await` has already said it.
		let is_known = self.shared.iter().any(|known| {
			(&known.reads, known.code) == (&shared.reads, shared.code)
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
			let is_changed = |module| self.graph.iter().any(|node| node.changes.contains(&module));
			if shared.reads.reach(is_changed) {
				self.error(shared.code, shared.message, shared.span);
			}
		}
	}

	/// Whether the code of a function or of an observer can designate this value. Its body can use a
	/// local of the same name instead.
	pub(crate) fn is_named_by_functions(&self, name: &str) -> bool {
		self.names_in_functions().contains_key(name)
	}

	fn names_in_functions(&self) -> &HashMap<&'tree str, NamedBy> {
		let names = || function_names(self.tree, |name| self.text(name));
		self.function_names.get_or_init(names)
	}
}

/// The code that names a value.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum NamedBy {
	/// Only observers of the top level. What they change is known where each one is declared.
	Observers,
	Functions,
}

/// The names in the functions and in the observers of all the files, except those of their own
/// values.
fn function_names<'tree>(
	tree: &'tree TypedSyntaxTree,
	text: impl Fn(Name) -> &'tree str,
) -> HashMap<&'tree str, NamedBy> {
	let mut names = HashMap::default();
	let files =
		(tree.nodes.iter().enumerate()).filter(|(_, node)| matches!(node, Node::Module { .. }));
	let roots = files.map(|(file, _)| (file, None::<Rc<Vec<_>>>, NamedBy::Functions));
	let mut pending: Vec<_> = roots.collect();
	while let Some((index, mut own, mut named_by)) = pending.pop() {
		match syntax::node(tree, index) {
			Node::ArrowFunction { signature, .. } => {
				let written = signature.parameters.iter();
				let written = written.filter_map(|&index| match syntax::parameter(tree, index) {
					Parameter::Typed { name, .. } | Parameter::Untyped(name) => Some(text(name)),
					_ => None,
				});
				Rc::make_mut(own.get_or_insert_default()).extend(written);
				named_by = NamedBy::Functions;
			}
			Node::Start { .. } => {
				own.get_or_insert_default();
				named_by = NamedBy::Functions;
			}
			Node::Watch { .. } | Node::Derived { .. } if own.is_none() => {
				own.get_or_insert_default();
				named_by = NamedBy::Observers;
			}
			_ => {}
		}
		if let Some(own) = &own
			&& let Some(name) = syntax::identifier(tree, index).map(&text)
			&& !own.contains(&name)
		{
			let known = names.entry(name).or_insert(named_by);
			if named_by == NamedBy::Functions {
				*known = named_by;
			}
		}
		for child in syntax::scoped_children(tree, index) {
			pending.push((child, own.clone(), named_by));
			if let Node::Let { name, .. }
			| Node::Mutable { name, .. }
			| Node::State { name, .. }
			| Node::Derived { name, .. }
			| Node::Use { name, .. } = syntax::node(tree, child)
				&& let Some(own) = &mut own
			{
				Rc::make_mut(own).push(text(*name));
			}
		}
	}
	names
}
