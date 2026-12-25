use crate::context::Context;
use crate::nodes::{ContractKind, EffectKind, FunctionSignature, Node};
use crate::parsing::parse_block_body::parse_block;
use crate::parsing::parse_expression::{ExpressionContext, parse_expression};
use crate::parsing::parse_expression_right::{RightExpressionResult, SIGNATURE_CLAUSE_STOP_TOKENS};
use crate::parsing::parse_parameters::PARAMETER_STOP_TOKENS;
use crate::priority::Priority;
use crate::tokens::TokenKind;

const CLAUSE_ORDER: &str =
	"in the order `: ReturnType`, `throws`, `requires`, `mutates`, `invalidates`";

fn from_parameters(parameters: Vec<usize>) -> FunctionSignature {
	FunctionSignature {
		parameters,
		..Default::default()
	}
}

/// The rank of the last clause of the signature, to check their order:
/// `: Return throws … requires … mutates … invalidates …`
fn last_clause_rank(signature: &FunctionSignature) -> u8 {
	if !signature.invalidations.is_empty() {
		4
	} else if !signature.mutations.is_empty() {
		3
	} else if !signature.requirements.is_empty() {
		2
	} else if signature.errors.is_some() {
		1
	} else {
		0
	}
}

/// Keep the conditions in written order even when a clause is misplaced.
fn parse_contract(context: &mut Context<'_>) -> Vec<usize> {
	let mut clauses = Vec::new();
	let mut previous = None;
	loop {
		let start = context.token().start;
		let kind = match context.kind() {
			TokenKind::Where => {
				if previous == Some(ContractKind::Ensures) {
					context.error_at_token("Write all `where` clauses before `ensures`");
				}
				ContractKind::Where
			}
			TokenKind::Ensures => ContractKind::Ensures,
			TokenKind::Throws
			| TokenKind::Requires
			| TokenKind::Mutates
			| TokenKind::Invalidates => {
				context.error_at_token("Write effects before `where` and `ensures`");
				context.skip_until(&[
					TokenKind::Where,
					TokenKind::Ensures,
					TokenKind::FatArrow,
					TokenKind::Equal,
				]);
				continue;
			}
			_ => break,
		};
		previous = Some(kind);
		context.go_to_next_token();
		let condition = parse_expression(
			context,
			Priority::TypeAssignment,
			ExpressionContext::expression(),
			&SIGNATURE_CLAUSE_STOP_TOKENS,
		);
		clauses.push(context.insert(
			Node::ContractClause { kind, condition },
			start,
			context.last_end(),
		));
	}
	clauses
}

/// Parse a lambda or function type from its first contract clause or arrow.
pub fn parse_arrow_function(
	context: &mut Context<'_>,
	left: usize,
	priority: Priority,
	stop_at: &[TokenKind],
	is_type: bool,
) -> RightExpressionResult {
	if priority >= Priority::TypeAssignment {
		return RightExpressionResult::Stop;
	}

	let mut signature = resolve_arrow_signature(context, left);
	signature.is_type = is_type;
	if context.kind() != TokenKind::FatArrow {
		if is_type {
			context.error_at_token("Write the clauses of a function type after its result type");
		}
		signature.clauses = parse_contract(context);
	}
	let start = context.span(left).start;

	let body = parse_arrow_body(context, is_type, stop_at);
	if matches!(context.kind(), TokenKind::Where | TokenKind::Ensures)
		&& !stop_at.contains(&context.kind())
	{
		if !is_type {
			context.error_at_token(
				"Write contract clauses before `=>` in a function, after it only in a function type",
			);
		} else if stop_at.contains(&TokenKind::GenericClose) || stop_at == PARAMETER_STOP_TOKENS {
			context
				.error_at_token("Put a nested function type with contract clauses in parentheses");
		}
		signature.clauses.extend(parse_contract(context));
	}
	let end = context.last_end();

	let node = Node::ArrowFunction {
		signature: Box::new(signature),
		body,
	};

	RightExpressionResult::Yield(context.insert(node, start, end))
}

