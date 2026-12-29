//! A contract observes public fields by parameter position and name. The
//! identities of those fields in a body are local to that body.

use std::collections::HashMap;

use super::Contract;
use crate::check::Checker;
use crate::checked::{ExpressionKind, Field, LocalId, ObjectPart, Type};
use crate::facts::{Condition, Origin, Side};
use crate::intervals::Interval;
use crate::iteration::place;
use crate::scopes::{Body, LocalKind};
use crate::syntax::{self, View};
use crate::values::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FieldInput {
	pub exit: bool,
	pub parameter: usize,
	pub path: Vec<String>,
	pub ty: Type,
}

impl FieldInput {
	pub fn range(&self) -> Interval {
		Interval::tracked(self.ty).expect("a contract field has a scalar observation")
	}

	pub fn at_return(&self, body: &Body) -> Side {
		let root = LocalId(self.parameter as u32);
		if self.path.is_empty() {
			return body
				.parameter_side(root)
				.unwrap_or_else(|| Side::within(self.range()));
		}
		body.observations
			.iter()
			.find(|field| {
				field.root.0 as usize == self.parameter
					&& field.fields == self.path
					&& field.declared == self.ty
			})
			.and_then(|field| {
				if self.exit {
					body.facts.read(field.slot)
				} else {
					Some(body.facts.resolve(field.initial))
				}
			})
			.unwrap_or_else(|| Side::within(self.range()))
	}

	pub fn input(&self, body: &mut Body, start: usize) -> Option<Side> {
		let root = LocalId((start + self.parameter) as u32);
		let span = body.local(root)?.name_span;
		let slot = if self.path.is_empty() {
			root
		} else {
			body.observe(root, self.path.clone(), self.ty, span)?
		};
		body.facts.read(slot)
	}

	/// Read the identity when the call runs. A narrower record may
	/// present the fields in a different order from the written type.
	fn read(&self, checker: &Checker, body: &mut Body, value: &Value) -> Option<Side> {
		let mut converted = value.converted.iter();
		if let Some((_, _, side)) =
			converted.find(|(path, ty, _)| (path, ty) == (&self.path, &self.ty))
		{
			return Some(*side);
		}
		let mut path = Vec::new();
		if let Some(local) = place(&value.expression, Some(&mut path)) {
			let names = checker.field_names(&path)?;
			let (root, mut names) = checker.observation_path(body, local, names);
			names.extend_from_slice(&self.path);
			if names.is_empty() {
				return body.parameter_side(root);
			}
			let mut ty = body.local(root)?.value_type?;
			let mut positions = Vec::with_capacity(names.len());
			for name in &names {
				let Type::Object(id) = ty else { return None };
				let (position, field) = Field::find(checker.types.fields(id), name)?;
				positions.push(position);
				ty = field.value_type;
			}
			if let Some(interval) = body.literal_parts.field_interval(root, &positions, ty) {
				return Some(Side::within(interval));
			}
			let slot = body.observe(root, names, ty, value.span())?;
			return body.facts.read(slot);
		}
		// Literal operands already evaluated as part of this expression
		// need no new read. Never inspect a local at a later point here.
		let mut expression = &value.expression;
		for name in &self.path {
			let Type::Object(id) = expression.value_type else {
				return None;
			};
			let (position, _) = Field::find(checker.types.fields(id), name)?;
			let ExpressionKind::Object(parts) = &expression.kind else {
				return None;
			};
			if parts
				.iter()
				.any(|part| matches!(part, ObjectPart::Spread { .. }))
			{
				return None;
			}
			expression = parts.iter().find_map(|part| match part {
				ObjectPart::Value(index, field) if *index == position => Some(field),
				_ => None,
			})?;
		}
		crate::field_facts::literal_range(expression).map(Side::within)
	}

	pub fn argument(&self, checker: &Checker, body: &mut Body, value: &Value) -> Side {
		self.read(checker, body, value)
			.unwrap_or_else(|| Side::within(self.range()))
	}
}

impl Body<'_> {
	pub(crate) fn parameter_side(&self, local: LocalId) -> Option<Side> {
		let range = Interval::tracked(self.local(local)?.value_type?)?;
		Some(
			self.facts
				.read(local)
				.unwrap_or_else(|| Side::within(range)),
		)
	}
}

