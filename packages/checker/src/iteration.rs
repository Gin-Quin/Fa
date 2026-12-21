//! A `for` reads its source once. Array loops bind the item as a place.
//! String loops copy a code point and count by its width in UTF-16.

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{
	ArrayId, Expression, ExpressionKind, FieldPath, LocalId, PathStep, Range, Statement,
	StringRead, Type,
};
use crate::codes;
use crate::facts::Side;
use crate::intervals::Interval;
use crate::scopes::{Body, LocalKind};
use crate::statements::initialize;
use crate::syntax;
use crate::values::{Effects, Value, Wants};

pub struct Counter {
	pub local: LocalId,
	pub code_point: Option<LocalId>,
	pub range: Box<Range>,
	pub end: Option<Side>,
	pub effects: Effects,
}

/// Evaluating the iterable or either endpoint can leave before the loop starts.
pub enum Source {
	Count(Box<Count>),
	Leaves(Box<Value>),
}

pub struct Count {
	pub counter: Counter,
	pub prefix: Vec<Statement>,
	pub binding: Option<Statement>,
	pub iteration: Option<Iteration>,
}

#[derive(Clone)]
pub struct Iteration {
	root: LocalId,
	path: FieldPath,
	length: Side,
	index: Expression,
	sequence: Type,
	item: Option<LocalId>,
}

impl<'tree> Checker<'tree> {
	pub fn count(&mut self, body: &mut Body<'tree>, source: &syntax::For) -> Option<Source> {
		if let Some(range) = syntax::range(self.tree, source.iterable) {
			return self.range_count(body, source, range);
		}
		let value = self.value(body, source.iterable, Wants::Value)?;
		if !value.effects.completes {
			return Some(Source::Leaves(Box::new(value)));
		}
		match value.value_type() {
			other if self.is_range(other) => self.stored_count(body, source, value),
			Type::Array(id) => self.array_count(body, source, value, id),
			other if self.types.accepts(Type::String, other) => {
				let text = self.present(value, "for")?;
				self.string_count(body, source, text)
			}
			other => {
				self.error(
					codes::NOT_ITERABLE,
					format!("Cannot iterate over {}", self.describe(other)),
					value.span(),
				);
				None
			}
		}
		.map(Source::Count)
	}

	fn range_binding(
		&mut self,
		source: &syntax::For,
		has_start: bool,
		span: SourceSpan,
	) -> Option<()> {
		if !has_start {
			self.error(
				codes::MISSING_START,
				"This range has no start: a `for` counts up from its start",
				span,
			);
			return None;
		}
		if let Some(index) = source.index {
			self.error(
				codes::RANGE_INDEX,
				"A range has no index: remove the second name",
				index.span(),
			);
			return None;
		}
		Some(())
	}

	fn stored_count(
		&mut self,
		body: &mut Body<'tree>,
		source: &syntax::For,
		value: Value,
	) -> Option<Box<Count>> {
		let has_start = self.start_presence(&value).interval.maximum != 0;
		self.range_binding(source, has_start, value.span())?;
		let local = self.counter_local(
			body,
			source.name,
			Side::within(Interval::bounds(self.target)),
			value.span(),
		)?;
		let counter = Counter {
			local,
			code_point: None,
			effects: value.effects,
			end: None,
			range: Box::new(Range::Stored(value.expression)),
		};
		Some(Box::new(Count {
			counter,
			prefix: Vec::new(),
			binding: None,
			iteration: None,
		}))
	}

	fn range_count(
		&mut self,
		body: &mut Body<'tree>,
		source: &syntax::For,
		range: syntax::Range,
	) -> Option<Source> {
		self.range_binding(source, range.start.is_some(), range.span)?;
		let start = range.start?;
		let wants = Wants::Type(Type::Integer(self.integer()));
		let start = self.value(body, start, wants);
		if start.as_ref().is_some_and(|start| !start.effects.completes) {
			return Some(Source::Leaves(Box::new(start?)));
		}
		let end = match range.end {
			Some(end) => Some(self.value(body, end, wants)?),
			None => None,
		};
		let start = start?;
		if end.as_ref().is_some_and(|end| !end.effects.completes) {
			return Some(Source::Leaves(Box::new(end?.after(start))));
		}
		let counter = self.counter(body, source.name, start, end, range.inclusive, range.span)?;
		Some(Source::Count(Box::new(Count {
			counter,
			prefix: Vec::new(),
			binding: None,
			iteration: None,
		})))
	}

