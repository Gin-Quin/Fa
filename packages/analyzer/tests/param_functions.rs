//! `Analysis::param_function`: the function of a parameter is the node a
//! call of it names (`Callee::Function`), or the lambda of a function value.

use fa_analyzer::analysis::Callee;

const PROGRAM: &str = "type Counter = {
	count: Integer
	function add = (self, step: Integer): Integer => self.count + step
}
function double = (value: Integer): Integer => value * 2
function outer = (start: Integer): Integer => {
	function inner = (offset: Integer): Integer => start + offset
	inner(1)
}
let counter = Counter { count = 1 }
function apply = (action: (Integer) => Integer): Integer => action(5)
console.log(double(2), counter.add(3), outer(4), apply((number) => number * 3))
";

#[test]
fn a_parameter_knows_the_function_a_call_names() {
	let (session, file) = fa_analyzer::analyze_source(PROGRAM);
	let analysis = session.analysis(file);
	assert!(
		analysis.diagnostics.is_empty(),
		"{:?}",
		analysis.diagnostics
	);
	let symbol_named = |name: &str| {
		(0..analysis.symbols.symbol_count())
			.map(fa_analyzer::ids::SymbolId::new)
			.find(|&symbol| {
				session
					.types
					.syms
					.resolve(analysis.symbols.symbol(symbol).name)
					== name
			})
			.unwrap_or_else(|| panic!("a symbol `{name}`"))
	};
	let function_of = |name: &str| {
		analysis
			.param_function(symbol_named(name))
			.unwrap_or_else(|| panic!("the function of `{name}`"))
	};
	let called: Vec<_> = analysis
		.calls
		.values()
		.filter_map(|call| match call.callee {
			Callee::Function(declaration) => Some(declaration),
			_ => None,
		})
		.collect();
	for (parameter, function) in [
		("action", "apply"),
		("value", "double"),
		("self", "add"),
		("step", "add"),
		("start", "outer"),
		("offset", "inner"),
	] {
		let declaration = analysis.symbols.symbol(symbol_named(function)).decl_node;
		assert_eq!(function_of(parameter), declaration, "`{parameter}`");
		assert!(
			called.contains(&declaration),
			"`{function}` is not called by its declaration"
		);
	}
	let lambda = function_of("number");
	let info = analysis.function(lambda).expect("the lambda's information");
	assert_eq!((info.declaration, info.lambda), (None, lambda));
}
