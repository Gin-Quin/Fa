use std::sync::Arc;

use crate::context::Context;
use crate::nodes::Node;
use crate::parsing::parse_block_body::parse_statements;
use crate::tokens::TokenKind;
use crate::typed_syntax_tree::TypedSyntaxTree;

/// Parse a file. The root of the tree is a `Node::Module`. Never panics: the problems found are
/// in `tree.diagnostics`, and the code that could not be parsed is `Node::Invalid`.
/// The tree keeps a copy of the source (see `parse_shared` to share it instead).
pub fn parse(source: &str) -> TypedSyntaxTree {
	parse_shared(Arc::from(source))
}

/// Parse a file whose text is shared, like a document of a language server: the tree keeps the
/// `Arc` instead of a copy.
pub fn parse_shared(source: Arc<str>) -> TypedSyntaxTree {
	let context = Context::new(&source, source.clone());
	parse_module(context, 0)
}

/// Independent module roots in one node arena. Each token stream ends at
/// the end of its own file. Names and spans stay valid across module calls.
pub struct ParsedFiles {
	pub tree: TypedSyntaxTree,
	pub roots: Vec<usize>,
}

impl ParsedFiles {
	/// The text of a file, without the byte that ends it.
	pub fn text(&self, file: usize) -> &str {
		let source = &self.tree.source;
		let range = self.tree.source_map.file_range(file);
		&source[range.start..range.end.min(source.len()) - 1]
	}
}

pub fn parse_files(files: &[(&str, &str)]) -> ParsedFiles {
	if files.is_empty() {
		return ParsedFiles {
			tree: parse(""),
			roots: Vec::new(),
		};
	}
	// A separate byte for each end-of-file keeps even empty files distinct.
	let mut text = String::new();
	let mut ranges = Vec::with_capacity(files.len());
	for &(file, source) in files {
		let start = text.len();
		text.push_str(source);
		ranges.push((file, start, text.len()));
		text.push('\n');
	}
	let shared: Arc<str> = text.into();
	let mut tree = TypedSyntaxTree::new(shared.clone());
	let mut roots = Vec::with_capacity(files.len());
	for (file, start, end) in ranges {
		tree.source_map.add_file(start, file);
		// A file for the platform is no Fa code: its module is empty, and its text stays.
		let end = if file.ends_with(".js") { start } else { end };
		tree = parse_module(Context::module(&shared[..end], tree, start), start);
		roots.push(tree.root);
	}
	ParsedFiles { tree, roots }
}

fn parse_module(mut context: Context<'_>, start: usize) -> TypedSyntaxTree {
	let statements = parse_statements(&mut context, TokenKind::End);

	let (start, end) = match (statements.first(), statements.last()) {
		(Some(first), Some(last)) => (context.span(*first).start, context.span(*last).end),
		_ => (start, start),
	};
	let root = context.insert(Node::Module { statements }, start, end);

	let mut tree = context.tree;
	tree.root = root;
	tree
}
