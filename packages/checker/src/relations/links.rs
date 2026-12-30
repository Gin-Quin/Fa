//! Reads and writes of a side of a relation. The code names an element, its slot finds its links.

use std::rc::Rc;

use fa_parser::{Name, SourceSpan};

use super::{Collection, End, Kind, Relation, Side};
use crate::callbacks::Traversal;
use crate::check::Checker;
use crate::checked::{
	Block, Expression, ExpressionKind, Field, IndexInput, LocalId, PathStep, Statement, Type,
};
use crate::codes;
use crate::iteration::place;
use crate::iterators::Chain;
use crate::members::Receiver;
use crate::scopes::Body;
use crate::statements;
use crate::syntax::{self, SideShape, View};
use crate::values::{Effects, Value, Wants};

/// The links of a relation, and the value that owns its collections.
#[derive(Clone)]
pub(crate) struct Links {
	value: Value,
	owner: Option<Value>,
}

/// A side with several elements, as the methods and the loops read it. Its value is the list of their
/// slots.
pub(crate) struct ManySide {
	side: Side,
	links: Links,
	/// The slot of the element that has the side.
	slot: Value,
	element: Expression,
	/// The collection of the elements that the side gives.
	pub items: Value,
	/// The type whose members the side has.
	pub ty: Type,
}

impl ManySide {
	/// Whether the elements have an order.
	pub fn is_list(&self) -> bool {
		self.side.shape == SideShape::Array
	}
}

impl<'tree> Checker<'tree> {
	pub(crate) fn side_named(&mut self, ty: Type, name: &str) -> Option<Side> {
		let sides = self.sides(ty);
		(sides.iter())
			.find(|side| self.text(side.name) == name)
			.cloned()
	}

	/// The value of a side. A pool keeps the side with it, for the code that reads its elements.
	pub(crate) fn read_side(
		&mut self,
		body: &mut Body<'tree>,
		element: Value,
		side: Side,
		span: SourceSpan,
	) -> Option<Value> {
		let relation = side.relation.clone();
		let is_place = place(&element.expression, None).is_some();
		if relation.kind == Kind::OwnerField && !is_place {
			return self.held(body, element, span, |checker, body, owner| {
				let owner = checker.local_value(body, owner, span)?;
				checker.read_side(body, owner, side, span)
			});
		}
		let gives = relation.collection(side.end.other());
		let Some((links, slot)) = self.side_position(body, &element, &side, span)? else {
			let pool = self.collection_type(&relation, gives)?;
			let item = self.types.collection_item(pool)?;
			if side.shape.is_many() {
				let ty = self.many_type(&side, pool)?;
				return Some(Value::new(ExpressionKind::Array(Vec::new()), ty, span));
			}
			// The code can ask, as it does of an element with links.
			let ty = self.optional(item);
			let absent = body.temporary(span, ty)?;
			let none = Value::new(ExpressionKind::None, Type::None, span);
			let (declared, _) = statements::initialize(self, body, absent, none, None);
			let absent = Value::new(ExpressionKind::Local(absent), ty, span);
			return Some(sequence(vec![declared], absent, span));
		};
		let items = self.collection_value(body, &links, gives)?;
		let (list, method) = match (side.end, side.shape.is_many()) {
			(End::Holder, false) => ("", "targetOf"),
			(End::Target, false) => ("", "holderOf"),
			(End::Holder, true) => ("targets", "targetsAt"),
			(End::Target, true) => ("holders", "holdersAt"),
		};
		let found = self.links_call(body, &links, method, vec![slot.clone()], span)?;
		if !side.shape.is_many() {
			return self.found_target(body, items, found, span);
		}
		let list = self.member(links.value.clone(), list)?;
		let set = self.types.collection_item(list.value_type())?;
		let mut value = list.indexed(None, found, set, span);
		value.side = Some(Rc::new(ManySide {
			ty: self.many_type(&side, items.value_type())?,
			side,
			links,
			slot,
			element: element.expression,
			items,
		}));
		Some(value)
	}

	/// The type of a side with several elements, of which this pool has the type.
	fn many_type(&mut self, side: &Side, pool: Type) -> Option<Type> {
		let item = self.types.collection_item(pool)?;
		Some(match side.shape {
			SideShape::Array => self.types.array(item),
			_ => pool,
		})
	}

