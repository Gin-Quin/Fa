//! Apply a resolved interface to the caller's arguments, shared values
//! and providers. The call may write even when it returns an error.

use fa_parser::SourceSpan;

use super::{Access, Effect, Root, Selection, Step};
use crate::check::Checker;
use crate::checked::{
	Expression, ExpressionKind, FieldMode, FieldPath, Index, LocalId, PathStep, Type, VariadicItem,
};
use crate::codes;
use crate::facts::Side;
use crate::field_facts::FieldChange;
use crate::intervals::Interval;
use crate::iteration::place;
use crate::references::{Change, Removal};
use crate::scopes::Body;
use crate::values::Value;

/// The places that an effect of a call changes.
pub(crate) struct Changed {
	pub root: LocalId,
	pub places: Vec<FieldPath>,
	/// The type of the places, or `None` when they are elements that leave their pool.
	pub collection: Option<Type>,
}

impl<'tree> Checker<'tree> {
	pub(crate) fn apply_access(
		&mut self,
		body: &mut Body<'tree>,
		access: &Access,
		values: &[Value],
		span: SourceSpan,
	) -> Option<()> {
		let bound;
		let access = if access.requirements.is_empty() {
			access
		} else {
			bound = access.with_providers(values.len() - access.requirements.len());
			&bound
		};
		self.check_dependencies(body, access, values)?;
		for value in values {
			self.capture_effects(body, value, (values, access.handles_events()), span)?;
		}
		// What the callee captured can take the storage of an argument, but the call keeps the
		// numbers and the texts that it receives.
		self.check_arguments(body, values, |checker, ty| !checker.is_copied(ty))?;
		if let Some((position, parts)) =
			values
				.iter()
				.enumerate()
				.find_map(|(i, v)| match &v.expression.kind {
					ExpressionKind::Gather(parts) => Some((i, parts)),
					_ => None,
				}) {
			self.apply_variadic(body, access, values, position, parts, span)
		} else {
			let mut changed = Vec::new();
			for effect in &access.changes {
				changed.extend(self.apply_visible(body, access, effect, values, false, span)?);
			}
			self.links_follow(body, &changed, span)
		}
	}

	/// The arguments that name a place of these types still have it. A later argument may have
	/// taken the storage of an earlier one.
	pub(crate) fn check_arguments(
		&mut self,
		body: &Body<'tree>,
		values: &[Value],
		is_checked: impl Fn(&Self, Type) -> bool,
	) -> Option<()> {
		for argument in values {
			let ty = argument.value_type();
			if !self.loaded(ty)
				&& is_checked(self, ty)
				&& let Some(local) = place(&argument.expression, None)
			{
				self.check_reference(body, local, argument.span())?;
			}
		}
		Some(())
	}

	/// Each part is a separate argument for the purposes of aliasing.
	/// Compute every relative index before applying the first write.
	fn apply_variadic(
		&mut self,
		body: &mut Body<'tree>,
		access: &Access,
		values: &[Value],
		position: usize,
		parts: &[VariadicItem],
		span: SourceSpan,
	) -> Option<()> {
		let mut expanded = values.to_vec();
		expanded.extend(parts.iter().map(|part| {
			Value::new(
				part.value.kind.clone(),
				part.value.value_type,
				part.value.span,
			)
		}));
		let mut changes = Vec::new();
		for effect in &access.changes {
			if effect.root != Root::Parameter(position) {
				changes.push((effect.clone(), false));
				continue;
			}
			for (i, part) in parts.iter().enumerate() {
				let mut change = effect.clone();
				if let Some(Step::Item(selection)) = change.path.first_mut() {
					let Some(relative) =
						selection.on_input(body, values, values[position].side(), part)
					else {
						continue;
					};
					*selection = relative;
				}
				change.root = Root::Parameter(values.len() + i);
				self.variadic_path(&mut change, part)?;
				changes.push((change, part.spread));
			}
		}
		let mut changed = Vec::new();
		for (effect, spread) in &changes {
			changed.extend(self.apply_visible(body, access, effect, &expanded, *spread, span)?);
		}
		self.links_follow(body, &changed, span)
	}

