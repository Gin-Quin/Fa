use crate::context::Context;
use crate::nodes::Node;
use crate::parsing::parse_block_body::parse_block;
use crate::parsing::parse_expression::{ExpressionContext, parse_expression};
use crate::priority::Priority;
use crate::tokens::TokenKind;

/// Parse `if` / `else`, or the compile-time `@if` / `@else`. The links of an `else if` chain are
/// parsed in a loop, not by recursion: a long chain must not exhaust the stack.
pub(crate) fn parse_if(context: &mut Context<'_>, is_compile_time: bool) -> usize {
	let (if_keyword, else_keyword, if_kind) = if is_compile_time {
		("@if", "@else", TokenKind::AtIf)
	} else {
		("if", "else", TokenKind::If)
	};
	// the start, the condition and the block of each `if` of the chain
	let mut links = Vec::new();
	let mut else_body = None;
	loop {
		let start = context.token().start;
		context.go_to_next_token();

		let condition = if context.kind() == TokenKind::BracesOpen {
			context.error_at_token(format!(
				"Expected a condition after `{if_keyword}`, like `{if_keyword} count > 0 {{ ... }}`"
			));
			context.insert_missing()
		} else {
			parse_expression(
				context,
				Priority::None,
				ExpressionContext::expression(),
				&[TokenKind::BracesOpen],
			)
		};
		links.push((start, condition, parse_block(context, if_keyword)));

		// `else` on the next line: report it, and attach it anyway
		if context.kind() == TokenKind::Stop
			&& matches!(
				context.lookup_next_token_kind(),
				TokenKind::Else | TokenKind::AtElse
			) {
			context.go_to_next_token();
			context.error_at_token_with_code(
				"E-LEX-5",
				format!(
					"`{}` must be on the line of the `}}` that closes the `{if_keyword}` block: write `}} {} {{`",
					context.slice(),
					context.slice()
				),
			);
		}

		if is_compile_time && context.kind() == TokenKind::Else {
			context.error_at_token("A compile-time `@if` continues with `@else`, not `else`");
		} else if !is_compile_time && context.kind() == TokenKind::AtElse {
			context.error_at_token("An `if` continues with `else`, not `@else`");
		}

		if !matches!(context.kind(), TokenKind::Else | TokenKind::AtElse) {
			break;
		}
		context.go_to_next_token();
		if context.kind() == if_kind {
			continue;
		}
		if context.kind() == TokenKind::BracesOpen {
			else_body = Some(parse_block(context, else_keyword));
		} else {
			let found = context.describe_token();
			context.error_at_token(format!(
				"Expected `{if_keyword}` or `{{` after `{else_keyword}`, found {found}"
			));
		}
		break;
	}

	// each `if` is the `else` of the one before, and ends where the chain ends
	let end = context.last_end();
	let mut node = else_body;
	for (start, condition, then_body) in links.into_iter().rev() {
		let link = Node::If {
			is_compile_time,
			condition,
			then_body,
			else_body: node,
		};
		node = Some(context.insert(link, start, end));
	}
	node.unwrap_or_else(|| context.insert_missing())
}
