use crate::context::Context;
use crate::margin::Margin;
use crate::nodes::{Node, StringPart};
use crate::parsing::parse_escape_sequence::parse_escape_sequence;
use crate::parsing::parse_expression::{ExpressionContext, parse_expression};
use crate::priority::Priority;
use crate::tokenize::find_interpolation_end;

/// Parse the string token at the current position: a `StringLiteral`, or a `StringTemplate`
/// when it interpolates expressions, like `"Hello {name}"`. The margin of a text of several lines
/// is left out here, so no later stage knows about it.
pub(crate) fn parse_string(context: &mut Context<'_>) -> usize {
	let token = context.token();
	context.go_to_next_token();

	let source = context.source;
	let bytes = source.as_bytes();
	let mut margin = Margin::of(source, token.start, token.end);
	let (start, end) = match &margin {
		Some(margin) => (margin.start, margin.end),
		None => (token.start + 1, token.end),
	};
	let mut parts: Vec<StringPart> = Vec::new();
	let mut literal = String::new();
	let mut index = skip_margin(context, &mut margin, start);
	let mut segment_start = index;

	while index < end {
		match bytes[index] {
			// the closing quote (the tokenizer already reported a missing one)
			b'"' => break,
			b'\\' => {
				push_segment(&mut literal, &source[segment_start..index]);
				index = parse_escape_sequence(context, index, end, &mut literal);
				segment_start = index;
			}
			b'{' if index + 1 < end && bytes[index + 1] == b'{' => {
				push_segment(&mut literal, &source[segment_start..index]);
				literal.push('{');
				index += 2;
				segment_start = index;
			}
			b'}' if index + 1 < end && bytes[index + 1] == b'}' => {
				push_segment(&mut literal, &source[segment_start..index]);
				literal.push('}');
				index += 2;
				segment_start = index;
			}
			b'}' => {
				context.error_with_code(
					"E-STR-4",
					"A `}` in a string must be doubled: write `}}` for a literal brace",
					index,
					index + 1,
				);
				index += 1;
			}
			b'{' => {
				push_segment(&mut literal, &source[segment_start..index]);
				if !literal.is_empty() {
					parts.push(StringPart::Literal(std::mem::take(&mut literal)));
				}
				let expression_start = index + 1;
				let Some(after_close) = find_interpolation_end(bytes, expression_start, end) else {
					// the tokenizer reported the string as never closed
					segment_start = end;
					index = end;
					break;
				};
				let expression_end = after_close - 1;
				if source[expression_start..expression_end].trim().is_empty() {
					context.error_with_code("E-STR-5", 
						"Empty `{}` in a string: write an expression between the braces, or `{{` and `}}` for literal braces",
						index,
						after_close,
					);
				} else {
					let expression = parse_interpolation(context, expression_start, expression_end);
					parts.push(StringPart::Expression(expression));
				}
				index = after_close;
				segment_start = index;
			}
			b'\n' if margin.is_some() => {
				push_segment(&mut literal, &source[segment_start..=index]);
				index = skip_margin(context, &mut margin, index + 1);
				segment_start = index;
			}
			_ => index += 1,
		}
	}
	push_segment(&mut literal, &source[segment_start.min(index)..index]);

	let node = if parts.is_empty() {
		Node::StringLiteral(literal)
	} else {
		if !literal.is_empty() {
			parts.push(StringPart::Literal(literal));
		}
		Node::StringTemplate { parts }
	};
	context.insert(node, token.start, token.end)
}

/// The position after the margin of the line that starts at `start`. Only the first line without it
/// is reported: a closing quote that is too far to the right breaks the rule on every line.
fn skip_margin(context: &mut Context<'_>, margin: &mut Option<Margin<'_>>, start: usize) -> usize {
	match margin
		.as_ref()
		.map_or(Ok(start), |margin| margin.skip(start))
	{
		Ok(position) => position,
		Err(position) => {
			let line = context.source[position..].lines().next().unwrap_or("");
			context.error_with_code(
				"E-STR-14",
				"This line does not start with the indentation of the closing quote of its text: write the same tabs and spaces before it, or move the closing quote to the left",
				position,
				position + line.len(),
			);
			*margin = None;
			position
		}
	}
}

/// Add a part of a string written as is, with its line breaks normalized to `\n`.
fn push_segment(literal: &mut String, segment: &str) {
	if segment.contains('\r') {
		literal.push_str(&segment.replace("\r\n", "\n"));
	} else {
		literal.push_str(segment);
	}
}

/// Parse the expression interpolated in `source[start..end]`.
fn parse_interpolation(context: &mut Context<'_>, start: usize, end: usize) -> usize {
	context.with_sub_tokens(start, end, |context| {
		context.skip_stops();
		let expression = parse_expression(
			context,
			Priority::None,
			ExpressionContext::expression(),
			&[],
		);
		context.skip_stops();
		if !context.done() {
			let found = context.describe_token();
			context.error_at_token(format!(
				"Unexpected {found} in the interpolated expression: a string interpolates one expression"
			));
		}
		expression
	})
}