	/// The element at a slot, or `none` for -1.
	fn found_target(
		&mut self,
		body: &mut Body<'tree>,
		items: Value,
		slot: Value,
		span: SourceSpan,
	) -> Option<Value> {
		let input = Some(IndexInput::Find(body.searched(&items)?));
		let item = self.types.collection_item(items.value_type())?;
		let item = self.optional(item);
		Some(items.indexed(input, slot, item, span))
	}

	/// A field that the compiler reads for itself.
	fn member(&self, object: Value, name: &str) -> Option<Value> {
		let Type::Object(id) = object.value_type() else {
			return None;
		};
		let (position, field) = Field::find(self.types.fields(id), name)?;
		let ty = field.value_type;
		Some(object.field(position, ty))
	}

	fn collection_type(&mut self, relation: &Relation, collection: Collection) -> Option<Type> {
		let Some(owner) = relation.owner else {
			return self.stored_type(collection.name);
		};
		let Type::Object(id) = self.declared_types[owner].known()? else {
			return None;
		};
		let name = self.text(collection.name);
		Some(Field::find(self.types.fields(id), name)?.1.value_type)
	}

	fn collection_value(
		&mut self,
		body: &mut Body<'tree>,
		links: &Links,
		collection: Collection,
	) -> Option<Value> {
		match &links.owner {
			Some(owner) => self.member(owner.clone(), self.text(collection.name)),
			None => {
				let local = self.module_local(body, collection.name)?;
				self.local_value(body, local, links.value.span())
			}
		}
	}

	/// Finds the links of an element from the place that the code names. A copy has none.
	fn side_position(
		&mut self,
		body: &mut Body<'tree>,
		element: &Value,
		side: &Side,
		span: SourceSpan,
	) -> Option<Option<(Links, Value)>> {
		let relation = &side.relation;
		let mut suffix = Vec::new();
		let Some(local) = place(&element.expression, Some(&mut suffix)) else {
			return Some(None);
		};
		body.follow_place(local);
		let slot_type = self.slot_type();
		if relation.kind == Kind::OwnerField {
			let owner = Some(element.clone());
			let value = self.member(element.clone(), &relation.links)?;
			let slot = Value::integer(0.into(), slot_type, span);
			return Some(Some((Links { value, owner }, slot)));
		}
		let collection = relation.collection(side.end);
		let (root, paths) = body.expand_paths(&self.types, local, &suffix);
		let known = body.local(root)?;
		if known.holds_snapshot && paths.iter().any(Vec::is_empty) {
			let message = format!(
				"This code runs later with a copy of `{}`, and a copy has no links: read `{}` before it, with `let`",
				self.written_name(known),
				self.text(side.name)
			);
			self.error(codes::COPY_LINK, message, span);
			return None;
		}
		let mut found: Option<&[PathStep]> = None;
		for path in &paths {
			match self.collection_steps(body, root, path, relation, collection) {
				Ok(steps) if found.is_none_or(|found| found == steps) => found = Some(steps),
				Err(true) if paths.len() == 1 => return Some(None),
				_ => {
					let example = format!(
						"{} in {}",
						self.type_name(element.value_type()),
						self.text(collection.name)
					);
					let advice = match body.local(root)?.name.as_ref() {
						"self" => format!("write a function that receives it as a `{example}`"),
						_ => format!("type it `{example}`"),
					};
					let message = format!(
						"Only an element of `{}` has the links of `{}`, and this one can be a copy: {advice}",
						self.text(collection.name),
						self.text(side.name)
					);
					self.error(codes::COPY_LINK, message, span);
					return None;
				}
			}
		}
		// The code that finds the links runs before the element, and can't use what it names.
		let mut inside = Vec::new();
		element.expression.declared_locals(&mut |local| {
			inside.extend(body.facts.references.known.remove_entry(&local));
		});
		let links = self.links_at(body, relation, (root, found?), span);
		body.facts.references.known.extend(inside);
		let links = links?;
		let pool = self.collection_value(body, &links, collection)?;
		let slot = slot_of(pool, element.clone(), slot_type, span);
		Some(Some((links, slot)))
	}

