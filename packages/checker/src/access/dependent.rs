//! A dependent argument designates a place in another argument. It does
//! not transfer a copy of the slot, even for an integer.

use std::collections::HashSet;

use super::{Access, Root, Step};
use crate::check::Checker;
use crate::checked::{
	Dependent, Expression, ExpressionKind, LocalId, Owner, PathStep, Selection, Type, Types,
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
			Root::Requirement(_) => false,
		}
	}
}

/// The places that an argument `item in owner` may designate, as far as the types tell.
#[derive(Default)]
struct Places {
	writable: bool,
	/// An element of a set, a key, a read-only field, or a place with a narrower type.
	restricted: bool,
}

impl Places {
	fn of(types: &Types, selection: Selection) -> Self {
		let mut pending = match selection.owner {
			Type::Array(id) => vec![(types.item_type(id), true)],
			Type::Table(id) => match types.map_pair(id) {
				Some((key, value)) => vec![(key, false), (value, true)],
				None => vec![(types.table_item(id), false)],
			},
			_ => Vec::new(),
		};
		let mut places = Self::default();
		let mut seen = HashSet::new();
		while let Some((place, writable)) = pending.pop() {
			if !seen.insert((place, writable)) {
				continue;
			}
			for &held in types.members(&place) {
				if types.accepts(selection.item, held) {
					places.writable |= writable;
					places.restricted |= !writable || ![place, held].contains(&selection.item);
				}
				match held {
					Type::Object(id) => pending.extend(
						(types.fields(id).iter()).map(|f| (f.value_type, writable && !f.readonly)),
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

impl Dependent {
	/// Whether the item is always an element of a set or a key of a map.
	pub(super) fn is_read_only(&self, types: &Types) -> bool {
		matches!(self.selection.owner, Type::Table(_))
			&& !Places::of(types, self.selection).writable
	}

	/// A caller checks the places a function names. One that only names the owner must be able to
	/// write the item wherever it is.
	pub(super) fn changes_with_owner(&self, types: &Types) -> bool {
		let places = Places::of(types, self.selection);
		places.writable && !places.restricted
	}
}

impl<'tree> Checker<'tree> {
	pub(crate) fn reference_argument(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
	) -> Option<Value> {
		let value = self.reference_value(body, index)?;
		self.typed(body, value, wants, false)
	}

	/// Generated adapters have the same aliases as the function type
	/// they implement, after shifting past the captured arguments.
	pub(super) fn wrapper_dependencies(
		&mut self,
		body: &mut Body<'tree>,
		span: fa_parser::SourceSpan,
	) -> Option<()> {
		for (position, dependent) in body.access.interface.dependencies.clone() {
			let slot = LocalId(position as u32);
			let root = match dependent.owner {
				Owner::Parameter(i) => LocalId(i as u32),
				Owner::Module(id) => self.module_local(body, self.globals.name_of(id)?)?,
			};
			self.bind_dependency(body, root, slot, &dependent, span);
		}
		Some(())
	}

	fn bind_dependency(
		&self,
		body: &mut Body,
		root: LocalId,
		slot: LocalId,
		dependency: &Dependent,
		span: fa_parser::SourceSpan,
	) {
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
		path.push(PathStep::Index(
			selection.owner,
			crate::checked::Index::plain(key),
		));
		path.extend(self.types.entry_steps(selection));
		body.mark_read(root);
		body.facts
			.references
			.dependent(slot, root, path, selection.item, selection.optional);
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
				Root::Parameter(_) | Root::Requirement(_) => {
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
			let dependent = Dependent {
				owner,
				fields,
				selection: Selection {
					owner: ty,
					item,
					optional,
				},
			};
			self.bind_dependency(start, root, LocalId(position as u32), &dependent, span);
			start
				.access
				.interface
				.dependencies
				.push((position, dependent));
		}
		Some(())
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
				Owner::Module(id) => self.module_local(body, self.globals.name_of(id)?),
			};
			for &(ty, i) in &dependent.fields {
				prefix.push(PathStep::Field(ty, i));
			}
			let mut suffix = Vec::new();
			if let Some(root) = owner
				&& let Some(local) = place(&given.expression, Some(&mut suffix))
				&& body.proves_owner(&self.types, root, &prefix, local, &suffix)
			{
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
