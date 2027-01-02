//! Statements and blocks: declarations, assignments, loops, `return`, `assert`, and the code
//! that never completes, which is checked and then left out.

use fa_parser::nodes::CompoundOperator;
use fa_parser::{Diagnostic, Name, SourceSpan};

use crate::access::Code;
use crate::check::{Checker, checked_body};
use crate::checked::{
	ArithmeticOperator, Block, Body as CheckedBody, Expression, ExpressionKind, FieldPath, Index,
	LocalId, PathStep, Range, Statement, TaggedId, Type,
};
use crate::codes;
use crate::destructuring::Bindings;
use crate::entry::Role;
use crate::facts::{Bound, Condition, Facts, Side};
use crate::field_facts::FieldChange;
use crate::intervals::Interval;
use crate::iteration::{Count, Counter, Source, optional_place};
use crate::modules::Reference;
use crate::references::Change;
use crate::scopes::{Body, BreakValue, Cover, Jumps, LocalKind, Rehearsal, ReturnRule, gather};
use crate::syntax::{self, View};
use crate::values::{BlockValue, ConditionOf, Effects, Value, Wants, Way};

/// A checked statement, and what running it may do.
type Checked = Option<(Statement, Effects)>;

/// The top-level statements of the file, without its functions.
pub fn top_level<'tree>(
	checker: &mut Checker<'tree>,
	statements: &[usize],
	root: usize,
) -> Option<CheckedBody> {
	let mut body = Body::new(ReturnRule::TopLevel);
	body.is_async = checker.modules.role() == Role::Standalone;
	let mut statements = checker.kept(statements);
	statements.retain(|&statement| {
		syntax::namespace(checker.tree, statement).is_none()
			&& !checker.is_alias(statement)
			&& !matches!(
				syntax::view(checker.tree, statement),
				View::Function { .. } | View::TypeDeclaration { .. } | View::Static { .. }
			)
	});
	let mut block = check_statements(checker, &mut body, &statements, Wants::Discard)?;
	checker.mark_dropped(&mut body);
	checker.report_unused(&body);
	checker.complete_entry(&mut body, &mut block, root)?;
	checked_body(body, block.block)
}

/// The body of a function. Its parameters and its outermost values share one scope.
pub fn function_body<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	wants: Wants,
) -> Option<BlockValue> {
	let block = match syntax::view(checker.tree, index) {
		View::Block(statements) => checker.nested(checker.span(index), 1, |checker| {
			statements_of(checker, body, statements, wants)
		}),
		_ => expression_body(checker, body, index, wants),
	}?;
	checker.locals_end(body, 0, checker.span(index))?;
	Some(block)
}

fn expression_body<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	wants: Wants,
) -> Option<BlockValue> {
	// `() => count += 1` gives no value.
	let is_assignment = matches!(syntax::view(checker.tree, index), View::Assignment { .. });
	let wants = match is_assignment && wants == Wants::Any {
		true => Wants::Discard,
		false => wants,
	};
	expression_block(checker, body, index, wants)
}

/// An expression as a block of its own.
pub fn expression_block<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	wants: Wants,
) -> Option<BlockValue> {
	if wants == Wants::Discard {
		let (statement, effects) = statement(checker, body, index)?;
		let block = Block {
			statements: vec![statement],
			result: None,
		};
		return Some(BlockValue {
			block,
			value_type: Type::Void,
			interval: None,
			effects,
		});
	}
	checker.tail(body, index, wants).map(Value::into_block)
}

/// A block in its own scope, one level deeper. Unless `wants` is `Discard`, its last
/// expression is its value.
pub fn block<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	wants: Wants,
) -> Option<BlockValue> {
	branch(checker, body, index, wants, None)
}

pub struct Binding {
	pub pattern: usize,
	pub subject: LocalId,
	pub member: Option<TaggedId>,
	pub matched: Vec<(Type, Option<Interval>)>,
}

impl Binding {
	/// A single named member can expose its data. Every other binding reads
	/// the held subject after the branch has established its facts.
	fn value<'tree>(&self, checker: &mut Checker<'tree>, body: &mut Body<'tree>) -> Option<Value> {
		let span = checker.span(self.pattern);
		if let Some(id) = self.member {
			return checker.bound_member(self.subject, id, span);
		}
		let matched = checker
			.types
			.union(self.matched.iter().map(|(item, _)| *item));
		let mut value = checker.local_value(body, self.subject, span)?;
		if !checker.types.accepts(matched, value.value_type()) {
			value = Value::new(ExpressionKind::Local(self.subject), matched, span);
		}
		// A union local tracks its position. Its numeric payload can still
		// use the bounds proved by a literal or a range in this branch.
		if matches!(
			value.value_type(),
			Type::Integer(_) | Type::Boolean | Type::BigInt | Type::Enumeration(_)
		) && let Some(bounds) = self
			.matched
			.iter()
			.filter(|(item, _)| *item == value.value_type())
			.filter_map(|(_, bounds)| *bounds)
			.reduce(Interval::hull)
		{
			let known = value.side().interval;
			if !bounds.is_disjoint(known) {
				value.interval = Some(Interval {
					minimum: known.minimum.max(bounds.minimum),
					maximum: known.maximum.min(bounds.maximum),
				});
			}
		}
		Some(value)
	}
}

pub fn branch<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	wants: Wants,
	binding: Option<Binding>,
) -> Option<BlockValue> {
	let first = body.locals.len();
	body.open_scope();
	let block = branch_body(checker, body, index, wants, binding);
	body.close_scope();
	checker.locals_end(body, first, checker.span(index))?;
	block
}

/// A branch in the scope of its binding, with or without braces.
pub fn branch_body<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	wants: Wants,
	binding: Option<Binding>,
) -> Option<BlockValue> {
	let statements = match syntax::view(checker.tree, index) {
		View::Block(statements) => statements,
		_ => std::slice::from_ref(&index),
	};
	let span = checker.span(index);
	checker.nested(span, 1, |checker| {
		let declaration = match binding {
			Some(binding) => Some(bind(checker, body, binding)?),
			None => None,
		};
		let mut block = statements_of(checker, body, statements, wants)?;
		if wants == Wants::Item && block.effects.completes {
			checker.gives_item(statements, span)?;
		}
		if let Some(value) = &block.block.result {
			checker.keep_fresh(body, value);
		}
		if let Some(declaration) = declaration {
			block.block.statements.splice(..0, declaration.statements);
			block.effects = declaration.effects.then(block.effects);
		}
		Some(block)
	})
}

/// Keep the initializer off the recursive path through nested matches.
fn bind<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	binding: Binding,
) -> Option<Box<Bindings>> {
	let value = binding.value(checker, body)?;
	checker
		.branch_bindings(body, binding.pattern, value)
		.map(Box::new)
}

/// The statements of a block. What the block may do comes from the statements that run: one
/// after a statement that never completes is checked, then left out.
pub(crate) fn statements_of<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	statements: &[usize],
	wants: Wants,
) -> Option<BlockValue> {
	checker.with_declarations(body, statements, |checker, body| {
		check_statements(checker, body, statements, wants)
	})
}
pub(crate) fn check_statements<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	statements: &[usize],
	wants: Wants,
) -> Option<BlockValue> {
	let tail = match statements.split_last() {
		Some((&last, leading))
			if match wants {
				Wants::Discard => false,
				Wants::Item => syntax::gives_item(checker.tree, last),
				_ => !syntax::is_statement(checker.tree, last),
			} =>
		{
			Some((leading, last))
		}
		_ => None,
	};
	let leading = tail.map_or(statements, |(leading, _)| leading);
	let mut result = BlockValue::empty();
	// the work of each statement is in its own function, so that this frame, on the stack once
	// per level of nesting, stays small
	let mut is_valid = true;
	let mut warned = false;
	for &index in leading {
		if checker.is_alias(index) || syntax::block_declaration(checker.tree, index).is_some() {
			checker.static_reached(body, index);
			continue;
		}
		warn_never_runs(checker, index, &result, &mut warned);
		let completed = result.effects.completes;
		is_valid &= if body.is_top_level() {
			checker.module_statement(body, index, |checker, body| {
				run(checker, body, index, &mut result)
			})
		} else {
			run(checker, body, index, &mut result)
		};
		// The code after an `@if` or an `@for` can run for another constant.
		let is_static = matches!(
			syntax::view(checker.tree, index),
			View::StaticIf { .. } | View::StaticFor(_)
		);
		warned |= completed && !result.effects.completes && is_static;
	}
	if let Some((_, last)) = tail {
		warn_never_runs(checker, last, &result, &mut warned);
		is_valid &= end_with(checker, body, last, wants, &mut result);
	}
	if is_valid {
		checker.declare_instances(body, &mut result.block.statements)?;
	}
	is_valid.then_some(result)
}