	fn counter_local(
		&mut self,
		body: &mut Body<'tree>,
		name: Option<Name>,
		start: Side,
		span: SourceSpan,
	) -> Option<LocalId> {
		let integer = Type::Integer(self.integer());
		let local = match name {
			Some(name) => self.declare(body, name, LocalKind::Let, Some(integer))?,
			None => body.temporary(span, integer)?,
		};
		body.facts
			.declare(local, Interval::bounds(self.target), start, false);
		Some(local)
	}

	fn counter(
		&mut self,
		body: &mut Body<'tree>,
		name: Option<Name>,
		start: Value,
		end: Option<Value>,
		inclusive: bool,
		span: SourceSpan,
	) -> Option<Counter> {
		let local = self.counter_local(body, name, start.side(), span)?;
		Some(Counter {
			local,
			code_point: None,
			effects: start
				.effects
				.then(end.as_ref().map_or(Effects::NONE, |end| end.effects)),
			end: end.as_ref().map(Value::side),
			range: Box::new(Range::Direct {
				start: start.expression,
				end: end.map(|end| Box::new(end.expression)),
				inclusive,
				span,
			}),
		})
	}

	fn string_count(
		&mut self,
		body: &mut Body<'tree>,
		source: &syntax::For,
		text: Value,
	) -> Option<Box<Count>> {
		let span = text.span();
		let effects = text.effects;
		// The body may replace the original string.
		let held = body.temporary(span, Type::String)?;
		let prefix = vec![initialize(self, body, held, text, None).0];
		let text = self.local_value(body, held, span)?;
		let integer = Type::Integer(self.integer());
		let start = Value::integer(0.into(), integer, span);
		let end = self.length(text.clone(), span);
		let mut counter = self.counter(body, source.index, start, Some(end), false, span)?;
		counter.effects = effects;
		let point = match source.name {
			Some(name) => self.declare(body, name, LocalKind::Let, Some(Type::String))?,
			None => body.temporary(span, Type::String)?,
		};
		counter.code_point = Some(point);
		let index = Value::new(ExpressionKind::Local(counter.local), integer, span);
		let read = self.read_string(text, index, StringRead::CodePoint, span);
		let binding = Some(initialize(self, body, point, read, None).0);
		Some(Box::new(Count {
			counter,
			prefix,
			binding,
			iteration: None,
		}))
	}

	fn array_count(
		&mut self,
		body: &mut Body<'tree>,
		source: &syntax::For,
		mut array: Value,
		id: ArrayId,
	) -> Option<Box<Count>> {
		let span = array.span();
		self.inferred_type(array.value_type(), span)?;
		let effects = array.effects;
		let mut prefix = Vec::new();
		let (root, path) = if let Some(local) = place_root(&array.expression) {
			let path = self.place_path(body, &mut array.expression, &mut prefix, false)?;
			body.expand_path(local, &path)
		} else {
			let local = body.temporary(span, array.value_type())?;
			prefix.push(initialize(self, body, local, array, None).0);
			array = self.local_value(body, local, span)?;
			(local, Vec::new())
		};
		if array.origin.is_none() {
			array.origin = body.facts.new_value(array.side().interval).origin;
		}
		let length = array.side();
		let start = Value::integer(0.into(), Type::Integer(self.integer()), span);
		let end = self.length(array.clone(), span);
		let mut counter = self.counter(body, source.index, start, Some(end), false, span)?;
		counter.effects = effects;
		let index = Expression {
			kind: ExpressionKind::Local(counter.local),
			value_type: Type::Integer(self.integer()),
			span,
		};
		let mut iteration = Iteration {
			root,
			path,
			length,
			index,
			sequence: Type::Array(id),
			item: None,
		};
		let binding = if let Some(name) = source.name {
			let kind = if self.mutable_source(body, &iteration) {
				LocalKind::Mutable
			} else {
				LocalKind::Let
			};
			let item_type = self.types.item_type(id);
			let local = self.declare(body, name, kind, Some(item_type))?;
			body.locals[local.0 as usize].item_of = Some(root);
			iteration.item = Some(local);
			let read = ExpressionKind::Index {
				length: None,
				array: Box::new(array.expression),
				index: Box::new(iteration.index.clone()),
			};
			let item = Value::new(read, item_type, name.span());
			Some(initialize(self, body, local, item, None).0)
		} else {
			None
		};
		Some(Box::new(Count {
			counter,
			prefix,
			binding,
			iteration: Some(iteration),
		}))
	}

