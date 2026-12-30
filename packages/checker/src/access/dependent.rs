//! A dependent argument designates a place in another argument. It does
//! not transfer a copy of the slot, even for an integer.

use std::collections::HashSet;

use fa_parser::SourceSpan;

use super::{Access, EffectPath, Root, Step, StructuralView};
use crate::check::Checker;
use crate::checked::{
	Dependent, Expression, ExpressionKind, FieldMode, Index, LocalId, Owner, PathStep, Selection,
	Type, Types,
};
use crate::codes;
use crate::iteration::place;
use crate::scopes::Body;
use crate::syntax::{self, Parameter, View};
use crate::values::{Value, Wants};

impl Access {
	pub(crate) fn dependent(&self, position: usize) -> Option<&Dependent> {
		self.dependencies
			.iter()
			.find(|(i, _)| *i == position)
			.map(|(_, d)| d)
	}

	pub(super) fn declares_alias(&self, root: Root, other: usize) -> bool {
		let owner = |position| self.dependent(position).map(|d| d.owner);
		match root {
			Root::Parameter(position) => {
				owner(position) == Some(Owner::Parameter(other))
					|| owner(other) == Some(Owner::Parameter(position))
			}
			// The argument is already known to come from its own module value.
			Root::Module(_) => matches!(owner(other), Some(Owner::Module(_))),
			Root::Requirement(_) | Root::Events => false,
		}
	}
}

impl Selection {
	/// The places that an argument `item in owner` may designate, as far as the types tell: the
	/// type that each one stores, and whether it can be written. An element of a set, a key and a
	/// read-only field can't.
	fn places(self, types: &Types) -> Vec<(Type, bool)> {
		let mut pending = match self.owner {
			Type::Array(id) => vec![(types.item_type(id), true)],
			Type::Table(id) => match types.map_pair(id) {
				Some((key, value)) => vec![(key, false), (value, true)],
				None => vec![(types.table_item(id), false)],
			},
			_ => Vec::new(),
		};
		let mut places = Vec::new();
		let mut seen = HashSet::new();
		while let Some((place, writable)) = pending.pop() {
			if !seen.insert((place, writable)) {
				continue;
			}
			for &held in types.members(&place) {
				let fits = [place, held]
					.into_iter()
					.filter(|&ty| types.accepts(self.item, ty));
				if let Some(stored) = fits.max_by_key(|&ty| (ty == self.item, ty == place)) {
					places.push((stored, writable));
				}
				match held {
					Type::Object(id) => pending.extend(
						(types.fields(id).iter())
							.map(|f| (f.value_type, writable && f.mode != FieldMode::Readonly)),
					),
					Type::Tagged(id) => {
						pending.extend(types.tagged(id).data().map(|data| (data, writable)));
					}
					_ => {}
				}
			}
		}
		places
	}
}

impl<'tree> Checker<'tree> {
	/// The same selection with the type that the collection stores. A parameter can hide some
	/// fields of its place when the types alone tell what the place stores, and when reading them
	/// needs no conversion.
	pub(super) fn stored_selection(
		&mut self,
		selection: Selection,
		is_parameter: bool,
		span: SourceSpan,
	) -> Option<Selection> {
		let Selection { owner, item, .. } = selection;
		let mut stored: Vec<Type> = selection
			.places(&self.types)
			.into_iter()
			.map(|place| place.0)
			.collect();
		stored.extend(self.types.accepts(item, owner).then_some(owner));
		if stored.is_empty() || stored.contains(&item) {
			return Some(selection);
		}
		let first = stored[0];
		let adds_none = item.may_be_none() && !first.may_be_none();
		if is_parameter
			&& !adds_none
			&& self.types.has_fields(item)
			&& !self.types.changes_records(first, item)
			&& stored.iter().all(|&ty| ty == first)
		{
			return Some(Selection {
				item: first,
				..selection
			});
		}
		let mut message = format!(
			"A reference has the type of its place, and {} doesn't store {}",
			self.describe(owner),
			self.describe(item)
		);
		if adds_none {
			message.push_str(". Write `(T in place)?` for a reference that may be absent");
		}
		self.error(codes::REFERENCE_TYPE, message, span);
		None
	}