/// The first statement after one that never completes by its kind warns, once per block.
fn warn_never_runs(checker: &mut Checker, index: usize, block: &BlockValue, warned: &mut bool) {
	if !block.effects.completes && !std::mem::replace(warned, true) {
		let span = checker.span(index);
		checker.warning(
			codes::NEVER_RUNS,
			"This code never runs: the statement before it never completes",
			span,
		);
	}
}

/// Checks a statement and appends it to the block, unless the block never reaches it.
pub(crate) fn run<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	block: &mut BlockValue,
) -> bool {
	if !block.effects.completes {
		return dead_code(body, |body| statement(checker, body, index));
	}
	let first = body.locals.len();
	run_statement(checker, body, index, block)
		&& (checker.temporaries_end(body, first, checker.span(index))).is_some()
}

fn run_statement<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	block: &mut BlockValue,
) -> bool {
	if let View::Destructuring {
		try_span,
		kind,
		pattern,
		value,
	} = syntax::view(checker.tree, index)
	{
		let Some(bindings) = checker.destructuring(body, kind, pattern, value, try_span) else {
			return false;
		};
		block.block.statements.extend(bindings.statements);
		block.effects = block.effects.then(bindings.effects);
		return true;
	}
	if body.lasts()
		&& let View::StaticFor(_) = syntax::view(checker.tree, index)
	{
		// The file keeps what each turn declares.
		let Some(turns) = checker.static_block(body, index, Wants::Discard) else {
			return false;
		};
		block.block.statements.extend(turns.block.statements);
		block.effects = block.effects.then(turns.effects);
		return true;
	}
	let Some((statement, effects)) = statement(checker, body, index) else {
		return false;
	};
	block.block.statements.push(statement);
	block.effects = block.effects.then(effects);
	true
}

/// Checks the last expression of the block, which gives its value.
fn end_with<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	wants: Wants,
	block: &mut BlockValue,
) -> bool {
	if !block.effects.completes {
		// Nothing needs its type, but an item can be a spread or a loop.
		let wants = match wants {
			Wants::Item => Wants::Item,
			_ => Wants::Any,
		};
		return dead_code(body, |body| checker.tail(body, index, wants));
	}
	let Some(value) = checker.tail(body, index, wants) else {
		return false;
	};
	let ending = value.into_block();
	block.block.statements.extend(ending.block.statements);
	block.block.result = ending.block.result;
	block.value_type = ending.value_type;
	block.interval = ending.interval;
	block.effects = block.effects.then(ending.effects);
	true
}

/// A `return` or a failure in code left out of the block decides neither the result
/// nor the errors of the body or of an enclosing `try` or `catch`.
pub(crate) fn dead_code<'tree, T>(
	body: &mut Body<'tree>,
	check: impl FnOnce(&mut Body<'tree>) -> Option<T>,
) -> bool {
	let saved = (body.bare_return, body.errors, body.cover.clone());
	let checked = check(body);
	(body.bare_return, body.errors, body.cover) = saved;
	checked.is_some()
}

fn statement<'tree>(checker: &mut Checker<'tree>, body: &mut Body<'tree>, index: usize) -> Checked {
	let span = checker.span(index);
	match syntax::view(checker.tree, index) {
		View::Destructuring {
			try_span,
			kind,
			pattern,
			value,
		} => {
			let bindings = checker.destructuring(body, kind, pattern, value, try_span)?;
			Some((statement_block(bindings.statements, span), bindings.effects))
		}
		View::Declaration {
			kind: LocalKind::Derived,
			name,
			..
		} => checker.derived_statement(body, index, name),
		View::Declaration {
			kind,
			name,
			type_expression,
			value,
		} => declaration(checker, body, kind, name, type_expression, value),
		View::Use {
			name,
			type_expression,
			source,
			mutable,
		} => checker.reference_declaration(body, name, type_expression, source, mutable),
		View::Reuse { name, source } => checker.reuse(body, name, source),
		View::Provide { ty, value } => checker.provide(body, ty, value),
		View::Assignment {
			target,
			operator,
			value,
		} => assignment(
			checker,
			body,
			index,
			target,
			operator,
			Given::Code(value),
			None,
		),
		View::For(range) => for_statement(checker, body, range, Wants::Discard),
		View::StaticIf { .. } | View::StaticFor(_) => checker.static_statement(body, index),
		View::While {
			binding,
			condition,
			body: loop_body,
		} => while_statement(checker, body, binding, condition, loop_body),
		View::Loop(loop_body) => loop_statement(checker, body, span, loop_body),
		View::Break(value) => break_statement(checker, body, span, value),
		View::Continue => continue_statement(checker, body, span),
		View::Return(value) => return_statement(checker, body, span, value),
		View::Assert(condition) => assertion(checker, body, span, condition),
		View::Try(covered)
			if let View::Declaration { kind, name, .. } = syntax::view(checker.tree, covered) =>
		{
			checker.misplaced_declaration_try(span);
			let _ = checker.declare(body, name, kind, None);
			None
		}
		View::Try(covered)
			if let View::Assignment {
				target,
				operator,
				value,
			} = syntax::view(checker.tree, covered) =>
		{
			checker.propagating(body, span, |checker, body| {
				let value = Given::Code(value);
				assignment(checker, body, covered, target, operator, value, Some(span))
			})
		}
		View::Function {
			name,
			is_predicate: false,
		} => checker.local_function(body, index, name),
		View::Watch => checker.watch_statement(body, index, span),
		_ => expression_statement(checker, body, index),
	}
}

/// A jump in an expression has exactly the same destination as a standalone jump.
pub fn jump<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	span: SourceSpan,
) -> Option<Value> {
	let (jump, effects) = statement(checker, body, index)?;
	Some(Value::stopped(vec![jump], effects, span))
}

fn expression_statement<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
) -> Checked {
	let value = checker.value(body, index, Wants::Discard)?;
	checker.task_ends(body, value.value_type(), value.span())?;
	if !value.effects.has_effect {
		checker.warning(
			codes::DROPPED_VALUE,
			"This value is computed, then dropped: use it, or remove it",
			value.span(),
		);
	}
	Some((Statement::Expression(value.expression), value.effects))
}

enum Repetition<'count> {
	Forever(BreakValue),
	While(Option<Name>, usize),
	/// A `for` of a list literal wants the items of each round.
	For(&'count Count, Wants),
}

/// The condition of a loop, if any, its body, and the join of the values of its `break`s.
type Pass = (Option<Box<LoopTest>>, BlockValue, Option<Way>);

struct LoopTest {
	value: Value,
	binding: Option<LocalId>,
}

