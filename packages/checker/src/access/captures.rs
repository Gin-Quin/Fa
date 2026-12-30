//! A nonescaping closure borrows its lexical environment. Keep the writes
//! with the declaration, replay them at a call and check escape once all
//! uses of a named function have been seen.

use std::collections::{BTreeMap, BTreeSet};

use fa_parser::SourceSpan;

use super::{Access, Root};
use crate::check::Checker;
use crate::checked::{
	Expression, ExpressionKind, FieldPath, FunctionId, LocalId, PathStep, Type, Types,
};
use crate::codes;
use crate::facts::Side;
use crate::field_facts::FieldChange;
use crate::iteration::{overlaps, place};
use crate::references::{Change, detach};
use crate::scopes::Body;
use crate::values::Value;

#[derive(Clone, PartialEq)]
pub(crate) struct Write {
	/// A place of the body that declares the function.
	pub(crate) source: LocalId,
	path: FieldPath,
	change: Change,
	span: SourceSpan,
}

impl Write {
	/// A change of any part of the place.
	pub(crate) fn whole(source: LocalId, span: SourceSpan) -> Self {
		Self {
			source,
			path: Vec::new(),
			change: Change::Assign,
			span,
		}
	}

	/// The same write by any number of calls, each with its own indexes and lengths.
	fn repeated(&self) -> Self {
		let mut write = self.clone();
		for step in &mut write.path {
			if let PathStep::Index(_, index) = step {
				index.repeated();
			}
		}
		match &mut write.change {
			Change::Remove(_) => write.change = Change::Replace,
			Change::Table { key, .. } => key.repeated(),
			_ => {}
		}
		write
	}

	/// Add the writes of code that can run any number of times.
	pub(crate) fn include_repeated(known: &mut Vec<Self>, found: &[Self]) {
		for write in found.iter().map(Self::repeated) {
			let is_known = known.iter().any(|known| {
				known.source == write.source
					&& known.path == write.path
					&& known.change == write.change
			});
			if !is_known {
				known.push(write);
			}
		}
	}

	pub(crate) fn places(&self, body: &Body, types: &Types) -> (LocalId, Vec<FieldPath>) {
		body.expand_paths(types, self.source, &self.path)
	}

	/// The write as `body` sees it, on the other side of the function that `inner` is the body of.
	pub(crate) fn detach(
		&mut self,
		body: &Body,
		inner: &Body,
		names: impl Fn(LocalId) -> Option<LocalId>,
	) {
		inner.facts.references.forget_inner(&mut self.path);
		detach(&mut self.path, body, self.source, &names);
		self.change.detach(body, self.source, names);
	}
}

#[derive(Clone, Default)]
pub(crate) struct Captures {
	pub(crate) borrowed: Option<usize>,
	writes: Vec<Write>,
	/// The captures whose place changes while the body runs, by any name.
	live: BTreeSet<LocalId>,
	/// The captures of places that the enclosing body only reads.
	stable: BTreeSet<LocalId>,
	functions: BTreeMap<FunctionId, Vec<Write>>,
	locals: BTreeMap<LocalId, Vec<Write>>,
	/// The places that the elements of each local function can change later.
	given: BTreeMap<LocalId, Vec<LocalId>>,
	/// The places that the elements of this body can change later.
	handled: BTreeSet<LocalId>,
}

impl Captures {
	pub(super) fn record(
		&mut self,
		source: LocalId,
		path: &[PathStep],
		change: &Change,
		span: SourceSpan,
	) {
		self.writes.push(Write {
			source,
			path: path.to_vec(),
			change: change.clone(),
			span,
		});
	}

	pub(crate) fn is_stable(&self, local: LocalId) -> bool {
		self.stable.contains(&local)
	}

	pub(crate) fn keep(&mut self, local: LocalId) {
		self.stable.insert(local);
	}

	pub(crate) fn writes(&self, local: LocalId) -> bool {
		self.live.contains(&local)
	}

