//! A `for` reads its source once. Collection loops bind parts as places.
//! String loops copy a code point and count by its width in UTF-16.

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{
	Expression, ExpressionKind, FieldPath, LocalId, PathStep, Range, Statement, StringRead, Type,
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
	pub bindings: Vec<Statement>,
	pub iteration: Option<Iteration>,
}

#[derive(Clone)]
pub struct Iteration {
	root: LocalId,
	path: FieldPath,
	length: Side,
	/// Each name and the full path from the original collection.
	bindings: Vec<(LocalId, FieldPath)>,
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
			Type::Array(id) => self.collection_count(body, source, value, self.types.item_type(id)),
			Type::Table(id) => {
				if let Some(index) = source.index {
					self.error(
						codes::RANGE_INDEX,
						"Maps and sets have no index. Remove the second name",
						index.span(),
					);
					return None;
				}
				self.collection_count(body, source, value, self.types.table_item(id))
			}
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

	fn scalar_binding(&mut self, source: &syntax::For) -> Option<Option<Name>> {
		let Some(pattern) = source.pattern else {
			return Some(None);
		};
		match syntax::binding_pattern(self.tree, pattern) {
			syntax::BindingPattern::Name(name) => Some(Some(name)),
			syntax::BindingPattern::Array(..) => {
				self.error(
					codes::ARRAY_LOOP_PATTERN,
					"A loop cannot use an array pattern",
					self.span(pattern),
				);
				None
			}
			_ => {
				self.error(
					codes::PATTERN_MISMATCH,
					"A range or string gives one value. Bind it with a name",
					self.span(pattern),
				);
				None
			}
		}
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
		let name = self.scalar_binding(source)?;
		let local = self.counter_local(
			body,
			name,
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
			bindings: Vec::new(),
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
		let name = self.scalar_binding(source)?;
		let counter = self.counter(body, name, start, end, range.inclusive, range.span)?;
		Some(Source::Count(Box::new(Count {
			counter,
			prefix: Vec::new(),
			bindings: Vec::new(),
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
		let point = match self.scalar_binding(source)? {
			Some(name) => self.declare(body, name, LocalKind::Let, Some(Type::String))?,
			None => body.temporary(span, Type::String)?,
		};
		counter.code_point = Some(point);
		let index = Value::new(ExpressionKind::Local(counter.local), integer, span);
		let read = self.read_string(text, index, StringRead::CodePoint, span);
		let bindings = vec![initialize(self, body, point, read, None).0];
		Some(Box::new(Count {
			counter,
			prefix,
			bindings,
			iteration: None,
		}))
	}

	fn collection_count(
		&mut self,
		body: &mut Body<'tree>,
		source: &syntax::For,
		mut collection: Value,
		item_type: Type,
	) -> Option<Box<Count>> {
		let span = collection.span();
		self.inferred_type(collection.value_type(), span)?;
		let effects = collection.effects;
		let mut prefix = Vec::new();
		let (root, path) = if let Some(local) = place_root(&collection.expression) {
			let path = self.place_path(body, &mut collection.expression, &mut prefix, false)?;
			body.expand_path(local, &path)
		} else {
			let local = body.temporary(span, collection.value_type())?;
			prefix.push(initialize(self, body, local, collection, None).0);
			collection = self.local_value(body, local, span)?;
			(local, Vec::new())
		};
		if collection.origin.is_none() {
			collection.origin = body.facts.new_value(collection.side().interval).origin;
		}
		let length = collection.side();
		let start = Value::integer(0.into(), Type::Integer(self.integer()), span);
		let end = self.length(collection.clone(), span);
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
			bindings: Vec::new(),
		};
		let bindings = if let Some(pattern) = source.pattern {
			let read = ExpressionKind::Index {
				input: None,
				array: Box::new(collection.expression),
				index: Box::new(index),
			};
			let item = Value::new(read, item_type, self.span(pattern));
			let bindings = self.iteration_bindings(body, pattern, item)?;
			self.iteration_places(body, &mut iteration, &bindings);
			bindings
		} else {
			Vec::new()
		};
		Some(Box::new(Count {
			counter,
			prefix,
			bindings,
			iteration: Some(iteration),
		}))
	}

	fn iteration_places(&self, body: &mut Body, iteration: &mut Iteration, bindings: &[Statement]) {
		for binding in bindings {
			let Statement::Declare { local, value } = binding else {
				continue;
			};
			let Some((root, path)) = body.read_place(value) else {
				continue;
			};
			debug_assert_eq!(root, iteration.root);
			let owner = body.local(root).map(|state| state.kind);
			let state = &mut body.locals[local.0 as usize];
			state.item_of = Some(root);
			if let Some(kind @ (LocalKind::Mutable | LocalKind::ReadOnlyModule(_))) = owner
				&& self.mutable_path(&path)
			{
				state.kind = kind;
			}
			iteration.bindings.push((*local, path));
		}
	}

	/// A map entry can change only through its value. A set item is a key.
	pub(super) fn mutable_path(&self, path: &[PathStep]) -> bool {
		path.iter().enumerate().all(|(position, step)| match step {
			PathStep::Index(Type::Table(id), _) => {
				id.is_map() && matches!(path.get(position + 1), Some(PathStep::Field(_, 1)))
			}
			PathStep::Field(Type::Object(id), field) => !self.types.fields(*id)[*field].readonly,
			PathStep::Shared(field) => {
				field.has_one_type(&self.types)
					&& field
						.choices
						.iter()
						.all(|choice| !self.types.fields(choice.object)[choice.field].readonly)
			}
			_ => true,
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

	/// Mutating collection methods use the same permission as assignments,
	/// including when the receiver is a field or an iteration binding.
	pub fn mutable_receiver(
		&mut self,
		body: &Body,
		receiver: &Value,
		method: &str,
	) -> Option<LocalId> {
		if let Some(local) = place_root(&receiver.expression) {
			match body.local(local)?.kind {
				LocalKind::Mutable => return Some(local),
				LocalKind::ReadOnlyModule(name) => {
					return self.refuse_module_write(name, receiver.span());
				}
				_ => {}
			}
		}
		self.error(
			codes::MUTABLE_RECEIVER,
			format!("`{method}` needs a mutable receiver"),
			receiver.span(),
		);
		None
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
				"Cannot change the structure of a collection while iterating over it",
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
		self.check_change(body, local, path, span, crate::references::Change::Replace)
	}

	pub(super) fn check_change(
		&mut self,
		body: &mut Body,
		local: LocalId,
		path: &[PathStep],
		span: SourceSpan,
		change: crate::references::Change,
	) -> Option<()> {
		let (root, path) = body.expand_path(local, path);
		self.can_change(body, root, &path, span)?;
		self.change_references(body, local, root, &path, span, change);
		for iteration in body
			.iterations
			.iter()
			.filter(|iteration| root == iteration.root)
		{
			for (item, bound) in &iteration.bindings {
				if *item != local
					&& path.len() <= bound.len()
					&& overlaps(&path, bound)
					&& let Some(range) = body
						.local(*item)?
						.value_type
						.and_then(|ty| self.fact_range(ty))
				{
					body.facts.assign(*item, Side::within(range));
				}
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

	/// Replacing an ancestor can invalidate a narrowing or an index.
	/// A write to a sibling or below the selection leaves the path intact.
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
				// `reuse` moves the binding without writing through it.
				(*changed == local && local != root)
					|| (*changed == root
						&& prefix.len() <= path.len()
						&& overlaps(prefix, &path)
						&& (receiver || prefix.len() < path.len()))
			})
		})
	}

	fn read_place(&self, expression: &Expression) -> Option<(LocalId, FieldPath)> {
		let mut path = Vec::new();
		let root = place(expression, Some(&mut path))?;
		Some(self.expand_path(root, &path))
	}

	/// Paths through references and loop bindings use the original root.
	pub(super) fn expand_path(&self, local: LocalId, path: &[PathStep]) -> (LocalId, FieldPath) {
		if let Some(owner) = self.facts.references.expand(local, path) {
			return owner;
		}
		for iteration in &self.iterations {
			if let Some((_, prefix)) = iteration.bindings.iter().find(|(item, _)| *item == local) {
				let mut full = prefix.clone();
				full.extend_from_slice(path);
				return (iteration.root, full);
			}
		}
		(local, path.to_vec())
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
pub(super) fn place(mut value: &Expression, mut path: Option<&mut FieldPath>) -> Option<LocalId> {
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
pub(super) fn overlaps(left: &[PathStep], right: &[PathStep]) -> bool {
	left.iter().zip(right).all(|(left, right)| match (left, right) {
		(PathStep::Field(_, a), PathStep::Field(_, b)) => a == b,
		(PathStep::Shared(a), PathStep::Shared(b)) => a.name == b.name,
		(PathStep::Field(_, index), PathStep::Shared(field)) | (PathStep::Shared(field), PathStep::Field(_, index)) => field.choices.iter().any(|choice| choice.field == *index),
		(PathStep::Index(_, a), PathStep::Index(_, b)) => !matches!((&a.kind, &b.kind), (ExpressionKind::Integer(a), ExpressionKind::Integer(b)) if a != b),
		_ => false,
	})
}
