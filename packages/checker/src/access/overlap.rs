//! A caller can lend an argument exclusively only if the invoked code
//! cannot reach it by another route. Local captures are known immediately.
//! Check paths through other functions once all bodies are available.

use std::collections::{BTreeMap, BTreeSet};

use fa_parser::SourceSpan;

use super::{Access, AccessState, Root};
use crate::check::Checker;
use crate::checked::{
	Callee, Expression, ExpressionKind, FieldPath, FunctionId, LocalId, ModuleId, Statement,
	StoredCode, Types, Visit,
};
use crate::codes;
use crate::iteration::{overlaps, place};
use crate::scopes::{Body, LocalKind};
use crate::values::Value;

#[derive(Clone, Default)]
pub(super) struct Known(BTreeMap<LocalId, Code>);

/// What runs when a function is called, or any function that a value holds.
#[derive(Clone, Default)]
pub(crate) struct Code {
	functions: BTreeSet<FunctionId>,
	parameters: BTreeSet<usize>,
	captures: BTreeSet<LocalId>,
	/// It runs a parameter of an enclosing function, which that function's
	/// callers check.
	enclosing: bool,
	unknown: bool,
}

impl Code {
	pub(crate) fn direct(function: FunctionId) -> Self {
		Self {
			functions: BTreeSet::from([function]),
			..Self::default()
		}
	}

	fn include(&mut self, other: Self) {
		self.functions.extend(other.functions);
		self.parameters.extend(other.parameters);
		self.captures.extend(other.captures);
		self.enclosing |= other.enclosing;
		self.unknown |= other.unknown;
	}

	pub(crate) fn of(body: &Body, types: &Types, expr: &Expression) -> Self {
		if !types.holds_function(expr.value_type) {
			return Self::default();
		}
		let mut code = Self::default();
		match &expr.kind {
			ExpressionKind::Closure(id, captures) => {
				code = Self::direct(*id);
				for capture in captures {
					if let ExpressionKind::Local(source) = capture.kind {
						code.captures.insert(source);
					}
					code.include(Self::of(body, types, capture));
				}
			}
			ExpressionKind::Do(block) | ExpressionKind::Sequence(block)
				if let Some(value) = &block.result =>
			{
				return Self::of(body, types, value);
			}
			ExpressionKind::Array(items) => {
				for item in items {
					code.include(Self::of(body, types, item));
				}
			}
			ExpressionKind::Object(parts) => {
				for part in parts {
					code.include(Self::of(body, types, part.evaluated()));
				}
			}
			_ => match place(expr, None) {
				Some(root) => return Self::named(body, root),
				None => code.unknown = true,
			},
		}
		code
	}

	/// A value that can change may hold any function later.
	pub(crate) fn named(body: &Body, local: LocalId) -> Self {
		let state = body.local(local);
		if let Some(collection) = state.and_then(|s| s.item_of) {
			return Self::named(body, collection);
		}
		let position = local.0 as usize;
		let changes = &body.access.interface.changes;
		if position < body.access.parameters
			&& !changes.iter().any(|c| c.root == Root::Parameter(position))
		{
			return Self {
				parameters: BTreeSet::from([position]),
				..Self::default()
			};
		}
		if state.is_some_and(|s| s.kind == LocalKind::Let || s.capture_from.is_some())
			&& let Some(code) = body.access.known.0.get(&local)
		{
			return code.clone();
		}
		Self {
			unknown: true,
			..Self::default()
		}
	}

	pub(crate) fn bind(body: &mut Body, types: &Types, local: LocalId, expr: &Expression) {
		if types.holds_function(expr.value_type) {
			let mut code = Self::of(body, types, expr);
			if body
				.local(local)
				.is_some_and(|s| !s.name.is_empty() && !s.direct_function)
			{
				// A stored closure owns its local environment. A module is
				// still shared and is read whenever the closure runs.
				code.captures
					.retain(|&id| body.local(id).is_some_and(|s| s.is_module_value));
			}
			body.access.known.0.insert(local, code);
		}
	}
}

impl AccessState {
	/// A call of the function being checked runs no other code than its body.
	pub(crate) fn recurses(&mut self, own: LocalId, captures: Vec<LocalId>) {
		let captures = captures.into_iter().collect();
		self.known.0.insert(
			own,
			Code {
				captures,
				..Code::default()
			},
		);
	}

	pub(crate) fn knows(&mut self, function: LocalId, code: Code) {
		self.known.0.insert(function, code);
	}
}

pub(crate) struct Exclusive {
	/// The module value, when another function reads it.
	owner: Option<ModuleId>,
	functions: BTreeSet<FunctionId>,
	/// The functions that the arguments give, which only some callees run.
	held: Code,
	span: SourceSpan,
}

