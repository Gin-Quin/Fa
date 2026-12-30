//! Effects are expressed in the caller's vocabulary at the call site.
//! The signature keeps positions and field names, never a body-local id.

use std::collections::BTreeMap;

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{
	self, ArithmeticOperator, Dependent, Expression, ExpressionKind, FieldPath, Integer, LocalId,
	Returned, Type, Types,
};
use crate::codes;
use crate::contracts::Moments;
use crate::relations::is_links_name;
use crate::scopes::Body;
use crate::values::Value;

mod binding;
mod calls;
mod captures;
mod changes;
mod declarations;
mod dependent;
mod events;
mod identity;
mod indices;
mod inputs;
mod overlap;
mod requirements;
mod returns;
mod taken;
mod views;

pub(crate) use calls::Changed;
pub(crate) use captures::{Captures, Write};
pub(crate) use indices::{IndexFacts, before};
pub(crate) use overlap::{Code, Exclusive};
pub(crate) use returns::NamedPlace;
use returns::Owner;
pub(crate) use views::StructuralView;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Access {
	pub(crate) requirements: Vec<Type>,
	result: Option<Owner>,
	projections: Vec<Vec<returns::Projection>>,
	pub(crate) dependencies: Vec<(usize, Dependent)>,
	changes: Vec<Effect>,
	/// A module value the receiver lends to a callback for writing.
	/// Check that callback's other accesses once its code is known.
	loans: Vec<(usize, Name)>,
	/// The parameters whose type makes them own their argument. Each other one borrows it.
	taken: Vec<usize>,
}