	fn variadic_path(&mut self, change: &mut Effect, part: &VariadicItem) -> Option<()> {
		if !part.spread {
			change.declared = self.types.array_item(change.declared)?;
			if matches!(change.path.first(), Some(Step::Item(_))) {
				change.path.remove(0);
			}
		} else if let Type::Table(table) = part.value.value_type {
			// A spread visits entries. In a map only the second tuple
			// field is writable and the index names no key.
			if !table.is_map()
				|| !matches!(change.path.as_slice(),
				[Step::Item(_), Step::Field(name), ..] if name == "1")
			{
				self.error(
					codes::READ_ONLY_ELEMENT,
					"Set elements and map keys are read-only. Change only the value of a map entry",
					part.value.span,
				);
				return None;
			}
			change.path.remove(1);
			change.path[0] = Step::Item(Selection::every());
			change.declared = self
				.types
				.table(self.types.array_item(change.declared)?, table.kind);
		} else if change.path.is_empty() {
			// Only the elements can change. Their array never loses slots.
			change.path.push(Step::Item(Selection::every()));
		}
		Some(())
	}

	/// A structural view exposes only its writable fields to the callee.
	fn apply_visible(
		&mut self,
		body: &mut Body<'tree>,
		access: &Access,
		effect: &Effect,
		values: &[Value],
		spread: bool,
		span: SourceSpan,
	) -> Option<Vec<Changed>> {
		let mut changed = Vec::new();
		let view = if spread && matches!(effect.path.as_slice(), [Step::Item(_)]) {
			self.types.array_item(effect.declared)
		} else if effect.path.is_empty()
			&& !effect.invalidates
			&& let Root::Parameter(position) = effect.root
			&& let Some(argument) = values.get(position)
			&& (argument.value_type() != effect.declared
				|| place(&argument.expression, None)
					.is_some_and(|id| body.access.views.contains_key(&id)))
		{
			Some(effect.declared)
		} else {
			None
		};
		if let Some(Type::Object(view)) = view {
			// Only the fields visible in the callee can be replaced.
			let fields: Vec<_> = self
				.types
				.fields(view)
				.iter()
				.filter(|f| f.mode != FieldMode::Readonly)
				.map(|f| f.name.clone())
				.collect();
			for name in fields {
				let mut visible = effect.clone();
				visible.path.push(Step::Field(name));
				changed.extend(self.apply_change(body, access, &visible, values, spread, span)?);
			}
		} else {
			changed.extend(self.apply_change(body, access, effect, values, spread, span)?);
		}
		Some(changed)
	}

	fn apply_change(
		&mut self,
		body: &mut Body<'tree>,
		access: &Access,
		effect: &Effect,
		values: &[Value],
		spread: bool,
		span: SourceSpan,
	) -> Option<Option<Changed>> {
		let mut path = Vec::new();
		let (local, ty) = match effect.root {
			Root::Events => {
				self.events_run(body, values, span)?;
				return Some(None);
			}
			Root::Requirement(_) => unreachable!("requirements have been bound at the call"),
			Root::Parameter(position) => {
				let value = values.get(position)?;
				let Some(local) = place(&value.expression, Some(&mut path)) else {
					self.change_temporary(body, effect, value)?;
					return Some(None);
				};
				let passed = self.check_changed_argument(body, effect, value, local, &path)?;
				(local, passed)
			}
			Root::Module(name) => {
				let local = self.module_local(body, name)?;
				(local, body.local(local)?.value_type?)
			}
		};
		if body.facts.references.is_view(local)
			&& path.is_empty()
			&& (effect.invalidates || !matches!(effect.path.first(), Some(Step::Item(_))))
		{
			self.error(
				codes::VIEW_WRITE,
				"The call can change the extent of this slice. Pass its owner instead",
				span,
			);
			return None;
		}
		let (ty, mut change) =
			self.effect_path(body, (local, ty), effect, values, &mut path, span)?;
		let mut fields = FieldChange::Store(None);
		// The callee can only write what the narrowed argument holds. It can
		// still assign the variable of a module value.
		if matches!(change, Change::Replace) && !matches!(ty, Type::Union(_)) {
			change = Change::Payload;
			fields = FieldChange::Payload;
		}
		let (owner, selected) = body.expand_paths(&self.types, local, &path);
		// Forwarding a spread retains the callee's item-only contract.
		// An ordinary array parameter could replace the selected slot.
		if !spread
			&& body.access.variadic == Some(owner)
			&& matches!(effect.path.last(), Some(Step::Item(_)))
			&& selected
				.iter()
				.any(|p| matches!(p.as_slice(), [PathStep::Index(..)]))
		{
			self.variadic_write(span);
		}
		if matches!(change, Change::Element) {
			self.check_leaving(&selected, values, effect.root, span)?;
		}
		self.check_other_arguments(body, access, effect.root, values, owner, &selected)?;
		if matches!(change, Change::Capacity) {
			self.check_change(body, local, &path, span, change)?;
			return Some(None);
		}
		self.check_change(body, local, &path, span, change.clone())?;
		if matches!(change, Change::Element) {
			body.calls_write(local, &path, change, span);
			self.element_left(body, owner, &selected, span);
			return Some(Some(Changed {
				root: owner,
				places: selected,
				collection: None,
			}));
		}
		// Elements that arrive have no links yet.
		let is_kept = matches!(change, Change::RetainItems);
		body.calls_write(local, &path, change, span);
		self.change_fields(body, local, &path, fields, span);
		if let Some(range) = self.fact_range(ty)
			&& let Some(slot) = self.length_slot(body, local, &path, ty, span)
		{
			body.facts.assign(slot, Side::within(range));
			self.sync_aliases(body, slot, None);
		}
		Some((!is_kept).then_some(Changed {
			root: owner,
			places: selected,
			collection: Some(ty),
		}))
	}

