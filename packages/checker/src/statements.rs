//! Statements and blocks: declarations, assignments, loops, `return`, `assert`, and the code
//! that never completes, which is checked and then left out.

use fa_parser::Name;
use fa_parser::nodes::CompoundOperator;

use crate::check::{Checker, checked_body};
use crate::checked::{
	ArithmeticOperator, Block, Body as CheckedBody, IntegerBase, LocalId, Range, Statement, Type,
};
use crate::codes;
use crate::expressions::{BlockValue, ConditionOf, Effects, Value, Wants};
use crate::facts::{Condition, Facts, Side};
use crate::intervals::Interval;
use crate::scopes::{Body, Jumps, LocalKind, ReturnRule, gather};
use crate::syntax::{self, View, later};

/// A checked statement, and what running it may do.
type Checked = Option<(Statement, Effects)>;

/// The top-level statements of the file, without its functions.
pub fn top_level<'tree>(checker: &mut Checker<'tree>, statements: &[usize]) -> Option<CheckedBody> {
	let statements: Vec<usize> = statements
		.iter()
		.copied()
		.filter(|&statement| {
			!matches!(syntax::view(checker.tree, statement), View::Function { .. })
		})
		.collect();
	let mut body = Body::new(ReturnRule::TopLevel);
	let block = statements_of(checker, &mut body, &statements, Wants::Discard);
	if block.is_some() {
		checker.report_unused(&body);
	}
	checked_body(body, block?.block)
}

/// The body of a function. Its parameters and its outermost values share one scope.
pub fn function_body<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	wants: Wants,
) -> Option<BlockValue> {
	if let View::Block(statements) = syntax::view(checker.tree, index) {
		let span = checker.span(index);
		return checker.nested(span, 1, |checker| {
			statements_of(checker, body, statements, wants)
		});
	}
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
	let View::Block(statements) = syntax::view(checker.tree, index) else {
		return None;
	};
	let span = checker.span(index);
	body.open_scope();
	let block = checker.nested(span, 1, |checker| {
		statements_of(checker, body, statements, wants)
	});
	body.close_scope();
	block
}

/// The statements of a block. What the block may do comes from the statements that run: one
/// after a statement that never completes is checked, then left out.
fn statements_of<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	statements: &[usize],
	wants: Wants,
) -> Option<BlockValue> {
	let tail = match statements.split_last() {
		Some((&last, leading))
			if wants != Wants::Discard && !syntax::is_statement(checker.tree, last) =>
		{
			Some((leading, last))
		}
		_ => None,
	};
	let leading = tail.map_or(statements, |(leading, _)| leading);
	let mut result = BlockValue {
		block: Block::default(),
		value_type: Type::Void,
		interval: None,
		effects: Effects::NONE,
	};
	// the work of each statement is in its own function, so that this frame, on the stack once
	// per level of nesting, stays small
	let mut is_valid = true;
	for &index in leading {
		is_valid &= run(checker, body, index, &mut result);
	}
	if let Some((_, last)) = tail {
		is_valid &= end_with(checker, body, last, wants, &mut result);
	}
	is_valid.then_some(result)
}

