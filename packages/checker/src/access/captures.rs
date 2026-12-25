//! A nonescaping closure borrows its lexical environment. Keep the writes
//! with the declaration, replay them at a call and check escape once all
//! uses of a named function have been seen.

use std::collections::BTreeMap;

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{Expression, ExpressionKind, FieldPath, FunctionId, LocalId, PathStep};
use crate::codes;
use crate::facts::Side;
use crate::field_facts::FieldChange;
use crate::iteration::{overlaps, place};
use crate::references::Change;
use crate::scopes::Body;
use crate::values::Value;

#[derive(Clone)]
struct Write {
	capture: LocalId,
	source: LocalId,
	path: FieldPath,
	change: Change,
	span: SourceSpan,
}

#[derive(Clone, Default)]
pub(crate) struct Captures {
	pub(crate) borrowed: Option<usize>,
	writes: Vec<Write>,
	functions: BTreeMap<FunctionId, Vec<Write>>,
	locals: BTreeMap<LocalId, FunctionId>,
}

impl Captures {
	pub(super) fn record(
		&mut self,
		capture: LocalId,
		source: LocalId,
		path: &[PathStep],
		change: &Change,
		span: SourceSpan,
	) {
		self.writes.push(Write {
			capture,
			source,
			path: path.to_vec(),
			change: change.clone(),
			span,
		});
	}

	pub(crate) fn writes(&self, local: LocalId) -> bool {
		self.writes.iter().any(|w| w.capture == local)
	}

	pub(crate) fn register(&mut self, function: FunctionId, body: Self) {
		if !body.writes.is_empty() {
			self.functions.insert(function, body.writes);
		}
	}

	pub(crate) fn bind(&mut self, local: LocalId, expression: &Expression) {
		if let Some(function) = self.target(expression) {
			self.locals.insert(local, function);
		}
	}

	pub(super) fn changed_by(&self, expr: &Expression) -> impl Iterator<Item = LocalId> + '_ {
		self.target(expr)
			.and_then(|id| self.functions.get(&id))
			.into_iter()
			.flatten()
			.map(|w| w.source)
	}

	fn target(&self, expr: &Expression) -> Option<FunctionId> {
		match &expr.kind {
			ExpressionKind::Closure(id, _) if self.functions.contains_key(id) => Some(*id),
			ExpressionKind::Local(id) => self.locals.get(id).copied(),
			_ => None,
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
		for (local, function) in &captures.locals {
			if body
				.local(*local)
				.is_some_and(|s| s.local_function.is_some() && !s.direct_function)
			{
				for write in &captures.functions[function] {
					self.escape_error(write.span);
				}
			}
		}
	}

	pub(crate) fn capture_effects(
		&mut self,
		body: &mut Body,
		value: &Value,
		arguments: &[Value],
		span: SourceSpan,
	) -> Option<()> {
		let captures = &body.access.captures;
		let Some(id) = captures.target(&value.expression) else {
			return Some(());
		};
		for write in captures.functions[&id].clone() {
			let (root, path) = body.expand_paths(&self.types, write.source, &write.path);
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
			self.check_change(body, write.source, &write.path, span, write.change)?;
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
