//! `@if` keeps one of its branches, and `@for` repeats its body for each item of a constant. Each
//! turn checks the body again, in a scope that gives the value of the item.

use std::rc::Rc;

use fa_parser::{Diagnostic, Name, SourceSpan};

use super::{Constant, Data, Refined, State, Static};
use crate::check::Checker;
use crate::checked::{Integer, Statement, Type};
use crate::codes;
use crate::identity::identity;
use crate::intervals::Interval;
use crate::scopes::{Body, BreakValue, Jumps, ReturnRule};
use crate::statements;
use crate::syntax::{self, BindingPattern, View};
use crate::values::{BlockValue, ConditionOf, Effects, Value, Wants};

/// Each turn is new code: more of them would make a program that nobody wants.
const MAXIMUM_TURNS: usize = 10_000;

/// The same for the whole program, where an `@for` can hold others.
const MAXIMUM_TOTAL_TURNS: usize = 100_000;

/// The length of a value in a message.
const MAXIMUM_SPELLING: usize = 40;

type Bound = Vec<(Name, Constant)>;

/// What an `@if` keeps, then what it drops.
fn branches(holds: bool, then_body: usize, else_body: Option<usize>) -> [Option<usize>; 2] {
	match holds {
		true => [Some(then_body), else_body],
		false => [else_body, Some(then_body)],
	}
}

impl<'tree> Checker<'tree> {
	/// An `@if` used as a value.
	pub(crate) fn static_if(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let is_statement = matches!(wants, Wants::Discard | Wants::Any | Wants::Item);
		if !is_statement && !syntax::has_last_else(self.tree, index) {
			let message =
				"An `@if` used as a value needs an `@else`, so that it always has a value";
			self.error(codes::IF_WITHOUT_ELSE, message, span);
			return None;
		}
		self.static_code(body, index, wants)
	}

	/// The code that an `@if` or an `@for` leaves in the program.
	pub(crate) fn static_code(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
	) -> Option<Value> {
		let block = self.static_block(body, index, wants)?;
		Some(block.into_scope(self.span(index)))
	}

	pub(crate) fn static_statement(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
	) -> Option<(Statement, Effects)> {
		(self.static_code(body, index, Wants::Discard)).map(Value::into_statement)
	}

	pub(crate) fn static_block(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
	) -> Option<BlockValue> {
		self.compile_time.is_used = true;
		match syntax::view(self.tree, index) {
			View::StaticIf {
				condition,
				then_body,
				else_body,
			} => {
				self.read_reflected(body, condition);
				let holds = self.static_condition(Some(body), condition)?;
				let [kept, dropped] = branches(holds, then_body, else_body);
				if let Some(dropped) = dropped {
					body.drops_code = true;
					self.mark_names(body, dropped);
				}
				let Some(kept) = kept else {
					return Some(BlockValue::empty());
				};
				let refined = self.compile_time.refined.len();
				self.refine(body.clone(), condition, (holds, kept));
				let block = statements::block(self, body, kept, wants);
				self.compile_time.refined.truncate(refined);
				block
			}
			View::StaticFor(source) => self.static_turns(body, source, wants),
			_ => None,
		}
	}

	/// What the tests of the condition say of the constants holds in the branch that stays.
	fn refine(&mut self, mut body: Body<'tree>, condition: usize, (holds, kept): (bool, usize)) {
		if !syntax::has_test(self.tree, condition) {
			return;
		}
		// The compiler already said what it has to say of the condition.
		let said = self.diagnostics.len();
		let (_, when_true, when_false) = self.condition(&mut body, condition, ConditionOf::If);
		body.facts = if holds { when_true } else { when_false };
		let branch = self.span(kept);
		let mut pending = vec![condition];
		while let Some(index) = pending.pop() {
			let named = matches!(
				syntax::view(self.tree, index),
				View::Name(_) | View::Access(_)
			);
			if named
				&& let Some(Some(from)) = self.constant_path(Some(&body), index)
				&& let Some(value) = self.value(&mut body, index, Wants::Value)
				&& value.value_type() != from.ty
			{
				let to = Rc::new(from.narrowed(value.value_type()));
				let text = self.source(self.span(index));
				(self.compile_time.refined).push(Refined {
					branch,
					text,
					from,
					to,
				});
			}
			pending.extend(syntax::node(self.tree, index).children());
		}
		self.diagnostics.truncate(said);
	}