	fn mutable_source(&self, body: &Body, iteration: &Iteration) -> bool {
		body.local(iteration.root)
			.is_some_and(|local| local.kind == LocalKind::Mutable)
			&& !iteration.path.iter().any(|step| match step {
				PathStep::Field(Type::Object(id), field) => self.types.fields(*id)[*field].readonly,
				PathStep::Shared(field) => field
					.choices
					.iter()
					.any(|choice| self.types.fields(choice.object)[choice.field].readonly),
				_ => false,
			})
	}

	/// A computed argument is a value. A direct argument can still designate a
	/// place in the receiver, including through a loop binding.
	pub fn check_alias(
		&mut self,
		body: &Body,
		receiver: &Expression,
		argument: &Expression,
		method: &str,
	) -> Option<()> {
		if let Some((other, path)) = body.read_place(argument)
			&& let Some((root, changed)) = body.read_place(receiver)
			&& other == root
			&& overlaps(&changed, &path)
		{
			// A copy would not help if the loop itself forbids this call.
			self.can_change(body, root, &changed, receiver.span)?;
			self.error(
				codes::ALIASED_ARGUMENT,
				format!("`{method}` changes the collection containing this argument. Copy the argument to a local first"),
				argument.span,
			);
			return None;
		}
		Some(())
	}

	fn can_change(
		&mut self,
		body: &Body,
		root: LocalId,
		path: &[PathStep],
		span: SourceSpan,
	) -> Option<()> {
		if body.iterations.iter().any(|iteration| {
			root == iteration.root
				&& path.len() <= iteration.path.len()
				&& overlaps(path, &iteration.path)
		}) {
			self.error(
				codes::ITERATION_WRITE,
				"Cannot change the structure of an array while iterating over it",
				span,
			);
			return None;
		}
		Some(())
	}

	/// A structural write cannot replace the array or an ancestor. Replacing
	/// an item by index can change a loop binding that names the same item.
	pub fn check_write(
		&mut self,
		body: &mut Body,
		local: LocalId,
		path: &[PathStep],
		span: SourceSpan,
	) -> Option<()> {
		let (root, path) = body.expand_path(local, path);
		self.can_change(body, root, &path, span)?;
		for iteration in &body.iterations {
			if root == iteration.root
				&& path.len() == iteration.path.len() + 1
				&& overlaps(&path, &iteration.path)
				&& let Some(item) = iteration.item
				&& item != local
				&& let Some(range) = body
					.local(item)?
					.value_type
					.and_then(|value_type| self.fact_range(value_type))
			{
				body.facts.assign(item, Side::within(range));
			}
		}
		if let Some(writes) = &mut body.selections {
			writes.push((root, path));
		}
		Some(())
	}
}

