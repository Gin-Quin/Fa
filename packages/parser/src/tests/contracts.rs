use super::helpers::{assert_has_error, assert_no_diagnostics, assert_statement};
use crate::parse;

#[test]
fn contracts_follow_effects() {
	assert_statement(
		"function at = (i: Integer): Integer throws E requires store: Store mutates store invalidates store.items\nwhere i >= 0\nwhere i < store.size\nensures result >= i\n=> i",
		"function at = (i: Integer): Integer throws E requires store: Store mutates store invalidates store.items where (i >= 0) where (i < store.size) ensures (result >= i) => i",
	);
	assert_statement(
		"(x) where ready ensures done => x",
		"(x) where ready ensures done => x",
	);
	let source = "function check = (x: Integer?) where not missing(x) and 0 <= x < 10 or valid(x) ensures x is not none => {}";
	assert_no_diagnostics(&parse(source), source);
}

#[test]
fn function_types_with_contracts() {
	assert_statement(
		"type Reader = (n: Integer) => Integer throws E\nwhere n >= 0 ensures result >= n",
		"type Reader = (n: Integer) => Integer throws E where (n >= 0) ensures (result >= n)",
	);
	assert_statement(
		"let read: (n: Integer) => Integer where n >= 0 = get",
		"let read: (n: Integer) => Integer where (n >= 0) = get",
	);
	assert_statement(
		"type Readers = Array<((n: Integer) => Integer where n > 0)>",
		"type Readers = Array<((n: Integer) => Integer where (n > 0))>",
	);
	assert_has_error("type Readers = Array<(n: Integer) => Integer where valid(n)>");
}

#[test]
fn predicate_declarations() {
	for declaration in ["predicate valid", "export predicate"] {
		let source =
			format!("{declaration} = <Item>(items: Array<Item>, i: Integer) => i < items.length");
		assert_statement(
			&source,
			&source.replace("i < items.length", "(i < items.length)"),
		);
	}
	for source in [
		"namespace Checks = { predicate valid = (x: Integer) => x > 0 }",
		"function f = () => { predicate valid = (x: Integer) => x > 0\n valid(1) }",
		"predicate valid = (x: Integer = 1) => valid(x)",
	] {
		assert_no_diagnostics(&parse(source), source);
	}
}

#[test]
fn contract_names() {
	for name in ["predicate", "result", "old", "new"] {
		let source = format!("let {name} = 1");
		assert_statement(&source, &source);
	}
	assert_statement("predicate(result, old, new)", "predicate(result, old, new)");
	assert_has_error("let where = 1");
	assert_has_error("let ensures = 1");
}

#[test]
fn invalid_predicates() {
	for value in [
		"(x: Integer): Boolean => true",
		"() throws E => true",
		"() where ready => true",
		"() ensures result => true",
		"(x) => true",
		"(...xs: Integer) => true",
		"() => { true }",
		"other",
	] {
		assert_has_error(&format!("predicate valid = {value}"));
	}
}

#[test]
fn misplaced_clauses() {
	for source in [
		"function f = () where => 0",
		"function f = () where ready",
		"function f = () => where ready",
		"function f = () where ready requires data: Store mutates data ensures done => 0",
		"function f = () where ensures done => 0",
		"function f = () => 0 where ready",
		"function f = () => {} ensures done",
		"function f = () ensures done where ready where allowed => 0",
		"function f = () where ready throws E => 0",
		"type F = () => Integer ensures done where ready",
		"type F = () => Integer where ready throws E",
		"type F = () where ready => Integer",
	] {
		let tree = parse(source);
		assert_eq!(
			tree.diagnostics.len(),
			1,
			"{source}: {:?}",
			tree.diagnostics
		);
		for keyword in ["where", "ensures"] {
			assert_eq!(
				tree.to_string().matches(keyword).count(),
				source.matches(keyword).count(),
				"{tree}"
			);
		}
	}
}

#[test]
fn nested_function_types() {
	for source in [
		"type Factory = () => ((x: Integer) => Integer where x > 0)",
		"function factory = (): ((x: Integer) => Integer where x > 0) where ready => f",
		"function run = (callback: ((n: Integer) => Integer where n >= 0)) => callback(0)",
		"export type = (n: Integer) => Integer where n >= 0",
		"type Check = <Item>(items: Array<Item>) => Boolean where items.length > 0",
		"type Check = (n: Integer) => Integer requires data: Store mutates data where n > 0",
		"type Check = (n: Integer) => (Integer | String) where n > 0",
	] {
		assert_no_diagnostics(&parse(source), source);
	}
	assert_has_error(
		"function run = (callback: (n: Integer) => Integer where n >= 0) => callback(0)",
	);
}

#[test]
fn clauses_keep_their_spans_and_order() {
	let source = "(x) ensures (x > 0) where valid(x) => x";
	let tree = crate::parse_single_statement(source);
	assert_eq!(tree.diagnostics.len(), 1);
	let crate::Node::ArrowFunction { signature, body } = tree.at(tree.root) else {
		panic!("expected a function")
	};
	assert_eq!(tree.text(*body), "x");
	assert_eq!(
		signature
			.clauses
			.iter()
			.map(|clause| tree.text(*clause))
			.collect::<Vec<_>>(),
		["ensures (x > 0)", "where valid(x)"]
	);
	assert_eq!(tree.diagnostics[0].span, crate::SourceSpan::new(20, 25));
}
