//! Declarations: `let`, `mutable`, `use`, `static`, `state`, `derived`, `reuse`, `type`,
//! `namespace`, their destructuring forms, and the generic parameters of types and functions.

use crate::context::Context;
use crate::nodes::{DeclarationKind, Node};
use crate::parsing::is_stop_token::{can_start_expression, is_parenthesis_open, is_stop_token};
use crate::parsing::parse_delimited::parse_delimited;
use crate::parsing::parse_expression::{ExpressionContext, parse_expression};
use crate::parsing::parse_generic_list::{
	parse_generic_list, report_spaced_generic_open, written_generic_list,
};
use crate::parsing::parse_pattern::{is_pattern_start, parse_pattern};
use crate::priority::Priority;
use crate::tokens::TokenKind;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum VariableDeclarationKind {
	Let,
	Static,
	Mutable,
	Use,
	MutableUse,
	State,
	Derived,
}

impl VariableDeclarationKind {
	fn keyword(self) -> &'static str {
		match self {
			VariableDeclarationKind::Let => "let",
			VariableDeclarationKind::Static => "static",
			VariableDeclarationKind::Mutable => "mutable",
			VariableDeclarationKind::Use => "use",
			VariableDeclarationKind::MutableUse => "mutable use",
			VariableDeclarationKind::State => "state",
			VariableDeclarationKind::Derived => "derived",
		}
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeDeclarationKind {
	Type,
	Namespace,
}

/// Tokens that end a type annotation, like `Integer` in `let value: Integer = 12`.
pub(crate) const TYPE_ANNOTATION_STOP_TOKENS: [TokenKind; 5] = [
	TokenKind::Equal,
	TokenKind::Comma,
	TokenKind::ParenthesisClose,
	TokenKind::BracesClose,
	TokenKind::BracketsClose,
];

/// Parse `let`, `mutable`, `use`, `mutable use`, `static`, `state` and `derived` declarations,
/// starting at the keyword: `let name: Type = value`, or a destructuring like `let { a } = b`.
pub(crate) fn parse_variable_declaration<'source>(
	context: &mut Context<'source>,
	kind: VariableDeclarationKind,
	stop_at: &[TokenKind],
) -> usize {
	let start = context.token().start;
	let keyword = kind.keyword();
	context.go_to_next_token();

	if is_pattern_start(context.kind()) {
		return parse_destructuring_declaration(context, kind, start, stop_at);
	}

	// `mutable type`, `let function`...: report the keyword, and parse the declaration
	if matches!(
		context.kind(),
		TokenKind::Type | TokenKind::Namespace | TokenKind::Function | TokenKind::Async
	) {
		let what = match context.kind() {
			TokenKind::Type => "a type",
			TokenKind::Namespace => "a namespace",
			_ => "a function",
		};
		let declaration = context.describe_token();
		let declaration_start = context.token().start;
		context.error(
			format!(
				"`{keyword}` can't declare {what}: remove `{keyword}` and write {declaration} alone"
			),
			start,
			declaration_start,
		);
		return parse_expression(
			context,
			Priority::None,
			ExpressionContext::new(true, false),
			stop_at,
		);
	}

	if context.kind() != TokenKind::Identifier {
		let found = context.describe_token();
		let message = format!("Expected a name after `{keyword}`, found {found}");
		context.error_expected_name(message);
		context.skip_to_statement_end();
		let end = context.last_end();
		return context.insert(Node::Invalid, start, end);
	}

	let name_text = context.slice();
	let name = context.name();
	let name_end = context.token().end;
	context.go_to_next_token();

	let type_expression = parse_optional_type_annotation(context);

	let expression = if context.kind() == TokenKind::Equal {
		context.go_to_next_token();
		Some(parse_expression(
			context,
			Priority::PrefixKeyword,
			ExpressionContext::expression(),
			stop_at,
		))
	} else {
		None
	};

	let requires_a_value = matches!(
		kind,
		VariableDeclarationKind::Use
			| VariableDeclarationKind::MutableUse
			| VariableDeclarationKind::Static
	);
	if expression.is_none() && (requires_a_value || type_expression.is_none()) {
		let message = if requires_a_value {
			format!("A `{keyword}` declaration needs a value: write `{keyword} {name_text} = ...`")
		} else {
			format!(
				"Expected `=` or `:` after `{keyword} {name_text}`: give it a value (`= ...`) or a type (`: Type`)"
			)
		};
		context.error_at_token(message);
	}

	// `let f = (x) => …` parses: the checker reports it (E-DECL-6)
	let end = expression
		.or(type_expression)
		.map_or(name_end, |index| context.span(index).end);
	let node = match kind {
		VariableDeclarationKind::Let => Node::Let {
			name,
			type_expression,
			expression,
		},
		VariableDeclarationKind::Mutable => Node::Mutable {
			name,
			type_expression,
			expression,
		},
		VariableDeclarationKind::State => Node::State {
			name,
			type_expression,
			expression,
		},
		VariableDeclarationKind::Derived => Node::Derived {
			name,
			type_expression,
			expression,
		},
		VariableDeclarationKind::Use
		| VariableDeclarationKind::MutableUse
		| VariableDeclarationKind::Static => {
			let expression = match expression {
				Some(expression) => expression,
				None => context.insert_missing(),
			};
			if kind == VariableDeclarationKind::Static {
				Node::Static {
					name,
					type_expression,
					expression,
				}
			} else {
				Node::Use {
					name,
					type_expression,
					expression,
					is_mutable: kind == VariableDeclarationKind::MutableUse,
				}
			}
		}
	};

	context.insert(node, start, end)
}

