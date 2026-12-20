//! Statements and blocks: declarations, assignments, loops, `return`, and the code that never
//! completes, which is checked and then left out.

use fa_parser::Name;
use fa_parser::nodes::CompoundOperator;

use crate::check::{Checker, checked_body};
use crate::checked::{
	ArithmeticOperator, Block, Body as CheckedBody, Expression, ExpressionKind, Statement, Type,
};
use crate::codes;
use crate::expressions::{Ending, Outcome, Value, Wants, describe};
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax::{self, DeclarationKind, Later, View};

/// A checked statement, and whether the code after it runs.
type Checked = Option<(Statement, bool)>;

/// The top-level statements of the file, without its functions.
pub fn top_level<'tree>(checker: &mut Checker<'tree>, statements: &[usize]) -> Option<CheckedBody> {
	let statements: Vec<usize> = statements
		.iter()
		.copied()
		.filter(|&statement| !matches!(syntax::view(checker.tree, statement), View::Function(_)))
		.collect();
	let mut body = Body::new(ReturnRule::TopLevel);
	let block = statements_of(checker, &mut body, &statements, None);
	checker.report_unused(&body);
	checked_body(body, block?.0)
}

/// The body of a function. Its parameters and its outermost values share one scope.
pub fn function_body<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	wants: Option<Wants>,
) -> Option<(Block, Outcome)> {
	if let View::Block(statements) = syntax::view(checker.tree, index) {
		return statements_of(checker, body, statements, wants);
	}
	match wants {
		Some(wants) => checker.tail(body, index, wants).map(Ending::into_block),
		None => {
			let (statement, completes) = statement(checker, body, index)?;
			Some((
				Block {
					statements: vec![statement],
					result: None,
				},
				if completes {
					Outcome::Void
				} else {
					Outcome::Leaves
				},
			))
		}
	}
}

/// A block in its own scope. With `wants`, its last expression is its value.
pub fn block<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	wants: Option<Wants>,
) -> Option<(Block, Outcome)> {
	let View::Block(statements) = syntax::view(checker.tree, index) else {
		return None;
	};
	body.open_scope();
	let block = statements_of(checker, body, statements, wants);
	body.close_scope();
	block
}

fn statements_of<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	statements: &[usize],
	wants: Option<Wants>,
) -> Option<(Block, Outcome)> {
	let (leading, last) = match (wants, statements.split_last()) {
		(Some(_), Some((&last, leading))) if is_expression(checker, last) => (leading, Some(last)),
		_ => (statements, None),
	};
	let mut block = Block::default();
	let mut completes = true;
	let mut has_errors = false;
	for &index in leading {
		match statement(checker, body, index) {
			Some((statement, statement_completes)) => {
				if completes {
					block.statements.push(statement);
				}
				completes &= statement_completes;
			}
			None => has_errors = true,
		}
	}
	let mut outcome = if completes {
		Outcome::Void
	} else {
		Outcome::Leaves
	};
	if let (Some(last), Some(wants)) = (last, wants) {
		match checker.tail(body, last, wants) {
			Some(ending) if completes => {
				let (ending_block, ending_outcome) = ending.into_block();
				block.statements.extend(ending_block.statements);
				block.result = ending_block.result;
				outcome = ending_outcome;
			}
			Some(_) => {}
			None => has_errors = true,
		}
	}
	(!has_errors).then_some((block, outcome))
}

/// Whether a node of a block is an expression, which can give the value of the block. An `if`
/// without `else` is a statement.
fn is_expression(checker: &Checker<'_>, index: usize) -> bool {
	!matches!(
		syntax::view(checker.tree, index),
		View::If {
			else_body: None,
			..
		} | View::Declaration { .. }
			| View::Assignment { .. }
			| View::While { .. }
			| View::Loop(_)
			| View::Break(_)
			| View::Continue
			| View::Return(_)
			| View::Function(_)
	)
}

