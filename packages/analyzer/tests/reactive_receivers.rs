//! `Analysis::reactive_receivers` and `reactive_passes` (D24): the functions
//! that receive sources are those a chain of calls reaches from a `state`
//! place, plus those other files may give sources; `reactive_args` keeps
//! only the places that can hold.

use fa_analyzer::analysis::{Analysis, Callee, ReactiveRoot};
use fa_analyzer::modules::CodebaseResolver;
use fa_analyzer::session::Session;

/// The names of the receivers, and of the callees of `reactive_args`.
fn tables(session: &Session, analysis: &Analysis) -> (Vec<String>, Vec<String>) {
	let name = |declaration| {
		let symbol = (0..analysis.symbols.symbol_count())
			.map(fa_analyzer::ids::SymbolId::new)
			.find(|&symbol| analysis.symbols.symbol(symbol).decl_node == declaration)
			.expect("the symbol of a declaration");
		let name = analysis.symbols.symbol(symbol).name;
		session.types.syms.resolve(name).to_string()
	};
	let mut receivers: Vec<String> = analysis
		.reactive_receivers
		.iter()
		.map(|&d| name(d))
		.collect();
	receivers.sort();
	let mut callees: Vec<String> = analysis
		.reactive_args
		.keys()
		.map(|&call| match analysis.call(call).expect("a call").callee {
			Callee::Function(declaration) => name(declaration),
			_ => "another file's".to_string(),
		})
		.collect();
	callees.sort();
	(receivers, callees)
}

