//! A `for` reads its source once. Collection loops bind parts as places.
//! String loops copy a code point and count by its width in UTF-16.

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{
	Expression, ExpressionKind, FieldPath, Index, IndexInput, LengthUse, LocalId, Parallel,
	PathStep, Range, Statement, StringRead, Type, Types,
};
use crate::codes;
use crate::facts::Side;
use crate::intervals::Interval;
use crate::iterators::{Chain, Items, Stages};
use crate::references::Change;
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
	/// The item of a collection, as each round reads it.
	pub item: Option<Value>,
	/// The collection behind an iterator, and what its items go through.
	pub stages: Option<(Value, Stages)>,
	pub parallel: Option<Parallel>,
}

impl Count {
	/// Whether a step of an iterator can keep an item from the body.
	pub fn may_skip(&self) -> bool {
		(self.stages.iter()).any(|(_, stages)| stages.skips())
	}
}

#[derive(Clone)]
pub struct Iteration {
	/// The name that the loop reads the collection through at each round.
	pub name: LocalId,
	pub(crate) root: LocalId,
	paths: Vec<FieldPath>,
	length: Side,
	/// Each name, with the root and the full paths of the item. The items that links give are in
	/// another collection.
	bindings: Vec<(LocalId, LocalId, Vec<FieldPath>)>,
}

impl Iteration {
	/// The names of the items that a value gives, with their only path.
	pub(crate) fn items(&self, value: LocalId) -> impl Iterator<Item = (LocalId, &FieldPath)> {
		(self.bindings.iter()).filter_map(move |(local, root, paths)| match paths.as_slice() {
			[path] if *root == value => Some((*local, path)),
			_ => None,
		})
	}
}

impl<'tree> Checker<'tree> {
	pub fn count(&mut self, body: &mut Body<'tree>, source: &syntax::For) -> Option<Source> {
		let syntax::View::Try(iterable) = syntax::view(self.tree, source.iterable) else {
			return self.count_over(body, source, source.iterable);
		};
		let span = self.span(source.iterable);
		self.propagating(body, span, |checker, body| {
			let mut iterable = checker.count_over(body, source, iterable)?;
			if let Source::Count(count) = &mut iterable
				&& let Some((_, stages)) = &mut count.stages
			{
				checker.steps_fail(body, stages)?;
				stages.is_tried = true;
			}
			Some(iterable)
		})
	}

	fn count_over(
		&mut self,
		body: &mut Body<'tree>,
		source: &syntax::For,
		iterable: usize,
	) -> Option<Source> {
		if let Some(range) = syntax::range(self.tree, iterable) {
			return self.range_count(body, source, range);
		}
		let read = |checker: &mut Self| {
			checker.reads_side = Some(checker.span(iterable));
			checker.value(body, iterable, Wants::Value)
		};
		let value = match self.chain_or(iterable, read) {
			Ok(chain) => return self.chain_count(body, source, chain),
			Err(value) => value?,
		};
		self.check_borrowed_input(body, &value);
		if !value.effects.completes {
			return Some(Source::Leaves(Box::new(value)));
		}
		if let Some(many) = &value.side {
			let is_list = many.is_list();
			let chain = Chain::linked(value);
			return match is_list && chain.source.effects.completes {
				true => self.collection_count(body, source, chain),
				false => self.chain_count(body, source, chain),
			};
		}
		match value.value_type() {
			other if self.is_range(other) => self.stored_count(body, source, value),
			Type::Array(id) if !id.is_pool() => {
				return self.collection_count(body, source, Chain::entries(value));
			}
			Type::Array(_) | Type::Table(_) => {
				if let Some(index) = source.index {
					self.error(
						codes::RANGE_INDEX,
						"The items of this collection have no index. Remove the second name",
						index.span(),
					);
					return None;
				}
				return self.collection_count(body, source, Chain::entries(value));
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

	fn chain_count(
		&mut self,
		body: &mut Body<'tree>,
		source: &syntax::For,
		chain: Chain,
	) -> Option<Source> {
		if let Some(index) = source.index {
			self.error(
				codes::RANGE_INDEX,
				"An iterator has no index. Remove the second name",
				index.span(),
			);
			return None;
		}
		if !chain.source.effects.completes {
			return Some(Source::Leaves(Box::new(chain.source)));
		}
		self.collection_count(body, source, chain)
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
			item: None,
			stages: None,
			parallel: None,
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
			item: None,
			stages: None,
			parallel: None,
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
		let end = self.length_for(LengthUse::Walk, text.clone(), span);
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
			item: None,
			stages: None,
			parallel: None,
		}))
	}