	/// The types of a signature say which type a selected place stores.
	pub(super) fn check_stored_type(
		&mut self,
		body: &Body,
		value: &Value,
		(local, path): (LocalId, &[PathStep]),
		selection: Selection,
	) -> Option<()> {
		let stored = body
			.storage(&self.types, local, path)
			.or_else(|| self.place_type(body, local, path))
			.unwrap_or(value.value_type());
		if stored == selection.item || self.without_none(stored) == Some(selection.item) {
			return Some(());
		}
		self.error(
			codes::REFERENCE_TYPE,
			format!(
				"This place holds {}, but the signature designates {}",
				self.describe(stored),
				self.describe(selection.item)
			),
			value.span(),
		);
		None
	}
}

impl Dependent {
	/// Whether the item is always an element of a set or a key of a map.
	pub(super) fn is_read_only(&self, types: &Types) -> bool {
		matches!(self.selection.owner, Type::Table(_))
			&& !self.selection.places(types).iter().any(|place| place.1)
	}

	/// A caller checks the places a function names. One that only names the owner must be able to
	/// write the item wherever it is.
	pub(super) fn changes_with_owner(&self, types: &Types) -> bool {
		let places = self.selection.places(types);
		!places.is_empty()
			&& places
				.iter()
				.all(|&place| place == (self.selection.item, true))
	}
}

impl<'tree> Checker<'tree> {
	pub(crate) fn reference_argument(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
	) -> Option<Value> {
		let value = self.place_value(body, index)?;
		self.typed(body, value, wants, false)
	}

	/// Generated adapters have the same aliases as the function type
	/// they implement, after shifting past the captured arguments.
	pub(crate) fn wrapper_dependencies(
		&mut self,
		body: &mut Body<'tree>,
		span: SourceSpan,
	) -> Option<()> {
		for (position, dependent) in body.access.interface.dependencies.clone() {
			let slot = LocalId(position as u32);
			let root = match dependent.owner {
				Owner::Parameter(i) => LocalId(i as u32),
				Owner::Module(id) => self.module_at(body, id)?,
			};
			self.bind_dependency(body, root, slot, &dependent, span)?;
		}
		Some(())
	}

	/// The path of the collection that holds the element given to a parameter.
	pub(crate) fn owner_of_argument(&self, access: &Access, position: usize) -> Option<EffectPath> {
		let dependent = access.dependent(position)?;
		let root = match dependent.owner {
			Owner::Parameter(position) => Root::Parameter(position),
			Owner::Module(id) => Root::Module(self.globals.name_of(id)),
		};
		let fields = dependent.fields.iter().map(|&(ty, field)| match ty {
			Type::Object(id) => Some(Step::Field(self.types.fields(id)[field].name.clone())),
			_ => None,
		});
		Some((root, fields.collect::<Option<_>>()?))
	}

	/// The parameter can show fewer fields than its place stores.
	fn bind_dependency(
		&mut self,
		body: &mut Body,
		root: LocalId,
		slot: LocalId,
		dependency: &Dependent,
		span: SourceSpan,
	) -> Option<()> {
		let key = Expression {
			kind: ExpressionKind::Local(slot),
			value_type: Type::Integer(self.integer()),
			span,
		};
		let selection = dependency.selection;
		let mut path = dependency
			.fields
			.iter()
			.map(|&(ty, field)| PathStep::Field(ty, field))
			.collect::<Vec<_>>();
		path.push(PathStep::Index(selection.owner, Index::plain(key)));
		path.extend(self.types.entry_steps(selection));
		body.mark_read(root);
		body.facts
			.references
			.dependent(slot, root, path, selection.item, selection.optional);
		let visible = body.local(slot)?.value_type?;
		let storage = if selection.optional {
			self.optional(selection.item)
		} else {
			selection.item
		};
		if visible != storage {
			let view = StructuralView {
				storage,
				input: None,
			};
			body.access.views.insert(slot, view);
		}
		Some(())
	}

	pub(crate) fn dependent_type(&self, index: usize) -> Option<(usize, usize, bool)> {
		let (index, optional) = match syntax::view(self.tree, index) {
			View::Optional(inner) => (inner, true),
			_ => (index, false),
		};
		let (item, path) = syntax::reference_type(self.tree, index)?;
		Some((item, path, optional))
	}

	pub(crate) fn parameter_type(&mut self, body: &mut Body<'tree>, index: usize) -> Option<Type> {
		if let Some((inner, _, optional)) = self.dependent_type(index) {
			let storage = self.written_in(body, inner, false)?;
			Some(if optional {
				self.optional(storage)
			} else {
				storage
			})
		} else {
			self.written_in(body, index, false)
		}
	}