#[test]
fn every_link_of_a_chain_from_a_state_value_receives() {
	let (session, file) = fa_analyzer::analyze_source(
		"function pushOne = (items: Array<Integer>): Void mutates items => items.push(1)
function pushTwo = (items: Array<Integer>): Void mutates items => {
	pushOne(items)
	pushOne(items)
}
function relay = (items: Array<Integer>): Void mutates items => pushTwo(items)
function plain = (items: Array<Integer>): Void mutates items => pushOne(items)
state seen = [0]
watch { console.log(\"seen {seen.length}\") }
relay(seen)
mutable other = [0]
plain(other)
",
	);
	let analysis = session.analysis(file);
	assert!(
		analysis.diagnostics.is_empty(),
		"{:?}",
		analysis.diagnostics
	);
	let (receivers, callees) = tables(&session, analysis);
	assert_eq!(receivers, ["pushOne", "pushTwo", "relay"]);
	assert_eq!(callees, ["pushOne", "pushOne", "pushTwo", "relay"]);
	assert_eq!(analysis.reactive_passes.len(), 4);
}

/// `design/reviews/repros/reactive-other-file-callee/hot-state/` in one
/// file: nothing reaches `fill`, so no call passes sources.
#[test]
fn a_chain_rooted_at_nothing_passes_nothing() {
	let (session, file) = fa_analyzer::analyze_source(
		"function pushOne = (items: Array<Integer>, value: Integer): Void mutates items => {
	items.push(value)
}
function fill = (items: Array<Integer>, count: Integer): Void mutates items => {
	for index in 0..count {
		pushOne(items, index)
		if items.length > 64 {
			items.clear()
		}
	}
}
state seen = [0]
watch { console.log(\"seen {seen.length}\") }
mutable items = [0]
fill(items, 300)
console.log(items.length)
",
	);
	let analysis = session.analysis(file);
	assert!(
		analysis.diagnostics.is_empty(),
		"{:?}",
		analysis.diagnostics
	);
	assert_eq!(tables(&session, analysis), (vec![], vec![]));
	assert!(analysis.reactive_passes.is_empty());
}

/// The package of `hot-state/`, its `main` also giving `fill` a `state`
/// value: `fill` may be given sources by another file, so it and what it
/// passes its parameter to receive; `main` has the edge to `fill`.
#[test]
fn an_exported_function_and_what_it_calls_receive() {
	let directory = "../../design/reviews/repros/reactive-other-file-callee/hot-state";
	let read =
		|path: &str| std::fs::read_to_string(format!("{directory}/{path}")).expect("the file");
	let main = "export function = () => {
	state seen = [0]
	watch { console.log(\"seen {seen.length}\") }
	mutable items = [0]
	fill(items, 3)
	fill(seen, 2)
	state bag = Bag { step = 1 }
	bag.grow()
	bag.fill(seen)
}
";
	// another file's methods: `self` is in the paths, not in `sig.params`
	let bag = "function pushOne = (items: Array<Integer>, value: Integer): Void mutates items => {
	items.push(value)
}
export type = {
	step: Integer
	values: Array<Integer> = []
	function grow = (self): Void mutates self => pushOne(self.values, self.step)
	function fill = (self, items: Array<Integer>): Void mutates items => pushOne(items, self.step)
}
";
	let texts = vec![
		("package.fa".to_string(), read("package.fa")),
		("application/main.fa".to_string(), main.to_string()),
		(
			"application/fill.fa".to_string(),
			read("application/fill.fa"),
		),
		("application/Bag.fa".to_string(), bag.to_string()),
	];
	let mut session = Session::new();
	session.set_resolver(Box::new(CodebaseResolver::from_texts(&texts, None)));
	session.analyze_package(Some("application/main"));
	let fill = session.file_of_module("application/fill").expect("fill.fa");
	let analysis = session.analysis(fill);
	assert!(
		analysis.diagnostics.is_empty(),
		"{:?}",
		analysis.diagnostics
	);
	let (receivers, callees) = tables(&session, analysis);
	assert_eq!(callees, ["pushOne"]);
	assert_eq!(receivers, ["fill", "pushOne"]);
	let bag = session.file_of_module("application/Bag").expect("Bag.fa");
	let analysis = session.analysis(bag);
	assert!(
		analysis.diagnostics.is_empty(),
		"{:?}",
		analysis.diagnostics
	);
	assert_eq!(tables(&session, analysis).0, ["fill", "grow", "pushOne"]);
	let main = session.file_of_module("application/main").expect("main.fa");
	let analysis = session.analysis(main);
	assert!(
		analysis.diagnostics.is_empty(),
		"{:?}",
		analysis.diagnostics
	);
	assert!(analysis.reactive_receivers.is_empty());
	// `fill(seen, 2)`, `bag.grow()` (its `self`), `bag.fill(seen)` (its `items`)
	assert_eq!(tables(&session, analysis).1, ["another file's"; 3]);
	let edges: Vec<_> = (analysis.reactive_passes.iter())
		.map(|&(from, module, _)| (from, module))
		.collect();
	let (fill, bag) = (session.module_id(fill), session.module_id(bag));
	assert_eq!(edges.len(), 3, "{edges:?}");
	for module in [fill, bag, bag] {
		assert!(edges.contains(&(None, module)), "{edges:?}");
	}
}

/// A variadic parameter: one place per value given, in order, and one edge
/// per place (`design/decisions.md`, "The source of a variadic parameter is
/// a list source the caller builds").
#[test]
fn a_variadic_parameter_has_one_place_per_value_given() {
	let (session, file) = fa_analyzer::analyze_source(
		"function pushEach = (value: Integer, ...lists: Array<Integer>): Void mutates lists => {
	for index in 0..lists.length {
		lists[index].push(value)
	}
}
state first = [0]
state second = [0]
watch { console.log(\"{first.length} {second.length}\") }
pushEach(1, first, second)
",
	);
	let analysis = session.analysis(file);
	assert!(
		analysis.diagnostics.is_empty(),
		"{:?}",
		analysis.diagnostics
	);
	assert_eq!(
		tables(&session, analysis),
		(vec!["pushEach".to_string()], vec!["pushEach".to_string()])
	);
	let places = analysis
		.reactive_args
		.values()
		.next()
		.expect("the call's entry");
	let roots: Vec<String> = (places.iter())
		.map(|place| match place.as_ref().map(|place| place.root) {
			Some(ReactiveRoot::Value(symbol)) => {
				let name = analysis.symbols.symbol(symbol).name;
				session.types.syms.resolve(name).to_string()
			}
			other => format!("{other:?}"),
		})
		.collect();
	assert_eq!(roots, ["None", "first", "second"]);
	assert_eq!(analysis.reactive_passes.len(), 2);
}

/// The names of the entries of `reactive_elements`: each loop variable with
/// the root of its collection's place.
fn elements(session: &Session, analysis: &Analysis) -> Vec<(String, String)> {
	let name = |symbol| {
		let name = analysis.symbols.symbol(symbol).name;
		session.types.syms.resolve(name).to_string()
	};
	let mut entries: Vec<(String, String)> = (analysis.reactive_elements.iter())
		.map(|(&symbol, place)| match place.root {
			ReactiveRoot::Value(root) | ReactiveRoot::Element(root) => (name(symbol), name(root)),
			other => (name(symbol), format!("{other:?}")),
		})
		.collect();
	entries.sort();
	entries
}

#[test]
fn a_loop_writing_through_its_variable_has_an_element_source() {
	let (session, file) = fa_analyzer::analyze_source(
		"state lists = [[0], [0]]
state grid = [[1, 2], [3, 4]]
watch { console.log(\"{lists} {grid}\") }
for list in lists {
	list.push(1)
}
for row in grid {
	for cell in row {
		cell = cell * 10
	}
}
",
	);
	let analysis = session.analysis(file);
	assert!(
		analysis.diagnostics.is_empty(),
		"{:?}",
		analysis.diagnostics
	);
	assert_eq!(
		elements(&session, analysis),
		[("cell", "row"), ("list", "lists"), ("row", "grid")]
			.map(|(a, b)| (a.to_string(), b.to_string()))
	);
}

#[test]
fn a_loop_that_only_reads_has_no_element_source() {
	let (session, file) = fa_analyzer::analyze_source(
		"state lists = [[0], [0]]
watch {
	for list in lists {
		console.log(\"{list.length}\")
	}
}
for list in lists {
	console.log(\"{list.length}\")
}
",
	);
	let analysis = session.analysis(file);
	assert!(
		analysis.diagnostics.is_empty(),
		"{:?}",
		analysis.diagnostics
	);
	assert!(elements(&session, analysis).is_empty());
}
