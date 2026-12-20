use crate::context::Context;
use crate::nodes::Node;
use crate::parsing::parse_declaration::{
	GenericParameters, parse_declaration_value, parse_optional_generic_parameters,
	parse_optional_type_annotation, report_generic_parameters_on_a_function_name,
};
use crate::parsing::parse_expression::ExpressionContext;
use crate::tokens::TokenKind;

/// Parse a function declaration, starting at the `function` keyword:
/// `function name = <function expression>`, `function name(Item) = ...` or
/// `function name: FunctionType = ...`. `start` is the start of the declaration (the `async`
/// keyword of an asynchronous function).
pub fn parse_function_declaration(
	context: &mut Context<'_>,
	is_async: bool,
	start: usize,
) -> usize {
	context.go_to_next_token(); // skip `function`

	if context.kind() != TokenKind::Identifier {
		let found = context.describe_token();
		context.error_expected_name(format!(
			"Expected the name of the function after `function`, found {found}"
		));
		context.skip_to_statement_end();
		let end = context.last_end();
		return context.insert(Node::Invalid, start, end);
	}

	let name_text = context.slice();
	let name = context.name();
	context.go_to_next_token();

	report_generic_parameters_on_a_function_name(context, &format!("function {name_text}"));
	let GenericParameters {
		parameters,
		angle_brackets,
	} = parse_optional_generic_parameters(context);

	let type_expression = parse_optional_type_annotation(context);

	let expression = parse_declaration_value(
		context,
		&format!("function {name_text}"),
		ExpressionContext::expression(),
		&[
			TokenKind::Comma,
			TokenKind::ParenthesisClose,
			TokenKind::BracesClose,
			TokenKind::BracketsClose,
		],
	);
	let end = context.span(expression).end;

	if is_async
		&& !matches!(
			context.at(expression),
			Node::ArrowFunction { .. } | Node::Invalid
		) {
		let span = context.span(expression);
		context.error(
			"An `async` function is declared with its parameters and body, like `async function load = (url: String) => ...`",
			span.start,
			span.end,
		);
	}

	context.insert(
		Node::Function {
			name,
			is_async,
			parameters,
			angle_brackets,
			type_expression,
			expression,
		},
		start,
		end,
	)
}

pub(crate) fn parse_predicate(
	context: &mut Context<'_>,
	start: usize,
	exported: bool,
	stop_at: &[TokenKind],
) -> usize {
	context.go_to_next_token();
	let name = if exported {
		None
	} else {
		if context.kind() != TokenKind::Identifier {
			context.error_expected_name("Expected a name after `predicate`");
		}
		let name = context.name();
		context.go_to_next_token();
		Some(name)
	};
	let before = context.tree.diagnostics.len();
	let expression = parse_declaration_value(
		context,
		"predicate",
		ExpressionContext::expression(),
		stop_at,
	);
	let span = context.span(expression);
	if context.tree.diagnostics.len() == before
		&& let Some(message) = predicate_error(context, expression)
	{
		context.error(message, span.start, span.end);
	}
	context.insert(Node::Predicate { name, expression }, start, span.end)
}

fn predicate_error(context: &Context<'_>, expression: usize) -> Option<&'static str> {
	let Node::ArrowFunction { signature, body } = context.at(expression) else {
		return Some("A predicate is written `predicate name = (parameters) => condition`");
	};
	if signature.is_async {
		return Some("A predicate cannot be asynchronous");
	}
	if signature.return_type_expression.is_some() {
		return Some("A predicate always returns `Boolean`: omit the result type");
	}
	if signature.errors.is_some()
		|| !signature.requirements.is_empty()
		|| !signature.mutations.is_empty()
		|| !signature.invalidations.is_empty()
	{
		return Some("A predicate cannot declare effects");
	}
	if !signature.clauses.is_empty() {
		return Some("A predicate cannot declare `where` or `ensures`");
	}
	for parameter in &signature.parameters {
		let typed_name = matches!(
			context.at(*parameter),
			Node::Assignment { name, type_expression: Some(_), .. }
				if matches!(context.at(*name), Node::Identifier { .. })
		);
		if !typed_name {
			return Some("A predicate takes named, typed parameters like `x: Integer`");
		}
	}
	if matches!(context.at(*body), Node::Block { .. }) {
		return Some("A predicate body is a single condition");
	}
	None
}