	fn collection_count(
		&mut self,
		body: &mut Body<'tree>,
		source: &syntax::For,
		chain: Chain,
	) -> Option<Source> {
		let (mut collection, is_iterator) = (chain.source.clone(), chain.items != Items::Entries);
		let item_type = self.types.collection_item(collection.value_type())?;
		let span = collection.span();
		self.inferred_type(collection.value_type(), span)?;
		let mut effects = collection.effects;
		let mut prefix = Vec::new();
		let (root, paths) = if place_root(&collection.expression).is_some() {
			self.name_selected(body, &mut collection.expression, &mut prefix)?;
			let path = self.place_path(body, &mut collection.expression, &mut prefix, false)?;
			let local = place_root(&collection.expression)?;
			body.expand_paths(&self.types, local, &path)
		} else {
			let local = body.temporary(span, collection.value_type())?;
			prefix.push(initialize(self, body, local, collection, None).0);
			collection = self.local_value(body, local, span)?;
			(local, vec![Vec::new()])
		};
		let (stages, evaluated) = body.selecting(|body, mark| {
			let stages = self.stages(body, &collection, chain, &mut prefix)?;
			self.check_held(body, &collection.expression, mark, span)?;
			Some(stages)
		})?;
		effects = effects.then(evaluated);
		if !effects.completes {
			return Some(Source::Leaves(Box::new(Value::stopped(
				prefix, effects, span,
			))));
		}
		if collection.origin.is_none() {
			collection.origin = body.facts.new_value(collection.side().interval).origin;
		}
		let length = collection.side();
		let start = Value::integer(0.into(), Type::Integer(self.integer()), span);
		let end = self.length_for(LengthUse::Walk, collection.clone(), span);
		let mut counter = self.counter(body, source.index, start, Some(end), false, span)?;
		counter.effects = effects;
		let index = Expression {
			kind: ExpressionKind::Local(counter.local),
			value_type: Type::Integer(self.integer()),
			span,
		};
		let mut iteration = Iteration {
			name: place_root(&collection.expression)?,
			root,
			paths,
			length,
			bindings: Vec::new(),
		};
		let read = ExpressionKind::Index {
			input: None,
			array: Box::new(collection.expression.clone()),
			index: Index::plain(index),
		};
		let mut item = Value::new(read, item_type, span);
		if let Some(pattern) = source.pattern {
			item.expression.span = self.span(pattern);
		}
		let (mut bindings, seen) = self.staged(body, &stages, item.clone())?;
		if let Some(pattern) = source.pattern {
			let names = self.iteration_bindings(body, pattern, seen)?;
			if !stages.is_made {
				self.iteration_places(body, &mut iteration, &names);
			}
			bindings.extend(names);
		}
		Some(Source::Count(Box::new(Count {
			counter,
			prefix,
			bindings,
			iteration: Some(iteration),
			item: Some(item),
			stages: is_iterator.then_some((collection, stages)),
			parallel: None,
		})))
	}

	fn iteration_places(&self, body: &mut Body, iteration: &mut Iteration, bindings: &[Statement]) {
		for binding in bindings {
			let Statement::Declare { local, value } = binding else {
				continue;
			};
			let Some((root, mut paths)) = body.read_place(&self.types, value) else {
				continue;
			};
			for path in &mut paths {
				body.facts.references.date(path);
			}
			let owner = body.local(root).map(|state| state.kind);
			let state = &mut body.locals[local.0 as usize];
			state.item_of = Some(root);
			if let Some(
				kind @ (LocalKind::Mutable | LocalKind::State | LocalKind::ReadOnlyModule(_)),
			) = owner
				&& paths.iter().all(|path| self.mutable_path(path))
			{
				state.kind = kind;
			}
			iteration.bindings.push((*local, root, paths));
		}
	}

	/// A map entry can change only through its value. A set item is a key.
	pub(super) fn mutable_path(&self, path: &[PathStep]) -> bool {
		path.iter().enumerate().all(|(position, step)| match step {
			PathStep::Index(Type::Table(id), _) => {
				id.is_map() && matches!(path.get(position + 1), Some(PathStep::Field(_, 1)))
			}
			PathStep::Field(Type::Object(id), field) => self.may_write_field(*id, *field),
			PathStep::Shared(field) => {
				field.has_one_type(&self.types)
					&& field
						.choices
						.iter()
						.all(|choice| self.may_write_field(choice.object, choice.field))
			}
			_ => true,
		})
	}