/// Parse `reuse name = value`, which moves a `mutable use` reference
pub(crate) fn parse_reuse(context: &mut Context<'_>, stop_at: &[TokenKind]) -> usize {
	let start = context.token().start;
	context.go_to_next_token();

	if context.kind() != TokenKind::Identifier {
		context.error_expected_name(
			"Expected the name of a `mutable use` reference after `reuse`, like `reuse best = player`",
		);
		context.skip_to_statement_end();
		let end = context.last_end();
		return context.insert(Node::Invalid, start, end);
	}

	let name_text = context.slice();
	let name = context.name();
	context.go_to_next_token();

	let expression = if context.kind() == TokenKind::Equal {
		context.go_to_next_token();
		parse_expression(
			context,
			Priority::PrefixKeyword,
			ExpressionContext::expression(),
			stop_at,
		)
	} else {
		context.error_at_token(format!(
			"Expected `=` after `reuse {name_text}`, like `reuse {name_text} = other`"
		));
		context.insert_missing()
	};
	let end = context.span(expression).end;

	context.insert(Node::Reuse { name, expression }, start, end)
}

/// Parse a destructuring declaration, like `let { a, b as c } = object`
fn parse_destructuring_declaration(
	context: &mut Context<'_>,
	kind: VariableDeclarationKind,
	start: usize,
	stop_at: &[TokenKind],
) -> usize {
	let keyword = kind.keyword();
	let declaration_kind = match kind {
		VariableDeclarationKind::Let => DeclarationKind::Let,
		VariableDeclarationKind::Mutable => DeclarationKind::Mutable,
		VariableDeclarationKind::Use => DeclarationKind::Use,
		VariableDeclarationKind::MutableUse => DeclarationKind::MutableUse,
		VariableDeclarationKind::Static
		| VariableDeclarationKind::State
		| VariableDeclarationKind::Derived => {
			context.error_at_token(format!(
				"A `{keyword}` value can't be destructured: declare it with a name, like `{keyword} name = ...`"
			));
			DeclarationKind::Let
		}
	};

	let pattern = parse_pattern(context);

	if context.kind() == TokenKind::Colon {
		context.error_at_token(
			"A destructuring declaration has no type annotation: the type comes from the value",
		);
		parse_optional_type_annotation(context);
	}

	let expression = if context.kind() == TokenKind::Equal {
		context.go_to_next_token();
		parse_expression(
			context,
			Priority::PrefixKeyword,
			ExpressionContext::expression(),
			stop_at,
		)
	} else {
		context.error_at_token(format!(
			"Expected `=` after the pattern: a destructuring declaration needs a value, like `{keyword} {{ a, b }} = object`"
		));
		context.insert_missing()
	};
	let end = context.span(expression).end;

	context.insert(
		Node::Destructuring {
			kind: declaration_kind,
			pattern,
			expression,
		},
		start,
		end,
	)
}

