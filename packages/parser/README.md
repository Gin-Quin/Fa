# Fa parser

`parse(&str)` parses a module. Use `parse_shared(Arc<str>)` to reuse the source allocation or `parse_single_statement(&str)` to make one statement the root and diagnose trailing input. All three return a [TypedSyntaxTree](src/typed_syntax_tree.rs) even on malformed input. It owns the source, nodes, parallel spans, comment spans and diagnostics. Children are node indices. Resolve a name with `tree.name(name)`.

## Adding syntax

1. Check the [language specification](../../documentation/README.md) and [precedence](../../documentation/operations/arithmetic.md). For a new token, update [tokenization](src/tokenize.rs) and [TokenKind and its describe method](src/tokens.rs). Check line breaks on both sides of the token. The tokenizer decides whether a newline becomes `Stop` or continues the expression.
2. Add the variant to [Node](src/nodes.rs), expose its children through `for_each_child`, name it in `kind_name` and render it in `TypedSyntaxTree::node_to_string`. The [tree API tests](src/tests/tree_api.rs) cap `Node` at 64 bytes.
3. Handle prefixes in [parse_expression.rs](src/parsing/parse_expression.rs) and infix or postfix forms in [parse_expression_right.rs](src/parsing/parse_expression_right.rs). Set [Priority](src/priority.rs) and respect the caller's `stop_at` tokens. Follow `List!` for flat chains and `Binary!` for binary nodes. Reuse [parse_delimited](src/parsing/parse_delimited.rs) for bracketed items separated by commas or newlines.
4. Add cases under [src/tests](src/tests) using the [assertion helpers](src/tests/helpers.rs). Cover precedence, line breaks, missing operands or delimiters and recovery into the next statement.

## Recovery and depth

- Malformed input must never panic or hang. Report the offending span and a suggested fix with `error` or `error_at_token` on [Context](src/context.rs). Use `Node::Invalid` for an unparseable expression.
- Each loop must advance or exit. Leave a separator or closing token for the enclosing construct when it can resume there. See [recovery tests](src/tests/recovery.rs).
- Count recursive calls and each link that wraps the preceding tree in `context.depth`. Even an iterative loop over `f()()` builds a deeper tree at each call. Follow `parse_expression` and [parse_pattern](src/parsing/parse_pattern.rs) to restore depth on return and call `skip_too_deep_code` at the limit. This also protects recursive tree walkers.

## Tests

Run `cargo test -p fa-parser` from the repository root. [doc_snippets](tests/doc_snippets.rs) checks documentation examples, tree structure and recovery on truncated and garbled input. Register deliberate syntax errors in `EXPECTED_ERRORS`. Run the larger set of malformed inputs with `cargo test -p fa-parser --test doc_snippets -- --ignored`.