	/// The root of the receiver and the part of it that an argument designates or holds.
	pub(crate) fn shared_place(
		&self,
		body: &Body,
		receiver: &Expression,
		argument: &Expression,
	) -> Option<(LocalId, FieldPath)> {
		let (other, paths) = body.read_place(&self.types, argument)?;
		let (root, changed) = body.read_place(&self.types, receiver)?;
		let is_shared = |changed: &FieldPath| paths.iter().any(|path| overlaps(changed, path));
		let changed = changed.into_iter().find(is_shared);
		Some((root, changed.filter(|_| other == root)?))
	}

	/// A computed argument is a value. A direct argument can still designate a
	/// place in the receiver, including through a loop binding.
	pub(crate) fn check_alias(
		&mut self,
		body: &Body,
		receiver: &Expression,
		argument: &Expression,
		message: String,
	) -> Option<()> {
		if let Some((root, changed)) = self.shared_place(body, receiver, argument) {
			// A copy would not help if the loop itself forbids this call.
			self.can_change(body, root, (&changed, false), receiver.span)?;
			self.error(codes::ALIASED_ARGUMENT, message, argument.span);
			return None;
		}
		Some(())
	}

	/// Mutating collection methods use the same permission as assignments,
	/// including when the receiver is a field or an iteration binding.
	pub fn mutable_receiver(
		&mut self,
		body: &mut Body<'tree>,
		receiver: &mut Value,
		method: &str,
		prefix: &mut Vec<Statement>,
	) -> Option<LocalId> {
		self.name_selected(body, &mut receiver.expression, prefix)?;
		if place_root(&receiver.expression).is_none()
			&& self.fresh_input(body, &receiver.expression)
		{
			let local = self.borrow_argument(body, receiver.clone(), prefix)?;
			receiver.expression.kind = ExpressionKind::Local(local);
		}
		self.mutable_root(body, receiver, method)
	}

