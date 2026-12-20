//! `"fib(" + String(i) + ") = " + String(n)` becomes `` `fib(${i}) = ${n}` ``. A template
//! converts its values as `String` does, and it reads the same operands in the same order.

use std::mem;

use crate::tree::{self, Callee, Expression, Operator, Statement, TemplatePart};

pub fn rewrite(mut statements: Vec<Statement>) -> Vec<Statement> {
	for statement in &mut statements {
		rewrite_statement(statement);
	}
	statements
}

fn rewrite_statement(statement: &mut Statement) {
	if let Some(expression) = statement.expression_mut() {
		rewrite_expression(expression);
	}
	for block in statement.blocks_mut() {
		for statement in block {
			rewrite_statement(statement);
		}
	}
}

/// A chain of concatenations becomes a template when it joins a text and a value.
fn rewrite_expression(expression: &mut Expression) {
	if let Expression::Template(parts) = expression {
		for part in mem::take(parts) {
			match part {
				TemplatePart::Text(text) => tree::push_text(parts, &text),
				TemplatePart::Value(value) => push_rewritten(value, parts),
			}
		}
		return;
	}
	if joins_text_and_value(expression) {
		let mut parts = Vec::new();
		flatten(
			mem::replace(expression, Expression::Boolean(false)),
			&mut parts,
		);
		*expression = Expression::Template(parts);
		return;
	}
	for operand in expression.operands_mut() {
		rewrite_expression(operand);
	}
}

fn joins_text_and_value(expression: &Expression) -> bool {
	let mut joined = Vec::new();
	collect_joined(expression, &mut joined);
	let is_text = |expression: &&Expression| matches!(expression, Expression::String(_));
	joined.len() > 1 && joined.iter().any(is_text) && !joined.iter().all(is_text)
}

fn collect_joined<'tree>(expression: &'tree Expression, joined: &mut Vec<&'tree Expression>) {
	match expression {
		Expression::Binary {
			operator: Operator::Concatenate,
			left,
			right,
		} => {
			collect_joined(left, joined);
			collect_joined(right, joined);
		}
		other => joined.push(other),
	}
}

/// The parts of a concatenation, from left to right. Joining strings is associative, so the
/// grouping of the chain does not matter.
fn flatten(expression: Expression, parts: &mut Vec<TemplatePart>) {
	match expression {
		Expression::Binary {
			operator: Operator::Concatenate,
			left,
			right,
		} => {
			flatten(*left, parts);
			flatten(*right, parts);
		}
		Expression::Call {
			callee: Callee::String,
			arguments,
		} => {
			for value in arguments {
				push_rewritten(value, parts);
			}
		}
		other => push_rewritten(other, parts),
	}
}

fn push_rewritten(mut value: Expression, parts: &mut Vec<TemplatePart>) {
	rewrite_expression(&mut value);
	tree::push_value(parts, value);
}