	pub(crate) fn dependent_parameters(
		&mut self,
		start: &mut Body<'tree>,
		parameters: &[usize],
	) -> Option<()> {
		for (position, &index) in parameters.iter().enumerate() {
			let Parameter::Typed {
				type_expression, ..
			} = syntax::parameter(self.tree, index)
			else {
				continue;
			};
			let Some((inner, owner, optional)) = self.dependent_type(type_expression) else {
				continue;
			};
			let item = self.written_in(start, inner, false)?;
			let span = self.span(owner);
			let Some((root, mut ty, steps)) = self.signature_path(start, owner, false) else {
				self.error(
					codes::RETURN_OWNER,
					"Name an owner in this signature or module",
					span,
				);
				return None;
			};
			let (owner, root) = match root {
				Root::Parameter(i) if i < position => (Owner::Parameter(i), LocalId(i as u32)),
				Root::Parameter(_) | Root::Requirement(_) | Root::Events => {
					self.error(
						codes::RETURN_OWNER,
						"Declare the owning collection before this parameter",
						span,
					);
					return None;
				}
				Root::Module(name) => {
					let slot = self.module_local(start, name)?;
					(
						Owner::Module(start.modules.iter().find(|(local, _)| *local == slot)?.1),
						slot,
					)
				}
			};
			let mut fields = Vec::new();
			for step in &steps {
				let (Type::Object(id), Step::Field(name)) = (ty, step) else {
					self.error(
						codes::RETURN_OWNER,
						"Name a single collection owning this reference",
						span,
					);
					return None;
				};
				let field = self.types.fields(id).iter().position(|f| f.name == *name)?;
				fields.push((ty, field));
				ty = self.step_type(ty, step)?;
			}
			if !matches!(ty, Type::Array(_) | Type::Table(_) | Type::String) {
				self.error(
					codes::RETURN_OWNER,
					"A reference parameter needs a collection owner",
					span,
				);
				return None;
			}
			let selection = Selection {
				owner: ty,
				item,
				optional,
			};
			let dependent = Dependent {
				owner,
				fields,
				selection: self.stored_selection(selection, true, self.span(type_expression))?,
			};
			self.bind_dependency(start, root, LocalId(position as u32), &dependent, span)?;
			start
				.access
				.interface
				.dependencies
				.push((position, dependent));
		}
		Some(())
	}

	/// A reference taken around a local function comes to it as a place, without the way to it from
	/// its collection.
	pub(crate) fn check_own_element(
		&mut self,
		body: &Body,
		(local, path): (LocalId, &[PathStep]),
		span: SourceSpan,
	) -> Option<()> {
		let Some(lent) = body.facts.references.lent(local, path) else {
			return Some(());
		};
		let message = format!(
			"`{}` is a reference taken around this function. Find the element again here, or receive its collection and the element as parameters",
			self.written_name(body.local(lent)?)
		);
		self.error(codes::DEPENDENT_ARGUMENT, message, span);
		None
	}

	pub(super) fn check_dependencies(
		&mut self,
		body: &mut Body<'tree>,
		access: &Access,
		values: &[Value],
	) -> Option<()> {
		for (position, dependent) in &access.dependencies {
			let given = values.get(*position)?;
			let writing = access
				.changes
				.iter()
				.any(|c| c.root == Root::Parameter(*position));
			if dependent.input().optional
				&& matches!(given.expression.kind, ExpressionKind::None)
				&& !writing
			{
				continue;
			}
			if writing
				&& (given.expression.guarded_receiver().is_some()
					|| matches!(given.expression.kind, ExpressionKind::None)
					|| given.expression.selects_optionally())
			{
				self.error(
					codes::ABSENT_REFERENCE,
					"The argument may designate nothing. Test the reference first",
					given.span(),
				);
				return None;
			}
			let mut prefix = Vec::new();
			let owner = match dependent.owner {
				Owner::Parameter(i) => place(&values.get(i)?.expression, Some(&mut prefix)),
				Owner::Module(id) => self.module_at(body, id),
			};
			for &(ty, i) in &dependent.fields {
				prefix.push(PathStep::Field(ty, i));
			}
			let mut suffix = Vec::new();
			if let Some(root) = owner
				&& let Some(local) = place(&given.expression, Some(&mut suffix))
				&& body.proves_owner(&self.types, root, &prefix, local, &suffix)
			{
				self.check_stored_type(body, given, (local, &suffix), dependent.selection)?;
				self.check_own_element(body, (local, &suffix), given.span())?;
				continue;
			}
			self.error(
				codes::DEPENDENT_ARGUMENT,
				"Pass a reference into the collection named by this parameter",
				given.span(),
			);
			return None;
		}
		Some(())
	}
}