fn statement<'tree>(checker: &mut Checker<'tree>, body: &mut Body<'tree>, index: usize) -> Checked {
	let span = checker.span(index);
	match syntax::view(checker.tree, index) {
		View::Declaration { .. } => declaration(checker, body, index),
		View::Assignment { .. } => assignment(checker, body, index),
		View::While {
			condition,
			body: loop_body,
		} => {
			let condition = checker.condition(body, condition, true);
			body.loops.push(false);
			let block = block(checker, body, loop_body, None);
			body.loops.pop();
			let statement = Statement::While {
				condition: condition?,
				body: block?.0,
			};
			Some((statement, true))
		}
		View::Loop(loop_body) => {
			body.loops.push(false);
			let block = block(checker, body, loop_body, None);
			let has_break = body.loops.pop().unwrap_or(false);
			Some((Statement::Loop { body: block?.0 }, has_break))
		}
		View::Break(label) => jump(checker, body, index, "break", label),
		View::Continue => jump(checker, body, index, "continue", None),
		View::Return(value) => return_statement(checker, body, index, value),
		View::Function(_) => {
			checker.later(
				Later {
					construct: "a function declared inside a block",
					level: 2,
				},
				span,
			);
			None
		}
		View::If { .. } => if_statement(checker, body, index),
		_ => {
			let value = checker.value(body, index)?;
			if is_pure(&value.expression) {
				checker.warning(
					codes::DROPPED_VALUE,
					"This value is computed, then dropped: use it, or remove it",
					value.expression.span,
				);
			}
			Some((Statement::Expression(value.expression), true))
		}
	}
}

/// Whether computing the expression has no effect, so that dropping its value is a mistake.
fn is_pure(expression: &Expression) -> bool {
	match &expression.kind {
		ExpressionKind::Integer(_)
		| ExpressionKind::Boolean(_)
		| ExpressionKind::String(_)
		| ExpressionKind::Local(_) => true,
		ExpressionKind::Template(parts) => parts.iter().all(|part| match part {
			crate::checked::TemplatePart::Text(_) => true,
			crate::checked::TemplatePart::Expression(expression) => is_pure(expression),
		}),
		ExpressionKind::Negate { operand, .. } | ExpressionKind::Not(operand) => is_pure(operand),
		ExpressionKind::Arithmetic { left, right, .. }
		| ExpressionKind::Concatenate { left, right }
		| ExpressionKind::And { left, right }
		| ExpressionKind::Or { left, right } => is_pure(left) && is_pure(right),
		ExpressionKind::Comparison { first, rest } => {
			is_pure(first) && rest.iter().all(|(_, expression)| is_pure(expression))
		}
		ExpressionKind::Call { .. } | ExpressionKind::If { .. } => false,
	}
}

fn declaration<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
) -> Checked {
	let View::Declaration {
		kind,
		name,
		type_expression,
		value,
	} = syntax::view(checker.tree, index)
	else {
		return None;
	};
	let text = checker.text(name);
	let keyword = match kind {
		DeclarationKind::Let => "let",
		DeclarationKind::Mutable => "mutable",
	};
	let written = type_expression.map(|written| checker.written_type(written, false));
	let value = match value {
		Some(value) => checker.value(body, value),
		None => {
			let span = checker.span(index);
			checker.error(
				codes::NO_INITIALIZER,
				format!("`{keyword} {text}` needs a value: write `{keyword} {text} = …`"),
				span,
			);
			None
		}
	};
	let accepted = match (&value, written) {
		(Some(value), written)
			if value.expression.value_type == Type::Void && written != Some(None) =>
		{
			checker.error(
				codes::VOID_VALUE,
				"This expression gives no value: there is nothing to declare",
				value.expression.span,
			);
			false
		}
		(Some(value), Some(Some(expected))) => {
			let place = format!("The type written for `{text}`");
			checker.expect_type(
				value.expression.value_type,
				value.expression.span,
				expected,
				&place,
			)
		}
		_ => true,
	};
	let value_type = match written {
		Some(written) => written,
		None => value
			.as_ref()
			.map(|value| value.expression.value_type)
			.filter(|value_type| *value_type != Type::Void),
	};
	let interval = match (kind, value_type) {
		(DeclarationKind::Let, Some(Type::Integer)) => {
			value.as_ref().and_then(|value| value.interval)
		}
		_ => None,
	};
	let local_kind = match kind {
		DeclarationKind::Let => LocalKind::Let,
		DeclarationKind::Mutable => LocalKind::Mutable,
	};
	let local = declare(checker, body, name, local_kind, value_type, interval);
	let value = value?;
	(accepted && value_type.is_some()).then_some(())?;
	Some((
		Statement::Declare {
			local: local?,
			value: value.expression,
		},
		true,
	))
}