	/// The writes of a closure body, for the body that creates the closure. One that several calls
	/// repeat counts once, where the last of them runs.
	pub(crate) fn outward(body: &Body, outer: &Body) -> Vec<Write> {
		let mut known: Vec<(&Write, bool)> = Vec::new();
		for write in body.access.captures.writes.iter().rev() {
			match known.iter_mut().find(|(other, _)| *other == write) {
				Some((_, is_repeated)) => *is_repeated = true,
				None => known.push((write, false)),
			}
		}
		let writes = known.into_iter().rev().map(|(write, is_repeated)| {
			let mut write = match is_repeated {
				true => write.repeated(),
				false => write.clone(),
			};
			write.detach(outer, body, |local| body.source_of(local));
			write
		});
		writes.collect()
	}

	pub(crate) fn register(&mut self, function: FunctionId, writes: Vec<Write>) {
		if !writes.is_empty() {
			self.functions.insert(function, writes);
		}
	}

	pub(crate) fn bind(&mut self, local: LocalId, expression: &Expression) {
		self.share(local, self.called(expression));
	}

	pub(crate) fn share(&mut self, local: LocalId, writes: Vec<Write>) {
		if !writes.is_empty() {
			self.locals.insert(local, writes);
		}
	}

	/// A call of this local function can give elements that change these places.
	pub(crate) fn give(&mut self, function: LocalId, places: Vec<LocalId>) {
		if !places.is_empty() {
			self.given.insert(function, places);
		}
	}

	pub(crate) fn given(&self, function: LocalId) -> &[LocalId] {
		self.given.get(&function).map_or(&[], Vec::as_slice)
	}

	/// What a call of this local function can change around it.
	pub(crate) fn changes(&self, local: LocalId) -> Vec<Write> {
		self.locals.get(&local).cloned().unwrap_or_default()
	}

	/// Whether the code of this closure changes what is around it. It can also give functions that
	/// do, which it does not call.
	pub(crate) fn is_changing(&self, closure: &Expression) -> bool {
		matches!(&closure.kind, ExpressionKind::Closure(id, _) if self.functions.contains_key(id))
	}

	pub(crate) fn called(&self, expr: &Expression) -> Vec<Write> {
		match &expr.kind {
			ExpressionKind::Closure(id, _) if let Some(writes) = self.functions.get(id) => {
				writes.clone()
			}
			// An adapter only calls the function that it captures.
			ExpressionKind::Closure(_, captures) => captures
				.iter()
				.filter(|capture| matches!(capture.value_type, Type::Function(_)))
				.flat_map(|capture| self.called(capture))
				.collect(),
			ExpressionKind::Object(parts) => (parts.iter())
				.flat_map(|part| self.called(part.evaluated()))
				.collect(),
			ExpressionKind::Local(id) => self.changes(*id),
			_ => Vec::new(),
		}
	}
}