fn parse_arrow_body(context: &mut Context<'_>, is_type: bool, stop_at: &[TokenKind]) -> usize {
	if context.kind() != TokenKind::FatArrow {
		context.error_at_token("Expected `=>` after the contract");
		return context.insert_missing();
	}
	context.go_to_next_token();

	if context.kind() == TokenKind::BracesOpen {
		parse_block(context, "function")
	} else if is_type {
		// A clause belongs to the outer type. A group opens a new type expression.
		parse_expression(
			context,
			Priority::Assignment,
			ExpressionContext::type_expression(),
			&[
				TokenKind::Where,
				TokenKind::Ensures,
				TokenKind::Comma,
				TokenKind::Equal,
			],
		)
	} else if matches!(context.kind(), TokenKind::Where | TokenKind::Ensures) {
		context.insert_missing()
	} else {
		parse_expression(
			context,
			Priority::Comma,
			ExpressionContext::expression(),
			stop_at,
		)
	}
}

/// Resolve the signature placed before `=>`:
/// `(parameters): ReturnType throws Errors requires name: Type mutates path invalidates path`
fn resolve_arrow_signature(context: &mut Context<'_>, left: usize) -> FunctionSignature {
	let span = context.span(left);
	match context.at(left).clone() {
		Node::Effect {
			signature,
			kind,
			paths,
		} => {
			let mut resolved = resolve_arrow_signature(context, signature);
			let rank = match kind {
				EffectKind::Mutates => 3,
				EffectKind::Invalidates => 4,
			};
			if last_clause_rank(&resolved) >= rank {
				context.error(
					format!("`{}` must be written once, {CLAUSE_ORDER}", kind.keyword()),
					span.start,
					span.end,
				);
			}
			match kind {
				EffectKind::Mutates => resolved.mutations.extend(paths),
				EffectKind::Invalidates => resolved.invalidations.extend(paths),
			}
			resolved
		}
		Node::Requires {
			signature,
			requirements,
		} => {
			let mut resolved = resolve_arrow_signature(context, signature);
			if last_clause_rank(&resolved) >= 2 {
				context.error(
					format!("`requires` must be written once, {CLAUSE_ORDER}"),
					span.start,
					span.end,
				);
			}
			resolved.requirements.extend(requirements);
			resolved
		}
		Node::Throws { signature, errors } => {
			let mut resolved = resolve_arrow_signature(context, signature);
			if last_clause_rank(&resolved) >= 1 {
				context.error(
					format!("`throws` must be written once, {CLAUSE_ORDER}"),
					span.start,
					span.end,
				);
			}
			resolved.errors = Some(errors);
			resolved
		}
		Node::Assignment {
			name,
			type_expression,
			expression,
		} => {
			let mut resolved = resolve_arrow_signature(context, name);
			if expression.is_some() {
				context.error(
					"Unexpected `=` in the signature of a function: a lambda is written `(parameters) => body`",
					span.start,
					span.end,
				);
			}
			if resolved.return_type_expression.is_some() || last_clause_rank(&resolved) > 0 {
				context.error(
					format!(
						"The return type must be written right after the parameters, {CLAUSE_ORDER}"
					),
					span.start,
					span.end,
				);
			}
			resolved.return_type_expression = type_expression;
			resolved
		}
		Node::Parameters { items } => from_parameters(items),
		Node::Group { expression } => from_parameters(match context.at(expression) {
			Node::Tuple { items } => items.clone(),
			_ => vec![expression],
		}),
		Node::EmptyGroup => from_parameters(Vec::new()),
		Node::Invalid => FunctionSignature::default(),
		_ => {
			let text = context.text(span.start, span.end);
			context.error(
				format!(
					"The parameters of a function are written between parentheses: write `({text}) => ...`"
				),
				span.start,
				span.end,
			);
			from_parameters(vec![left])
		}
	}
}