/// Declares a local, or reports the declaration of the same name in this scope.
fn declare<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	name: Name,
	kind: LocalKind,
	value_type: Option<Type>,
	interval: Option<crate::intervals::Interval>,
) -> Option<crate::checked::LocalId> {
	let text = checker.text(name);
	let declared = body.declare(text, name.span(), kind, value_type, interval);
	let is_function = declared
		.ok()
		.and_then(|local| body.local(local))
		.is_some_and(|local| local.is_module_value)
		&& checker.function_named(text).is_some();
	if let Err(existing) = declared {
		// the name is used by this declaration, whose value takes the place of the first one
		body.mark_read(existing);
	}
	if declared.is_err() || is_function {
		checker.error(
			codes::DECLARED_TWICE,
			format!("`{text}` is already declared in this scope: give this value another name"),
			name.span(),
		);
		return None;
	}
	declared.ok()
}

fn assignment<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
) -> Checked {
	let View::Assignment {
		target,
		operator,
		value,
	} = syntax::view(checker.tree, index)
	else {
		return None;
	};
	let local = assigned_local(checker, body, target);
	let operator = operator.map(|operator| compound_operator(checker, index, operator));
	let value = checker.value(body, value);
	let (local, value) = (local?, value?);
	let state = body.local(local)?;
	let (name, local_type) = (state.name, state.value_type?);
	let value = match operator {
		None => value,
		Some(operator) => {
			body.mark_read(local);
			let target = Value::new(
				ExpressionKind::Local(local),
				local_type,
				checker.span(target),
			);
			checker.binary(operator?, target, value)?
		}
	};
	let place = format!("`{name}`");
	checker
		.expect_type(
			value.expression.value_type,
			value.expression.span,
			local_type,
			&place,
		)
		.then_some(())?;
	Some((
		Statement::Assign {
			local,
			value: value.expression,
		},
		true,
	))
}

fn compound_operator(
	checker: &mut Checker<'_>,
	index: usize,
	operator: CompoundOperator,
) -> Option<ArithmeticOperator> {
	let level = match operator {
		CompoundOperator::Add => return Some(ArithmeticOperator::Add),
		CompoundOperator::Subtract => return Some(ArithmeticOperator::Subtract),
		CompoundOperator::Multiply => return Some(ArithmeticOperator::Multiply),
		_ => 1,
	};
	let construct = match operator {
		CompoundOperator::Update => "`.=`",
		CompoundOperator::Power => "`**=`",
		CompoundOperator::Divide => "`/=`",
		CompoundOperator::IntegerDivide => "`//=`",
		_ => "`%%=`",
	};
	let span = checker.span(index);
	checker.later(Later { construct, level }, span);
	None
}