impl Checker<'_> {
	pub(crate) fn reject_captured_writes(&mut self, writes: &[Write]) {
		for write in writes {
			self.escape_error(write.span);
		}
	}

	/// A cleanup function has copies of the values that its block follows.
	pub(crate) fn reject_cleanup_writes(&mut self, outer: &Body, writes: &[Write]) {
		for write in writes {
			let Some(state) = outer.local(write.source) else {
				continue;
			};
			let advice = match outer.is_module(write.source) {
				true => ". Change it in a function of the top level, which the cleanup calls",
				false => "",
			};
			let message = format!(
				"The cleanup function has its own copy of `{}`, so this change would be lost{advice}",
				self.written_name(state)
			);
			self.error(codes::CAPTURE_WRITE, message, write.span);
		}
	}

	fn escape_error(&mut self, span: SourceSpan) {
		self.error(
			codes::CAPTURE_WRITE,
			"This closure can escape. Pass the value as a mutable argument or return its new value",
			span,
		);
	}

	pub(crate) fn escaping_writes(&mut self, body: &Body) {
		let captures = &body.access.captures;
		for (local, writes) in &captures.locals {
			if body
				.local(*local)
				.is_some_and(|s| s.local_function.is_some() && !s.direct_function)
			{
				for write in writes {
					self.escape_error(write.span);
				}
			}
		}
	}

	/// A detached task copies the variables of a function when it starts. A function that is also
	/// kept saved them where it is declared.
	pub(crate) fn kept_functions(&mut self, body: &Body) {
		for &(local, span) in &body.started_functions {
			let Some(state) = body.local(local).filter(|state| !state.direct_function) else {
				continue;
			};
			let name = &state.name;
			let message = format!(
				"The task would read other values than `{name}`, which is also kept with a copy of its variables. Start a kept one: `let kept = {name}`, then `start kept(…)`"
			);
			self.error(codes::CAPTURE_WRITE, message, span);
		}
		// The code that declares the function tells.
		for (&function, places) in &body.borrowed_captures {
			let state = &body.locals[function.0 as usize];
			let is_declared = state.local_function.is_some() && state.capture_from.is_none();
			if is_declared && !state.direct_function {
				let subject = format!("`{}`", state.name);
				self.kept_places(body, places, &subject, state.name_span);
			}
		}
	}

	/// A closure kept as a value also keeps the local functions that it uses. One that was checked
	/// as if it was lent did not copy the values that it reads.
	/// The cleanup function of a `watch` block ends with the block, which holds the same places. Those
	/// that the closure borrows last as long as it.
	pub(crate) fn kept_closure(
		&mut self,
		body: &Body,
		closure: &Expression,
		is_cleanup: bool,
		borrows: impl Fn(LocalId) -> bool,
	) {
		let ExpressionKind::Closure(function, captures) = &closure.kind else {
			return;
		};
		// The functions of a loop rehearsal have no entry.
		let code = self.functions.get(function.0 as usize);
		let Some(code) = code.and_then(|function| function.checked.as_ref()) else {
			return;
		};
		let mut places = BTreeMap::new();
		for ((_, local), capture) in code.body.captures().zip(captures) {
			let ExpressionKind::Local(source) = capture.kind else {
				continue;
			};
			let is_lent = !is_cleanup && self.types.holds_lent(capture.value_type);
			if !local.is_snapshot || is_lent {
				*places.entry(source).or_default() |= local.is_followed;
			}
			let nested = body.borrowed_captures.get(&source);
			let nested = nested.filter(|_| body.locals[source.0 as usize].direct_function);
			for (&place, &is_reached) in nested.into_iter().flatten() {
				*places.entry(place).or_default() |= is_reached || local.is_followed;
			}
		}
		places.retain(|&place, _| !borrows(place));
		self.kept_places(body, &places, "This function", closure.span);
	}

	/// The function would need a copy, and the other names of the value stay up to date.
	fn kept_places(
		&mut self,
		body: &Body,
		places: &BTreeMap<LocalId, bool>,
		function: &str,
		span: SourceSpan,
	) {
		for (&place, &is_followed) in places {
			let state = &body.locals[place.0 as usize];
			let name = self.written_name(state);
			let is_number = (state.value_type).is_some_and(|ty| !self.types.may_have_places(ty));
			if state.value_type.is_some_and(|ty| self.types.holds_lent(ty)) {
				let message = format!(
					"{function} is kept, as a value or by a task that nothing waits for, so it can last longer than `{name}`, which can use the values of a component. Only call it, or give it to a component"
				);
				self.error(codes::LENT_VALUE_KEPT, message, span);
				continue;
			}
			let message = if state.kind.is_derived() {
				format!(
					"{function} is kept as a value, and can last longer than the `derived` value `{name}` that it reads. Declare `let value = {name}` before it, and read `value`"
				)
			} else if is_followed && is_number && state.local_function.is_none() {
				format!(
					"{function} is kept as a value, and can last longer than `{name}`, which its `watch` block follows. Only call it, or give it the value"
				)
			} else {
				continue;
			};
			self.error(codes::OBSERVER_ESCAPE, message, span);
		}
	}

	/// A bound callback changes a provider as if it had captured it.
	pub(super) fn provided_writes(
		&mut self,
		body: &mut Body,
		function: &Value,
		access: &Access,
		providers: &[Value],
		span: SourceSpan,
	) -> Option<Vec<Write>> {
		let mut writes = body.access.captures.called(&function.expression);
		for effect in &access.with_providers(0).changes {
			let Root::Parameter(position) = effect.root else {
				continue;
			};
			let provider = &providers[position];
			let mut path = Vec::new();
			let source = place(&provider.expression, Some(&mut path))?;
			let owner = (source, provider.value_type());
			let (_, change) = self.effect_path(body, owner, effect, providers, &mut path, span)?;
			writes.push(Write {
				source,
				path,
				change,
				span,
			});
		}
		Some(writes)
	}

	/// The caller can know the length, and so the item that `pop` removes.
	fn replayed(&self, body: &mut Body, write: &Write, span: SourceSpan) -> Change {
		if let Change::Remove(removal) = &write.change
			&& removal.pop
		{
			let collection = self.place_type(body, write.source, &write.path);
			let slot = collection.and_then(|collection| {
				self.length_slot(body, write.source, &write.path, collection, span)
			});
			if let Some(length) = slot.and_then(|slot| body.facts.read(slot)) {
				return Change::pop(length);
			}
		}
		write.change.clone()
	}

	/// Applies the effects of a call. A call that gives a subscription, or puts one in a place,
	/// leaves `watch` blocks that can make its changes again at each wait. No block changes the
	/// local value that keeps it: it would outlive this value.
	pub(crate) fn leaves_blocks<'body, T>(
		&mut self,
		body: &mut Body<'body>,
		result: Type,
		apply: impl FnOnce(&mut Self, &mut Body<'body>) -> Option<T>,
	) -> Option<T> {
		body.called = self.types.has_subscriptions.then(Vec::new);
		let applied = apply(self, body)?;
		let writes = body.called.take().unwrap_or_default();
		let holds = |ty| self.types.holds_subscription(ty);
		let root = |write: &Write| write.places(body, &self.types).0;
		let changed = |write: &Write| self.place_type(body, write.source, &write.path);
		let keepers = (writes.iter()).filter(|write| changed(write).is_some_and(holds));
		let keepers: Vec<_> = keepers.map(root).collect();
		let is_left =
			|write: &&Write| holds(result) || keepers.iter().any(|&keeper| keeper != root(write));
		let left: Vec<_> = writes.iter().filter(is_left).cloned().collect();
		self.hold_writes(body, &left);
		Some(applied)
	}

	/// The effects of a function that the code calls, or gives to a call that can run it. Only a call
	/// that runs event handlers runs one that it receives.
	pub(crate) fn capture_effects(
		&mut self,
		body: &mut Body,
		value: &Value,
		(arguments, runs_handlers): (&[Value], bool),
		span: SourceSpan,
	) -> Option<()> {
		let is_handler = self.types.is_handler(value.value_type());
		for write in body.access.captures.called(&value.expression) {
			let (root, path) = write.places(body, &self.types);
			// The code that runs a handler already has these effects. It still needs the places.
			if is_handler && (body.is_module(root) || body.is_lasting(root)) {
				body.access.captures.handled.insert(root);
				let around = body.local(root)?.capture_from;
				for path in path {
					body.share_write(&self.types, root, &path);
					if let Some(task) = body.starting(span) {
						task.writes.push((root, path.clone()));
					}
					if let Some(source) = around.filter(|_| runs_handlers) {
						let captures = &mut body.access.captures;
						captures.record(source, &path, &write.change, span);
					}
				}
				continue;
			}
			for argument in arguments {
				if !self.is_copied(argument.value_type())
					&& body.supplies(&self.types, argument, root, &path)
				{
					self.error(
						codes::ARGUMENT_ALIAS,
						"This argument overlaps a capture the callback can change",
						argument.span(),
					);
					return None;
				}
			}
			self.check_reference(body, write.source, span)?;
			self.write_again(body, &write, span)?;
		}
		Some(())
	}

	/// The code that runs here makes a write that its declaration found.
	pub(crate) fn write_again(
		&mut self,
		body: &mut Body,
		write: &Write,
		span: SourceSpan,
	) -> Option<()> {
		let change = self.replayed(body, write, span);
		let is_kept = change == Change::Cancel;
		self.check_change(body, write.source, &write.path, span, change.clone())?;
		if is_kept {
			return Some(());
		}
		if change == Change::Element {
			let (root, selected) = write.places(body, &self.types);
			self.element_left(body, root, &selected, span);
			body.calls_write(write.source, &write.path, change, span);
			return Some(());
		}
		let unknown = FieldChange::Store(None);
		self.change_fields(body, write.source, &write.path, unknown, span);
		if write.path.is_empty()
			&& let Some(range) =
				(body.local(write.source)?.value_type).and_then(|ty| self.fact_range(ty))
		{
			body.facts.assign(write.source, Side::within(range));
			self.sync_aliases(body, write.source, None);
		}
		body.calls_write(write.source, &write.path, change, span);
		Some(())
	}
}