/// Checks a statement and appends it to the block, unless the block never reaches it.
fn run<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	block: &mut BlockValue,
) -> bool {
	let bare_return = body.bare_return;
	let Some((statement, effects)) = statement(checker, body, index) else {
		return false;
	};
	if block.effects.completes {
		block.block.statements.push(statement);
		block.effects = block.effects.then(effects);
	} else {
		// a `return` never reached does not decide the result
		body.bare_return = bare_return;
	}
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
		// a dead end is checked on its own, like a dead statement: it is not the value of the
		// block, and a `return` in it does not decide the result
		let bare_return = body.bare_return;
		let value = checker.tail(body, index, Wants::Any);
		body.bare_return = bare_return;
		return value.is_some();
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

fn statement<'tree>(checker: &mut Checker<'tree>, body: &mut Body<'tree>, index: usize) -> Checked {
	let span = checker.span(index);
	match syntax::view(checker.tree, index) {
		View::Declaration {
			kind,
			name,
			type_expression,
			value,
		} => declaration(checker, body, kind, name, type_expression, value),
		View::Assignment {
			target,
			operator,
			value,
		} => assignment(checker, body, index, target, operator, value),
		View::For(range) => for_statement(checker, body, range),
		View::While {
			condition,
			body: loop_body,
		} => loop_statement(checker, body, Repetition::While(condition), loop_body),
		View::Loop(loop_body) => loop_statement(checker, body, Repetition::Forever, loop_body),
		View::Break(label) => jump(checker, body, span, true, label),
		View::Continue => jump(checker, body, span, false, None),
		View::Return(value) => return_statement(checker, body, span, value),
		View::Assert(condition) => assertion(checker, body, span, condition),
		View::Function { name, .. } => {
			checker.later(later("a function declared inside a block", 2), span);
			let _ = checker.declare(body, name, LocalKind::Let, None);
			None
		}
		View::Later(construct, Some(name)) => {
			checker.later(construct, span);
			let _ = checker.declare(body, name, LocalKind::Let, None);
			None
		}
		_ => expression_statement(checker, body, index),
	}
}

fn expression_statement<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
) -> Checked {
	let value = checker.value(body, index, Wants::Discard)?;
	if !value.effects.has_effect {
		checker.warning(
			codes::DROPPED_VALUE,
			"This value is computed, then dropped: use it, or remove it",
			value.span(),
		);
	}
	Some((Statement::Expression(value.expression), value.effects))
}

enum Repetition {
	Forever,
	While(usize),
	For {
		local: LocalId,
		range: Box<Range>,
		end: Option<Side>,
		effects: Effects,
	},
}

fn for_statement<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	range: syntax::ForRange,
) -> Checked {
	body.open_scope();
	let result = match counter(checker, body, &range) {
		Some(repetition) => loop_statement(checker, body, repetition, range.body),
		None => None,
	};
	body.close_scope();
	result
}

/// Both bounds are read before the counter is declared, outside the loop's passes.
fn counter<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	range: &syntax::ForRange,
) -> Option<Repetition> {
	let Some(start) = range.start else {
		checker.error(
			codes::MISSING_START,
			"This range has no start: a `for` counts up from its start",
			range.span,
		);
		return None;
	};
	if let Some(index) = range.index {
		checker.error(
			codes::RANGE_INDEX,
			"A range has no index: remove the second name",
			index.span(),
		);
		return None;
	}
	let integer = Type::Integer(IntegerBase::Integer.whole(checker.target));
	let start = checker.operand(body, start, Wants::Type(integer));
	let end = match range.end {
		Some(end) => Some(checker.operand(body, end, Wants::Type(integer))?),
		None => None,
	};
	let start = start?;
	let local = match range.name {
		Some(name) => checker.declare(body, name, LocalKind::Let, Some(integer))?,
		None => {
			let local = body
				.declare("", range.span, LocalKind::Let, Some(integer))
				.ok()?;
			body.mark_read(local);
			local
		}
	};
	body.facts
		.declare(local, Interval::bounds(checker.target), start.side());
	Some(Repetition::For {
		local,
		effects: start
			.effects
			.then(end.as_ref().map_or(Effects::NONE, |end| end.effects)),
		end: end.as_ref().map(Value::side),
		range: Box::new(Range {
			start: start.expression,
			end: end.map(|end| end.expression),
			inclusive: range.inclusive,
			span: range.span,
		}),
	})
}