impl<'tree> Checker<'tree> {
	/// The names and the paths of a condition that give a constant which a clause can compare.
	pub(super) fn constants_in(&mut self, body: &Body, index: usize) -> Vec<usize> {
		let mut found = Vec::new();
		let mut pending = vec![index];
		while let Some(index) = pending.pop() {
			if let View::Access(_) | View::Name(_) = syntax::view(self.tree, index) {
				let constant = self.constant_path(Some(body), index).flatten();
				if constant.is_some_and(|constant| constant.is_scalar()) {
					found.push(index);
				}
			} else {
				pending.extend(syntax::scoped_children(self.tree, index));
			}
		}
		found
	}

	pub(super) fn contract_field(&self, body: &Body, path: &[usize]) -> bool {
		let Some((&root, names)) = path.split_first() else {
			return false;
		};
		let Some(name) = syntax::identifier(self.tree, root) else {
			return false;
		};
		let Some(local) = body.lookup(self.text(name)).and_then(|id| body.local(id)) else {
			return false;
		};
		if !matches!(
			local.kind,
			LocalKind::Parameter | LocalKind::Mutable | LocalKind::State
		) || local.name == "result"
		{
			return false;
		}
		let Some(mut ty @ Type::Object(_)) = local.value_type else {
			return false;
		};
		for (i, &node) in names.iter().enumerate() {
			let Some(name) = syntax::identifier(self.tree, node) else {
				return false;
			};
			let text = self.text(name);
			let Type::Object(id) = ty else {
				return i + 1 == names.len()
					&& matches!(
						(ty, text),
						(Type::Array(_) | Type::String, "length") | (Type::Table(_), "size")
					);
			};
			let Some((_, field)) = Field::find(self.types.fields(id), text) else {
				return false;
			};
			if text.starts_with('#') || field.required_method {
				return false;
			}
			ty = field.value_type;
		}
		matches!(ty, Type::Integer(_) | Type::Boolean)
	}
}

impl Contract {
	/// Clause checking may allocate temporaries and saved tests. Publish
	/// only the tracked parameters, their observed fields and then result.
	pub(crate) fn publish(
		&mut self,
		body: &Body,
		parameters: usize,
		result: Option<Side>,
		predicate: Option<&mut Condition>,
	) -> bool {
		let mut names = HashMap::new();
		let mut slot = 0;
		let mut bind = |side: Side| {
			if let Some(origin) = side.origin {
				names.insert(origin.parameter().0, Origin::parameter_at(slot));
			}
			slot += 1;
		};
		for i in 0..parameters {
			if let Some(side) = body.parameter_side(LocalId(i as u32)) {
				bind(side);
			}
		}
		for field in &body.observations {
			let parameter = field.root.0 as usize;
			if parameter < parameters && !field.fields.is_empty() {
				self.fields.push(FieldInput {
					exit: false,
					parameter,
					path: field.fields.clone(),
					ty: field.declared,
				});
				bind(field.initial);
			}
		}
		for (field, _, initial) in &body.access.observations.exits {
			self.fields.push(field.clone());
			bind(*initial);
		}
		if let Some(result) = result {
			bind(result);
		}
		let clauses = self
			.preconditions
			.iter_mut()
			.chain(&mut self.guarantees)
			.map(|c| &mut c.condition);
		for condition in clauses.chain(predicate) {
			let mut pending = vec![condition];
			while let Some(test) = pending.pop() {
				match test {
					Condition::Bound(bound) => {
						for side in [&mut bound.left, &mut bound.right] {
							if let Some(origin) = side.origin {
								let (i, offset) = origin.parameter();
								if let Some(slot) = names.get(&i) {
									side.origin = Some(slot.plus(offset));
								} else if side.interval.minimum == side.interval.maximum {
									// A named argument or an omitted default can bind a
									// constant to a temporary inside a predicate call.
									side.origin = None;
								} else {
									return false;
								}
							}
						}
					}
					Condition::Not(inner) => pending.push(inner),
					Condition::And(left, right)
					| Condition::Or(left, right)
					| Condition::Covers(left, right) => {
						pending.push(left);
						pending.push(right);
					}
				}
			}
		}
		true
	}

	pub(crate) fn append_fields(
		&self,
		checker: &Checker,
		body: &mut Body,
		values: &[Value],
		sides: &mut Vec<Side>,
	) -> Option<()> {
		for field in &self.fields {
			sides.push(field.argument(checker, body, values.get(field.parameter)?));
		}
		Some(())
	}
}