fn while_statement<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	binding: Option<Name>,
	condition: usize,
	loop_body: usize,
) -> Checked {
	body.open_scope();
	let pass = repeat(
		checker,
		body,
		&Repetition::While(binding, condition),
		loop_body,
	);
	body.close_scope();
	let (condition, block, _) = pass?;
	let LoopTest { mut value, binding } = *condition?;
	if !value.effects.completes {
		return Some(value.into_statement());
	}
	if checker.gives_turns(body) {
		let span = value.span();
		let mut block = value.into_block();
		block.prepend(checker.turn(span), Effects::NONE);
		value = block.into_value(span);
	}
	let effects = value.effects.then(AN_EFFECT);
	let statement = Statement::While {
		binding,
		condition: value.expression,
		body: block.block,
	};
	Some((statement, effects))
}

fn for_statement<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	source: syntax::For,
	wants: Wants,
) -> Checked {
	let is_parallel = source.parallel.is_some();
	let threads = match &source.parallel {
		Some(arguments) => checker.threads(body, arguments, checker.span(source.iterable))?,
		None => None,
	};
	if (threads.as_ref()).is_some_and(|threads| !threads.effects.completes) {
		return Some(threads?.into_statement());
	}
	body.open_scope();
	let result = checker.count(body, &source).and_then(|iterable| {
		let mut count = match iterable {
			Source::Leaves(value) => return Some(value.into_statement()),
			Source::Count(count) => count,
		};
		if is_parallel {
			checker.share_rounds(body, &mut count, threads)?;
		}
		if wants == Wants::Item {
			checker.count_rounds(body, &count);
		}
		let depth = body.iterations.len();
		body.iterations.extend(count.iteration.take());
		let around = (body.in_rounds, body.is_async);
		if is_parallel {
			(body.in_rounds, body.is_async) = (true, false);
		}
		let pass = repeat(checker, body, &Repetition::For(&count, wants), source.body);
		(body.in_rounds, body.is_async) = around;
		let gives_turns = !is_parallel && checker.gives_turns(body);
		body.iterations.truncate(depth);
		let (_, mut block, _) = pass?;
		if gives_turns {
			let turn = checker.turn(count.counter.range.span());
			block.block.statements.insert(0, turn);
		}
		Some(finish_count(count, block))
	});
	body.close_scope();
	result
}

/// A `for` that adds items to the list literal around it.
pub fn for_items<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	source: syntax::For,
	span: SourceSpan,
) -> Option<Value> {
	if source.parallel.is_some() {
		checker.error(
			codes::PARALLEL_ROUND,
			"The items of a list keep their order: use `std.parallel.map(items, …)`, or `for` without `parallel`",
			span,
		);
		return None;
	}
	let (statement, effects) = for_statement(checker, body, source, Wants::Item)?;
	let block = Block {
		statements: vec![statement],
		result: None,
	};
	Some(Value::new(ExpressionKind::Sequence(block), Type::Void, span).with(None, effects))
}

fn finish_count(count: Box<Count>, mut block: BlockValue) -> (Statement, Effects) {
	let counter = count.counter;
	let mut prefix = count.prefix;
	block.block.statements.splice(..0, count.bindings);
	// Like a `loop`, a range without an end completes only through a `break`.
	let completes =
		!matches!(*counter.range, Range::Direct { end: None, .. }) || block.effects.breaks;
	let span = counter.range.span();
	let statement = Statement::For {
		local: counter.local,
		code_point: counter.code_point,
		range: counter.range,
		body_completes: block.effects.completes,
		body: block.block,
		parallel: count.parallel,
	};
	let effects = counter.effects.then(Effects::effect(false, completes));
	if prefix.is_empty() {
		return (statement, effects);
	}
	prefix.push(statement);
	(statement_block(prefix, span), effects)
}

/// A `loop` used as a statement, which drops its value. It nests like a `while`, one level for
/// its block.
fn loop_statement<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	span: fa_parser::SourceSpan,
	loop_body: usize,
) -> Checked {
	let value = loop_expression(checker, body, loop_body, span, Wants::Discard)?;
	Some((Statement::Expression(value.expression), value.effects))
}

/// A `loop`, as a statement or as a value: `wants` says which. Its value is the join of the
/// values of its `break`s, and without a `break` it never completes.
pub fn loop_expression<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	loop_body: usize,
	span: fa_parser::SourceSpan,
	wants: Wants,
) -> Option<Value> {
	let break_value = match wants {
		Wants::Discard => BreakValue::Dropped,
		wants => BreakValue::Given(wants),
	};
	let repetition = Repetition::Forever(break_value);
	repeat(checker, body, &repetition, loop_body).map(|(_, block, value)| {
		let effects = Effects::effect(false, block.effects.breaks);
		let mut block = block;
		if checker.gives_turns(body) {
			block.block.statements.insert(0, checker.turn(span));
		}
		let kind = ExpressionKind::Loop { body: block.block };
		let value_type = value.map_or(Type::Void, |value| value.value_type());
		let interval = value.and_then(|value| value.interval());
		Value::new(kind, value_type, span).with(interval, effects)
	})
}

/// Rehearse the outermost loop until its facts stabilize. Only the loop decisions
/// survive a rehearsal. Inner loops take part in the same pass, even in a condition.
fn repeat<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	repetition: &Repetition,
	loop_body: usize,
) -> Option<Pass> {
	let outermost = !checker.loops.is_walking();
	if outermost {
		rehearse(checker, body, repetition, loop_body);
	}
	let result = loop_pass(checker, body, repetition, loop_body);
	if outermost {
		// After an error, it can read more: a rehearsal reports nothing, and stops sooner.
		assert!(
			!checker.loops.changed || checker.diagnostics.iter().any(Diagnostic::is_error),
			"the last walk of a loop reads what its last rehearsal read"
		);
		checker.loops.found.clear();
		checker.loops.results.clear();
		checker.loops.watched.clear();
	}
	result
}

fn rehearse<'tree>(
	checker: &mut Checker<'tree>,
	body: &Body<'tree>,
	repetition: &Repetition,
	loop_body: usize,
) {
	let previous = checker.loops.rehearsing.replace(Rehearsal::Loop);
	loop {
		checker.loops.changed = false;
		loop_pass(checker, &mut body.clone(), repetition, loop_body);
		if !checker.loops.changed {
			break;
		}
	}
	checker.loops.rehearsing = previous;
}