/// Rehearse the outermost loop until its facts stabilize. Only the loop decisions
/// survive a rehearsal. Inner loops take part in the same pass, even in a condition.
fn loop_statement<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	repetition: Repetition,
	loop_body: usize,
) -> Checked {
	let outermost = !checker.loops.is_walking();
	if outermost {
		rehearse(checker, body, &repetition, loop_body);
	}
	let result = loop_pass(checker, body, &repetition, loop_body);
	if outermost {
		assert!(
			!checker.loops.changed,
			"the last walk of a loop reads what its last rehearsal read"
		);
		checker.loops.found.clear();
	}
	repetition.checked(result?)
}

fn rehearse<'tree>(
	checker: &mut Checker<'tree>,
	body: &Body<'tree>,
	repetition: &Repetition,
	loop_body: usize,
) {
	checker.loops.rehearsing = true;
	loop {
		checker.loops.changed = false;
		loop_pass(checker, &mut body.clone(), repetition, loop_body);
		if !checker.loops.changed {
			break;
		}
	}
	checker.loops.rehearsing = false;
}

impl Repetition {
	fn checked(self, (condition, block): (Option<Value>, BlockValue)) -> Checked {
		let body = block.block;
		let breaks = block.effects.breaks;
		match self {
			// a `loop` completes only through a `break` that its body reaches
			Self::Forever => Some((Statement::Loop { body }, Effects::effect(false, breaks))),
			Self::While(_) => {
				let condition = condition?;
				let effects = condition.effects.then(AN_EFFECT);
				let statement = Statement::While {
					condition: condition.expression,
					body,
				};
				Some((statement, effects))
			}
			Self::For {
				local,
				range,
				effects,
				..
			} => {
				// like a `loop`, a range without an end completes only through a `break`
				let completes = range.end.is_some() || breaks;
				let statement = Statement::For {
					local,
					range,
					body_completes: block.effects.completes,
					body,
				};
				let effects = effects.then(Effects::effect(false, completes));
				Some((statement, effects))
			}
		}
	}

	/// Enter the body and save the other outcome for the exit. Only a written condition warns.
	fn test<'tree>(
		&self,
		checker: &mut Checker<'tree>,
		body: &mut Body<'tree>,
	) -> Option<(Option<Value>, Facts)> {
		let (condition, enter, exit) = match self {
			Self::While(index) => checker.condition(body, *index, ConditionOf::While),
			Self::For {
				local,
				range,
				end: Some(end),
				..
			} => {
				let maximum = if range.inclusive { 0 } else { -1 };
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
		let Self::For {
			local, range, end, ..
		} = self
		else {
			return Some(());
		};
		if range.inclusive || end.is_none() {
			let limit = end.unwrap_or_else(|| {
				Side::within(Interval::exact(checker.target.integer_bounds().1))
			});
			let more = Condition::at_most(facts.read(*local)?, limit, -1);
			let (back, last) = facts.outcomes(&more);
			*facts = back;
			if range.inclusive {
				exit.join(last);
			}
		}
		let current = facts.read(*local)?;
		let next = Side {
			interval: current.interval.plus(1),
			origin: current.origin.map(|origin| origin.plus(1)),
		};
		facts.assign(*local, next);
		Some(())
	}
}

fn loop_pass<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	repetition: &Repetition,
	loop_body: usize,
) -> Option<(Option<Value>, BlockValue)> {
	let found = checker.loops.found.entry(loop_body).or_default();
	found.apply(&mut body.facts);
	let start = body.facts.clone();
	let (condition, mut exit) = repetition.test(checker, body)?;
	// A jump in the condition belongs to the enclosing loop.
	let enclosing = body.jumps.replace(Jumps::default());
	let block = block(checker, body, loop_body, Wants::Discard);
	let jumps = std::mem::replace(&mut body.jumps, enclosing)?;
	body.rejoin(jumps.continues);
	repetition.advance(checker, &mut body.facts, &mut exit)?;
	let back = std::mem::replace(&mut body.facts, exit);
	body.rejoin(jumps.breaks);
	let found = checker.loops.found.get_mut(&loop_body)?;
	checker.loops.changed |= found.update(&start, &back);
	Some((condition, block?))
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
		_ => "mutable",
	};
	let written = type_expression.map(|written| checker.written_type(written, false));
	let wants = match written {
		Some(Some(written)) => Wants::Type(written),
		_ => Wants::Value,
	};
	let value = match value {
		Some(value) => checker.operand_or_void(body, value, wants),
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
	let value = value.filter(|value| {
		let is_void = value.value_type() == Type::Void && written != Some(None);
		if is_void {
			checker.error(
				codes::VOID_VALUE,
				"This expression gives no value: there is nothing to declare",
				value.span(),
			);
		}
		!is_void && written != Some(None)
	});
	// a written type may be wider than the type of the value
	let value_type = value
		.as_ref()
		.map(|value| written.flatten().unwrap_or(value.value_type()));
	let local = checker.declare(body, name, kind, value_type);
	let value = value?;
	// the interval comes from the value, with its own type, until a write replaces it
	if let (Some(local), Some(range)) = (local, value_type.and_then(Interval::of_type)) {
		let side = value.saved(&mut body.facts);
		body.facts.declare(local, range, side);
	}
	let effects = value.effects.then(AN_EFFECT);
	Some((
		Statement::Declare {
			local: local?,
			value: value.expression,
		},
		effects,
	))
}