impl<'tree> Checker<'tree> {
	/// A captured function runs the same code in the closure.
	pub(crate) fn share_code(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		(capture, source): (LocalId, LocalId),
	) -> Option<()> {
		if !self.types.holds_function(outer.local(source)?.value_type?) {
			return Some(());
		}
		let mut code = Code::named(outer, source);
		code.enclosing |= !std::mem::take(&mut code.parameters).is_empty();
		code.captures = std::mem::take(&mut code.captures)
			.into_iter()
			.map(|place| self.environment(body, outer, place))
			.collect::<Option<_>>()?;
		body.access.known.0.insert(capture, code);
		Some(())
	}

	pub(crate) fn exclusive_call(
		&mut self,
		body: &mut Body<'tree>,
		access: &Access,
		values: &[Value],
		mut code: Code,
		span: SourceSpan,
	) {
		if self.loops.rehearsing.is_some() {
			return;
		}
		self.runs(body, &code);
		let mut separate = true;
		for &(position, name) in &access.loans {
			if let Some(argument) = values.get(position)
				&& let Some(owner) = self.module_local(body, name)
			{
				let callback = Code::of(body, &self.types, &argument.expression);
				let held = Code::default();
				separate &= self.exclusive(body, owner, &[Vec::new()], (&callback, held), span);
			}
		}
		let initial = code.clone();
		let mut held = Code::default();
		for (position, value) in values.iter().enumerate() {
			let mut callback = Code::of(body, &self.types, &value.expression);
			body.access.stored_code.passes_unknown |= callback.unknown;
			if self.types.is_callback(value.value_type()) {
				code.captures.extend(&callback.captures);
			}
			// A callback passed beside a changed argument can still
			// reach shared state by another name. Only a direct call
			// of the parameter can lend it a module value explicitly.
			callback.unknown |= !callback.parameters.is_empty() || callback.enclosing;
			// The callee itself counts what it can put in a value that it changes.
			if !access.mutates(position) {
				held.include(callback);
			}
			for write in body.access.captures.called(&value.expression) {
				let (owner, path) = write.places(body, &self.types);
				let held = Code::default();
				separate &= self.exclusive(body, owner, &path, (&initial, held), span);
			}
		}
		for effect in &access.changes {
			let position = match effect.root {
				Root::Parameter(i) => i,
				Root::Module(_) => continue,
				Root::Requirement(ty) => {
					let Some(i) = access
						.requirements
						.iter()
						.position(|&required| required == ty)
					else {
						continue;
					};
					values.len() - access.requirements.len() + i
				}
			};
			let Some(value) = values.get(position) else {
				continue;
			};
			let mut check = |expression: &Expression| {
				let mut path = Vec::new();
				if let Some(local) = place(expression, Some(&mut path)) {
					let (root, path) = body.expand_paths(&self.types, local, &path);
					separate &= self.exclusive(body, root, &path, (&code, held.clone()), span);
				}
			};
			if let ExpressionKind::Gather(parts) = &value.expression.kind {
				for item in parts {
					check(&item.value);
				}
			} else {
				check(&value.expression);
			}
		}
		if separate {
			for value in values {
				self.check_captures(body, value, span);
			}
		}
	}

	/// A method that moves or removes the items of its receiver while its
	/// callback runs lends the callback only the items it passes.
	pub(crate) fn exclusive_receiver(
		&mut self,
		body: &mut Body,
		receiver: &Value,
		callback: &Value,
	) -> Option<()> {
		let mut path = Vec::new();
		if self.loops.rehearsing.is_none()
			&& let Some(local) = place(&receiver.expression, Some(&mut path))
		{
			let (root, paths) = body.expand_paths(&self.types, local, &path);
			let code = Code::of(body, &self.types, &callback.expression);
			let held = Code::default();
			if !self.exclusive(body, root, &paths, (&code, held), callback.span()) {
				return None;
			}
		}
		Some(())
	}

	/// A built-in operation runs its callback, once or more.
	pub(crate) fn check_repeated(
		&mut self,
		body: &mut Body,
		callback: &Value,
		span: SourceSpan,
	) -> Option<()> {
		let code = Code::of(body, &self.types, &callback.expression);
		self.runs(body, &code);
		self.check_captures(body, callback, span)
	}

	/// A call can run a callback again after the changes the callback made,
	/// so the references it captures must still be valid.
	fn check_captures(
		&mut self,
		body: &mut Body,
		callback: &Value,
		span: SourceSpan,
	) -> Option<()> {
		if self.types.is_callback(callback.value_type()) {
			for source in Code::of(body, &self.types, &callback.expression).captures {
				self.check_reference(body, source, span)?;
			}
		}
		Some(())
	}