impl Repetition<'_> {
	fn break_value(&self) -> BreakValue {
		match self {
			Self::Forever(break_value) => *break_value,
			Self::For(_, Wants::Item) => BreakValue::Unavailable,
			Self::For(count, _) if count.parallel.is_some() => BreakValue::Parallel,
			_ => BreakValue::Refused,
		}
	}

	fn wants(&self) -> Wants {
		match self {
			Self::For(_, wants) => *wants,
			_ => Wants::Discard,
		}
	}

	/// Enter the body and save the other outcome for the exit. Only a written condition warns.
	fn test<'tree>(
		&self,
		checker: &mut Checker<'tree>,
		body: &mut Body<'tree>,
	) -> Option<(Option<Box<LoopTest>>, Facts)> {
		let (condition, enter, exit) = match self {
			Self::While(None, index) => {
				let (condition, enter, exit) = checker.condition(body, *index, ConditionOf::While);
				(
					condition.map(|value| {
						Box::new(LoopTest {
							value,
							binding: None,
						})
					}),
					enter,
					exit,
				)
			}
			Self::While(Some(name), index) => {
				let value = checker.value(body, *index, Wants::Value)?;
				if !value.effects.completes {
					let test = LoopTest {
						value,
						binding: None,
					};
					return Some((Some(Box::new(test)), body.facts.clone()));
				}
				let value = checker.optional_operand(
					value,
					codes::WHILE_NOT_OPTIONAL,
					"is never `none`: `while let` needs an optional value",
					"is always `none`, so this loop never runs",
				)?;
				let Type::Union(union) = value.value_type() else {
					unreachable!()
				};
				let (exit, mut enter) =
					body.facts
						.outcomes(&value.holds(checker, union, Type::None));
				let inner = checker.without_none(value.value_type())?;
				let local = checker.declare(body, *name, LocalKind::Let, Some(inner))?;
				if let Some(range) = Interval::of_type(inner) {
					enter.declare(
						local,
						range,
						Side::within(range),
						matches!(inner, Type::Union(_)),
					);
				}
				(
					Some(Box::new(LoopTest {
						value,
						binding: Some(local),
					})),
					enter,
					exit,
				)
			}
			Self::For(count, _) if matches!(*count.counter.range, Range::Stored(_)) => {
				return Some((None, body.facts.clone()));
			}
			Self::For(
				Count {
					counter:
						Counter {
							local,
							range,
							end: Some(end),
							..
						},
					..
				},
				_,
			) => {
				let maximum = if range.inclusive() { 0 } else { -1 };
				let test = Condition::at_most(body.facts.read(*local)?, *end, maximum);
				let (enter, exit) = body.facts.outcomes(&test);
				(None, enter, exit)
			}
			_ => {
				let mut exit = body.facts.clone();
				exit.never_reached();
				return Some((None, exit));
			}
		};
		body.facts = enter;
		Some((condition, exit))
	}

	/// The last included value leaves the loop. Overflow stops the program, so it
	/// contributes neither to the exit nor to the next round.
	fn advance(&self, checker: &Checker, facts: &mut Facts, exit: &mut Facts) -> Option<()> {
		let Self::For(count, _) = self else {
			return Some(());
		};
		let Counter {
			local,
			code_point,
			range,
			end,
			..
		} = &count.counter;
		if matches!(**range, Range::Stored(_)) {
			// A stored range may finish after any round, including the first.
			exit.join(facts.clone());
		}
		if range.inclusive() || end.is_none() {
			let limit = end.unwrap_or_else(|| {
				Side::within(Interval::exact(checker.target.integer_bounds().1))
			});
			let more = Condition::at_most(facts.read(*local)?, limit, -1);
			let (back, last) = facts.outcomes(&more);
			*facts = back;
			if range.inclusive() {
				exit.join(last);
			}
		}
		let current = facts.read(*local)?;
		if let Some(point) = code_point {
			// A code point consumes one or two units but never crosses the end.
			let width = facts.read(*point)?.interval;
			let next = Interval {
				minimum: current.interval.minimum + width.minimum,
				maximum: current.interval.maximum + width.maximum,
			};
			facts.assign(*local, Side::within(next));
			facts.learn(Bound {
				left: facts.read(*local)?,
				right: (*end)?,
				maximum: 0.into(),
			});
			return Some(());
		}
		facts.assign(*local, current.plus(1));
		Some(())
	}
}

fn loop_pass<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	repetition: &Repetition,
	loop_body: usize,
) -> Option<Pass> {
	let site = (checker.modules.turn(), loop_body);
	let found = checker.loops.found.entry(site).or_default();
	found.apply(&mut body.facts);
	let first = body.locals.len();
	// The places that the loop declares are new ones at each round.
	let watched = checker.loops.watched.iter();
	let watched = watched.filter(|write| body.local(write.source).is_some());
	body.watch_writes(&watched.cloned().collect::<Vec<_>>(), true);
	if checker.gives_turns(body) {
		// Nothing written there changes anything, so the messages find an empty text.
		let mut round = checker.span(loop_body);
		round.end = round.start;
		checker.waited(body, round)?;
	}
	let start = body.facts.clone();
	let (condition, mut exit) = repetition.test(checker, body)?;
	if condition
		.as_ref()
		.is_some_and(|test| !test.value.effects.completes)
	{
		let empty = BlockValue::empty();
		return Some((condition, empty, None));
	}
	let skipped = match repetition {
		Repetition::For(count, _) => run_steps(checker, body, count)?,
		_ => None,
	};
	// A jump in the condition belongs to the enclosing loop.
	let destination = checker
		.loops
		.results
		.remove(&site)
		.filter(|_| !checker.loops.is_rehearsal());
	let enclosing = body
		.jumps
		.replace(Jumps::new(repetition.break_value(), destination));
	let block = block(checker, body, loop_body, repetition.wants());
	let jumps = std::mem::replace(&mut body.jumps, enclosing)?;
	body.rejoin(jumps.continues);
	body.rejoin(skipped.clone());
	checker.locals_end(body, first, checker.span(loop_body))?;
	repetition.advance(checker, &mut body.facts, &mut exit)?;
	let back = std::mem::replace(&mut body.facts, exit);
	body.rejoin(jumps.breaks);
	body.rejoin(skipped);
	checker.locals_end(body, first, checker.span(loop_body))?;
	let found = checker.loops.found.get_mut(&site)?;
	checker.loops.changed |= found.update(&start, &back);
	if checker.loops.is_rehearsal()
		&& let Some(value) = jumps.value
		&& checker.types.has_object_choice(value.value_type())
	{
		checker.loops.results.insert(site, value.value_type());
	}
	Some((condition, block?, jumps.value))
}

/// The functions of an iterator run at each round, before the body. Returns what is known when one
/// of its steps keeps the item from the body, or ends the loop.
fn run_steps<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	count: &Count,
) -> Option<Option<Facts>> {
	let Some((source, stages)) = &count.stages else {
		return Some(None);
	};
	let mut skipped = body.facts.clone();
	checker.run_stages(body, source, stages, count.counter.range.span())?;
	skipped.join(body.facts.clone());
	Some(stages.skips().then_some(skipped))
}

const AN_EFFECT: Effects = Effects::effect(false, true);

fn declaration<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	kind: LocalKind,
	name: Name,
	type_expression: Option<usize>,
	value: Option<usize>,
) -> Checked {
	let text = checker.text(name);
	let keyword = match kind {
		LocalKind::Let => "let",
		LocalKind::State => "state",
		_ => "mutable",
	};
	let written = type_expression.map(|written| checker.written_in(body, written, false));
	let wants = match written {
		Some(Some(written)) => Wants::Type(written),
		_ => Wants::Value,
	};
	let value_index = value;
	let value = match value {
		_ if matches!(written, Some(None))
			&& type_expression
				.is_some_and(|ty| !syntax::function_generics(checker.tree, ty).is_empty()) =>
		{
			None
		}
		Some(value) if checker.declares_lambda(name, value) => None,
		Some(value) => checker.tail(body, value, wants),
		None => {
			let span = name.span();
			checker.error(
				codes::NO_INITIALIZER,
				format!("`{keyword} {text}` needs a value: write `{keyword} {text} = …`"),
				span,
			);
			None
		}
	};
	if value.as_ref().is_some_and(|value| !value.effects.completes) {
		let local = checker.declare(
			body,
			name,
			kind,
			Some(written.flatten().unwrap_or(Type::Never)),
		)?;
		body.mark_read(local);
		return Some(value?.into_statement());
	}
	if let (Some(index), Some(value)) = (value_index, &value) {
		checker.written_twice(written, index, value);
	}
	let (subject, example) = (
		format!("`{text}`"),
		format!("{keyword} {text}: Integer? = none"),
	);
	let value = value.and_then(|value| checker.named(value, written, &subject, &example));
	let local = checker.declare(body, name, kind, value.as_ref().map(|(_, named)| *named))?;
	let (value, _) = value?;
	Some(initialize(checker, body, local, value, written.flatten()))
}