fn assignment<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	target: usize,
	operator: Option<CompoundOperator>,
	value: usize,
) -> Checked {
	let local = assigned_local(checker, body, target);
	let local_type = local.and_then(|local| body.local(local)?.value_type);
	let operator = operator.map(|operator| compound_operator(checker, index, operator));
	let wants = match (operator, local_type) {
		(Some(_), _) => Wants::Operand,
		(None, Some(local_type)) => Wants::Type(local_type),
		_ => Wants::Value,
	};
	// `a += b` reads `a` before `b`
	let span = checker.span(target);
	let current = match (operator, local) {
		(Some(_), Some(local)) => checker.local_value(body, local, span),
		_ => None,
	};
	let value = checker.operand(body, value, wants);
	let (local, value, local_type) = (local?, value?, local_type?);
	let value = match operator {
		None => value,
		Some(operator) => {
			checker.binary(body, operator?, current?, value, Wants::Type(local_type))?
		}
	};
	let side = value.saved(&mut body.facts);
	body.facts.assign(local, side);
	let effects = value.effects.then(AN_EFFECT);
	Some((
		Statement::Assign {
			local,
			value: value.expression,
		},
		effects,
	))
}

fn compound_operator(
	checker: &mut Checker<'_>,
	index: usize,
	operator: CompoundOperator,
) -> Option<ArithmeticOperator> {
	let construct = match operator {
		CompoundOperator::Add => return Some(ArithmeticOperator::Add),
		CompoundOperator::Subtract => return Some(ArithmeticOperator::Subtract),
		CompoundOperator::Multiply => return Some(ArithmeticOperator::Multiply),
		CompoundOperator::IntegerDivide => return Some(ArithmeticOperator::FloorDivide),
		CompoundOperator::Remainder => return Some(ArithmeticOperator::FloorRemainder),
		CompoundOperator::Power => return Some(ArithmeticOperator::Power),
		CompoundOperator::Divide => "`/=`",
		CompoundOperator::Update => "`.=`",
	};
	checker.later(later(construct, 1), checker.span(index));
	None
}