	/// Only a whole element can leave its pool.
	fn check_leaving(
		&mut self,
		selected: &[FieldPath],
		values: &[Value],
		root: Root,
		span: SourceSpan,
	) -> Option<()> {
		let is_element =
			|path: &FieldPath| matches!(path.last(), Some(PathStep::Index(ty, _)) if ty.is_pool());
		if selected.iter().all(is_element) {
			return Some(());
		}
		let argument = match root {
			Root::Parameter(position) => values.get(position).map(Value::span),
			_ => None,
		};
		self.error(
			codes::DEPENDENT_ARGUMENT,
			"The function removes this element: pass a reference to a whole element of the pool",
			argument.unwrap_or(span),
		);
		None
	}

	/// The size of the pool that lost an element is no longer known.
	pub(crate) fn element_left(
		&self,
		body: &mut Body,
		root: LocalId,
		selected: &[FieldPath],
		span: SourceSpan,
	) {
		for path in selected {
			let Some((PathStep::Index(pool, _), owner)) = path.split_last() else {
				continue;
			};
			self.change_fields(body, root, owner, FieldChange::Contents, span);
			if let Some(range) = self.fact_range(*pool)
				&& let Some(slot) = self.length_slot(body, root, owner, *pool, span)
			{
				body.facts.assign(slot, Side::within(range));
				self.sync_aliases(body, slot, None);
			}
		}
	}

	/// The change of a value built for this call is lost with it.
	fn change_temporary(&mut self, body: &Body, effect: &Effect, value: &Value) -> Option<()> {
		if self.fresh_input(body, &value.expression) {
			return self.check_effect_type(effect, value.value_type(), value.span());
		}
		self.refuse_change(value);
		None
	}

	/// The argument is no place, or the function would change what a conversion built from it.
	pub(crate) fn refuse_change(&mut self, value: &Value) {
		let (code, message) = if let Some((_, stored)) = value.stored {
			let changed = self.describe(value.value_type());
			let mut stored = self.describe(stored);
			if stored == changed {
				stored += " with other methods";
			}
			(
				codes::NARROWER_WRITE,
				format!(
					"The function changes {changed}, but this place stores {stored}. Declare it with the type of the parameter"
				),
			)
		} else {
			(
				codes::MUTABLE_RECEIVER,
				"Pass a mutable place for this argument".to_string(),
			)
		};
		self.error(code, message, value.span());
	}