/// Gives a declared local its first value. `written` is the type written in the source, if any.
pub fn initialize(
	checker: &Checker,
	body: &mut Body,
	local: LocalId,
	value: Value,
	written: Option<Type>,
) -> (Statement, Effects) {
	Code::bind(body, &checker.types, local, &value.expression);
	checker.hold_task(body, local, &value.expression);
	if body
		.local(local)
		.is_some_and(|state| state.kind == LocalKind::Let)
	{
		if body.local(local).and_then(|state| state.value_type) == Some(value.value_type()) {
			body.literal_parts.remember(local, &value.expression);
		}
		let literal = match &value.expression.kind {
			ExpressionKind::String(text) => Some(text.as_str().into()),
			ExpressionKind::Local(source) => body
				.local(*source)
				.and_then(|state| state.literal_string.clone()),
			_ => None,
		};
		let float = value.known_float(Some(body));
		let field = checker.worker_field(body, &value.expression);
		let state = &mut body.locals[local.0 as usize];
		state.literal_string = literal;
		state.literal_float = float;
		state.from_field = field;
		state.discriminant = value.discriminant.clone();
	} else if body.local(local).is_some_and(|s| s.kind.is_mutable()) {
		checker.store_fields(body, local, &mut Vec::new(), &value.expression);
	}
	// the interval comes from the value, with its own type, until a write replaces it; a written
	// union type starts with an unknown position, as the declared value has that type
	if let Some(place) = body.local(local).and_then(|state| state.value_type)
		&& let Some(range) = checker.fact_range(place)
	{
		let side = match written {
			Some(Type::Union(_)) => Side::within(range),
			_ => value.saved(checker, &mut body.facts, place),
		};
		body.facts
			.declare(local, range, side, matches!(place, Type::Union(_)));
	}
	let effects = value.effects.then(AN_EFFECT);
	(
		Statement::Declare {
			local,
			value: value.expression,
		},
		effects,
	)
}

impl<'tree> Checker<'tree> {
	/// `let name = (value) => …`: only `function` declares a function by its body.
	pub fn declares_lambda(&mut self, name: Name, value: usize) -> bool {
		let is_lambda = syntax::lambda(self.tree, value);
		if is_lambda {
			let text = self.text(name);
			self.error(
				codes::LAMBDA_DECLARATION,
				format!("Declare this function with `function {text} = …`"),
				name.span(),
			);
		}
		is_lambda
	}

	/// The type that a value gives to a name, a local, a field or an item of a tuple: the written
	/// type, which may be wider, or else the type of the value. A value without type (`Void`), a
	/// `none` without a written type and a written type with an error give none. `example` shows
	/// where `subject` writes its type.
	pub fn named(
		&mut self,
		value: Value,
		written: Option<Option<Type>>,
		subject: &str,
		example: &str,
	) -> Option<(Value, Type)> {
		let named = self.named_type(value.value_type(), value.span(), written, subject, example)?;
		Some((value, named))
	}

	/// The same for a value of the type `given`.
	pub fn named_type(
		&mut self,
		given: Type,
		span: SourceSpan,
		written: Option<Option<Type>>,
		subject: &str,
		example: &str,
	) -> Option<Type> {
		if given == Type::Void && written != Some(None) {
			self.error(
				codes::VOID_VALUE,
				"This expression gives no value: there is nothing to declare",
				span,
			);
			return None;
		}
		if given == Type::None && written.is_none() {
			self.error(
				codes::NO_TYPE,
				format!("`none` gives no type to {subject}: write the type, like `{example}`"),
				span,
			);
			return None;
		}
		match written {
			Some(written) => written,
			None => match self.inferred_type(given, span)? {
				Type::Tagged(id) => Some(self.types.tagged(id).union),
				other => Some(other),
			},
		}
	}
}

/// The place receives the value of this parameter.
pub(crate) fn place_written<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	place: usize,
	parameter: LocalId,
) -> Option<BlockValue> {
	let mut value = checker.local_value(body, parameter, checker.span(place))?;
	value.expression.wrap(ExpressionKind::Copy);
	let given = Given::Value(Box::new(value));
	let (statement, effects) = assignment(checker, body, place, place, None, given, None)?;
	let mut block = BlockValue::empty();
	block.block.statements.push(statement);
	block.effects = effects;
	Some(block)
}

/// What an assignment stores.
enum Given {
	Code(usize),
	Value(Box<Value>),
}

/// A change of a mutable property goes to the place that it stands for.
fn assignment<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	target: usize,
	operator: Option<CompoundOperator>,
	value: Given,
	prefix: Option<SourceSpan>,
) -> Checked {
	let known = body.changed_properties.len();
	let assigned = assigned(checker, body, index, target, operator, value, prefix);
	if body.changed_properties.len() == known {
		return assigned;
	}
	with_places_set(checker, body, assigned?, (known, checker.span(index)))
}

/// An assignment, then the new values of the properties that it changed.
fn with_places_set<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	(statement, effects): (Statement, Effects),
	(known, span): (usize, SourceSpan),
) -> Checked {
	if let Statement::Assign { local, path, value } = &statement
		&& path.is_empty()
		&& body.changed_properties[known..] == [*local]
	{
		body.changed_properties.truncate(known);
		let value = Value::new(value.kind.clone(), value.value_type, value.span);
		let set = checker.set_property(body, *local, value, span)?;
		return Some((Statement::Expression(set.expression), effects));
	}
	let mut statements = vec![statement];
	statements.extend(checker.set_changed(body, known, span)?);
	Some((statement_block(statements, span), effects))
}

fn assigned<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	target: usize,
	operator: Option<CompoundOperator>,
	value: Given,
	prefix: Option<SourceSpan>,
) -> Checked {
	body.selecting(|body, _| {
		let is_update = operator == Some(CompoundOperator::Update);
		let mut declarations = Vec::new();
		let place = assigned_place(checker, body, target, operator, &mut declarations);
		if let Some(assigned) = checker.relations.assigned.take() {
			let value = match value {
				Given::Code(value) if operator.is_none() => Some(value),
				_ => None,
			};
			return checker.assign_side(body, *assigned, value, checker.span(target));
		}
		if let Some(destination) = &place
			&& let Some(variadic) = body.access.variadic
		{
			let (root, paths) =
				body.expand_paths(&checker.types, destination.local, &destination.path);
			if root == variadic
				&& paths
					.iter()
					.any(|path| matches!(path.as_slice(), [PathStep::Index(..)]))
			{
				checker.variadic_write(checker.span(target));
			}
		}
		// Each index has already checked the place that it selects from.
		let mark = body.written();
		let effects = place
			.as_ref()
			.and_then(|place| place.read.as_ref())
			.map_or(Effects::NONE, |read| read.effects);
		if !effects.completes {
			return Some(place?.read?.into_statement());
		}
		let span = checker.span(index);
		let needs_failure = prefix.filter(|_| matches!(body.cover, Some(Cover::Try(Type::Never))));
		if let Some(prefix) = needs_failure
			&& place.is_some()
			&& (operator.is_none() || is_update)
		{
			checker.misplaced_store_try(prefix);
			return None;
		}
		let (statement, assigned) = if is_update && let Given::Code(value) = value {
			update(checker, body, place?, value, (span, mark))?
		} else {
			assign_value(
				checker,
				body,
				place,
				(target, mark),
				operator,
				value,
				needs_failure,
			)?
		};
		let effects = effects.then(assigned);
		if declarations.is_empty() {
			return Some((statement, effects));
		}
		declarations.push(statement);
		Some((statement_block(declarations, span), effects))
	})
}

/// A proof belongs to the place read before the rest of the assignment.
fn check_target(
	checker: &mut Checker,
	body: &Body,
	(local, path): (LocalId, &[PathStep]),
	mark: usize,
	span: SourceSpan,
) -> Option<()> {
	if body.invalidated(&checker.types, mark, local, path, false) {
		checker.error(
			codes::CONFLICTING_CHANGE,
			"The assigned value changes the target before the store, or waits while other tasks can change it. Put this value in a `let` first",
			span,
		);
		return None;
	}
	Some(())
}

fn statement_block(statements: Vec<Statement>, span: SourceSpan) -> Statement {
	Statement::Expression(Expression {
		kind: ExpressionKind::Sequence(Block {
			statements,
			result: None,
		}),
		value_type: Type::Void,
		span,
	})
}