	/// Note what the callers must know of the code that this body runs.
	fn runs(&self, body: &mut Body, code: &Code) {
		let stored = &mut body.access.stored_code;
		stored.runs_unknown |= code.unknown;
		stored.runs_argument |= code.enclosing || !code.parameters.is_empty();
	}

	/// Whether the code cannot be seen to use one of the paths. A use found
	/// through other functions is reported once all bodies are checked.
	fn exclusive(
		&mut self,
		body: &mut Body,
		root: LocalId,
		paths: &[FieldPath],
		(code, held): (&Code, Code),
		span: SourceSpan,
	) -> bool {
		let module = body.modules.iter().find(|(id, _)| *id == root).copied();
		let shared = module.is_some()
			|| body
				.local(root)
				.is_some_and(|s| s.is_module_value && !s.name.is_empty());
		// Callers learn of a loan only to a parameter that is itself a function.
		let stored = code.parameters.iter().any(|&parameter| {
			(body.locals[parameter].value_type).is_some_and(|ty| !self.types.is_callback(ty))
		});
		let unknown = code.unknown || code.enclosing || stored;
		// Nothing tells whether a parameter runs what the arguments hold.
		let mut functions = code.functions.clone();
		let runs_argument = !code.parameters.is_empty();
		if runs_argument {
			functions.extend(&held.functions);
		}
		if shared && (unknown || runs_argument && held.unknown)
			|| code.captures.iter().any(|&id| {
				let (other, selection) = body.expand_paths(&self.types, id, &[]);
				other == root
					&& paths
						.iter()
						.any(|p| selection.iter().any(|s| overlaps(p, s)))
			}) {
			self.exclusive_error(span);
			return false;
		}
		if let Some((_, owner)) = module {
			let name = self.globals.name_of(owner);
			for &parameter in &code.parameters {
				let loan = (parameter, name);
				if !body.access.interface.loans.contains(&loan) {
					body.access.interface.loans.push(loan);
				}
			}
		}
		if shared {
			self.exclusive.push(Exclusive {
				owner: module.map(|(_, owner)| owner),
				functions,
				held,
				span,
			});
		}
		true
	}

	fn exclusive_error(&mut self, span: SourceSpan) {
		self.error(
			codes::ARGUMENT_ALIAS,
			"The call can also reach this mutable argument through a module or callback. Pass an independent value",
			span,
		);
	}

	pub(crate) fn check_exclusive_calls(&mut self) {
		if self.exclusive.is_empty() {
			return;
		}
		// Follow actual reads, rather than all signature dependencies. A
		// dependent parameter already declares its overlap with its owner.
		let edges: Vec<_> =
			self.functions
				.iter()
				.map(|entry| {
					let mut calls = Vec::new();
					let mut reads = BTreeSet::new();
					let mut stored = StoredCode::default();
					if let Some(function) = &entry.checked {
						let body = &function.body;
						stored = body.stored_code;
						body.block.any(&mut |visit| {
							let local = match visit {
								Visit::Expression(expr) => match &expr.kind {
									ExpressionKind::Local(local)
									| ExpressionKind::Is { local, .. } => Some(*local),
									ExpressionKind::Call {
										callee: Callee::Function(id),
										..
									}
									| ExpressionKind::Closure(id, _) => {
										calls.push(*id);
										None
									}
									_ => None,
								},
								Visit::Statement(Statement::Assign { local, .. }) => Some(*local),
								_ => None,
							};
							if let Some(id) = local {
								let root = body.locals[id.0 as usize].item_of.unwrap_or(id);
								if let Some((_, module)) =
									body.modules.iter().find(|(slot, _)| *slot == root)
								{
									reads.insert(*module);
									let ty = body.locals[root.0 as usize].value_type;
									if self.types.holds_function(ty) {
										let code = self.globals.code(*module);
										calls.extend(&code.functions);
										stored.runs_unknown |= code.unknown;
									}
								}
							}
							false
						});
					}
					(calls, reads, stored)
				})
				.collect();
		for check in std::mem::take(&mut self.exclusive) {
			let mut pending = check.functions;
			let mut seen = BTreeSet::new();
			let mut unknown = false;
			let mut runs_argument = false;
			let mut holds_unknown = check.held.unknown;
			while let Some(id) = pending.pop_first() {
				if seen.insert(id)
					&& let Some((calls, reads, stored)) = edges.get(id.0 as usize)
				{
					unknown |= stored.runs_unknown
						|| check.owner.is_some_and(|owner| reads.contains(&owner));
					holds_unknown |= stored.passes_unknown;
					pending.extend(calls);
					if stored.runs_argument {
						runs_argument = true;
						pending.extend(&check.held.functions);
					}
				}
			}
			if unknown || runs_argument && holds_unknown {
				self.exclusive_error(check.span);
			}
		}
	}
}