	/// The type the callee sees. A parameter with the type of the whole place
	/// can change it to another alternative, which ends the narrowing.
	fn check_changed_argument(
		&mut self,
		body: &mut Body<'tree>,
		effect: &Effect,
		value: &Value,
		local: LocalId,
		path: &FieldPath,
	) -> Option<Type> {
		let span = value.span();
		self.check_designation(body, local, span)?;
		if !body.local(local)?.kind.is_mutable() {
			self.error(
				codes::MUTABLE_RECEIVER,
				"This argument is read-only, but the function changes it",
				span,
			);
			return None;
		}
		self.writable_fields(path, span)?;
		if body.access.views.contains_key(&local) {
			self.writable_fields(&body.storage_path(&self.types, local, path), span)?;
		}
		let passed = self
			.place_type(body, local, path)
			.filter(|&whole| whole == effect.declared)
			.unwrap_or(value.value_type());
		let actual = body.storage(&self.types, local, path).unwrap_or(passed);
		// An element that leaves is not written: it can show fewer fields than it has.
		if !effect.invalidates {
			self.check_effect_type(effect, actual, span)?;
		}
		Some(passed)
	}

	/// Change paths use names and written indices. Actual places use
	/// positions in the caller's records and the pre-call index facts.
	pub(super) fn effect_path(
		&mut self,
		body: &mut Body,
		(local, mut ty): (LocalId, Type),
		effect: &Effect,
		values: &[Value],
		path: &mut FieldPath,
		span: SourceSpan,
	) -> Option<(Type, Change)> {
		// A function can store another value in every place that its effects
		// name, except in the variable that gives a parameter its value.
		let mut change = if effect.path.is_empty() && effect.invalidates {
			Change::Element
		} else if effect.path.is_empty() && !matches!(effect.root, Root::Module(_)) {
			Change::Replace
		} else {
			Change::Assign
		};
		for (depth, step) in effect.path.iter().enumerate() {
			if let Type::Tagged(id) = ty {
				path.push(PathStep::Field(ty, 0));
				ty = Type::Object(self.types.object_payload(id)?);
			}
			// Earlier indices only select the collection. Deletion affects
			// the final index, never its parent in a nested collection.
			let remove = effect.invalidates && depth + 1 == effect.path.len();
			match (ty, step) {
				(Type::Object(id), Step::Field(name)) => {
					let field = self.types.fields(id).iter().position(|f| f.name == *name)?;
					path.push(PathStep::Field(ty, field));
				}
				(_, Step::Capacity) => {
					change = Change::Capacity;
					break;
				}
				(_, Step::Count) => {
					change = Change::RetainItems;
					break;
				}
				(Type::Table(id), Step::Item(selection)) => {
					let operand = Expression {
						kind: selection
							.key(body, values)
							.unwrap_or(ExpressionKind::Local(local)),
						value_type: self.types.table_key(id),
						span,
					};
					let facts = selection.at_call(body, values, None);
					let key = Box::new(Index { operand, facts });
					if remove {
						change = Change::Table { key, removed: true };
						break;
					}
					path.push(PathStep::Index(ty, key));
					if id.is_map() {
						path.push(PathStep::Field(self.types.table_item(id), 1));
					}
				}
				(_, Step::Item(selection)) => {
					let length = self
						.length_slot(body, local, path, ty, span)
						.and_then(|id| body.facts.read(id));
					let facts = selection.at_call(body, values, length);
					if remove {
						let first = facts
							.first
							.unwrap_or_else(|| Side::within(Interval::exact(0)));
						change = Change::Remove(Box::new(Removal {
							first,
							last: facts.last,
							written: selection.written_start(values).unwrap_or(first),
							pop: false,
						}));
						break;
					}
					let operand = Expression {
						kind: ExpressionKind::Local(local),
						value_type: Type::Integer(self.integer()),
						span,
					};
					path.push(PathStep::Index(ty, Box::new(Index { operand, facts })));
				}
				_ => return None,
			}
			ty = self.step_type(ty, step)?;
		}
		Some((ty, change))
	}

	fn check_other_arguments(
		&mut self,
		body: &Body,
		access: &Access,
		changed: Root,
		values: &[Value],
		owner: LocalId,
		selected: &[FieldPath],
	) -> Option<()> {
		for (other, argument) in values.iter().enumerate() {
			if changed == Root::Parameter(other) || access.declares_alias(changed, other) {
				continue;
			}
			if body.supplies(&self.types, argument, owner, selected) {
				self.error(
					codes::ARGUMENT_ALIAS,
					"This argument overlaps a place the call can change. Pass a separate value",
					argument.span(),
				);
				return None;
			}
		}
		Some(())
	}
}