fn assign_value<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	mut place: Option<AssignedPlace>,
	(target, mark): (usize, usize),
	operator: Option<CompoundOperator>,
	value: Given,
	needs_failure: Option<SourceSpan>,
) -> Checked {
	let wants = place
		.as_ref()
		.map_or(Wants::Value, |place| Wants::Type(place.value_type));
	let value = match (operator.map(arithmetic_operator), value) {
		(_, Given::Value(value)) => checker.typed(body, *value, wants, false),
		(None, Given::Code(value)) => checker.value(body, value, wants),
		(Some(operator), Given::Code(value)) => {
			// `a += b` reads `a` before `b`.
			let current = place.as_mut().and_then(|place| {
				let span = checker.span(target);
				let read = place.read.take();
				read.or_else(|| checker.local_value(body, place.local, span))
			});
			let right = checker.value(
				body,
				value,
				checker.key_set_wants(value, wants, checker.numeric_operand(wants)),
			)?;
			let current = current?;
			let result = if let Some(prefix) = needs_failure {
				checker.try_operator(body, prefix, |checker, body| {
					checker.binary(body, operator, current, right, wants)
				})?
			} else {
				checker.binary(body, operator, current, right, wants)?
			};
			checker.typed(body, result, wants, false)
		}
	};
	let AssignedPlace {
		local,
		path,
		value_type: _,
		read,
		map_key,
	} = place?;
	if map_key.is_some()
		|| !path.is_empty()
		|| body.facts.references.contains(local)
		// `text += value` holds the text, but a number is already loaded.
		|| operator.is_some() && !checker.loaded(body.local(local)?.value_type?)
	{
		check_target(checker, body, (local, &path), mark, checker.span(target))?;
	}
	if let Some(key) = map_key {
		let map = read?;
		let span = checker.span(target);
		checker.check_view_write(body, local, &path, span)?;
		checker.table_write(
			body,
			local,
			&path,
			map.value_type(),
			span,
			Change::Table {
				key: Index::keyed(&key),
				removed: false,
			},
		)?;
		return Some(checker.map_put(map, key, value?, span).into_statement());
	}
	if value.as_ref().is_some_and(|value| !value.effects.completes) {
		return Some(value?.into_statement());
	}
	checker.check_write(body, local, &path, checker.span(target))?;
	// A root assignment updates the local itself. Below it, update only the affected fields.
	if path.is_empty() {
		// A union position determines which patterns are possible. A failed store
		// must leave every position possible on the next round of a loop.
		let value_type = body.local(local)?.value_type?;
		let side = match &value {
			Some(value) => value.saved(checker, &mut body.facts, value_type),
			None if matches!(value_type, Type::Union(_)) => {
				Side::within(Interval::of_type(value_type)?)
			}
			None => return None,
		};
		body.facts.assign(local, side);
		checker.sync_aliases(body, local, value.as_ref());
		if let Some(value) = &value {
			checker.hold_task(body, local, &value.expression);
		}
	}
	checker.change_fields(
		body,
		local,
		&path,
		FieldChange::Store(value.as_ref()),
		checker.span(target),
	);
	let value = value?;
	let span = checker.span(target);
	checker.write_start(body, local, &path, value.value_type());
	let effects = value.effects.then(AN_EFFECT);
	let mut ended = Vec::new();
	let collection = (value.value_type(), span);
	checker.end_all_links(body, (local, &path), collection, &mut ended)?;
	let assign = Statement::Assign {
		local,
		path,
		value: value.expression,
	};
	Some((with_links_ended(assign, ended, span), effects))
}

/// The elements of a collection that an assignment replaces keep no link.
fn with_links_ended(assign: Statement, mut ended: Vec<Statement>, span: SourceSpan) -> Statement {
	if ended.is_empty() {
		return assign;
	}
	ended.insert(0, assign);
	statement_block(ended, span)
}

/// `target .= { field = value, … }`: each value checked as in a literal of the type of the
/// target and held in an unnamed local, then each field assigned in the written order, as
/// `target.field = value` assigns it.
fn update<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	place: AssignedPlace,
	value: usize,
	(span, mark): (SourceSpan, usize),
) -> Checked {
	// the parser refuses any other right side
	let View::Object(members) = syntax::view(checker.tree, value) else {
		return None;
	};
	let Type::Object(object) = place.value_type else {
		unreachable!("an update requires an object")
	};
	checker.nested(span, 1, |checker| {
		let fields = checker.updated_fields(body, object, members)?;
		if !place.path.is_empty() || body.facts.references.contains(place.local) {
			check_target(checker, body, (place.local, &place.path), mark, span)?;
		}
		if fields
			.last()
			.is_some_and(|(_, value)| !value.effects.completes)
		{
			let effects = fields
				.iter()
				.fold(Effects::NONE, |e, (_, v)| e.then(v.effects));
			let prefix = fields.into_iter().map(|(_, value)| value.expression);
			return Some(Value::stopped_operands(prefix, effects, span).into_statement());
		}
		let paths: Vec<_> = fields
			.iter()
			.map(|(position, value)| {
				let step = checker.writable_field(Type::Object(object), *position, value.span())?;
				let mut path = place.path.clone();
				path.push(step);
				checker.check_write(body, place.local, &path, value.span())?;
				checker.change_fields(
					body,
					place.local,
					&path,
					FieldChange::Store(Some(value)),
					value.span(),
				);
				checker.write_start(body, place.local, &path, value.value_type());
				Some(path)
			})
			.collect();
		let paths: Vec<_> = paths.into_iter().collect::<Option<_>>()?;
		let mut statements = Vec::with_capacity(2 * fields.len());
		let mut assignments = Vec::with_capacity(fields.len());
		let mut effects = Effects::NONE;
		for ((position, value), path) in fields.into_iter().zip(paths) {
			let value_type = checker.types.fields(object)[position].value_type;
			let value_span = value.span();
			let held = body.temporary(value_span, value_type)?;
			let (declaration, declared) = initialize(checker, body, held, value, None);
			statements.push(declaration);
			effects = effects.then(declared);
			let collection = (value_type, value_span);
			checker.end_all_links(body, (place.local, &path), collection, &mut assignments)?;
			assignments.push(Statement::Assign {
				local: place.local,
				path,
				value: Expression {
					kind: ExpressionKind::Local(held),
					value_type,
					span: value_span,
				},
			});
		}
		statements.append(&mut assignments);
		Some((statement_block(statements, span), effects))
	})
}

/// What an assignment changes: a `mutable` local, or a field or item below one.
struct AssignedPlace {
	local: LocalId,
	path: FieldPath,
	value_type: Type,
	/// A compound assignment reads the place before evaluating its right side.
	read: Option<Value>,
	/// A plain store through the last map index adds or replaces an entry.
	map_key: Option<Value>,
}

/// The operation of `a op= b`. `.=` is an update, which `assignment` checks first.
fn arithmetic_operator(operator: CompoundOperator) -> ArithmeticOperator {
	match operator {
		CompoundOperator::Add => ArithmeticOperator::Add,
		CompoundOperator::Subtract => ArithmeticOperator::Subtract,
		CompoundOperator::Multiply => ArithmeticOperator::Multiply,
		CompoundOperator::IntegerDivide => ArithmeticOperator::FloorDivide,
		CompoundOperator::Remainder => ArithmeticOperator::FloorRemainder,
		CompoundOperator::Power => ArithmeticOperator::Power,
		CompoundOperator::Divide => ArithmeticOperator::Divide,
		CompoundOperator::Update => unreachable!("`.=` is an update"),
	}
}

const IMMUTABLE_TEXT: &str = "A string is immutable: assign a new string instead";

