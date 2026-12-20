//! Statements and blocks: declarations, assignments, loops, `return`, `assert`, and the code
//! that never completes, which is checked and then left out.

use fa_parser::Name;
use fa_parser::nodes::CompoundOperator;

use crate::check::{Checker, checked_body};
use crate::checked::{ArithmeticOperator, Block, Body as CheckedBody, Statement, Type};
use crate::codes;
use crate::expressions::{BlockValue, ConditionOf, Effects, Value, Wants};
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
		View::While {
			condition,
			body: loop_body,
		} => loop_statement(checker, body, Some(condition), loop_body),
		View::Loop(loop_body) => loop_statement(checker, body, None, loop_body),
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

/// Rehearse the outermost loop until its facts stabilize. Only the loop decisions
/// survive a rehearsal. Inner loops take part in the same pass, even in a condition.
fn loop_statement<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	condition: Option<usize>,
	loop_body: usize,
) -> Checked {
	if checker.loops.is_walking() {
		return loop_pass(checker, body, condition, loop_body);
	}
	checker.loops.rehearsing = true;
	loop {
		checker.loops.changed = false;
		loop_pass(checker, &mut body.clone(), condition, loop_body);
		if !checker.loops.changed {
			break;
		}
	}
	checker.loops.rehearsing = false;
	let result = loop_pass(checker, body, condition, loop_body);
	assert!(
		!checker.loops.changed,
		"the last walk of a loop reads what its last rehearsal read"
	);
	checker.loops.found.clear();
	result
}

fn loop_pass<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	condition: Option<usize>,
	loop_body: usize,
) -> Checked {
	let found = checker.loops.found.entry(loop_body).or_default();
	found.apply(&mut body.facts);
	let start = body.facts.clone();
	let (condition, exit) = if let Some(index) = condition {
		let (condition, when_true, when_false) = checker.condition(body, index, ConditionOf::While);
		body.facts = when_true;
		(Some(condition), when_false)
	} else {
		let mut exit = start.clone();
		exit.never_reached();
		(None, exit)
	};
	// A jump in the condition belongs to the enclosing loop.
	let enclosing = body.jumps.replace(Jumps::default());
	let block = block(checker, body, loop_body, Wants::Discard);
	let jumps = std::mem::replace(&mut body.jumps, enclosing)?;
	body.rejoin(jumps.continues);
	let back = std::mem::replace(&mut body.facts, exit);
	body.rejoin(jumps.breaks);
	let found = checker.loops.found.get_mut(&loop_body)?;
	checker.loops.changed |= found.update(&start, &back);

	let block = block?;
	if let Some(condition) = condition {
		let condition = condition?;
		let effects = condition.effects.then(AN_EFFECT);
		let statement = Statement::While {
			condition: condition.expression,
			body: block.block,
		};
		return Some((statement, effects));
	}
	// a `loop` completes only through a `break` that its body reaches
	let effects = Effects::effect(false, block.effects.breaks);
	Some((Statement::Loop { body: block.block }, effects))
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
	match operator {
		CompoundOperator::Add => Some(ArithmeticOperator::Add),
		CompoundOperator::Subtract => Some(ArithmeticOperator::Subtract),
		CompoundOperator::Multiply => Some(ArithmeticOperator::Multiply),
		other => {
			let span = checker.span(index);
			let construct = match other {
				CompoundOperator::Update => "`.=`",
				CompoundOperator::Power => "`**=`",
				CompoundOperator::Divide => "`/=`",
				CompoundOperator::IntegerDivide => "`//=`",
				_ => "`%%=`",
			};
			checker.later(later(construct, 1), span);
			None
		}
	}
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