	/// The statements of a file, where each `@if` gives those that it keeps.
	pub(crate) fn kept(&self, statements: &[usize]) -> Vec<usize> {
		let mut kept = Vec::with_capacity(statements.len());
		for &index in statements {
			match self.compile_time.branches.get(&index) {
				Some(&[Some(branch), _]) => match syntax::view(self.tree, branch) {
					View::Block(statements) => kept.extend(self.kept(statements)),
					_ => kept.extend(self.kept(&[branch])),
				},
				Some(_) => {}
				None => kept.push(index),
			}
		}
		kept
	}

	/// Declares what each `@if` and `@for` of a file leaves there, in the order of the source.
	/// Their constants use what stands outside, or in the ones before.
	pub(crate) fn declare_pending(&mut self) {
		while let Some((scope, index, is_module)) = self.modules.pending.pop_front() {
			self.compile_time.is_used = true;
			let later = std::mem::take(&mut self.modules.pending);
			self.in_scope(scope, |checker| match syntax::view(checker.tree, index) {
				View::StaticIf {
					condition,
					then_body,
					else_body,
				} => {
					let holds = checker.static_condition(None, condition);
					let found = holds.map(|holds| branches(holds, then_body, else_body));
					let found = found.unwrap_or_default();
					checker.compile_time.branches.insert(index, found);
					if let Some(kept) = found[0] {
						let body = Body::new(ReturnRule::Constant);
						checker.refine(body, condition, (holds == Some(true), kept));
						checker.declare_code(kept, is_module);
					}
				}
				View::StaticFor(source) => {
					for (turn, names) in checker.turns(None, &source).unwrap_or_default() {
						if checker.check_turns(checker.span(source.body)).is_none() {
							break;
						}
						checker.in_turn(None, source.body, turn, names, |checker, _| {
							checker.declare_code(source.body, is_module);
						});
					}
				}
				_ => {}
			});
			self.modules.pending.extend(later);
			self.resolve_aliases();
		}
	}

	fn declare_code(&mut self, index: usize, is_module: bool) {
		match syntax::view(self.tree, index) {
			View::Block(statements) => self.declare_scope(statements, is_module),
			_ => {
				let scope = self.modules.current;
				self.modules.pending.push_back((scope, index, is_module));
			}
		}
	}

	/// The names that an `@if` drops from the file can still be used for another constant.
	pub(crate) fn mark_dropped(&mut self, body: &mut Body<'tree>) {
		let branches = self.compile_time.branches.values();
		let dropped: Vec<_> = branches.filter_map(|branch| branch[1]).collect();
		for dropped in dropped {
			self.mark_names(body, dropped);
		}
	}

	/// The code that an `@if` or an `@for` drops still uses its names for another constant.
	fn mark_names(&mut self, body: &mut Body<'tree>, index: usize) {
		let mut pending = vec![index];
		while let Some(index) = pending.pop() {
			if let Some(name) = syntax::identifier(self.tree, index) {
				let text = self.text(name);
				if let Some(local) = body.lookup(text) {
					body.mark_read(local);
				} else if let Some(name) = self.modules.lookup(text) {
					let declared = (self.modules.scope_of(name), name);
					if let Some(constant) = self.compile_time.statics.get_mut(&declared) {
						constant.is_read = true;
					}
				}
			}
			pending.extend(syntax::node(self.tree, index).children());
		}
	}

	pub(crate) fn static_condition(
		&mut self,
		around: Option<&Body<'tree>>,
		index: usize,
	) -> Option<bool> {
		let constant = self.computed(around, index, Wants::Value)?;
		if let Data::Boolean(value) = constant.data {
			return Some(value);
		}
		let message = format!(
			"The condition of an `@if` is a `Boolean`, and this is {}",
			self.describe(constant.ty)
		);
		self.error(codes::STATIC_CONDITION, message, self.span(index));
		None
	}