impl Body<'_> {
	pub(super) fn calls_write(
		&mut self,
		source: LocalId,
		path: &[PathStep],
		change: Change,
		span: SourceSpan,
	) {
		if let Some(called) = &mut self.called {
			let path = path.to_vec();
			called.push(Write {
				source,
				path,
				change,
				span,
			});
		}
	}

	/// Whether an argument, borrowed or copied, comes from one of these places.
	pub(super) fn supplies(
		&self,
		types: &Types,
		argument: &Value,
		owner: LocalId,
		places: &[FieldPath],
	) -> bool {
		let mut steps = Vec::new();
		let Some(local) = place(types.given(&argument.expression), Some(&mut steps)) else {
			return false;
		};
		let (root, paths) = match self.access.supplied.get(&local) {
			Some(source) => source.clone(),
			None => self.expand_paths(types, local, &steps),
		};
		self.computes_from(root, owner)
			|| root == owner
				&& places
					.iter()
					.any(|place| paths.iter().any(|path| overlaps(place, path)))
	}

	/// The capture of an outer local whose value both bodies agree on.
	pub(crate) fn capture_of(&self, source: LocalId) -> Option<LocalId> {
		let mut captures = self.access.captures.stable.iter().copied();
		captures.find(|&local| self.source_of(local) == Some(source))
	}

	fn source_of(&self, local: LocalId) -> Option<LocalId> {
		self.local(local)?
			.capture_from
			.filter(|_| self.access.captures.is_stable(local))
	}

	/// The code gives a function that can change these places: it needs them too, even if it never
	/// calls the function.
	pub(crate) fn give_places(&mut self, types: &Types, function: &Body) {
		for (local, state) in (0..).map(LocalId).zip(&function.locals) {
			if let Some(source) = state.capture_from.filter(|_| !state.is_snapshot)
				&& function.access.captures.writes(local)
			{
				self.give_place(types, source);
			}
		}
	}

	pub(crate) fn give_place(&mut self, types: &Types, place: LocalId) {
		self.access.captures.handled.insert(place);
		let (root, paths) = self.expand_paths(types, place, &[]);
		for path in paths {
			self.share_write(types, root, &path);
		}
	}

	/// The places around this body that its elements can change.
	pub(crate) fn given_places(&self) -> Vec<LocalId> {
		let handled = self.access.captures.handled.iter();
		handled
			.filter_map(|&local| self.local(local)?.capture_from)
			.collect()
	}

	/// Two captures can name one place. After a write by either name, the
	/// other one must not read a value saved before it.
	pub(crate) fn share_write(&mut self, types: &Types, root: LocalId, path: &[PathStep]) {
		for (position, state) in self.locals.iter().enumerate() {
			let local = LocalId(position as u32);
			if state.capture_from.is_some()
				&& !self.access.captures.live.contains(&local)
				&& let (owner, selected) = self.expand_paths(types, local, &[])
				&& owner == root
				&& selected.iter().any(|other| overlaps(path, other))
			{
				self.access.captures.live.insert(local);
			}
		}
	}
}