/// Parse `type Name(Parameters) = expression` or `namespace name = expression`.
pub(crate) fn parse_type_declaration(
	context: &mut Context<'_>,
	kind: TypeDeclarationKind,
	stop_at: &[TokenKind],
) -> usize {
	let start = context.token().start;
	let keyword = match kind {
		TypeDeclarationKind::Type => "type",
		TypeDeclarationKind::Namespace => "namespace",
	};
	context.go_to_next_token();

	if context.kind() != TokenKind::Identifier {
		let found = context.describe_token();
		context.error_expected_name(format!("Expected a name after `{keyword}`, found {found}"));
		context.skip_to_statement_end();
		return context.insert(Node::Invalid, start, context.last_end());
	}

	// The tokenizer keeps the declaration keyword when a name follows.
	let name_text = context.slice();
	let name = context.name();
	context.go_to_next_token();

	if kind == TypeDeclarationKind::Namespace && opens_generic_parameters(context.kind()) {
		context.error_at_token(
			"A namespace has no parameters: only types and functions can be generic",
		);
	}
	let GenericParameters {
		parameters,
		angle_brackets,
	} = parse_optional_generic_parameters(context);

	let expression = parse_declaration_value(
		context,
		&format!("{keyword} {name_text}"),
		if kind == TypeDeclarationKind::Type {
			ExpressionContext::type_expression()
		} else {
			ExpressionContext::new(true, false)
		},
		stop_at,
	);
	let end = context.span(expression).end;

	let node = match kind {
		TypeDeclarationKind::Type => Node::Type {
			name,
			parameters,
			angle_brackets,
			expression,
		},
		TypeDeclarationKind::Namespace => Node::Namespace { name, expression },
	};
	context.insert(node, start, end)
}

/// Parse `= value` after a declared name (`declaration` is how the declaration starts, for
/// diagnostics). A missing `=` is reported, and the value is parsed anyway if there is one.
pub(crate) fn parse_declaration_value(
	context: &mut Context<'_>,
	declaration: &str,
	expression_context: ExpressionContext,
	stop_at: &[TokenKind],
) -> usize {
	if context.kind() == TokenKind::Equal {
		context.go_to_next_token();
	} else {
		let found = context.describe_token();
		context.error_at_token(format!("Expected `=` after `{declaration}`, found {found}"));
		if !can_start_expression(context.kind()) || is_stop_token(stop_at, context.kind()) {
			return context.insert_missing();
		}
	}

	parse_expression(
		context,
		Priority::PrefixKeyword,
		expression_context,
		stop_at,
	)
}

/// The generic parameters of a declaration, and whether they are written `<…>` (`false`: the
/// parenthesized spelling of the transition, or no parameters).
pub(crate) struct GenericParameters {
	pub parameters: Vec<usize>,
	pub angle_brackets: bool,
}

/// Parse one generic parameter, like `Item`, `Value: Integer | Float`, `Index = Integer` or
/// `rows: Integer`. A capitalized parameter is a type parameter, a lowercase one is a
/// compile-time value.
fn parse_generic_parameter(context: &mut Context<'_>, stop_at: &[TokenKind]) -> usize {
	if context.kind() != TokenKind::Identifier {
		let found = context.describe_token();
		context.error_expected_name(format!(
			"Expected a generic parameter, like `Item`, `Value: Integer | Float` or `rows: Integer`, found {found}"
		));
	}
	let parameter = parse_expression(
		context,
		Priority::Comma,
		ExpressionContext::expression(),
		stop_at,
	);
	let name_and_type = match context.at(parameter) {
		Node::Identifier { name } => Some((*name, false)),
		Node::Assignment {
			name,
			type_expression,
			..
		} => match context.at(*name) {
			Node::Identifier { name } => Some((*name, type_expression.is_some())),
			_ => None,
		},
		_ => None,
	};
	let span = context.span(parameter);
	match name_and_type {
		Some((name, has_type)) => {
			let name_text = context.name_text(name);
			let is_type_parameter =
				name_text.starts_with(|character: char| character.is_ascii_uppercase());
			if !is_type_parameter && !has_type {
				context.error_with_code(
					"GN001",
					format!(
						"The compile-time value parameter `{name_text}` needs a type, like `{name_text}: Integer`. Type parameters are capitalized"
					),
					span.start,
					span.end,
				);
			}
		}
		None => context.error(
			"Expected a generic parameter, like `Item`, `Value: Integer | Float` or `rows: Integer`",
			span.start,
			span.end,
		),
	}
	parameter
}

