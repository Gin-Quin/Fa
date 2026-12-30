//! A function given to a method of a collection reads the sides of the elements. It receives the
//! slot of each element, and its parameter designates the element there, like the name of a `for`.

use fa_parser::SourceSpan;

use super::Checker;
use crate::checked::{ExpressionKind, Index, LocalId, ObjectId, PathStep, Statement, Type};
use crate::iteration::place;
use crate::references::same_position;
use crate::scopes::{Body, LocalKind};
use crate::syntax::{self, Parameter};
use crate::values::Value;

/// The collection whose elements a lambda receives, as the code around the lambda names it.
pub(crate) struct Elements {
	root: LocalId,
	path: Vec<PathStep>,
	pool: Type,
	/// The parameter that receives a slot.
	position: usize,
}

impl<'tree> Checker<'tree> {
	/// The type of the slots that a lambda receives instead of the elements of this collection.
	pub(crate) fn lends_elements(
		&mut self,
		outer: &Body<'tree>,
		lambda: usize,
		(collection, position): (&Value, usize),
	) -> Option<Type> {
		self.relations.elements.remove(&lambda);
		let pool = collection.value_type();
		if !pool.is_pool() || !self.has_relations() || !syntax::lambda(self.tree, lambda) {
			return None;
		}
		let parameters = syntax::specialized_signature(self.tree, lambda)?.parameters;
		let parameter = syntax::parameter(self.tree, *parameters.get(position)?);
		if !matches!(parameter, Parameter::Untyped(_)) {
			return None;
		}
		let item = self.types.collection_item(pool)?;
		if self.sides(item).is_empty() {
			return None;
		}
		let mut path = Vec::new();
		let root = place(&collection.expression, Some(&mut path))?;
		let (root, mut paths) = outer.expand_paths(&self.types, root, &path);
		let mut path = paths.pop().filter(|_| paths.is_empty())?;
		let mut root = root;
		if let Some((name, length)) = outer.name_on_way(root, &path) {
			root = name;
			path.drain(..length);
		}
		let elements = Elements {
			root,
			path,
			pool,
			position,
		};
		self.relations.elements.insert(lambda, elements);
		Some(self.slot_type())
	}

	/// The parameter of a lambda designates an element of the collection.
	pub(crate) fn name_element(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		(lambda, parameters): (usize, &[usize]),
	) -> Option<Option<Statement>> {
		let Some(elements) = self.relations.elements.get(&lambda) else {
			return Some(None);
		};
		let &Elements {
			root,
			pool,
			position,
			..
		} = elements;
		let mut path = elements.path.clone();
		let Parameter::Untyped(name) = syntax::parameter(self.tree, parameters[position]) else {
			unreachable!("an untyped parameter")
		};
		let span = name.span();
		let known = body.locals.len();
		for step in &mut path {
			if let PathStep::Index(_, index) = step
				&& let ExpressionKind::Local(local) = &mut index.operand.kind
			{
				*local = self.environment(body, outer, *local)?;
				body.mark_read(*local);
			}
		}
		let root = self.environment(body, outer, root)?;
		self.share_environment(body, outer, known)?;
		let collection = self.place_at(body, root, &path, span)?;
		let slot = self.local_value(body, LocalId(position as u32), span)?;
		let item = self.types.collection_item(pool)?;
		let element = collection.indexed(None, slot, item, span);
		body.open_scope();
		let (statement, _) = self.borrow_place(body, Some(name), None, element, false)?;
		if let Statement::Borrow { local, .. } = &statement {
			body.locals[local.0 as usize].kind = LocalKind::Let;
		}
		Some(Some(statement))
	}

	/// The arguments of a function that can receive the slots of the elements.
	pub(crate) fn with_slots(&self, function: &Value, arguments: Vec<Value>) -> Vec<Value> {
		let Type::Function(id) = function.value_type() else {
			return arguments;
		};
		let parameters = self.types.function(id).parameters.iter();
		let arguments = arguments.into_iter().zip(parameters);
		let arguments = arguments.map(|(given, wanted)| {
			let is_lent =
				matches!(wanted, Type::Integer(_)) && matches!(given.value_type(), Type::Object(_));
			given.selected_slot().filter(|_| is_lent).unwrap_or(given)
		});
		arguments.collect()
	}

	/// The place at the end of a path. The path has the type of each value on the way: it is there,
	/// even where this body didn't test it.
	pub(super) fn place_at(
		&mut self,
		body: &mut Body<'tree>,
		root: LocalId,
		steps: &[PathStep],
		span: SourceSpan,
	) -> Option<Value> {
		let (name, length) = body.name_on_way(root, steps).unwrap_or((root, 0));
		body.follow_place(name);
		let mut found = self.local_value(body, name, span)?;
		for step in &steps[length..] {
			found = match step {
				PathStep::Field(ty, field) if let Some(object) = self.fields_of(*ty) => {
					found.expression.value_type = *ty;
					self.field_at(found, object, *field, span)
				}
				PathStep::Index(ty, index) if self.is_current(body, index, span) => {
					found.expression.value_type = *ty;
					let item = self.types.collection_item(*ty)?;
					let kind = ExpressionKind::Index {
						array: Box::new(found.expression),
						input: None,
						index: index.clone(),
					};
					Value::new(kind, item, span)
				}
				_ => {
					let message = "Name the value that owns this element first, with `use`, and reach the element through this name";
					self.error(crate::codes::OTHER_OWNER, message, span);
					return None;
				}
			};
		}
		Some(found)
	}

	/// The object that a type is, or that a member of a union carries.
	fn fields_of(&self, ty: Type) -> Option<ObjectId> {
		match ty {
			Type::Object(object) => Some(object),
			Type::Tagged(member) => self.types.object_payload(member),
			_ => None,
		}
	}

	/// Whether the operand of an index still selects the same item.
	fn is_current(&mut self, body: &mut Body<'tree>, index: &Index, span: SourceSpan) -> bool {
		match index.operand.kind {
			ExpressionKind::Integer(position) => position >= 0,
			ExpressionKind::Local(local) if body.local(local).is_some() => {
				let now = self
					.local_value(body, local, span)
					.map(|value| value.side());
				let position = index.position().filter(|side| side.interval.minimum >= 0);
				now.zip(position)
					.is_some_and(|(now, then)| same_position(now, then))
			}
			_ => false,
		}
	}
}

impl Body<'_> {
	/// The place of a captured element tells its slot in the place of its collection. Their values
	/// don't.
	pub(super) fn follow_place(&mut self, local: LocalId) {
		let state = &mut self.locals[local.0 as usize];
		state.is_followed |= state.capture_from.is_some();
	}
}

impl Value {
	/// The slot from which this value reads an element.
	pub(crate) fn selected_slot(&self) -> Option<Self> {
		let ExpressionKind::Index { index, .. } = &self.expression.kind else {
			return None;
		};
		let slot = index.operand.clone();
		Some(Self::new(slot.kind, slot.value_type, slot.span))
	}
}
