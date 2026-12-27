//! A closure captures leading arguments. Translate every position on a
//! remaining path, including index expressions and dependent owners.

use super::returns::{NamedPlace, PlaceRoot, Projection};
use super::{Access, Base, Root, Selection, Step, Term};
use crate::checked::{ExpressionKind, Owner};
use crate::generics::Instances;
use crate::values::Value;

impl NamedPlace {
	/// What the body that declares a function holds for a default.
	pub(crate) fn around(instances: Instances) -> Self {
		Self {
			root: PlaceRoot::Around(instances),
			fields: Vec::new(),
		}
	}

	/// The position of the parameter that holds this place.
	pub(crate) fn parameter(&self) -> Option<usize> {
		match self.root {
			PlaceRoot::Parameter(position) => Some(position),
			_ => None,
		}
	}

	pub(crate) fn is_parameter(&self) -> bool {
		self.fields.is_empty() && self.parameter().is_some()
	}

	/// The same place once some parameters are bound, or the bound parameter that it names.
	pub(crate) fn bound(&self, positions: &[Option<usize>]) -> Result<Self, usize> {
		let mut place = self.clone();
		if let PlaceRoot::Parameter(position) = &mut place.root {
			if let Some(value) = positions[*position] {
				return Err(value);
			}
			*position -= positions[..*position].iter().flatten().count();
		}
		Ok(place)
	}
}

impl Access {
	pub(crate) fn binds_place(&self, position: usize) -> bool {
		self.dependent(position).is_some()
			|| self.returns_from(position)
			|| self
				.dependencies
				.iter()
				.any(|(_, d)| d.owner == Owner::Parameter(position))
	}

	/// Whether the call reaches the place of this argument, not only its value.
	pub(crate) fn borrows(&self, position: usize, value: &Value) -> bool {
		self.mutates(position)
			|| (self.binds_place(position)
				&& crate::iteration::place_root(&value.expression).is_some())
	}

	pub(crate) fn bound(
		&self,
		positions: &[Option<usize>],
		values: &[Value],
		offset: usize,
	) -> Self {
		let mut result = self.clone();
		let position = |p: usize| offset + p - positions.iter().take(p).flatten().count();
		let root = |r: &mut Root| {
			if let Root::Parameter(p) = r {
				*p = position(*p)
			}
		};
		let term = |t: &Term| -> Option<Term> {
			let mut term = t.clone();
			let p = match term.base {
				Base::Parameter(p) | Base::Count(p) => p,
				_ => return Some(term),
			};
			if let Some(Some(i)) = positions.get(p) {
				match (&term.base, &values[*i].expression.kind) {
					(Base::Parameter(_), ExpressionKind::Integer(n)) => {
						term.base = Base::Zero;
						term.offset += *n;
					}
					(Base::Parameter(_), ExpressionKind::String(key)) => {
						term.base = Base::Key(key.clone())
					}
					_ => return None,
				}
			} else {
				term.base = if matches!(term.base, Base::Count(_)) {
					Base::Count(position(p))
				} else {
					Base::Parameter(position(p))
				};
			}
			Some(term)
		};
		for effect in &mut result.changes {
			root(&mut effect.root);
			for step in &mut effect.path {
				if let Step::Item(selector) = step {
					match selector {
						Selection::One(t) => {
							*selector = term(t).map_or_else(Selection::every, Selection::One)
						}
						Selection::Range { start, end, .. } => {
							*start = start.as_ref().and_then(term);
							*end = end.as_ref().and_then(term);
						}
					}
				}
			}
		}
		result.loans.retain_mut(|(p, _)| {
			if positions.get(*p).is_some_and(Option::is_some) {
				return false;
			}
			*p = position(*p);
			true
		});
		result
			.taken
			.retain(|&p| positions.get(p).is_none_or(Option::is_none));
		for p in &mut result.taken {
			*p = position(*p);
		}
		for (p, dependent) in &mut result.dependencies {
			*p = position(*p);
			if let Owner::Parameter(i) = &mut dependent.owner {
				*i = position(*i);
			}
		}
		if let Some(owner) = &mut result.result {
			root(&mut owner.root);
		}
		for projection in result.projections.iter_mut().flatten() {
			if let Projection::Index(_, index) = projection {
				*index = index.as_ref().and_then(term);
			}
		}
		result
	}

	/// A composition returns the result of its final step. Effects on the
	/// intermediate values stay private. Effects on a module escape.
	pub(crate) fn then(&mut self, step: &Access) {
		self.result = None;
		self.projections.clear();
		for effect in &step.changes {
			if matches!(effect.root, Root::Module(_) | Root::Requirement(_))
				&& !self.changes.contains(effect)
			{
				self.changes.push(effect.clone());
			}
		}
	}
}