/// Parse the generic parameters written after a declared name, between `<` and `>`, like
/// `<Item>`, `<Value: Integer | Float>`, `<Index = Integer>` or `<rows: Integer>`, or between
/// parentheses, the spelling of the transition: `(Item)`.
pub(crate) fn parse_generic_parameters(context: &mut Context<'_>) -> GenericParameters {
	let open = context.token();
	if matches!(open.kind, TokenKind::GenericOpen | TokenKind::LessThan) {
		// `type Pair< Left, Right>`: reported, and read as a generic list
		let closing = if open.kind == TokenKind::LessThan {
			report_spaced_generic_open(context);
			TokenKind::GreaterThan
		} else {
			TokenKind::GenericClose
		};
		let (parameters, _) = parse_generic_list(
			context,
			closing,
			None,
			&[TokenKind::Comma, closing],
			parse_generic_parameter,
		);
		return GenericParameters {
			parameters,
			angle_brackets: true,
		};
	}

	let list = written_generic_list(context);
	context.error_at_token_with_code(
		"GN031",
		format!(
			"Generic parameters use angle brackets: write `<{list}>`. Run `fa migrate-generics --write <path>` to update existing code"
		),
	);
	let (parameters, _) = parse_delimited(context, TokenKind::ParenthesisClose, |context| {
		parse_generic_parameter(context, &[TokenKind::Comma, TokenKind::ParenthesisClose])
	});
	if parameters.is_empty() {
		context.error(
			"Generic parameters can't be empty: remove the `()`",
			open.start,
			context.last_end(),
		);
	}
	GenericParameters {
		parameters,
		angle_brackets: false,
	}
}

/// Parse the generic parameters if the current token opens them: `<`, or `(` (the
/// parenthesized spelling of the transition).
pub(crate) fn parse_optional_generic_parameters(context: &mut Context<'_>) -> GenericParameters {
	if opens_generic_parameters(context.kind()) {
		parse_generic_parameters(context)
	} else {
		GenericParameters {
			parameters: Vec::new(),
			angle_brackets: false,
		}
	}
}

/// A generic function, from its `<`: the generic parameters belong to the function value, like
/// `<Item>(items: Array<Item>): Item? => items.get(0)`, a method
/// `<Output>(self, transform: (item: Item) => Output) => …`, or a generic function type
/// `<T>(value: T) => T`. The parameters are stored in the signature of the `ArrowFunction`.
pub(crate) fn parse_generic_function(
	context: &mut Context<'_>,
	expression_context: ExpressionContext,
	stop_at: &[TokenKind],
) -> usize {
	const EXAMPLE: &str = "like `<Item>(items: Array<Item>): Item? => items.get(0)`";
	let start = context.token().start;
	let (generics, _) = parse_generic_list(
		context,
		TokenKind::GenericClose,
		None,
		&[TokenKind::Comma, TokenKind::GenericClose],
		parse_generic_parameter,
	);
	if !is_parenthesis_open(context.kind()) {
		context.error_at_token(format!(
			"Expected the parameters of a generic function after its generic list, {EXAMPLE}"
		));
		let end = context.last_end();
		return context.insert(Node::Invalid, start, end);
	}
	let function = parse_expression(context, Priority::Assignment, expression_context, stop_at);
	if let Node::ArrowFunction { signature, .. } = context.tree.at_mutable(function) {
		signature.generics = generics;
		context.tree.spans[function].start = start;
		function
	} else {
		let span = context.span(function);
		context.error(
			format!("A generic list `<…>` is followed by a function, {EXAMPLE}"),
			span.start,
			span.end,
		);
		function
	}
}

/// Report the generic parameters written after the name of a function, like
/// `function first<Item> = …`: they belong to its value, `function first = <Item>(…) => …`.
pub(crate) fn report_generic_parameters_on_a_function_name(
	context: &mut Context<'_>,
	declaration: &str,
) {
	if matches!(context.kind(), TokenKind::GenericOpen | TokenKind::LessThan) {
		let list = written_generic_list(context);
		context.error_at_token(format!(
			"The generic parameters of a function belong to its value: write `{declaration} = <{list}>(…) => …`"
		));
	} else if is_parenthesis_open(context.kind()) {
		let list = written_generic_list(context);
		context.error_at_token_with_code(
			"GN031",
			format!(
				"The generic parameters of a function belong to its value: write `{declaration} = <{list}>(…) => …`. Run `fa migrate-generics --write <path>` to update existing code"
			),
		);
	}
}

/// Whether a token after a declared name opens its generic parameters: `<` (with or without a
/// space after it), or `(`.
pub(crate) fn opens_generic_parameters(kind: TokenKind) -> bool {
	matches!(kind, TokenKind::GenericOpen | TokenKind::LessThan) || is_parenthesis_open(kind)
}

/// Parse `: Type` if the current token is `:`.
pub(crate) fn parse_optional_type_annotation(context: &mut Context<'_>) -> Option<usize> {
	if context.kind() != TokenKind::Colon {
		return None;
	}
	context.go_to_next_token();
	Some(parse_expression(
		context,
		Priority::Assignment,
		ExpressionContext::type_expression(),
		&TYPE_ANNOTATION_STOP_TOKENS,
	))
}
