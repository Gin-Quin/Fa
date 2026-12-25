//! The entry and exit of a call are separate observations. These slots
//! exist only in the proof, never in the executable body.

use fa_parser::SourceSpan;

use super::{Clause, Contract, FieldInput};
use crate::check::Checker;
use crate::checked::{Field, LocalId, Type};
use crate::codes;
use crate::facts::{Condition, Origin, Side};
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::Value;

#[derive(Clone, Default)]
pub(crate) struct Moments {
	pub(crate) ensures: bool,
	pub(super) exits: Vec<(FieldInput, LocalId, Side)>,
	entry: Vec<Option<Side>>,
}

impl Body<'_> {
	pub(crate) fn entry_side(&self, local: LocalId) -> Option<Side> {
		self.access
			.observations
			.entry
			.get(local.0 as usize)
			.copied()
			.flatten()
			.map(|side| self.facts.resolve(side))
			.or_else(|| self.parameter_side(local))
	}
}

impl Contract {
	/// A default is checked once, in declaration scope. Its result and the
	/// effects visible to later defaults or clauses cross that boundary.
	pub(crate) fn default_argument(
		start: &Body,
		body: &Body,
		result: Option<Side>,
		span: SourceSpan,
	) -> (Self, Option<Side>) {
		let mut summary = Self {
			access: Box::new(body.access.interface.clone()),
			..Self::default()
		};
		let mut inputs = Vec::new();
		let mut outputs = Vec::new();
		for (parameter, local) in start.locals.iter().enumerate() {
			let root = LocalId(parameter as u32);
			if let Some(side) = start.parameter_side(root) {
				inputs.push(side);
				if summary.access.mutates(parameter)
					&& let Some(ty) = local.value_type
				{
					outputs.push(FieldInput {
						parameter,
						path: Vec::new(),
						ty,
						exit: true,
					});
				}
			}
		}
		for field in &body.observations {
			let parameter = field.root.0 as usize;
			if parameter >= start.locals.len() || field.fields.is_empty() {
				continue;
			}
			let input = FieldInput {
				parameter,
				path: field.fields.clone(),
				ty: field.declared,
				exit: false,
			};
			inputs.push(field.initial);
			summary.fields.push(input.clone());
			if summary.access.mutates(parameter) {
				outputs.push(FieldInput {
					exit: true,
					..input
				});
			}
		}
		for (i, field) in outputs.into_iter().enumerate() {
			let after = body.facts.relative_to(field.at_return(body), &inputs);
			let exit = Side {
				origin: Some(Origin::parameter_at(inputs.len() + i)),
				interval: field.range(),
			};
			summary.fields.push(field);
			summary.guarantees.push(Clause {
				span,
				condition: Condition::equal(exit, after),
			});
		}
		(
			summary,
			result.map(|side| body.facts.relative_to(side, &inputs)),
		)
	}

	pub(crate) fn record_entry(&self, body: &mut Body) -> Option<()> {
		if self.guarantees.is_empty() {
			return Some(());
		}
		body.access.observations.entry = (0..body.access.parameters)
			.map(|p| body.parameter_side(LocalId(p as u32)))
			.collect();
		for field in &self.fields {
			if !field.path.is_empty() {
				field.input(body, 0)?;
			}
		}
		Some(())
	}
}

impl<'tree> Checker<'tree> {
	fn observation(&self, body: &Body, index: usize) -> Option<FieldInput> {
		let (root, names) = match syntax::view(self.tree, index) {
			View::Name(name) => (name, &[][..]),
			View::Access([base, rest @ ..]) => (syntax::identifier(self.tree, *base)?, rest),
			_ => return None,
		};
		let local = body.lookup(self.text(root))?;
		let parameter = local.0 as usize;
		if parameter >= body.access.parameters {
			return None;
		}
		let mut ty = body.local(local)?.value_type?;
		let mut path = Vec::new();
		let mut count = false;
		for &index in names {
			if count {
				return None;
			}
			let name = self.text(syntax::identifier(self.tree, index)?);
			match (ty, name) {
				(Type::Array(_) | Type::String, "length") | (Type::Table(_), "size") => {
					count = true
				}
				(Type::Object(id), name) if !name.starts_with('#') => {
					let (_, field) = Field::find(self.types.fields(id), name)?;
					if field.required_method {
						return None;
					}
					ty = field.value_type;
					path.push(name.to_string());
				}
				_ => return None,
			}
		}
		if !count && !matches!(ty, Type::Integer(_) | Type::Boolean | Type::Union(_)) {
			return None;
		}
		body.access
			.interface
			.changes_observation(parameter, &path, count)
			.then_some(FieldInput {
				parameter,
				path,
				ty,
				exit: false,
			})
	}

	pub(super) fn check_markers(&mut self, body: &Body, index: usize) -> Option<()> {
		let mut pending = vec![index];
		while let Some(index) = pending.pop() {
			match syntax::view(self.tree, index) {
				View::Call { callee, .. }
					if syntax::identifier(self.tree, callee)
						.is_some_and(|name| matches!(self.text(name), "old" | "new")) =>
				{
					continue;
				}
				View::Access(_) | View::Name(_) => {
					if self.observation(body, index).is_some() {
						self.error(
							codes::INVALID_CLAUSE,
							"This path may change. Use `old(path)` on entry or `new(path)` on successful return",
							self.span(index),
						);
						return None;
					}
					continue;
				}
				_ => pending.extend(syntax::node(self.tree, index).children()),
			}
		}
		Some(())
	}

	pub(crate) fn contract_moment(
		&mut self,
		body: &mut Body<'tree>,
		argument: usize,
		exit: bool,
		span: SourceSpan,
	) -> Option<Value> {
		let Some(mut field) = self.observation(body, argument) else {
			self.error(
				codes::INVALID_CLAUSE,
				"Name a single observation the declared effects can change, such as a field or a collection length",
				span,
			);
			return None;
		};
		field.exit = exit;
		let root = LocalId(field.parameter as u32);
		body.mark_read(root);
		let slot = if !exit {
			if field.path.is_empty() {
				root
			} else {
				body.observe(root, field.path.clone(), field.ty, span)?
			}
		} else if let Some((_, local, _)) = body
			.access
			.observations
			.exits
			.iter()
			.find(|(seen, _, _)| *seen == field)
		{
			*local
		} else {
			let local = body.temporary(span, field.ty)?;
			let range = field.range();
			let side = body.facts.new_value(range);
			body.facts
				.declare(local, range, side, matches!(field.ty, Type::Union(_)));
			body.access
				.observations
				.exits
				.push((field.clone(), local, side));
			local
		};
		let value = self.local_value(body, slot, span)?;
		Some(
			if matches!(field.ty, Type::Array(_) | Type::Table(_) | Type::String) {
				self.length(value, span)
			} else {
				value
			},
		)
	}
}