impl Body<'_> {
	/// Keep a log only until the outermost destination has been checked.
	pub fn selecting<T>(&mut self, check: impl FnOnce(&mut Self, usize) -> T) -> T {
		let outer = self.selections.is_none();
		let mark = self.selections.get_or_insert_with(Vec::new).len();
		let result = check(self, mark);
		if outer {
			self.selections = None;
		}
		result
	}

	/// A write to an ancestor may invalidate an index. A change to a sibling,
	/// or a write below the selected item, preserves the bounds of the path.
	pub fn invalidated(
		&self,
		mark: usize,
		local: LocalId,
		path: &[PathStep],
		receiver: bool,
	) -> bool {
		let (root, path) = self.expand_path(local, path);
		self.selections.as_ref().is_some_and(|writes| {
			writes[mark..].iter().any(|(changed, prefix)| {
				*changed == root
					&& prefix.len() <= path.len()
					&& overlaps(prefix, &path)
					&& (receiver
						|| path[prefix.len()..]
							.iter()
							.any(|step| matches!(step, PathStep::Index(..))))
			})
		})
	}

	fn read_place(&self, expression: &Expression) -> Option<(LocalId, FieldPath)> {
		let mut path = Vec::new();
		let root = place(expression, Some(&mut path))?;
		Some(self.expand_path(root, &path))
	}

	/// Paths of nested loop bindings are relative to the original array.
	fn expand_path(&self, local: LocalId, path: &[PathStep]) -> (LocalId, FieldPath) {
		let Some(iteration) = self.iterations.iter().find(|it| it.item == Some(local)) else {
			return (local, path.to_vec());
		};
		let mut full = iteration.path.clone();
		full.push(PathStep::Index(
			iteration.sequence,
			Box::new(iteration.index.clone()),
		));
		full.extend_from_slice(path);
		(iteration.root, full)
	}

	/// A repeated read of the same field or indexed place sees the length
	/// against which the loop tested its index.
	pub fn iterated_length(&self, array: &mut Value) {
		for iteration in self.iterations.iter().rev() {
			if same_place(&array.expression, iteration.root, &iteration.path) {
				array.origin = iteration.length.origin;
				array.interval = Some(iteration.length.interval);
				break;
			}
		}
	}
}

pub fn place_root(value: &Expression) -> Option<LocalId> {
	place(value, None)
}

/// Inspect a place without binding or re-evaluating its indices.
fn place(mut value: &Expression, mut path: Option<&mut FieldPath>) -> Option<LocalId> {
	loop {
		value = match &value.kind {
			ExpressionKind::Local(local) => {
				if let Some(path) = path {
					path.reverse();
				}
				return Some(*local);
			}
			ExpressionKind::Index { array, index, .. } => {
				if let Some(path) = &mut path {
					path.push(PathStep::Index(array.value_type, index.clone()));
				}
				array
			}
			ExpressionKind::Field { object, field } => {
				if let Some(path) = &mut path {
					path.push(PathStep::Field(object.value_type, *field));
				}
				object
			}
			ExpressionKind::SharedField { object, field } => {
				if let Some(path) = &mut path {
					path.push(PathStep::Shared(field.clone()));
				}
				object
			}
			_ => return None,
		};
	}
}

fn same_place(value: &Expression, root: LocalId, path: &[PathStep]) -> bool {
	match (&value.kind, path.split_last()) {
		(ExpressionKind::Local(local), None) => *local == root,
		(ExpressionKind::Field { object, field }, Some((PathStep::Field(_, expected), prefix))) => {
			field == expected && same_place(object, root, prefix)
		}
		(
			ExpressionKind::SharedField { object, field },
			Some((PathStep::Shared(expected), prefix)),
		) => field == expected && same_place(object, root, prefix),
		(
			ExpressionKind::Index { array, index, .. },
			Some((PathStep::Index(_, expected), prefix)),
		) => index.kind == expected.kind && same_place(array, root, prefix),
		_ => false,
	}
}

/// Two indices may select the same element unless they are distinct constants.
fn overlaps(left: &[PathStep], right: &[PathStep]) -> bool {
	left.iter().zip(right).all(|(left, right)| match (left, right) {
		(PathStep::Field(_, a), PathStep::Field(_, b)) => a == b,
		(PathStep::Shared(a), PathStep::Shared(b)) => a.name == b.name,
		(PathStep::Field(_, index), PathStep::Shared(field)) | (PathStep::Shared(field), PathStep::Field(_, index)) => field.choices.iter().any(|choice| choice.field == *index),
		(PathStep::Index(_, a), PathStep::Index(_, b)) => !matches!((&a.kind, &b.kind), (ExpressionKind::Integer(a), ExpressionKind::Integer(b)) if a != b),
		_ => false,
	})
}