/// The `mutable` local that an assignment changes. A local without type is silent.
fn assigned_local<'tree>(
	checker: &mut Checker<'tree>,
	body: &Body<'tree>,
	target: usize,
) -> Option<crate::checked::LocalId> {
	let span = checker.span(target);
	let name = match syntax::view(checker.tree, target) {
		View::Name(name) => checker.text(name),
		View::Invalid => return None,
		View::Later(construct, _) => {
			checker.later(construct, span);
			return None;
		}
		View::Access(_) => {
			checker.later(later("assigning a field", 1), span);
			return None;
		}
		_ => {
			checker.error(
				codes::NOT_MUTABLE,
				"Only a `mutable` value can be assigned",
				span,
			);
			return None;
		}
	};
	let Some(local) = body.lookup(name) else {
		if checker.function_named(name).is_some() {
			checker.error(
				codes::NOT_MUTABLE,
				format!("`{name}` is a function: it can't be assigned"),
				span,
			);
		} else {
			checker.unknown_name(body, name, span);
		}
		return None;
	};
	let state = body.local(local)?;
	state.value_type?;
	let message = match state.kind {
		LocalKind::Mutable => return Some(local),
		LocalKind::Let => format!(
			"`{name}` is declared with `let`, so it can't change: declare it with `mutable`"
		),
		LocalKind::Parameter => {
			format!("`{name}` is a parameter, which can't be assigned: declare a `mutable` copy")
		}
	};
	checker.error(codes::NOT_MUTABLE, message, span);
	None
}

/// `break` or `continue`.
fn jump<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	span: fa_parser::SourceSpan,
	is_break: bool,
	label: Option<usize>,
) -> Checked {
	let keyword = if is_break { "break" } else { "continue" };
	let Some(jumps) = &mut body.jumps else {
		checker.error(
			codes::OUTSIDE_LOOP,
			format!("`{keyword}` is only valid inside a loop: use `return` to leave a function"),
			span,
		);
		return None;
	};
	if let Some(label) = label {
		let is_label = match syntax::view(checker.tree, label) {
			View::Name(name) => {
				let text = checker.text(name);
				body.lookup(text).is_none()
					&& checker.function_named(text).is_none()
					&& checker.top_level_value(text).is_none()
					&& crate::check::prelude_level(text).is_none()
			}
			_ => false,
		};
		if is_label {
			checker.error(
				codes::LABELED_BREAK,
				"Loops have no labels: `break` leaves the innermost loop. To leave several loops, put them in a function and `return`",
				span,
			);
		} else {
			checker.later(later("`break` with a value", 1), span);
		}
		return None;
	}
	let (statement, ways) = if is_break {
		(Statement::Break, &mut jumps.breaks)
	} else {
		(Statement::Continue, &mut jumps.continues)
	};
	gather(ways, body.facts.clone());
	body.facts.never_reached();
	let effects = Effects::effect(is_break, false);
	Some((statement, effects))
}

/// `assert condition`: it stops the program when its condition is false, so the code after it
/// knows the condition true.
fn assertion<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	span: fa_parser::SourceSpan,
	condition: usize,
) -> Checked {
	let (condition, when_true, _) = checker.condition(body, condition, ConditionOf::Assert);
	body.facts = when_true;
	let condition = condition?;
	let effects = condition.effects.then(AN_EFFECT);
	let statement = Statement::Assert {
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
		ReturnRule::Written(expected) if expected != Type::Void => Wants::Result(expected),
		_ => Wants::Value,
	};
	let checked = value.map(|value| checker.operand(body, value, wants));
	// a function with a result proves its guarantees at the value returned
	if value.is_none() && wants == Wants::Value {
		checker.prove_guarantees(body, None, span);
	}
	body.facts.never_reached();
	let leaves = Effects::effect(false, false);
	match (body.return_rule, checked) {
		(ReturnRule::TopLevel, _) => {
			checker.error(
				codes::RETURN_OUTSIDE_FUNCTION,
				"`return` is only valid in a function: the top level gives no result",
				span,
			);
			None
		}
		(ReturnRule::NotWritten, Some(_)) => {
			checker.error(
				codes::RETURN_WITHOUT_TYPE,
				"This function has no result type, so `return` gives no value: write the result type, like `(…): Integer =>`",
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
			let effects = value.effects.then(leaves);
			Some((Statement::Return(Some(value.expression)), effects))
		}
	}
}