	/// The variable that a change of this place goes through.
	pub fn mutable_root(&mut self, body: &Body, receiver: &Value, method: &str) -> Option<LocalId> {
		let mut path = Vec::new();
		if let Some(local) = place(&receiver.expression, Some(&mut path)) {
			self.check_view_write(body, local, &path, receiver.span())?;
			if matches!(receiver.expression.kind, ExpressionKind::Local(_))
				&& body.facts.references.is_view(local)
			{
				self.error(
					codes::VIEW_WRITE,
					"A slice has a fixed extent. Change the owner or use `reuse`",
					receiver.span(),
				);
				return None;
			}
			match body.local(local)?.kind {
				kind if kind.is_mutable() => return Some(local),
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

	/// A call selects its place once. Name it, as `use` does, before using it again.
	fn name_selected(
		&mut self,
		body: &mut Body<'tree>,
		place: &mut Expression,
		prefix: &mut Vec<Statement>,
	) -> Option<()> {
		if place.selected_by_call() {
			let value = Value::new(place.kind.clone(), place.value_type, place.span);
			place.kind = ExpressionKind::Local(self.borrow_argument(body, value, prefix)?);
			return Some(());
		}
		match &mut place.kind {
			ExpressionKind::Field { object, .. } | ExpressionKind::SharedField { object, .. } => {
				self.name_selected(body, object, prefix)
			}
			ExpressionKind::Index { array, .. } => self.name_selected(body, array, prefix),
			_ => Some(()),
		}
	}

	/// Whether no loop goes over a collection that the change can move, remove or, when its items
	/// `stay`, resize.
	fn can_change(
		&mut self,
		body: &Body,
		root: LocalId,
		(path, stay): (&[PathStep], bool),
		span: SourceSpan,
	) -> Option<()> {
		let disturbs = |source: &FieldPath| {
			reaches(path, source)
				&& !enters_view(path, source)
				&& (!stay || path.len() == source.len() || unclear(path, source).is_some())
		};
		if body
			.iterations
			.iter()
			.any(|iteration| root == iteration.root && iteration.paths.iter().any(disturbs))
		{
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
		// A whole assignment was already checked against the actual slot
		// type by `reference_destination`, including a write of `none`.
		if !path.is_empty() {
			self.check_view_write(body, local, path, span)?;
		}
		self.check_change(body, local, path, span, Change::Assign)
	}

	pub(super) fn check_change(
		&mut self,
		body: &mut Body,
		local: LocalId,
		path: &[PathStep],
		span: SourceSpan,
		change: Change,
	) -> Option<()> {
		if change == Change::Cancel {
			return self.cancel_change(body, local, path, span);
		}
		if !matches!(change, Change::RetainItems | Change::Capacity)
			&& let Some(ty) = self.place_type(body, local, path)
		{
			body.ends_task |= self.can_display(ty);
		}
		let (root, paths) = body.expand_paths(&self.types, local, path);
		// The enclosing body knows this alias, and more precisely than its copy.
		let alias = local != root && body.local(local)?.capture_from.is_some();
		if alias {
			self.record_change(body, local, path, &change, span)?;
		}
		body.facts.set_fresh(root, false);
		for path in paths {
			let stay = matches!(change, Change::RetainItems | Change::Capacity);
			self.can_change(body, root, (&path, stay), span)?;
			if matches!(change, Change::Element) {
				let pool = crate::references::owner_path(&path)?;
				self.can_change(body, root, (pool, true), span)?;
			}
			body.share_write(&self.types, root, &path);
			if self.types.has_workers() {
				(body.renewed).extend(path.iter().flat_map(|step| self.worker_fields(step)));
			}
			if !alias {
				let (named, suffix) = body
					.facts
					.references
					.dependent_path(root, &path, &body.access.interface)
					.unwrap_or((root, &path));
				self.record_change(body, named, suffix, &change, span)?;
			}
			self.change_references(body, local, root, &path, span, &change);
			for iteration in &body.iterations {
				let bindings = iteration.bindings.iter();
				for (item, _, bound) in bindings.filter(|(_, from, _)| *from == root) {
					let ty = body.local(*item)?.value_type;
					let keeps =
						matches!(change, Change::Payload) && matches!(ty, Some(Type::Union(_)));
					if *item != local
						&& bound.iter().any(|bound| {
							reaches(&path, bound) && !(keeps && bound.len() == path.len())
						})
						&& let Some(range) = ty.and_then(|ty| self.fact_range(ty))
					{
						body.facts.assign(*item, Side::within(range));
					}
				}
			}
			if let Some(task) = body.starting(span) {
				task.writes.push((root, path.clone()));
			}
			if let Some(writes) = &mut body.selections {
				writes.push((root, path, change.clone()));
			}
		}
		if body.local(root)?.kind == LocalKind::Property {
			body.changed_properties.push(root);
		}
		self.change_derived(body, root, span)
	}
}

impl Body<'_> {
	/// How many writes the log holds: those that follow are later operands.
	pub(crate) fn written(&self) -> usize {
		self.selections.as_ref().map_or(0, Vec::len)
	}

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
		types: &Types,
		mark: usize,
		local: LocalId,
		path: &[PathStep],
		receiver: bool,
	) -> bool {
		let (root, paths) = self.expand_paths(types, local, path);
		self.selections.as_ref().is_some_and(|writes| {
			writes[mark..].iter().any(|(changed, prefix, change)| {
				// `reuse` moves the binding without writing through it.
				(*changed == local && local != root)
					|| (*changed == root
						&& paths.iter().any(|path| {
							reaches(prefix, path)
								&& (receiver
									|| match change {
										Change::RetainItems | Change::Capacity | Change::Cancel => {
											false
										}
										Change::Assign | Change::Element => true,
										// A new entry goes last. A removal can move the others.
										Change::Table {
											key,
											removed: false,
										} if let Some(PathStep::Index(_, selected)) =
											path.get(prefix.len()) =>
										{
											key.same_entry(selected)
										}
										_ => {
											prefix.len() < path.len()
												|| unclear(prefix, path).is_some()
										}
									})
						}))
			})
		})
	}

	/// Whether code after the mark writes to the place, to a part of it or to what holds it.
	pub(crate) fn rewrites(&self, types: &Types, mark: usize, expression: &Expression) -> bool {
		let (Some(writes), Some((root, paths))) =
			(&self.selections, self.read_place(types, expression))
		else {
			return false;
		};
		writes[mark..].iter().any(|(changed, written, _)| {
			*changed == root && paths.iter().any(|path| overlaps(written, path))
		})
	}

	fn read_place(
		&self,
		types: &Types,
		expression: &Expression,
	) -> Option<(LocalId, Vec<FieldPath>)> {
		let mut path = Vec::new();
		let root = place(expression, Some(&mut path))?;
		Some(self.expand_paths(types, root, &path))
	}

	/// Whether nothing changes this value while the body runs. A place in
	/// another value changes with it, even by a name that only reads it.
	pub(crate) fn keeps(&self, local: LocalId) -> bool {
		let Some(state) = self.local(local) else {
			return false;
		};
		let references = &self.facts.references;
		if let Some(root) = state.item_of.or_else(|| references.root(local)) {
			return !references.movable(local) && self.keeps(root);
		}
		!state.kind.is_mutable() && state.kind != LocalKind::Derived
			|| self.access.is_read_only(local)
			|| self.access.captures.is_stable(local)
	}

	/// Paths through references and loop bindings use the original root.
	pub(super) fn expand_paths(
		&self,
		types: &Types,
		local: LocalId,
		path: &[PathStep],
	) -> (LocalId, Vec<FieldPath>) {
		if self.facts.references.contains(local) {
			let physical = self.storage_path(types, local, path);
			return self
				.facts
				.references
				.expand(local, &physical)
				.expect("reference binding");
		}
		for iteration in &self.iterations {
			if let Some((_, root, prefix)) =
				iteration.bindings.iter().find(|(item, ..)| *item == local)
			{
				let mut full = prefix.clone();
				for item in &mut full {
					item.extend_from_slice(path);
				}
				return (*root, full);
			}
		}
		(local, vec![path.to_vec()])
	}

	/// A repeated read of the same field or indexed place sees the length
	/// against which the loop tested its index.
	pub fn iterated_length(&self, array: &mut Value) {
		for iteration in self.iterations.iter().rev() {
			if iteration
				.paths
				.iter()
				.all(|path| same_place(&array.expression, iteration.root, path))
			{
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
			ExpressionKind::Local(local) | ExpressionKind::ReadView { local, .. } => {
				if let Some(path) = path {
					path.reverse();
				}
				return Some(*local);
			}
			ExpressionKind::Index {
				array,
				index,
				input,
			} => {
				if let Some(path) = &mut path {
					match input {
						Some(IndexInput::View(_)) => path.push(PathStep::View(
							array.value_type,
							Box::new(index.operand.clone()),
						)),
						Some(IndexInput::Returned { path: suffix, .. }) if !suffix.is_empty() => {
							path.extend(suffix.iter().rev().cloned())
						}
						Some(IndexInput::MapSlot { key, .. }) => {
							path.push(PathStep::Index(array.value_type, key.clone()))
						}
						_ => path.push(PathStep::Index(array.value_type, index.clone())),
					}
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

/// The place that fields read through `?.` select when every receiver is there.
pub(super) fn optional_place(value: &Expression) -> Option<(LocalId, FieldPath)> {
	let mut path = Vec::new();
	let ExpressionKind::OptionalField {
		receiver,
		local,
		field,
		..
	} = &value.kind
	else {
		return Some((place(value, Some(&mut path))?, path));
	};
	let (root, mut path) = optional_place(receiver)?;
	let (present, fields) = optional_place(field)?;
	path.extend(fields);
	(present == *local).then_some((root, path))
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
		) => index.operand.kind == expected.operand.kind && same_place(array, root, prefix),
		_ => false,
	}
}

/// Two indices may select the same element unless they are distinct constants.
pub(super) fn overlaps(left: &[PathStep], right: &[PathStep]) -> bool {
	let known = unclear(left, right).unwrap_or(left.len());
	left[..known]
		.iter()
		.zip(right)
		.all(|(left, right)| match (left, right) {
			(PathStep::View(..), PathStep::View(..) | PathStep::Index(..))
			| (PathStep::Index(..), PathStep::View(..)) => true,
			(PathStep::Field(_, a), PathStep::Field(_, b)) => a == b,
			(PathStep::Shared(a), PathStep::Shared(b)) => a.name == b.name,
			(PathStep::Field(_, index), PathStep::Shared(field))
			| (PathStep::Shared(field), PathStep::Field(_, index)) => {
				field.choices.iter().any(|choice| choice.field == *index)
			}
			(PathStep::Index(Type::Table(_), a), PathStep::Index(Type::Table(_), b)) => {
				a.same_entry(b)
			}
			(PathStep::Index(_, a), PathStep::Index(_, b)) => a.overlaps(b),
			(PathStep::Within, PathStep::Within) => true,
			_ => false,
		})
}

/// The step from which two paths can no longer be compared, because only one of
/// them names its position inside the element.
pub(super) fn unclear(left: &[PathStep], right: &[PathStep]) -> Option<usize> {
	left.iter()
		.zip(right)
		.enumerate()
		.find_map(|(depth, (a, b))| {
			let within = *a == PathStep::Within || *b == PathStep::Within;
			(within && left[..=depth] != right[..=depth]).then_some(depth)
		})
}

/// Whether a path goes through an item where another one shows a part of the same collection.
fn enters_view(path: &[PathStep], view: &[PathStep]) -> bool {
	(path.iter().zip(view)).any(|steps| matches!(steps, (PathStep::Index(..), PathStep::View(..))))
}

/// Whether a path can name another one or a place above it.
fn reaches(path: &[PathStep], other: &[PathStep]) -> bool {
	overlaps(path, other) && (path.len() <= other.len() || unclear(path, other).is_some())
}