	fn static_turns(
		&mut self,
		body: &mut Body<'tree>,
		source: syntax::For,
		wants: Wants,
	) -> Option<BlockValue> {
		if source.parallel.is_some() {
			self.error(
				codes::PARALLEL_ROUND,
				"An `@for` repeats its code while the program compiles: remove `parallel`",
				self.span(source.iterable),
			);
			return None;
		}
		// The scope of the turn, and that of its block.
		let unrolled = if body.lasts() && wants == Wants::Discard {
			2
		} else {
			0
		};
		body.unrolled += unrolled;
		let enclosing = body.jumps.replace(Jumps::new(BreakValue::Unrolled, None));
		self.read_reflected(body, source.iterable);
		let turns = self.turns(Some(body), &source);
		if turns.as_ref().is_some_and(Vec::is_empty) {
			body.drops_code = true;
			self.mark_names(body, source.body);
		}
		let mut result = turns.as_ref().map(|_| BlockValue::empty());
		let mut warnings: Option<Vec<Diagnostic>> = None;
		for (turn, names) in turns.unwrap_or_default() {
			if self.check_turns(self.span(source.body)).is_none() {
				result = None;
				break;
			}
			let start = self.diagnostics.len();
			let check = |body: &mut Body<'tree>| {
				self.in_turn(Some(body), source.body, turn, names, |checker, body| {
					statements::block(checker, body?, source.body, wants)
				})
			};
			let is_dead = result
				.as_ref()
				.is_some_and(|whole| !whole.effects.completes);
			let turn = match is_dead {
				true => statements::dead_code(body, check).then(BlockValue::empty),
				false => check(body),
			};
			let found = self.take_warnings(start, self.span(source.body));
			match &mut warnings {
				Some(warnings) => warnings.retain(|warning| found.contains(warning)),
				None => warnings = Some(found),
			}
			let Some((mut whole, turn)) = result.take().zip(turn) else {
				continue;
			};
			let effects = turn.effects;
			if unrolled > 0 {
				whole.block.statements.extend(turn.block.statements);
			} else {
				let turn = turn.into_scope(self.span(source.body));
				(whole.block.statements).push(Statement::Expression(turn.expression));
			}
			whole.effects = whole.effects.then(effects);
			result = Some(whole);
		}
		self.diagnostics.extend(warnings.into_iter().flatten());
		body.jumps = enclosing;
		body.unrolled -= unrolled;
		result
	}

	/// The values of the generic parameters and of the `@for` around the code being checked.
	pub(crate) fn constants_around(&self) -> Option<String> {
		// Those of the library mean nothing to the program.
		if self.modules.is_library(self.modules.file()) {
			return None;
		}
		let bound = self.bound_constants();
		let turns = self.modules.turn_names();
		let turns =
			turns.filter_map(
				|declared| match &self.compile_time.statics.get(&declared)?.state {
					State::Read(Some(constant)) => Some((declared.1, constant)),
					_ => None,
				},
			);
		let mut found: Vec<_> = bound.chain(turns).collect();
		found.sort_by_key(|(name, _)| name.start);
		let values = found.into_iter().map(|(name, constant)| {
			let mut value = constant.short_spelling(&self.types, 4 * MAXIMUM_SPELLING);
			if let Some((end, _)) = value.char_indices().nth(MAXIMUM_SPELLING) {
				value.truncate(end);
				value.push('…');
			}
			format!("`{}` = {value}", self.text(name))
		});
		let values: Vec<_> = values.collect();
		(!values.is_empty()).then(|| values.join(", "))
	}

	fn check_turns(&mut self, span: SourceSpan) -> Option<()> {
		if self.compile_time.turns < MAXIMUM_TOTAL_TURNS {
			return Some(());
		}
		if !self.compile_time.is_too_large {
			self.compile_time.is_too_large = true;
			let message = format!(
				"The `@for` of a program have at most {MAXIMUM_TOTAL_TURNS} turns together"
			);
			self.error(codes::EVALUATION_LIMIT, message, span);
		}
		None
	}

	/// The warnings of one turn, which count when every turn has them.
	fn take_warnings(&mut self, start: usize, code: SourceSpan) -> Vec<Diagnostic> {
		let is_there = |span: SourceSpan| code.start <= span.start && span.end <= code.end;
		let found = self.diagnostics.extract_if(start.., |diagnostic| {
			!diagnostic.is_error() && is_there(diagnostic.span)
		});
		found.collect()
	}

	/// Checks the code of one turn.
	pub(crate) fn in_turn<T>(
		&mut self,
		mut body: Option<&mut Body<'tree>>,
		index: usize,
		turn: u64,
		names: Bound,
		check: impl FnOnce(&mut Self, Option<&mut Body<'tree>>) -> T,
	) -> T {
		let context = (turn, self.generics.active.clone());
		let place = (self.caller, index);
		let (scope, is_new) = self.modules.turn_scope(place, self.span(index), context);
		let saved = std::mem::replace(&mut self.modules.current, scope);
		if is_new {
			self.compile_time.turns += 1;
			for (name, constant) in names {
				self.modules.bind(self.text(name), name);
				let declaration = Static {
					index,
					state: State::Read(Some(Rc::new(constant))),
					is_read: false,
				};
				(self.compile_time.statics).insert((scope, name), declaration);
			}
		}
		if let Some(body) = &mut body {
			body.open_scope();
			body.hide_outer(self.modules.names_of(scope));
		}
		let result = check(self, body.as_deref_mut());
		if let Some(body) = body {
			body.close_scope();
		}
		self.modules.current = saved;
		result
	}

	/// The identity of each turn of an `@for`, with the values of its names.
	pub(crate) fn turns(
		&mut self,
		around: Option<&Body<'tree>>,
		source: &syntax::For,
	) -> Option<Vec<(u64, Bound)>> {
		let written = source
			.pattern
			.map(|pattern| syntax::binding_names(self.tree, pattern));
		for name in written.into_iter().flatten().chain(source.index) {
			self.valid_name(name).then_some(())?;
			self.check_binding(name);
		}
		let items = self.static_items(around, source.iterable)?;
		let place = identity((self.context_identity(), self.place(source.body)));
		let mut turns = Vec::with_capacity(items.len());
		for (position, item) in items.into_iter().enumerate() {
			let mut names = Vec::new();
			if let Some(pattern) = source.pattern {
				self.bind_item(pattern, item, &mut names)?;
			}
			if let Some(name) = source.index {
				names.push((name, self.whole_number(position as i128)));
			}
			turns.push((identity((place, position)), names));
		}
		Some(turns)
	}

	fn whole_number(&self, number: i128) -> Constant {
		Constant {
			ty: Type::Integer(self.integer()),
			data: Data::Integer(Integer::new(number)),
		}
	}

	fn static_items(
		&mut self,
		around: Option<&Body<'tree>>,
		index: usize,
	) -> Option<Vec<Constant>> {
		let span = self.span(index);
		let items = match syntax::range(self.tree, index) {
			Some(range) => self.static_range(around, &range)?,
			None => {
				let constant = self.computed(around, index, Wants::Value)?;
				if self.is_range(constant.ty) {
					let bound = |name| match constant.field(&self.types, name)?.data {
						Data::Integer(number) => Some(number),
						_ => None,
					};
					let (start, end) = (bound("start"), bound("end"));
					let inclusive = constant.field(&self.types, "includesEnd")?;
					let inclusive = inclusive.data == Data::Boolean(true);
					return self.numbers_of(start, end, inclusive, span);
				}
				let Some(items) = self.constant_items(&constant) else {
					let message = format!(
						"An `@for` goes through a collection, a key set or a range, and this is {}",
						self.describe(constant.ty)
					);
					self.error(codes::STATIC_ITEMS, message, span);
					return None;
				};
				items
			}
		};
		if items.len() > MAXIMUM_TURNS {
			let message = format!("An `@for` has at most {MAXIMUM_TURNS} items: use a `for`");
			self.error(codes::EVALUATION_LIMIT, message, span);
			return None;
		}
		Some(items)
	}

	fn static_range(
		&mut self,
		around: Option<&Body<'tree>>,
		range: &syntax::Range,
	) -> Option<Vec<Constant>> {
		let mut bound = |index: usize| {
			let constant = self.computed(around, index, Wants::Value)?;
			if let Data::Integer(number) = constant.data {
				return Some(number);
			}
			let message = "A bound of the range of an `@for` is an `Integer`";
			self.error(codes::STATIC_ITEMS, message, self.span(index));
			None
		};
		let start = range
			.start
			.map_or(Some(None), |index| bound(index).map(Some));
		let end = range.end.map_or(Some(None), |index| bound(index).map(Some));
		self.numbers_of(start?, end?, range.inclusive, range.span)
	}

	fn numbers_of(
		&mut self,
		start: Option<Integer>,
		end: Option<Integer>,
		inclusive: bool,
		span: SourceSpan,
	) -> Option<Vec<Constant>> {
		let Some(end) = end else {
			let message = "An `@for` needs a range with an end";
			self.error(codes::STATIC_ITEMS, message, span);
			return None;
		};
		let (start, end) = (start.unwrap_or(Integer::ZERO), end);
		let whole = Interval::of(self.integer());
		if [start, end]
			.iter()
			.any(|&bound| !whole.contains(Interval::exact(bound)))
		{
			let message = "The bounds of an `@for` are values of `Integer`";
			self.error(codes::STATIC_ITEMS, message, span);
			return None;
		}
		// One more shows that there are too many.
		let (start, end) = (start.as_i128(), end.as_i128() + i128::from(inclusive));
		let items = (start..end).take(MAXIMUM_TURNS + 1);
		Some(items.map(|number| self.whole_number(number)).collect())
	}

	/// The items of a collection, or the keys of a set of fields.
	fn constant_items(&mut self, constant: &Constant) -> Option<Vec<Constant>> {
		let Some(names) = constant.keys(&self.types) else {
			return constant.items(&self.types);
		};
		let key = |name: String| Constant {
			ty: self.types.add_literal(&name),
			data: Data::String(name),
		};
		Some(names.into_iter().map(key).collect())
	}

	/// Gives its part of the item to each name of the pattern.
	fn bind_item(&mut self, pattern: usize, item: Constant, names: &mut Bound) -> Option<()> {
		let part = |checker: &Self, name: &str| item.field(&checker.types, name);
		match syntax::binding_pattern(self.tree, pattern) {
			BindingPattern::Name(name) => {
				names.push((name, item));
				return Some(());
			}
			BindingPattern::Tuple(items) => {
				let parts = (0..items.len()).map(|position| part(self, &position.to_string()));
				if let Some(parts) = parts.collect::<Option<Vec<_>>>() {
					return (items.iter().zip(parts))
						.try_for_each(|(&pattern, part)| self.bind_item(pattern, part, names));
				}
			}
			BindingPattern::Object(fields, None) if fields.iter().all(|f| f.default.is_none()) => {
				let parts = fields.iter().map(|field| part(self, self.text(field.name)));
				if let Some(parts) = parts.collect::<Option<Vec<_>>>() {
					return fields.iter().zip(parts).try_for_each(|(field, part)| {
						let Some(nested) = field.nested else {
							names.push((field.alias.unwrap_or(field.name), part));
							return Some(());
						};
						self.bind_item(nested, part, names)
					});
				}
			}
			BindingPattern::Invalid => return None,
			_ => {}
		}
		let message = format!(
			"This pattern doesn't fit {}: name the fields or the items that it has",
			self.describe(item.ty)
		);
		self.error(codes::STATIC_ITEMS, message, self.span(pattern));
		None
	}
}