/// A string field or array item can be replaced, but its code units cannot.
/// Reject the write before checking the bounds of a read that cannot happen.
fn assignment_read<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	target: usize,
	plain: bool,
) -> Option<(Value, Option<Value>)> {
	let span = checker.span(target);
	let View::Index {
		target: sequence,
		index,
	} = syntax::view(checker.tree, target)
	else {
		let field = match syntax::view(checker.tree, syntax::ungrouped(checker.tree, target)) {
			View::Access(operands) => operands.last().map(|&name| checker.span(name)),
			_ => None,
		};
		let saved = std::mem::replace(&mut body.assigned_field, field);
		let value = checker.value(body, target, Wants::Operand);
		body.assigned_field = saved;
		return Some((value?, None));
	};
	checker.nested(span, 1, |checker| {
		let value = checker.value(body, sequence, Wants::Operand)?;
		if checker.types.accepts(Type::String, value.value_type()) {
			checker.error(codes::NOT_MUTABLE, IMMUTABLE_TEXT, span);
			return None;
		}
		if plain
			&& let Type::Table(id) = value.value_type()
			&& let Some((key, _)) = checker.types.map_pair(id)
		{
			let mark = body.written();
			let key = checker.value(body, index, Wants::Type(key))?;
			if let Some((local, path)) = optional_place(&value.expression)
				&& body.invalidated(&checker.types, mark, local, &path, false)
			{
				checker.changing_index(checker.span(index));
				return None;
			}
			return Some((value, Some(key)));
		}
		Some((checker.item_of(body, value, index, span, true)?, None))
	})
}

/// The place that an assignment changes: a `mutable` local, or a field or item below one, since
/// immutability is deep. An update assigns fields of its target. A local without type is
/// silent.
fn assigned_place<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	target: usize,
	operator: Option<CompoundOperator>,
	declarations: &mut Vec<Statement>,
) -> Option<AssignedPlace> {
	let is_update = operator == Some(CompoundOperator::Update);
	let span = checker.span(target);
	let root = syntax::place_root(checker.tree, target);
	let mut is_field = is_update || root != syntax::ungrouped(checker.tree, target);
	let name = match syntax::view(checker.tree, root) {
		View::Name(name) => checker.text(name),
		View::Invalid => return None,
		View::SafeAccess { .. } => {
			checker.error(
				codes::NOT_MUTABLE,
				"`?.` gives a value, not a place: test the value with `is not none`, then assign through `.`",
				span,
			);
			return None;
		}
		_ => {
			checker.error(
				codes::NOT_MUTABLE,
				"Only a variable, a field or an item can be assigned. Name the place with `use` first",
				span,
			);
			return None;
		}
	};
	let mut global = checker.global_named(body, name);
	if body.lookup(name).is_none() {
		let mut path = target;
		while path != root {
			match syntax::view(checker.tree, path) {
				View::Index { target, .. } => path = target,
				View::Access(operands) => {
					if let Some((Reference::Value(declaration), len)) =
						checker.qualified(Some(body), operands)?
					{
						global = Some(declaration);
						is_field = is_update || path != target || len < operands.len();
						break;
					}
					path = operands[0];
				}
				_ => break,
			}
		}
	}
	let local = if let Some(local) = body.lookup(name) {
		local
	} else if let Some(global) = global {
		checker.module_place(body, global, span)?
	} else {
		if checker.function_named(name).is_some() {
			checker.error(
				codes::NOT_MUTABLE,
				format!("`{name}` is a function: it can't be assigned"),
				span,
			);
		} else if checker.constant_named(name).is_some() {
			let message = format!(
				"`{name}` is computed while compiling, so it can't change: declare it with `mutable`"
			);
			checker.error(codes::NOT_MUTABLE, message, span);
		} else {
			checker.unknown_name(body, name, span);
		}
		return None;
	};
	if body.facts.references.contains(local) {
		body.mark_read(local);
		checker.check_reference(body, local, span)?;
	}
	// The collection keeps what the code writes in its item.
	if body.local(local)?.item_of.is_some() {
		body.mark_read(local);
	}
	if !is_field && body.facts.references.is_view(local) {
		checker.error(
			codes::VIEW_WRITE,
			"A slice cannot be replaced. Write individual items or use `reuse`",
			span,
		);
		return None;
	}
	let value_type = checker.reference_destination(body, local, span)?;
	let state = body.local(local)?;
	// An alias of the whole parameter replaces it too.
	let (root, paths) = body.expand_paths(&checker.types, local, &[]);
	if !is_field
		&& paths.iter().any(Vec::is_empty)
		&& (body.is_parameter(root) || body.access.requirement(root).is_some())
		&& body.access.interface.dependent(root.0 as usize).is_none()
	{
		let message = format!(
			"`{}` is a parameter. Assign its fields or declare a local mutable value",
			body.local(root)?.name
		);
		checker.error(codes::PARAMETER_ASSIGNMENT, message, span);
		return None;
	}
	if state.capture_from.is_some() && !state.kind.is_mutable() {
		checker.error(
			codes::CAPTURE_WRITE,
			format!("The captured value `{name}` is immutable"),
			span,
		);
		return None;
	}
	if is_field && value_type != Type::String && body.access.missing_mutation(&checker.types, local)
	{
		checker.error(
			codes::MUTATION_NOT_DECLARED,
			format!("Declare the write to `{name}` with `mutates`"),
			span,
		);
		return None;
	}
	if is_field && matches!(value_type, Type::Cell(_)) {
		let message = checker.closed_contents(value_type);
		checker.error(codes::NOT_MUTABLE, message, span);
		return None;
	}
	let indexed = matches!(syntax::view(checker.tree, target), View::Index { .. });
	if indexed && checker.types.accepts(Type::String, value_type) {
		checker.error(codes::NOT_MUTABLE, IMMUTABLE_TEXT, span);
		return None;
	}
	let (code, message) = match (state.kind, is_field) {
		(LocalKind::ReadOnlyModule(declaration), _) => {
			return checker.refuse_module_write(declaration, span);
		}
		(LocalKind::Mutable | LocalKind::State | LocalKind::Property, false) => {
			return Some(AssignedPlace {
				local,
				path: Vec::new(),
				value_type,
				read: None,
				map_key: None,
			});
		}
		(LocalKind::Mutable | LocalKind::State | LocalKind::Property, true) => {
			let (mut read, map_key) = assignment_read(checker, body, target, operator.is_none())?;
			let path = if read.effects.completes {
				if is_update {
					read = checker.object_of(read, ".=")?.0;
				}
				checker.writable_path(body, &mut read.expression, declarations)?
			} else {
				Vec::new()
			};
			let value_type = if map_key.is_some()
				&& let Type::Table(id) = read.value_type()
			{
				checker.types.map_pair(id)?.1
			} else if is_update {
				read.value_type()
			} else {
				checker.field_type(&path).unwrap_or(read.value_type())
			};
			return Some(AssignedPlace {
				local,
				path,
				value_type,
				read: Some(read),
				map_key,
			});
		}
		(LocalKind::Derived, _) => (
			codes::NOT_MUTABLE,
			format!("`{name}` is computed: change the values that it reads"),
		),
		(LocalKind::Let | LocalKind::Binding, false) => (
			codes::NOT_MUTABLE,
			format!(
				"`{name}` is declared with `let`, so it can't change: declare it with `mutable`"
			),
		),
		(LocalKind::Parameter, false) => (
			codes::NOT_MUTABLE,
			format!("`{name}` is a parameter, which can't be assigned: declare a `mutable` copy"),
		),
		(LocalKind::Let | LocalKind::Binding, true) => (
			codes::IMMUTABLE_FIELD,
			format!(
				"`{name}` is declared with `let`, so its fields can't change either: declare it with `mutable`"
			),
		),
		(LocalKind::Parameter, true) => (
			codes::IMMUTABLE_FIELD,
			format!(
				"`{name}` is a parameter, whose fields can't be assigned: declare a `mutable` copy"
			),
		),
	};
	checker.error(code, message, span);
	None
}