	/// The steps of the collection of an element in a path, or whether the path leads to a copy.
	fn collection_steps<'path>(
		&self,
		body: &Body,
		root: LocalId,
		path: &'path [PathStep],
		relation: &Relation,
		collection: Collection,
	) -> Result<&'path [PathStep], bool> {
		let is_given = body.is_given(root);
		let Some((last, steps)) = path.split_last() else {
			return Err(!is_given);
		};
		if !matches!(last, PathStep::Index(ty, _) if ty.is_pool()) {
			return Err(matches!(last, PathStep::Index(..) | PathStep::Field(..)));
		}
		if relation.owner.is_none() {
			let is_named = self.is_module_value(body, root, collection.name);
			return match steps {
				[] if is_named => Ok(steps),
				_ => Err(!steps.is_empty() || !is_given),
			};
		}
		match steps.split_last() {
			Some((&PathStep::Field(Type::Object(id), field), _))
				if self.types.object_owner(id) == relation.owner
					&& self.types.fields(id)[field].name == self.text(collection.name) =>
			{
				Ok(steps)
			}
			Some(_) => Err(!is_given),
			None => Err(!is_given),
		}
	}

	pub(super) fn is_module_value(&self, body: &Body, local: LocalId, name: Name) -> bool {
		let mut modules = body.modules.iter();
		modules.any(|&(module, id)| module == local && self.globals.name_of(id) == name)
	}

	/// The links of a relation, from the place of one of its collections.
	pub(crate) fn links_at(
		&mut self,
		body: &mut Body<'tree>,
		relation: &Relation,
		(root, steps): (LocalId, &[PathStep]),
		span: SourceSpan,
	) -> Option<Links> {
		if relation.owner.is_none() {
			let name = self.module_links(relation)?;
			let local = self.module_local(body, name)?;
			let value = self.local_value(body, local, span)?;
			return Some(Links { value, owner: None });
		}
		let collection = self.place_at(body, root, steps, span)?;
		let ExpressionKind::Field { object: owner, .. } = collection.expression.kind else {
			return None;
		};
		let owner = Value::new(owner.kind, owner.value_type, owner.span);
		let value = self.member(owner.clone(), &relation.links)?;
		let owner = Some(owner);
		Some(Links { value, owner })
	}

	/// The hidden value that holds the links between two collections of the modules.
	pub(super) fn module_links(&mut self, relation: &Relation) -> Option<Name> {
		if let Some(&name) = self.relations.links.get(&relation.reverse) {
			return Some(name);
		}
		let ty = self.links_type(relation.kind)?;
		// What observes one of the collections observes the links.
		let holders = self.stored_kind(relation.holders.name)?;
		let targets = self.stored_kind(relation.targets.name)?;
		let kind = if holders.is_reactive() {
			holders
		} else {
			targets
		};
		let name = self.hidden_value(relation.reverse, kind, ty)?;
		self.relations.links.insert(relation.reverse, name);
		Some(name)
	}

	pub(super) fn slot_type(&self) -> Type {
		let mut slot = self.integer();
		slot.minimum = 0.into();
		Type::Integer(slot)
	}

	/// Calls a function of the library on the links.
	pub(crate) fn links_call(
		&mut self,
		body: &mut Body<'tree>,
		links: &Links,
		method: &str,
		arguments: Vec<Value>,
		span: SourceSpan,
	) -> Option<Value> {
		self.written_call(body, links.value.clone().at(span), method, arguments, span)
	}

	/// `element.side = target`.
	pub(crate) fn assign_side(
		&mut self,
		body: &mut Body<'tree>,
		(element, side): (Value, Side),
		target: Option<usize>,
		span: SourceSpan,
	) -> Option<(Statement, Effects)> {
		self.writable_side(&side, span)?;
		let name = self.text(side.name);
		let Some(target) = target.filter(|_| !side.shape.is_many()) else {
			let message = match side.shape {
				SideShape::Pool => format!("Change `{name}` with `add`, `delete` and `clear`"),
				SideShape::Array => format!("Change `{name}` with `push` and `clear`"),
				_ => format!("Assign an element or `none` to `{name}`"),
			};
			self.error(codes::NOT_MUTABLE, message, span);
			return None;
		};
		let (links, slot) = self.linked(body, &element, &side, span)?;
		let mut statements = Vec::new();
		let linked =
			self.target_slot(body, &links, side.relation.targets, target, &mut statements)?;
		if !linked.effects.completes {
			return Some(Value::stopped(statements, linked.effects, span).into_statement());
		}
		self.still_valid(body, &element)?;
		let effects = linked.effects;
		let link = self.links_call(body, &links, "link", vec![slot, linked], span)?;
		let effects = effects
			.then(link.effects)
			.then(Effects::effect(false, true));
		statements.push(link.into_statement().0);
		let kind = ExpressionKind::Sequence(Block {
			statements,
			result: None,
		});
		let value = Value::new(kind, Type::Void, span).with(None, effects);
		Some(value.into_statement())
	}

	fn still_valid(&mut self, body: &mut Body<'tree>, element: &Value) -> Option<()> {
		let local = place(&element.expression, None)?;
		self.check_reference(body, local, element.span())
	}

	pub(super) fn writable_side(&mut self, side: &Side, span: SourceSpan) -> Option<()> {
		if side.end == End::Holder {
			return Some(());
		}
		let relation = &side.relation;
		let message = format!(
			"`{}` is the reverse side of `{}` and is read-only: change `{1}` of the other element",
			self.text(side.name),
			self.text(relation.direct),
		);
		self.error(codes::REVERSE_WRITE, message, span);
		None
	}

	/// The links of an element that the code changes.
	fn linked(
		&mut self,
		body: &mut Body<'tree>,
		element: &Value,
		side: &Side,
		span: SourceSpan,
	) -> Option<(Links, Value)> {
		match self.side_position(body, element, side, span)? {
			Some(linked) => Some(linked),
			None => {
				let message = format!(
					"This value is a copy, so nothing can link it: change `{}` of the element of `{}`",
					self.text(side.name),
					self.text(side.relation.holders.name)
				);
				self.error(codes::COPY_LINK, message, span);
				None
			}
		}
	}

	/// The slot of the element that an expression designates, or -1 for `none`.
	pub(super) fn target_slot(
		&mut self,
		body: &mut Body<'tree>,
		links: &Links,
		collection: Collection,
		target: usize,
		statements: &mut Vec<Statement>,
	) -> Option<Value> {
		let span = self.span(target);
		let slot_type = self.slot_type();
		let absent = Value::integer((-1).into(), Type::Integer(self.integer()), span);
		if matches!(syntax::view(self.tree, target), View::None) {
			return Some(absent);
		}
		let value = self.place_value(body, target)?;
		let effects = value.effects;
		if !effects.completes || value.value_type() == Type::None {
			statements.push(value.into_statement().0);
			return Some(absent.with(None, effects));
		}
		let pool = self.collection_value(body, links, collection)?;
		let item = self.types.collection_item(pool.value_type())?;
		let mut path = Vec::new();
		let root = place(&pool.expression, Some(&mut path))?;
		let element = match value.expression.kind {
			ExpressionKind::Local(local) => local,
			_ if place(&value.expression, None).is_some() => {
				self.lend_place(body, value.clone(), statements)?
			}
			_ => return self.no_target(collection, span),
		};
		self.check_reference(body, element, span)?;
		let may_be_none = value.value_type().may_be_none();
		if !may_be_none {
			self.check_designation(body, element, span)?;
		}
		if self
			.without_none(value.value_type())
			.unwrap_or(value.value_type())
			!= item
			|| !body.proves_owner(&self.types, root, &path, element, &[])
			|| !self.names_element(body, element)
		{
			return self.no_target(collection, span);
		}
		let named = Value::new(ExpressionKind::Local(element), item, span);
		let slot = slot_of(pool, named, slot_type, span);
		if !may_be_none {
			return Some(slot.with(None, effects));
		}
		let is_none = ExpressionKind::Is {
			local: element,
			alternative: Type::None,
		};
		let is_none = Value::new(is_none, Type::Boolean, span);
		let ty = absent.value_type();
		Some(Value::choice(is_none, absent, slot, ty, span).with(None, effects))
	}

	fn no_target<T>(&mut self, collection: Collection, span: SourceSpan) -> Option<T> {
		let message = format!(
			"Link an element of the `{}` of the same owner, such as the one that `add` or `find` gives",
			self.text(collection.name)
		);
		self.error(codes::OTHER_OWNER, message, span);
		None
	}

	/// A method of a side that is a pool. The arguments run after the code has read the element.
	pub(crate) fn side_method(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		name: Name,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let many = value.side.clone()?;
		self.after_arguments(body, [&many.element], |checker, body| {
			checker.side_call(body, (value, &many), name, arguments, span)
		})
	}

	fn side_call(
		&mut self,
		body: &mut Body<'tree>,
		(mut value, many): (Value, &ManySide),
		name: Name,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let text = self.text(name);
		let is_list = many.is_list();
		match text {
			"clear" | "add" | "delete" | "push"
				if text == "clear" || is_list == (text == "push") =>
			{
				self.writable_side(&many.side, span)?;
				let mut statements = Vec::new();
				let (method, values) = if text == "clear" {
					self.argument_count(text, span, arguments, std::iter::empty())?;
					("removeHolder", vec![many.slot.clone()])
				} else {
					let argument = self.single_argument(text, span, arguments, "target")?;
					let target = self.present_slot(body, many, argument, &mut statements)?;
					let method = if text == "delete" { "unlink" } else { "link" };
					(method, vec![many.slot.clone(), target])
				};
				let call = self.links_call(body, &many.links, method, values, span)?;
				Some(sequence(statements, call, span))
			}
			"includes" => {
				let argument = self.single_argument(text, span, arguments, "target")?;
				let mut statements = Vec::new();
				let other = self.present_slot(body, many, argument, &mut statements)?;
				let ends = match many.side.end {
					End::Holder => vec![many.slot.clone(), other],
					End::Target => vec![other, many.slot.clone()],
				};
				let found = self.links_call(body, &many.links, text, ends, span)?;
				Some(sequence(statements, found, span))
			}
			"find" => {
				let chain = Chain::linked(value);
				let position =
					self.traverse_collection(body, chain, Traversal::FindIndex, arguments, span)?;
				self.found_target(body, many.items.clone(), position, span)
			}
			"get" if is_list => {
				let argument = self.single_argument(text, span, arguments, "index")?;
				let index =
					self.value(body, argument, Wants::Type(Type::Integer(self.integer())))?;
				let ends = vec![many.slot.clone(), index];
				let slot = self.links_call(body, &many.links, "targetAt", ends, span)?;
				self.found_target(body, many.items.clone(), slot, span)
			}
			"isEmpty" if !is_list => {
				value.side = None;
				let size = self.length(value, span);
				self.argument_count(text, span, arguments, std::iter::empty())?;
				let zero = Value::integer(0.into(), size.value_type(), span);
				self.compared(
					vec![size, zero],
					&[crate::checked::ComparisonOperator::Equal],
					span,
				)
			}
			_ if let Some(method) = Traversal::named(many.ty, text) => {
				self.traverse_collection(body, Chain::linked(value), method, arguments, span)
			}
			"size" | "length" if is_list == (text == "length") => {
				value.side = None;
				self.builtin_member(
					Receiver::Value(Box::new(value)),
					name,
					Some(arguments),
					span,
				)
			}
			_ => {
				let message = format!(
					"`{}` is a side of a relation, which has no `{text}`",
					self.text(many.side.name)
				);
				self.error(codes::UNKNOWN_MEMBER, message, name.span());
				None
			}
		}
	}

	/// The slot of the element given to a method.
	fn present_slot(
		&mut self,
		body: &mut Body<'tree>,
		many: &ManySide,
		argument: usize,
		statements: &mut Vec<Statement>,
	) -> Option<Value> {
		let collection = many.side.relation.collection(many.side.end.other());
		let slot = self.target_slot(body, &many.links, collection, argument, statements)?;
		if slot.value_type() != self.slot_type() {
			let message = "This element may be `none`: test it first";
			self.error(codes::NEEDS_NARROWING, message, self.span(argument));
			return None;
		}
		Some(slot)
	}

	/// A side that is a pool stands for the links of its element: it is read where it is named.
	pub(crate) fn no_side(&mut self, value: &Value) -> Option<()> {
		let Some(many) = &value.side else {
			return Some(());
		};
		let message = format!(
			"`{}` is not a value to keep: read its elements here, or collect what you need with `map`",
			self.text(many.side.name)
		);
		self.error(codes::KEPT_ITERATOR, message, value.span());
		None
	}
}

/// The slot of an element that a pool holds.
pub(crate) fn slot_of(pool: Value, element: Value, slot: Type, span: SourceSpan) -> Value {
	let kind = ExpressionKind::Slot {
		pool: Box::new(pool.expression),
		element: Box::new(element.expression),
	};
	Value::new(kind, slot, span)
}

fn sequence(mut statements: Vec<Statement>, value: Value, span: SourceSpan) -> Value {
	if statements.is_empty() {
		return value;
	}
	let (ty, effects) = (value.value_type(), value.effects);
	let result = if ty.has_values() {
		Some(Box::new(value.expression))
	} else {
		statements.push(Statement::Expression(value.expression));
		None
	};
	let kind = ExpressionKind::Sequence(Block { statements, result });
	Value::new(kind, ty, span).with(None, effects)
}