/// The `mutable` local that an assignment changes.
fn assigned_local<'tree>(
	checker: &mut Checker<'tree>,
	body: &Body<'tree>,
	target: usize,
) -> Option<crate::checked::LocalId> {
	let span = checker.span(target);
	let name = match syntax::view(checker.tree, target) {
		View::Name(name) => checker.text(name),
		View::Invalid => return None,
		View::Later(later) => {
			checker.later(later, span);
			return None;
		}
		View::Access(_) => {
			checker.later(
				Later {
					construct: "assigning a field",
					level: 1,
				},
				span,
			);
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
	let message = match body.local(local)?.kind {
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
	index: usize,
	keyword: &str,
	label: Option<usize>,
) -> Checked {
	let span = checker.span(index);
	if body.loops.is_empty() {
		checker.error(
			codes::OUTSIDE_LOOP,
			format!("`{keyword}` is only valid inside a loop: use `return` to leave a function"),
			span,
		);
		return None;
	}
	if let Some(label) = label {
		let is_label = match syntax::view(checker.tree, label) {
			View::Name(name) => body.lookup(checker.text(name)).is_none(),
			_ => false,
		};
		if is_label {
			checker.error(
				codes::LABELED_BREAK,
				"Loops have no labels: `break` leaves the innermost loop. To leave several loops, put them in a function and `return`",
				span,
			);
		} else {
			checker.later(
				Later {
					construct: "`break` with a value",
					level: 1,
				},
				span,
			);
		}
		return None;
	}
	if keyword == "continue" {
		return Some((Statement::Continue, false));
	}
	if let Some(has_break) = body.loops.last_mut() {
		*has_break = true;
	}
	Some((Statement::Break, false))
}

fn return_statement<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
	value: Option<usize>,
) -> Checked {
	let span = checker.span(index);
	let value_span = value.map(|value| checker.span(value));
	let value = value.map(|value| checker.value(body, value));
	match (body.return_rule, value, value_span) {
		(ReturnRule::TopLevel, _, _) => {
			checker.error(
				codes::RETURN_OUTSIDE_FUNCTION,
				"`return` is only valid in a function: the top level gives no result",
				span,
			);
			None
		}
		(ReturnRule::NotWritten, Some(_), Some(value_span)) => {
			checker.error(
				codes::RETURN_WITHOUT_TYPE,
				"This function has no result type, so `return` gives no value: write the result type, like `(…): Integer =>`",
				value_span,
			);
			None
		}
		(ReturnRule::NotWritten, _, _) => {
			body.bare_return.get_or_insert(span);
			Some((Statement::Return(None), false))
		}
		(ReturnRule::Written(Type::Void), None, _) => Some((Statement::Return(None), false)),
		(ReturnRule::Written(expected), None, _) => {
			checker.error(
				codes::MISSING_RESULT,
				format!(
					"This function gives {}: write the value after `return`",
					describe(expected)
				),
				span,
			);
			None
		}
		(ReturnRule::Written(expected), Some(value), _) => {
			let value = value?;
			let place = if expected == Type::Void {
				"This function gives no value: remove the value after `return`. It"
			} else {
				"The result of this function"
			};
			checker
				.expect_type(
					value.expression.value_type,
					value.expression.span,
					expected,
					place,
				)
				.then_some(())?;
			Some((Statement::Return(Some(value.expression)), false))
		}
	}
}

fn if_statement<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
) -> Checked {
	let View::If {
		condition,
		then_body,
		else_body,
	} = syntax::view(checker.tree, index)
	else {
		return None;
	};
	let span = checker.span(index);
	let condition = checker.condition(body, condition, false);
	let then_branch = block(checker, body, then_body, None);
	let else_branch = match else_body {
		None => Some(None),
		Some(else_body) => else_block(checker, body, else_body).map(Some),
	};
	let (then_block, then_outcome) = then_branch?;
	let else_branch = else_branch?;
	let then_completes = !matches!(then_outcome, Outcome::Leaves);
	let completes = then_completes || else_branch.as_ref().is_none_or(|(_, completes)| *completes);
	let kind = ExpressionKind::If {
		condition: Box::new(condition?),
		then_block,
		else_block: else_branch.map(|(block, _)| block),
	};
	let expression = Expression {
		kind,
		value_type: Type::Void,
		span,
	};
	Some((Statement::Expression(expression), completes))
}

/// The `else` of an `if` statement, and whether the code after it runs.
fn else_block<'tree>(
	checker: &mut Checker<'tree>,
	body: &mut Body<'tree>,
	index: usize,
) -> Option<(Block, bool)> {
	if let View::If { .. } = syntax::view(checker.tree, index) {
		let (statement, completes) = if_statement(checker, body, index)?;
		let block = Block {
			statements: vec![statement],
			result: None,
		};
		return Some((block, completes));
	}
	let (block, outcome) = block(checker, body, index, None)?;
	Some((block, !matches!(outcome, Outcome::Leaves)))
}