/// `break`, with or without a value, leaves the innermost loop: a `loop` used as a value
/// takes its value.
fn break_statement<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	span: fa_parser::SourceSpan,
	value: Option<usize>,
) -> Checked {
	let break_value = innermost_loop(checker, body, span, "break")?;
	if break_value == BreakValue::Parallel {
		checker.stays_in_round(body, "`break`", span)?;
	}
	if value.is_some_and(|value| is_label(checker, body, value)) {
		checker.error(
			codes::LABELED_BREAK,
			"Loops have no labels: `break` leaves the innermost loop. To leave several loops, put them in a function and `return`",
			span,
		);
		return None;
	}
	let value = match (value, break_value) {
		(Some(_), BreakValue::Refused) => {
			checker.error(
				codes::BREAK_VALUE_OUTSIDE_LOOP_VALUE,
				"A `for` or a `while` has no value, so its `break` takes none: remove the value, or use a `loop`",
				span,
			);
			return None;
		}
		(Some(value), BreakValue::Dropped) => {
			let value = checker.value(body, value, Wants::Discard)?;
			if !value.effects.completes {
				return Some(value.into_statement());
			}
			checker.warning(
				codes::DROPPED_BREAK_VALUE,
				"This `loop` is a statement, so the value of its `break` is dropped: use the loop as a value, or remove the value",
				value.span(),
			);
			Some(value)
		}
		(Some(value), BreakValue::Given(wants)) => {
			let value = checker.value(body, value, wants)?;
			if !value.effects.completes {
				return Some(value.into_statement());
			}
			checker.keep_fresh(body, &value.expression);
			let jumps = body.jumps.as_mut()?;
			let way = Way::of_value(&value);
			jumps.value = Some(match jumps.value {
				Some(joined) => checker.join(joined, way, wants)?,
				None => way,
			});
			Some(if let Some(dest) = jumps.destination {
				checker.record_store(body, value, dest)?
			} else {
				value
			})
		}
		(None, BreakValue::Given(_)) => {
			checker.error(
				codes::BREAK_WITHOUT_VALUE,
				"This `loop` is used as a value, so its `break` gives one: write the value after `break`",
				span,
			);
			return None;
		}
		(None, _) => None,
		(Some(_), BreakValue::Unavailable | BreakValue::Unrolled | BreakValue::Parallel) => {
			return None;
		}
	};
	let jumps = body.jumps.as_mut()?;
	gather(&mut jumps.breaks, body.facts.clone());
	body.facts.never_reached();
	let effects = value.as_ref().map_or(Effects::NONE, |value| value.effects);
	let statement = Statement::Break(value.map(|value| value.expression));
	Some((statement, effects.then(Effects::effect(true, false))))
}

/// `continue` starts the next round of the innermost loop.
fn continue_statement<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	span: fa_parser::SourceSpan,
) -> Checked {
	innermost_loop(checker, body, span, "continue")?;
	let jumps = body.jumps.as_mut()?;
	gather(&mut jumps.continues, body.facts.clone());
	body.facts.never_reached();
	Some((Statement::Continue, Effects::effect(false, false)))
}

/// What a `break` of the innermost loop does with a value, or an error outside a loop.
fn innermost_loop(
	checker: &mut Checker,
	body: &Body,
	span: fa_parser::SourceSpan,
	keyword: &str,
) -> Option<BreakValue> {
	let break_value = body.jumps.as_ref().map(|jumps| jumps.break_value);
	if break_value.is_none() {
		checker.error(
			codes::OUTSIDE_LOOP,
			format!("`{keyword}` is only valid inside a loop: use `return` to leave a function"),
			span,
		);
	}
	let left = match break_value {
		Some(BreakValue::Unavailable) => "the `for` of a list: choose its items with an `if`",
		Some(BreakValue::Unrolled) => "an `@for`, which only repeats its code: write an `@if`",
		_ => return break_value,
	};
	let message = format!("`{keyword}` can't leave {left}");
	checker.error(codes::OUTSIDE_LOOP, message, span);
	None
}

/// Whether the name after `break` names nothing that is a value: then it is a label.
fn is_label(checker: &Checker, body: &Body, index: usize) -> bool {
	let View::Name(name) = syntax::view(checker.tree, index) else {
		return false;
	};
	let text = checker.text(name);
	body.lookup(text).is_none()
		&& checker.function_named(text).is_none()
		&& checker.top_level_value(text).is_none()
		&& crate::check::prelude_level(text).is_none()
}

/// `assert condition`: it stops the program when its condition is false, so the code after it
/// knows the condition true.
fn assertion<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	span: fa_parser::SourceSpan,
	condition: usize,
) -> Checked {
	let text = checker.tree.text(condition).to_owned();
	let (condition, when_true, _) = checker.condition(body, condition, ConditionOf::Assert);
	body.facts = when_true;
	let condition = condition?;
	if !condition.effects.completes {
		return Some(condition.into_statement());
	}
	let effects = condition.effects.then(AN_EFFECT);
	let statement = Statement::Assert {
		text,
		condition: condition.expression,
		span,
	};
	Some((statement, effects))
}

fn return_statement<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	span: fa_parser::SourceSpan,
	value: Option<usize>,
) -> Checked {
	let wants = match body.return_rule {
		ReturnRule::Written(expected) if expected.has_values() => Wants::Result(expected),
		_ => Wants::Value,
	};
	let checked = value.map(|value| checker.value(body, value, wants));
	checker.stays_in_round(body, "`return`", span)?;
	// a function with a result proves its guarantees at the value returned
	if value.is_none() && wants == Wants::Value {
		checker.prove_guarantees(body, None, span);
	}
	body.facts.never_reached();
	let leaves = Effects::effect(false, false);
	match (body.return_rule, checked) {
		(
			ReturnRule::TopLevel
			| ReturnRule::Initializer
			| ReturnRule::FieldDefault
			| ReturnRule::Constant
			| ReturnRule::Derived
			| ReturnRule::Property
			| ReturnRule::Component,
			_,
		) => {
			checker.error(
				codes::RETURN_OUTSIDE_FUNCTION,
				"`return` is only valid in a function",
				span,
			);
			None
		}
		(_, Some(Some(value))) if !value.effects.completes => Some(value.into_statement()),
		(ReturnRule::NotWritten, Some(_)) => {
			checker.error(
				codes::RETURN_WITHOUT_TYPE,
				"This function has no result type, so `return` gives no value: write the result type, like `(…): Integer =>`",
				span,
			);
			None
		}
		(ReturnRule::Written(Type::Never), _) => {
			checker.error(
				codes::NEVER_COMPLETES,
				"This `return` leaves a function of type `Never`, which always stops the program or loops forever: remove it, or change the result type",
				span,
			);
			None
		}
		(ReturnRule::Watch, None) => {
			let none = checker.no_cleanup(body, span)?.expression;
			Some((Statement::Return(Some(none)), leaves))
		}
		(ReturnRule::Watch, Some(_)) => {
			checker.error(
				codes::TYPE_MISMATCH,
				"A `watch` or a `mount` block gives no value: end it with `return`, or with a lambda that cleans up",
				span,
			);
			None
		}
		(ReturnRule::NotWritten, None) => {
			body.bare_return.get_or_insert(span);
			Some((Statement::Return(None), leaves))
		}
		(ReturnRule::Written(Type::Void), None) => Some((Statement::Return(None), leaves)),
		(ReturnRule::Written(expected), None) => {
			checker.error(
				codes::MISSING_RESULT,
				format!(
					"This function gives {}: write the value after `return`",
					checker.describe(expected)
				),
				span,
			);
			None
		}
		(ReturnRule::Written(Type::Void), Some(Some(value))) => {
			checker.error(
				codes::TYPE_MISMATCH,
				"This function gives no value: remove the value after `return`",
				value.span(),
			);
			None
		}
		(ReturnRule::Written(_), Some(value)) => {
			let value = value?;
			body.returns_received |= !checker.is_fresh(body, &value.expression);
			let effects = value.effects.then(leaves);
			Some((Statement::Return(Some(value.expression)), effects))
		}
	}
}
