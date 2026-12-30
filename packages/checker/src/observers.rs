//! A `watch` block and a `derived` value are functions that run again after a change of what
//! they read. They follow the places that observers can see change, and copy the other values.

mod derived;

pub(crate) use derived::{Derivation, Derived, Reads};

use std::collections::BTreeMap;

use fa_parser::{Name, SourceSpan};

use crate::access::Write;
use crate::check::Checker;
use crate::checked::{
	Block, Category, Expression, ExpressionKind, FunctionType, LocalId, Statement, Type,
};
use crate::codes;
use crate::functions::LocalDeclaration;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::statements::initialize;
use crate::syntax;
use crate::values::{BlockValue, Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	pub(crate) fn subscription(&mut self) -> Type {
		self.types.has_subscriptions = true;
		Type::Subscription
	}

	/// The block runs where it is written, so the code around it has its effects. It runs again
	/// at a wait, as long as its scope is open or as other code can hold its subscription.
	pub(crate) fn watch(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		span: SourceSpan,
		is_held: bool,
	) -> Option<Value> {
		let ends_seen = !is_held && (body.lasts() || body.return_rule == ReturnRule::Component);
		let run = self.block_run(body, index, span, ends_seen)?;
		let effects = run.effects;
		let ExpressionKind::IndirectCall { mut callee, .. } = run.expression.kind else {
			return None;
		};
		callee.span = syntax::watch(self.tree, index).span();
		let mut writes = body.access.captures.called(&callee);
		let Type::Function(id) = callee.value_type else {
			return None;
		};
		let contract = self.types.function(id).contract.clone();
		// The captures do not hold what the block changes through the functions that it calls.
		for name in contract.access.changed_modules() {
			writes.push(Write::whole(self.module_local(body, name)?, span));
		}
		match is_held {
			true => self.hold_writes(body, &writes),
			false => body.watch_writes(&writes, body.lasts()),
		}
		let ty = self.subscription();
		Some(Value::new(ExpressionKind::Watch(callee), ty, span).with(None, effects))
	}

	/// The first run of a `watch` or a `mount` block, which gives its cleanup function.
	pub(crate) fn block_run(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		span: SourceSpan,
		ends_seen: bool,
	) -> Option<Value> {
		let cleanup = self.add_signature(FunctionType::of_block(Type::Void));
		let expected = FunctionType::of_block(self.optional(cleanup));
		let mut declaration = LocalDeclaration {
			ends_seen,
			..LocalDeclaration::default()
		};
		let block = self.lending(body, index, |checker, body| {
			checker.with_declaration(body, index, Some(&expected), false, &mut declaration)
		})?;
		let block = self.bind_callback_requirements(body, block)?;
		let Type::Function(id) = block.value_type() else {
			return None;
		};
		let signature = self.types.function(id).clone();
		let first = (block, Some("watch"));
		self.invoke(body, &signature, first, Vec::new(), Effects::NONE, span)
	}

	/// Other code can hold the `watch` blocks that make these changes: they can run at each wait
	/// until the end of the body, and in an earlier round of its loops.
	pub(crate) fn hold_writes(&mut self, body: &mut Body, writes: &[Write]) {
		body.watch_writes(writes, true);
		if self.loops.is_walking() {
			let known = self.loops.watched.len();
			Write::include_repeated(&mut self.loops.watched, writes);
			self.loops.changed |= self.loops.watched.len() > known;
		}
	}

	/// The scope around the statement holds the block, which has no name.
	pub(crate) fn watch_statement(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		span: SourceSpan,
	) -> Option<(Statement, Effects)> {
		self.stays_in_round(body, "`watch`", span)?;
		let value = self.watch(body, index, span, false)?;
		let local = body.temporary(span, value.value_type())?;
		Some(initialize(self, body, local, value, None))
	}

	/// `subscription.stop()` moves the subscription into a block, whose end destroys it.
	pub(crate) fn subscription_method(
		&mut self,
		body: &mut Body<'tree>,
		subscription: Value,
		name: Name,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		if self.text(name) != "stop" {
			let message = format!(
				"A subscription has no member `{}`: `stop()` ends its `watch` block",
				self.text(name)
			);
			self.error(codes::UNKNOWN_MEMBER, message, name.span());
			return None;
		}
		self.argument_count("stop", span, arguments, std::iter::empty())?;
		body.ends_task |= self.can_display(Type::Subscription);
		let ended = body.temporary(span, Type::Subscription)?;
		body.locals[ended.0 as usize].is_provider = true;
		let (moved, effects) = initialize(self, body, ended, subscription, None);
		let block = Block {
			statements: vec![moved],
			result: None,
		};
		let ended = Value::new(ExpressionKind::Do(block), Type::Void, span);
		Some(ended.with(None, effects))
	}

	/// What the cleanup function changes counts as changed by its block. Code can follow the end of
	/// the block without seeing these changes, unless the block ends with the program or with the
	/// call that creates an instance.
	pub(crate) fn cleanup_changes(
		&mut self,
		block: &mut Body,
		cleanup: &Body,
		is_seen: bool,
		span: SourceSpan,
	) -> Option<()> {
		let changes = &cleanup.access.interface;
		if !is_seen && !changes.changes_nothing() && !self.displays() {
			let message = "The cleanup function of a `watch` block can change something outside only when the block is a statement of the top level or of a component";
			self.error(codes::MUTATION_NOT_DECLARED, message, span);
			return None;
		}
		block.access.interface.include_changes(changes);
		Some(())
	}

	/// The end of a `watch` block without a cleanup function.
	pub(crate) fn without_cleanup(
		&mut self,
		body: &mut Body<'tree>,
		block: &mut BlockValue,
		span: SourceSpan,
	) -> Option<()> {
		if block.effects.completes && block.value_type == Type::Void {
			let none = self.no_cleanup(body, span)?;
			block.value_type = none.value_type();
			block.block.result = Some(Box::new(none.expression));
		}
		Some(())
	}

	pub(crate) fn no_cleanup(&mut self, body: &mut Body<'tree>, span: SourceSpan) -> Option<Value> {
		let cleanup = self.add_signature(FunctionType::of_block(Type::Void));
		let wants = Wants::Result(self.optional(cleanup));
		let none = Value::new(ExpressionKind::None, Type::None, span);
		self.typed(body, none, wants, false)
	}

	/// What an observer holds between its runs: the places that it follows, and copies of the
	/// other values. The name of an item would not follow a change of the collection.
	pub(crate) fn observed(
		&mut self,
		body: &Body,
		outer: &Body,
		mut captures: Vec<Expression>,
	) -> Option<Vec<Expression>> {
		let inner = body.locals.iter();
		let inner = inner.filter(|local| local.is_read && local.capture_from.is_some());
		for (local, capture) in inner.zip(&mut captures) {
			let source = local.capture_from?;
			if body.is_lent {
				if local.is_snapshot {
					self.copied_by_element(outer, source, local.name_span)?;
					capture.wrap(ExpressionKind::Copy);
				}
				continue;
			}
			let called = outer.borrowed_captures.get(&source);
			for &place in called.into_iter().flat_map(BTreeMap::keys).chain([&source]) {
				self.lasts(body, outer, place, local.name_span)?;
			}
			if local.is_snapshot {
				capture.wrap(ExpressionKind::Copy);
			}
		}
		Some(captures)
	}

	/// A function gives its observers the place of a captured `state` value, even when its own code
	/// only needs the value. An observer also needs the places of the functions that it calls.
	/// Returns these places, with those that the observers of other functions follow.
	pub(crate) fn follow_captures(&self, body: &Body, outer: &mut Body) -> Vec<LocalId> {
		let observes = body.is_lent || body.return_rule.observes();
		let mut followed = Vec::new();
		for (id, local) in (0..).map(LocalId).zip(&body.locals) {
			let Some(source) = local.capture_from.filter(|_| !local.is_snapshot) else {
				continue;
			};
			let is_number = (local.value_type).is_some_and(|ty| !self.types.may_have_places(ty));
			if (is_number || body.is_lent) && (local.is_followed || observes) {
				outer.locals[source.0 as usize].is_followed = true;
				followed.extend(local.local_function.is_none().then_some(source));
			}
			let used = body.borrowed_captures.get(&id).filter(|_| local.is_read);
			for (place, _) in used.into_iter().flatten().filter(|used| *used.1) {
				followed.extend(body.locals[place.0 as usize].capture_from);
			}
		}
		followed
	}

	fn lasts(&mut self, body: &Body, outer: &Body, place: LocalId, span: SourceSpan) -> Option<()> {
		let state = outer.local(place)?;
		let name = &state.name;
		let references = &outer.facts.references;
		let collection = match references.contains(place) {
			true => references.owner_of_item(place),
			false => state.item_of,
		};
		if collection.is_some_and(|collection| !outer.keeps(collection)) {
			let message = format!(
				"`{name}` names an item of a value that can change before this code runs again: take the item inside the code"
			);
			self.error(codes::MODULE_REFERENCE, message, span);
			return None;
		}
		if body.return_rule == ReturnRule::Derived
			&& state.kind == LocalKind::Mutable
			&& !outer.is_given(place)
			&& state.value_type.map(|ty| self.types.ownership(ty)) == Some(Category::Unique)
		{
			let message = format!(
				"A `derived` value does not see the changes of `{name}`, which can't be copied: declare it with `let` or `state`"
			);
			self.error(codes::IMPURE_DERIVED, message, span);
			return None;
		}
		Some(())
	}

	/// Whether an observer reads this place itself when it runs. A parameter with parts is the
	/// place that a caller gave, which can be reactive.
	pub(crate) fn follows(&self, body: &Body, local: LocalId) -> bool {
		let (root, _) = body.expand_paths(&self.types, local, &[]);
		let Some(state) = body.local(root) else {
			return false;
		};
		let Some(ty) = state.value_type else {
			return false;
		};
		state.kind.is_reactive()
			|| state.kind == LocalKind::Mutable && self.types.holds_state(ty)
			|| body.is_given(root) && self.types.may_have_places(ty)
			|| state.direct_function
			|| self.types.ownership(ty) == Category::Unique
			|| self.types.holds_lent(ty)
	}
}
