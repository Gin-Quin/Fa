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

#[derive(Clone)]
pub(crate) struct Write {
	/// A place of the body that declares the function.
	pub(crate) source: LocalId,
	path: FieldPath,
	change: Change,
	span: SourceSpan,
}

impl Write {
	pub(super) fn places(&self, body: &Body, types: &Types) -> (LocalId, Vec<FieldPath>) {
		body.expand_paths(types, self.source, &self.path)
	}

	fn detach(&mut self, names: impl Fn(LocalId) -> Option<LocalId>) {
		detach(&mut self.path, self.source, names);
		self.change.detach(self.source);
	}
}

#[derive(Clone, Default)]
pub(crate) struct Captures {
	pub(crate) borrowed: Option<usize>,
	writes: Vec<Write>,
	/// The captures whose place changes while the body runs, by any name.
	live: BTreeSet<LocalId>,
	functions: BTreeMap<FunctionId, Vec<Write>>,
	locals: BTreeMap<LocalId, Vec<Write>>,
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

	pub(crate) fn writes(&self, local: LocalId) -> bool {
		self.live.contains(&local)
	}

	/// `names` gives the outer local behind a capture that keeps its value.
	pub(crate) fn register(
		&mut self,
		function: FunctionId,
		mut body: Self,
		names: impl Fn(LocalId) -> Option<LocalId>,
	) {
		if !body.writes.is_empty() {
			for write in &mut body.writes {
				write.detach(&names);
			}
			self.functions.insert(function, body.writes);
		}
	}

	pub(super) fn provide(&mut self, function: FunctionId, writes: Vec<Write>) {
		self.functions.insert(function, writes);
	}

	pub(crate) fn bind(&mut self, local: LocalId, expression: &Expression) {
		let writes = self.called(expression);
		if !writes.is_empty() {
			self.locals.insert(local, writes);
		}
	}

	pub(crate) fn share(&mut self, local: LocalId, mut write: Write) {
		write.detach(|_| None);
		self.locals.entry(local).or_default().push(write);
	}

	/// What a call of this local function can change around it.
	pub(crate) fn changes(&self, local: LocalId) -> Vec<Write> {
		self.locals.get(&local).cloned().unwrap_or_default()
	}

	pub(super) fn called(&self, expr: &Expression) -> Vec<Write> {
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
			ExpressionKind::Local(id) => self.changes(*id),
			_ => Vec::new(),
		}
	}
}

impl Checker<'_> {
	pub(crate) fn reject_captured_writes(&mut self, captures: &Captures) {
		for write in &captures.writes {
			self.escape_error(write.span);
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
	fn replayed(&self, body: &mut Body, write: &Write, span: SourceSpan) -> Option<Change> {
		if let Change::Remove(removal) = &write.change
			&& removal.pop
		{
			let collection = if write.path.is_empty() {
				body.local(write.source)?.value_type?
			} else {
				self.field_type(&write.path)?
			};
			let slot = self.length_slot(body, write.source, &write.path, collection, span);
			if let Some(length) = slot.and_then(|slot| body.facts.read(slot)) {
				return Some(Change::pop(length));
			}
		}
		Some(write.change.clone())
	}

	pub(crate) fn capture_effects(
		&mut self,
		body: &mut Body,
		value: &Value,
		arguments: &[Value],
		span: SourceSpan,
	) -> Option<()> {
		for write in body.access.captures.called(&value.expression) {
			let (root, path) = write.places(body, &self.types);
			for argument in arguments {
				let mut steps = Vec::new();
				if let Some(local) = place(&argument.expression, Some(&mut steps)) {
					let (other, steps) = body.expand_paths(&self.types, local, &steps);
					if root == other && path.iter().any(|p| steps.iter().any(|s| overlaps(p, s))) {
						self.error(
							codes::ARGUMENT_ALIAS,
							"This argument overlaps a capture the callback can change",
							argument.span(),
						);
						return None;
					}
				}
			}
			self.check_reference(body, write.source, span)?;
			let change = self.replayed(body, &write, span)?;
			self.check_change(body, write.source, &write.path, span, change)?;
			self.change_fields(
				body,
				write.source,
				&write.path,
				FieldChange::Store(None),
				span,
			);
			if write.path.is_empty()
				&& let Some(range) = body
					.local(write.source)?
					.value_type
					.and_then(|ty| self.fact_range(ty))
			{
				body.facts.assign(write.source, Side::within(range));
				self.sync_aliases(body, write.source, None);
			}
		}
		Some(())
	}
}

impl Body<'_> {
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
