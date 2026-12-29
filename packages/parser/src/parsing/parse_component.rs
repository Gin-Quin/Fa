//! `component Name = { … }` and what only its body declares. These words keep their other uses:
//! each one is recognized at the start of a statement, by what follows it.

use crate::context::Context;
use crate::nodes::Node;
use crate::parsing::parse_block_body::{parse_block, parse_keyword_block};
use crate::parsing::parse_declaration::parse_optional_type_annotation;
use crate::parsing::parse_expression::{ExpressionContext, parse_expression};
use crate::priority::Priority;
use crate::tokens::TokenKind;

/// Parse the statement at the current token if it is one of a component.
pub(crate) fn parse_component_statement(
	context: &mut Context<'_>,
	stop_at: &[TokenKind],
) -> Option<usize> {
	let start = context.token().start;
	let next = context.lookup_next_token_kind();
	let node = match (context.slice(), next) {
		("component", TokenKind::Identifier) => {
			context.go_to_next_token();
			parse_component(context, start, true)
		}
		("property", TokenKind::Identifier) => parse_property(context, start, false, stop_at),
		("mount", TokenKind::BracesOpen) => {
			parse_keyword_block(context, "mount", |body| Node::Mount { body })
		}
		("render", TokenKind::BracesOpen) => {
			parse_keyword_block(context, "render", |body| Node::Render { body })
		}
		_ => return None,
	};
	Some(node)
}

/// Whether the `mutable` at the current token starts `mutable property name`.
pub(crate) fn is_mutable_property(context: &Context<'_>) -> bool {
	let next = context.next_token();
	let after = context.tokens.get(context.token_index + 2);
	next.kind == TokenKind::Identifier
		&& context.text(next.start, next.end) == "property"
		&& after.is_some_and(|token| token.kind == TokenKind::Identifier)
}

/// Parse `Name = { … }`, or `= { … }` after `export component`.
pub(crate) fn parse_component(context: &mut Context<'_>, start: usize, is_named: bool) -> usize {
	let name = is_named.then(|| {
		let name = context.name();
		context.go_to_next_token();
		name
	});
	if context.kind() == TokenKind::Equal {
		context.go_to_next_token();
	} else {
		let found = context.describe_token();
		context.error_at_token(format!(
			"Expected `=` and the body of the component, found {found}: write `component Name = {{ … }}`"
		));
	}
	let body = parse_block(context, "component");
	let end = context.last_end();
	context.insert(Node::Component { name, body }, start, end)
}

/// Parse `name: Type = default` after `property`, the current token.
pub(crate) fn parse_property(
	context: &mut Context<'_>,
	start: usize,
	is_mutable: bool,
	stop_at: &[TokenKind],
) -> usize {
	context.go_to_next_token();
	let name = context.name();
	let text = context.slice().to_owned();
	context.go_to_next_token();
	let type_expression = parse_optional_type_annotation(context);
	let type_expression = type_expression.unwrap_or_else(|| {
		context.error_at_token(format!(
			"Expected the type of the property: write `property {text}: Type`"
		));
		context.insert_missing()
	});
	let expression = (context.kind() == TokenKind::Equal).then(|| {
		context.go_to_next_token();
		let expected = ExpressionContext::expression();
		parse_expression(context, Priority::PrefixKeyword, expected, stop_at)
	});
	let end = context.last_end();
	let node = Node::Property {
		is_mutable,
		name,
		type_expression,
		expression,
	};
	context.insert(node, start, end)
}
