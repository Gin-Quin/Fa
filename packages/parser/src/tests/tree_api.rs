//! The API of the tree for the checker and the language server.

use std::sync::Arc;

use crate::nodes::{Name, Node};
use crate::parsing::parse::{parse, parse_shared};
use crate::source::SourceSpan;

#[test]
fn children_lists_every_child() {
	let tree = parse("let total = price * (1 + rate)");
	let mut visited = vec![false; tree.nodes.len()];
	let mut stack = vec![tree.root];
	while let Some(index) = stack.pop() {
		visited[index] = true;
		stack.extend(tree.at(index).children());
	}
	assert!(visited.iter().all(|visited| *visited));
}

#[test]
fn children_of_a_lambda_include_its_signature() {
	let tree = parse("(a: Integer): Integer throws E => a");
	let Node::Module { statements } = tree.at(tree.root) else {
		panic!("expected a module");
	};
	assert_eq!(tree.at(statements[0]).children().count(), 4);
}

#[test]
fn kind_name_names_the_variant() {
	let tree = parse("f(x)");
	let Node::Module { statements } = tree.at(tree.root) else {
		panic!("expected a module");
	};
	assert_eq!(tree.at(statements[0]).kind_name(), "FunctionCall");
	assert_eq!(tree.at(tree.root).kind_name(), "Module");
}

#[test]
fn names_point_into_the_source() {
	let tree = parse("let count = 1");
	let Node::Module { statements } = tree.at(tree.root) else {
		panic!("expected a module");
	};
	let Node::Let { name, .. } = tree.at(statements[0]) else {
		panic!("expected a declaration");
	};
	assert_eq!(tree.name(*name), "count");
	assert_eq!(*name, Name::new(4, 9));
}

#[test]
fn shared_source_is_not_copied() {
	let source: Arc<str> = Arc::from("let a = 1");
	let tree = parse_shared(source.clone());
	assert!(Arc::ptr_eq(&source, &tree.source));
}

#[test]
fn tree_outlives_the_parsed_string() {
	let tree = {
		let source = String::from("let a = 1");
		parse(&source)
	};
	assert_eq!(tree.to_string(), "let a = 1;");
}

#[test]
fn blocks_are_nodes_holding_a_use_before_its_function() {
	let source = "if a {\n\tf()\n\tfunction f = () => 1\n}";
	let tree = parse(source);
	assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
	let Node::Module { statements } = tree.at(tree.root) else {
		panic!("expected a module");
	};
	let Node::If { then_body, .. } = tree.at(statements[0]) else {
		panic!("expected an if");
	};
	let Node::Block { statements } = tree.at(*then_body) else {
		panic!("expected a block");
	};
	assert_eq!(tree.text(*then_body), &source[5..]);
	assert!(matches!(tree.at(statements[0]), Node::FunctionCall { .. }));
	let Node::Function { name, .. } = tree.at(statements[1]) else {
		panic!("expected a function");
	};
	assert_eq!(tree.name(*name), "f");
	assert_eq!(tree.text(statements[1]), "function f = () => 1");
}

#[test]
fn module_holds_a_use_before_its_function() {
	let tree = parse("f()\nfunction f = () => 1");
	assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
	assert_eq!(tree.to_string(), "f();\nfunction f = () => 1;");
	assert_eq!(tree.span(tree.root), crate::SourceSpan::new(0, 24));
}

#[test]
fn documentation_is_the_comment_above_a_declaration() {
	let tree = parse("-- the answer\n-- to everything\nlet answer = 42");
	let Node::Module { statements } = tree.at(tree.root) else {
		panic!("expected a module");
	};
	assert_eq!(
		tree.documentation(statements[0]).as_deref(),
		Some("the answer\nto everything")
	);
}

#[test]
fn blank_line_detaches_the_documentation() {
	let tree = parse("-- a note\n\nlet answer = 42");
	let Node::Module { statements } = tree.at(tree.root) else {
		panic!("expected a module");
	};
	assert_eq!(tree.documentation(statements[0]), None);
}

#[test]
fn a_comment_after_code_documents_nothing() {
	for text in ["note", "💻", "日本語日本語"] {
		let tree = parse(&format!("let a = \"{text}\" -- note\nlet answer = 42"));
		let Node::Module { statements } = tree.at(tree.root) else {
			panic!("expected a module");
		};
		assert_eq!(tree.documentation(statements[1]), None);
	}
}

#[test]
fn diagnostics_have_line_and_column() {
	let tree = parse("let a = 1\nlet = 2");
	let text = tree.diagnostics[0].display(&tree.source_map).to_string();
	assert!(text.starts_with("2:5: error:"), "{text}");
}

#[test]
fn node_is_small() {
	assert!(std::mem::size_of::<Node>() <= 64);
}

#[test]
fn record_sizes() {
	let node = std::mem::size_of::<Node>();
	let span = std::mem::size_of::<SourceSpan>();
	println!("parser record sizes: Node={node} SourceSpan={span}");
	assert_eq!(node, 64);
	assert_eq!(span, 16);
}

#[test]
fn a_pattern_has_a_range_when_one_of_its_alternatives_is_written_as_one() {
	let has_range = |source: &str| {
		let tree = parse(source);
		assert!(!tree.has_errors(), "{source}");
		let mut tests = tree.nodes.iter().filter_map(|node| match node {
			Node::Is { right, .. } | Node::IsIn { right, .. } => Some(*right),
			_ => None,
		});
		tree.has_range(tests.next().expect("a test"))
	};
	for source in [
		"x is 0..5",
		"x is ..",
		"x is not (0..5)",
		"x is in ((0..5))",
		"x is 1 | 2..5",
		"x is not in (none | (2..))",
		"let f = () => x is (1..5)",
		"when true is { x is (1..5) => 1, else => 2 }",
	] {
		assert!(has_range(source), "{source}");
	}
	for source in [
		"x is 1 | 2",
		"x is Integer",
		"x is in passing",
		"x is in items[0..5]",
		"x is in slice(0..5)",
		"x is in [0..5]",
		"x is in do { 0..5 }",
	] {
		assert!(!has_range(source), "{source}");
	}
}
