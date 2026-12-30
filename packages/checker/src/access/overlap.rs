//! A caller can lend an argument exclusively only if the invoked code
//! cannot reach it by another route. Local captures are known immediately.
//! Check paths through other functions once all bodies are available.

use std::collections::{BTreeMap, BTreeSet};

use fa_parser::SourceSpan;

use super::{Access, AccessState, Root};
use crate::check::Checker;
use crate::checked::{
	Expression, ExpressionKind, FieldPath, FunctionId, LocalId, ModuleId, Owner, Types,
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

	pub(crate) fn captures(&self) -> impl Iterator<Item = LocalId> {
		self.captures.iter().copied()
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
				separate &=
					self.exclusive(body, (owner, None), &[Vec::new()], (&callback, held), span);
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
				separate &= self.exclusive(body, (owner, None), &path, (&initial, held), span);
			}
		}
		for effect in &access.changes {
			let position = match effect.root {
				Root::Parameter(i) => i,
				Root::Module(_) | Root::Events => continue,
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
			// The function knows that `T in items` is inside the module value `items`.
			let known = match access.dependent(position).map(|dependent| dependent.owner) {
				Some(Owner::Module(id)) => Some(id),
				_ => None,
			};
			let mut check = |expression: &Expression| {
				let mut path = Vec::new();
				if let Some(local) = place(expression, Some(&mut path)) {
					let (root, path) = body.expand_paths(&self.types, local, &path);
					let code = (&code, held.clone());
					separate &= self.exclusive(body, (root, known), &path, code, span);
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
			let mut code = Code::of(body, &self.types, &callback.expression);
			// The other elements of a pool stay in their places. The callback can look for one, but
			// a reference to it can be the one that leaves.
			if receiver.value_type().is_pool() {
				code.captures.retain(|&id| {
					let (_, places) = body.expand_paths(&self.types, id, &[]);
					places.iter().any(|place| place.len() > paths[0].len())
				});
				code = Code {
					captures: code.captures,
					..Code::default()
				};
			}
			let held = Code::default();
			if !self.exclusive(body, (root, None), &paths, (&code, held), callback.span()) {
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
		(root, known): (LocalId, Option<ModuleId>),
		paths: &[FieldPath],
		(code, held): (&Code, Code),
		span: SourceSpan,
	) -> bool {
		let module = body.modules.iter().find(|(id, _)| *id == root).copied();
		let name = match module {
			Some((_, owner)) => Some(self.text(self.globals.name_of(owner))),
			None => (body.local(root))
				.filter(|local| local.is_module_value)
				.map(|local| &*local.name),
		};
		if name.is_some() {
			self.needs_program();
		}
		let shared = name.is_some_and(|name| self.named_by(name).is_some());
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
				let overlap = |path: &FieldPath| selection.iter().any(|read| overlaps(path, read));
				other == root && paths.iter().any(overlap) || body.computes_from(other, root)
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
				owner: module
					.map(|(_, owner)| owner)
					.filter(|owner| known != Some(*owner)),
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

	/// What runs when a function that this module value holds is called.
	fn held_code(&self, module: ModuleId) -> Option<&Code> {
		let ty = self.globals.module(module).value_type;
		(self.types.holds_function(ty)).then(|| self.globals.code(module))
	}

	pub(crate) fn check_exclusive_calls(&mut self) {
		let is_cleanup = |id: &usize| self.graph[*id].stored.is_cleanup;
		let cleanups: Vec<_> = (0..self.graph.len()).filter(is_cleanup).collect();
		for check in std::mem::take(&mut self.exclusive) {
			if !self.can_reach(&check, Some(&cleanups)) {
				continue;
			}
			if self.can_reach(&check, None) {
				self.exclusive_error(check.span);
			} else {
				self.error(
					codes::ARGUMENT_ALIAS,
					"The call can end a value whose destructor, or a `watch` block whose cleanup function, reads this mutable argument. Pass an independent value",
					check.span,
				);
			}
		}
	}

	/// Whether the code that a call runs can read its mutable argument by another name. It also runs
	/// the destructors of the values that it ends and, if it ends blocks, these cleanup functions.
	fn can_reach(&self, check: &Exclusive, mut cleanups: Option<&[usize]>) -> bool {
		let of =
			|ids: &BTreeSet<FunctionId>| -> Vec<_> { ids.iter().map(|id| id.0 as usize).collect() };
		let with_endings = cleanups.is_some();
		let mut pending = of(&check.functions);
		let mut seen = BTreeSet::new();
		let mut unknown = false;
		let mut runs_argument = false;
		let mut holds_unknown = check.held.unknown;
		while let Some(id) = pending.pop() {
			let Some(node) = self.graph.get(id).filter(|_| seen.insert(id)) else {
				continue;
			};
			// Follow actual reads, rather than all signature dependencies. A
			// dependent parameter already declares its overlap with its owner.
			for &module in &node.reads {
				unknown |= check.owner == Some(module);
				if let Some(code) = self.held_code(module) {
					unknown |= code.unknown;
					pending.extend(of(&code.functions));
				}
			}
			unknown |= node.stored.runs_unknown;
			holds_unknown |= node.stored.passes_unknown;
			pending.extend(node.calls.iter().chain(&node.handlers));
			if with_endings {
				pending.extend(&node.ends);
			}
			if node.stored.ends_blocks {
				pending.extend(cleanups.take().into_iter().flatten());
			}
			if node.stored.runs_argument {
				runs_argument = true;
				pending.extend(of(&check.held.functions));
			}
		}
		unknown || runs_argument && holds_unknown
	}
}