/// A place as a signature names it.
pub(crate) type EffectPath = (Root, Vec<Step>);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Effect {
	declared: Type,
	root: Root,
	path: Vec<Step>,
	invalidates: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Root {
	Requirement(Type),
	Parameter(usize),
	Module(Name),
	/// What the event handlers of the components can reach: each module value, and each place that
	/// a component declares.
	Events,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Step {
	Field(String),
	Count,
	Capacity,
	Item(Selection),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Selection {
	One(Term),
	Range {
		start: Option<Term>,
		end: Option<Term>,
		inclusive: bool,
	},
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Term {
	base: Base,
	offset: Integer,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Base {
	Zero,
	Parameter(usize),
	Count(usize),
	Key(String),
}

impl Term {
	/// Identities are captured when evaluating an argument or index, before
	/// the call can change a length or reassign a source variable.
	fn of(body: &Body, expr: &Expression) -> Option<Self> {
		let mut offset = Integer::ZERO;
		let base = match &expr.kind {
			ExpressionKind::String(key) => Base::Key(key.clone()),
			ExpressionKind::Integer(value) => {
				offset = *value;
				Base::Zero
			}
			ExpressionKind::Local(id) if body.is_parameter(*id) => Base::Parameter(id.0 as usize),
			ExpressionKind::Local(id) => {
				return body.access.saved.get(id).cloned().or_else(|| {
					let side = body.facts.read(*id)?;
					Checker::symbolic(body, side)
				});
			}
			ExpressionKind::Arithmetic {
				operator,
				left,
				right,
				..
			} if matches!(
				operator,
				ArithmeticOperator::Add | ArithmeticOperator::Subtract
			) =>
			{
				let mut term = Self::of(body, left)?;
				let ExpressionKind::Integer(delta) = right.kind else {
					return None;
				};
				term.offset += if *operator == ArithmeticOperator::Add {
					delta
				} else {
					-delta
				};
				return Some(term);
			}
			_ => return None,
		};
		Some(Self { base, offset })
	}

	fn instantiate(
		&self,
		body: &Body,
		argument: impl FnOnce(usize) -> Option<ExpressionKind>,
	) -> Option<ExpressionKind> {
		match &self.base {
			Base::Zero => Some(ExpressionKind::Integer(self.offset)),
			Base::Key(key) => Some(ExpressionKind::String(key.clone())),
			Base::Parameter(index) => {
				let mut value = argument(*index)?;
				if let ExpressionKind::Local(id) = value
					&& let Some(bound) = body.access.saved.get(&id)
				{
					value = match &bound.base {
						Base::Zero => ExpressionKind::Integer(bound.offset),
						Base::Key(key) => ExpressionKind::String(key.clone()),
						Base::Parameter(index) if bound.offset == 0 => {
							ExpressionKind::Local(LocalId(*index as u32))
						}
						_ => value,
					};
				}
				match value {
					ExpressionKind::Integer(x) => Some(ExpressionKind::Integer(x + self.offset)),
					_ if self.offset == 0 => Some(value),
					_ => None,
				}
			}
			_ => None,
		}
	}
}

impl Selection {
	/// The key a call gives to a table effect, when it names a single one.
	fn key(&self, body: &Body, values: &[Value]) -> Option<ExpressionKind> {
		let Self::One(term) = self else { return None };
		term.instantiate(body, |i| Some(values.get(i)?.expression.kind.clone()))
	}

	/// A negative index counts from the end, where it can only be compared
	/// with the whole collection.
	fn covers(&self, other: &Self) -> bool {
		match (self.bounds(), other.bounds()) {
			(Some((Integer::ZERO, None)), _) => true,
			(Some((first, end)), Some((start, stop))) => {
				first <= start && end.is_none_or(|end| stop.is_some_and(|stop| stop <= end))
			}
			_ => self == other,
		}
	}

	/// The first index and the one after the last, when both are written.
	fn bounds(&self) -> Option<(Integer, Option<Integer>)> {
		let number = |term: &Term| {
			(term.base == Base::Zero && term.offset >= Integer::ZERO).then_some(term.offset)
		};
		match self {
			Self::One(term) => number(term).map(|index| (index, Some(index + Integer::ONE))),
			Self::Range {
				start,
				end,
				inclusive,
			} => {
				let first = start.as_ref().map_or(Some(Integer::ZERO), number)?;
				let end = match end {
					Some(term) => Some(number(term)? + Integer::from(i64::from(*inclusive))),
					None => None,
				};
				Some((first, end))
			}
		}
	}

	fn every() -> Self {
		Self::Range {
			start: None,
			end: None,
			inclusive: false,
		}
	}
}

impl Access {
	/// The access of a function that changes these parameters.
	pub(crate) fn changing(parameters: impl Iterator<Item = (usize, Type)>) -> Self {
		let changes = parameters.map(|(position, declared)| Effect {
			declared,
			root: Root::Parameter(position),
			path: Vec::new(),
			invalidates: false,
		});
		Self {
			changes: changes.collect(),
			..Self::default()
		}
	}

	/// Whether the function changes nothing that its callers can see.
	pub(crate) fn changes_nothing(&self) -> bool {
		self.changes.is_empty()
	}

	pub(crate) fn changed_modules(&self) -> impl Iterator<Item = Name> {
		self.changes.iter().filter_map(|effect| match effect.root {
			Root::Module(name) => Some(name),
			_ => None,
		})
	}

	/// Whether it is that of an event handler.
	pub(crate) fn handles_events(&self) -> bool {
		(self.changes.iter()).any(|effect| effect.root == Root::Events)
	}

	/// The access of an event handler, which can change more than its type says.
	pub(crate) fn handling_events(mut self) -> Self {
		self.changes.push(Effect::events());
		self
	}

	/// A borrowed callback can lend additional effects to the particular
	/// call that executes it. Stored functions use `compatible_access`.
	pub(crate) fn include_changes(&mut self, actual: &Self) -> bool {
		let before = self.changes.len();
		for effect in &actual.changes {
			if !self.changes.iter().any(|e| e.covers(effect)) {
				self.changes.push(effect.clone());
			}
		}
		self.changes.len() != before
	}

	/// Whether a call that assumed these effects saw all the actual ones.
	pub(crate) fn includes(&self, actual: &Self) -> bool {
		actual
			.requirements
			.iter()
			.all(|ty| self.requirements.contains(ty))
			&& (actual.changes.iter())
				.all(|effect| self.changes.iter().any(|known| known.allows(effect)))
	}

	/// What a recursive function can change if a pass over its body finds this when each of
	/// its calls changes `known`. Every call computes its own indexes. A path can also go one
	/// field deeper at each pass, so one that is not `exact` changes its whole root.
	pub(crate) fn repeated(&self, known: &Self, exact: bool) -> Self {
		let mut access = Self {
			changes: known.changes.clone(),
			..self.clone()
		};
		for effect in &self.changes {
			if access.changes.iter().any(|e| e.covers(effect)) {
				continue;
			}
			let mut effect = effect.clone();
			if !exact {
				effect.path.clear();
				effect.invalidates = false;
			}
			for step in &mut effect.path {
				if let Step::Item(item) = step
					&& item.bounds().is_none()
				{
					*item = Selection::every();
				}
			}
			access.changes.push(effect);
		}
		access
	}

	/// Add what a callback changes in modules beyond its declared type. The
	/// result is false if it also changes a value that its caller lends.
	pub(crate) fn include_shared(&mut self, declared: &Self, actual: &Self) -> bool {
		for effect in &actual.changes {
			if declared.changes.iter().any(|known| known.allows(effect)) {
				continue;
			}
			if matches!(effect.root, Root::Parameter(_)) {
				return false;
			}
			self.changes.push(effect.clone());
		}
		true
	}

	pub(crate) fn changes_observation(
		&self,
		parameter: usize,
		fields: &[String],
		count: bool,
	) -> bool {
		self.changes.iter().any(|effect| {
			let mut changed = effect.path.as_slice();
			if effect.root != Root::Parameter(parameter) {
				let Some(slot) = self.dependent(parameter) else {
					return false;
				};
				if !matches!(slot.owner, crate::checked::Owner::Parameter(i) if effect.root == Root::Parameter(i))
				{
					return false;
				}
				if changed.len() <= slot.fields.len() {
					return true;
				}
				changed = &changed[slot.fields.len() + 1..];
			}
			for field in fields {
				let Some((step, rest)) = changed.split_first() else {
					return true;
				};
				if !matches!(step, Step::Field(name) if name == field) {
					return false;
				}
				changed = rest;
			}
			changed.is_empty()
				|| count
					&& (matches!(changed, [Step::Count])
						|| effect.invalidates && matches!(changed, [Step::Item(_)]))
		})
	}

	pub(crate) fn lends_module(&self, position: usize) -> bool {
		self.loans.iter().any(|&(i, _)| i == position)
	}

	/// Whether a declared change can reach this parameter, by its own name or
	/// through the collection that owns it.
	fn may_change(&self, types: &Types, position: usize) -> bool {
		let dependent = self.dependent(position);
		self.changes.iter().any(|change| {
			// The links of an element are beside its collection.
			let is_link =
				matches!(change.path.last(), Some(Step::Field(name)) if is_links_name(name));
			let owner = dependent
				.filter(|dependent| is_link || dependent.changes_with_owner(types))
				.map(|dependent| dependent.owner);
			match (change.root, owner) {
				(Root::Parameter(changed), Some(checked::Owner::Parameter(owner))) => {
					changed == position || changed == owner
				}
				(Root::Parameter(changed), _) => changed == position,
				(Root::Module(_), Some(checked::Owner::Module(_))) => true,
				_ => false,
			}
		})
	}

	pub(crate) fn changes_outside(&self) -> bool {
		let mut roots = self.changes.iter().map(|change| change.root);
		roots.any(|root| matches!(root, Root::Module(_) | Root::Events))
	}

	pub(crate) fn mutates(&self, position: usize) -> bool {
		if self.dependent(position).is_some() {
			return false;
		}
		self.changes.iter().any(|change| {
			let Root::Parameter(changed) = change.root else {
				return false;
			};
			changed == position
				|| self
					.dependent(changed)
					.is_some_and(|slot| slot.owner == checked::Owner::Parameter(position))
		})
	}
}

#[derive(Clone, Default)]
pub(crate) struct AccessState {
	known: overlap::Known,
	pub(crate) views: BTreeMap<LocalId, StructuralView>,
	pub(crate) variadic: Option<LocalId>,
	pub(crate) stored_code: checked::StoredCode,
	pub(crate) requirements: Vec<(Type, LocalId)>,
	pub(crate) captures: Captures,
	pub(crate) observations: Moments,
	pub(crate) projections: BTreeMap<LocalId, crate::checked::Selection>,
	saved: BTreeMap<LocalId, Term>,
	/// The place whose value a temporary argument holds until its call.
	pub(crate) supplied: BTreeMap<LocalId, (LocalId, Vec<FieldPath>)>,
	pub(crate) returned: Option<Box<Returned>>,
	pub(crate) interface: Access,
	pub(crate) parameters: usize,
	pub(crate) infer: bool,
	/// It can change what its signature has no word for: private values of other files, and what
	/// event handlers change.
	pub(crate) infer_unwritten: bool,
	pub(crate) infer_requirements: bool,
	/// The cleanup function of this `watch` block, and whether what it changes at the end of the
	/// block is seen.
	pub(crate) cleanup: Option<(usize, bool)>,
	default_needs: Vec<(Type, SourceSpan)>,
	declarations: Vec<(SourceSpan, bool)>,
	defaults: Vec<(Effect, SourceSpan)>,
}

impl Effect {
	/// What a call of an event handler can change.
	fn events() -> Self {
		Self {
			declared: Type::Void,
			root: Root::Events,
			path: Vec::new(),
			invalidates: false,
		}
	}

	/// Whether code that expects this effect accepts the actual one. An event handler can change each
	/// module value, but a signature that names one still says more.
	fn allows(&self, actual: &Effect) -> bool {
		self.root == Root::Events && matches!(actual.root, Root::Module(_)) || self.covers(actual)
	}

	/// What the removal of an element of a collection changes besides.
	fn count(&self) -> Option<Effect> {
		let Some((Step::Item(_), owner)) = self.path.split_last().filter(|_| self.invalidates)
		else {
			return None;
		};
		let mut path = owner.to_vec();
		path.push(Step::Count);
		Some(Effect {
			path,
			invalidates: false,
			..self.clone()
		})
	}

	fn covers(&self, actual: &Effect) -> bool {
		self.root == actual.root
			&& self.path.len() <= actual.path.len()
			&& (!actual.invalidates || self.invalidates || self.path.len() < actual.path.len())
			&& self.path.iter().zip(&actual.path).all(|(expected, step)| {
				expected == step
					|| matches!((expected, step), (Step::Count, Step::Capacity))
					|| matches!((expected, step),
					(Step::Item(declared), Step::Item(item)) if declared.covers(item))
			})
	}
}

impl AccessState {
	pub(crate) fn remember(body: &mut Body, id: LocalId, value: &Expression) {
		if let Some(term) = Term::of(body, value) {
			body.access.saved.insert(id, term);
		}
	}

	/// Whether the callers need the body to know what the function changes.
	pub(crate) fn infers_changes(&self) -> bool {
		self.infer || self.infer_unwritten
	}

	/// Whether the signature lets nothing change this parameter, not even through an element of it.
	pub(crate) fn is_read_only(&self, local: LocalId) -> bool {
		let position = local.0 as usize;
		position < self.parameters
			&& !self.infer
			&& self.interface.dependent(position).is_none()
			&& !self.interface.mutates(position)
	}

	pub(crate) fn missing_mutation(&self, types: &Types, local: LocalId) -> bool {
		let position = local.0 as usize;
		position < self.parameters && !self.infer && !self.interface.may_change(types, position)
	}

	pub(crate) fn default_changes(&mut self, source: &Access, span: SourceSpan) {
		self.default_needs
			.extend(source.requirements.iter().map(|&ty| (ty, span)));
		self.defaults
			.extend(source.changes.iter().map(|change| (change.clone(), span)));
	}
}

impl<'tree> Checker<'tree> {
	pub(crate) fn compatible_access(
		&mut self,
		source: &Access,
		target: &Access,
		span: SourceSpan,
	) -> Option<()> {
		if source.requirements.iter().any(|&ty| {
			!target
				.requirements
				.iter()
				.any(|&expected| self.same_requirement(ty, expected))
		}) {
			self.error(
				codes::STORED_REQUIREMENT,
				"The function type must declare every requirement of the stored function",
				span,
			);
			return None;
		}
		if source.result != target.result || source.dependencies != target.dependencies {
			self.error(
				codes::WRONG_OWNER,
				"The function type names a different owner for a reference",
				span,
			);
			return None;
		}
		if !source.takes_like(target) {
			self.error(
				codes::TYPE_MISMATCH,
				"One function owns an argument that the other borrows. Give a function that borrows or owns the same ones",
				span,
			);
			return None;
		}
		if source.changes.iter().any(|change| {
			let above = self.owner_effect(target, change);
			!target.changes.iter().any(|expected| {
				expected.allows(change)
					|| above.as_ref().is_some_and(|above| expected.covers(above))
			})
		}) {
			self.error(
				codes::MUTATION_NOT_COVERED,
				"The function type must declare every effect of the stored function",
				span,
			);
			return None;
		}
		Some(())
	}
}
