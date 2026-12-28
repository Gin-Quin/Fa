//! The shape of the checked program: one form per meaning, every name resolved.

use fa_checker::check;
use fa_checker::checked::{
	ArithmeticOperator, Callee, ComparisonOperator, Expression, ExpressionKind, FunctionId,
	IntegerBase, LocalId, Overflow, Program, Statement, Target, TemplatePart, Type,
};

fn program_for(source: &str, target: Target) -> Program {
	let tree = fa_parser::parse(source);
	let checked = check(&tree, target);
	let errors: Vec<&str> = checked
		.diagnostics
		.iter()
		.map(|diagnostic| diagnostic.message.as_str())
		.collect();
	checked
		.program
		.unwrap_or_else(|| panic!("no checked program: {errors:?}"))
}

fn program(source: &str) -> Program {
	program_for(source, Target::JavaScript)
}

fn javascript_integer() -> Type {
	Type::Integer(IntegerBase::Integer.whole(Target::JavaScript))
}

/// The value of the top-level statement at `position`, a declaration or an assignment.
fn value_of(program: &Program, position: usize) -> &Expression {
	match &program.entry.block.statements[position] {
		Statement::Declare { value, .. } | Statement::Assign { value, .. } => value,
		other => panic!("not a declaration nor an assignment: {other:?}"),
	}
}

fn integer(expression: &Expression) -> i128 {
	match expression.kind {
		ExpressionKind::Integer(value) => value.try_into().unwrap(),
		ref other => panic!("not an integer: {other:?}"),
	}
}

fn local(expression: &Expression) -> LocalId {
	match expression.kind {
		ExpressionKind::Local(local) => local,
		ref other => panic!("not a local: {other:?}"),
	}
}

fn overflow(expression: &Expression) -> Overflow {
	match expression.kind {
		ExpressionKind::Arithmetic { overflow, .. } | ExpressionKind::Negate { overflow, .. } => {
			overflow
		}
		ref other => panic!("not arithmetic: {other:?}"),
	}
}

#[test]
fn a_compound_assignment_assigns_the_operation_on_the_local() {
	let program = program("mutable total = 1\ntotal += 2\nconsole.log(total)\n");
	let Statement::Assign {
		local: assigned,
		path,
		value,
	} = &program.entry.block.statements[1]
	else {
		panic!("not an assignment");
	};
	assert!(path.is_empty());
	let ExpressionKind::Arithmetic {
		operator,
		left,
		right,
		..
	} = &value.kind
	else {
		panic!("not arithmetic: {value:?}");
	};
	assert_eq!(*assigned, LocalId(0));
	assert_eq!(*operator, ArithmeticOperator::Add);
	assert_eq!(local(left), LocalId(0));
	assert_eq!(integer(right), 2);
	assert_eq!(value.value_type, javascript_integer());
}

#[test]
fn a_chain_of_comparisons_is_one_comparison_with_each_operand_once() {
	let program = program("let inside = 1 < 2 <= 3\nconsole.log(inside)\n");
	let ExpressionKind::Comparison { first, rest } = &value_of(&program, 0).kind else {
		panic!("not a comparison");
	};
	assert_eq!(integer(first), 1);
	let rest: Vec<(ComparisonOperator, i128)> = rest
		.iter()
		.map(|(operator, operand)| (*operator, integer(operand)))
		.collect();
	assert_eq!(
		rest,
		[
			(ComparisonOperator::Less, 2),
			(ComparisonOperator::LessOrEqual, 3)
		]
	);
}

#[test]
fn equality_is_a_chain_of_one_comparison() {
	let program = program("let same = 1 != 2\nconsole.log(same)\n");
	let value = value_of(&program, 0);
	let ExpressionKind::Comparison { first, rest } = &value.kind else {
		panic!("not a comparison");
	};
	assert_eq!(integer(first), 1);
	assert_eq!(rest.len(), 1);
	assert_eq!(rest[0].0, ComparisonOperator::NotEqual);
	assert_eq!(value.value_type, Type::Boolean);
}

#[test]
fn a_template_keeps_its_parts_in_order() {
	let program = program("let count = 2\nlet text = \"{count} items\"\nconsole.log(text)\n");
	let ExpressionKind::Template(parts) = &value_of(&program, 1).kind else {
		panic!("not a template");
	};
	assert_eq!(parts.len(), 2);
	assert!(
		matches!(&parts[0], TemplatePart::Expression(expression) if local(expression) == LocalId(0))
	);
	assert_eq!(parts[1], TemplatePart::Text(" items".to_string()));
}

#[test]
fn a_group_disappears() {
	let program = program("let value = (4)\nconsole.log(value)\n");
	assert_eq!(integer(value_of(&program, 0)), 4);
}

#[test]
fn the_last_expression_of_a_block_body_is_its_result() {
	let program = program(
		"function next = (x: Integer): Integer => {\n\tlet y = x + 1\n\ty\n}\nconsole.log(next(1))\n",
	);
	let function = &program.functions[0];
	assert_eq!(function.parameter_count, 1);
	assert_eq!(function.result, javascript_integer());
	assert_eq!(function.body.block.statements.len(), 1);
	let result = function.body.block.result.as_deref().expect("a result");
	assert_eq!(local(result), LocalId(1));
}

#[test]
fn an_expression_body_is_the_result_of_its_block() {
	let program = program("function answer = () => 42\nconsole.log(answer())\n");
	let function = &program.functions[0];
	assert_eq!(function.result, javascript_integer());
	assert!(function.body.block.statements.is_empty());
	assert_eq!(
		integer(function.body.block.result.as_deref().expect("a result")),
		42
	);
}

#[test]
fn a_function_is_called_above_its_declaration() {
	let program = program("console.log(later())\nfunction later = () => true\n");
	let Statement::Expression(print) = &program.entry.block.statements[0] else {
		panic!("not an expression");
	};
	let ExpressionKind::Call { arguments, .. } = &print.kind else {
		panic!("not a call");
	};
	let ExpressionKind::Call {
		callee,
		arguments: none,
	} = &arguments[0].kind
	else {
		panic!("not a call");
	};
	assert_eq!(*callee, Callee::Function(FunctionId(0)));
	assert!(none.is_empty());
	assert_eq!(arguments[0].value_type, Type::Boolean);
}

#[test]
fn shadowing_gives_two_locals() {
	let program = program(
		"let value = 1\nif value > 0 {\n\tlet value = value + 1\n\tconsole.log(value)\n}\n",
	);
	let names: Vec<&str> = program
		.entry
		.locals
		.iter()
		.map(|local| local.name.as_str())
		.collect();
	assert_eq!(names, ["value", "value"]);
	let Statement::Expression(condition) = &program.entry.block.statements[1] else {
		panic!("not an if");
	};
	let ExpressionKind::If { then_block, .. } = &condition.kind else {
		panic!("not an if");
	};
	let Statement::Declare {
		local: inner,
		value,
	} = &then_block.statements[0]
	else {
		panic!("not a declaration");
	};
	assert_eq!(*inner, LocalId(1));
	let ExpressionKind::Arithmetic { left, .. } = &value.kind else {
		panic!("not arithmetic");
	};
	assert_eq!(local(left), LocalId(0));
}

#[test]
fn no_statement_follows_a_return() {
	let program = program(
		"function first = (): Integer => {\n\treturn 1\n\tconsole.log(\"never\")\n\t2\n}\nconsole.log(first())\n",
	);
	let block = &program.functions[0].body.block;
	assert_eq!(block.statements.len(), 1);
	assert!(matches!(block.statements[0], Statement::Return(Some(_))));
	assert!(block.result.is_none());
}

#[test]
fn only_the_guarded_increment_can_skip_its_check() {
	let program = program("mutable i = 0\nwhile i < 10 { i += 1 }\ni = 0\nloop { i += 1 }\n");
	let statements = &program.entry.block.statements;
	let Statement::While { body: guarded, .. } = &statements[1] else {
		panic!("not a while");
	};
	let Statement::Expression(Expression {
		kind: ExpressionKind::Loop { body: unguarded },
		..
	}) = &statements[3]
	else {
		panic!("not a loop");
	};
	for (body, expected) in [
		(guarded, Overflow::Impossible),
		(unguarded, Overflow::Possible),
	] {
		let Statement::Assign { value, .. } = &body.statements[0] else {
			panic!("not an assignment");
		};
		assert_eq!(overflow(value), expected);
	}
}

#[test]
fn no_statement_follows_a_loop_without_break() {
	let program = program("loop {\n\tconsole.log(1)\n}\nconsole.log(2)\n");
	assert_eq!(program.entry.block.statements.len(), 1);
}

#[test]
fn a_break_never_reached_does_not_end_the_loop() {
	let program = program("loop {\n\tcontinue\n\tbreak\n}\nconsole.log(2)\n");
	let statements = &program.entry.block.statements;
	assert_eq!(statements.len(), 1);
	let Statement::Expression(Expression {
		kind: ExpressionKind::Loop { body },
		..
	}) = &statements[0]
	else {
		panic!("not a loop: {statements:?}");
	};
	assert!(matches!(body.statements.as_slice(), [Statement::Continue]));
}

/// The text that the only diagnostic of `source` points at.
fn pointed_text(source: &str) -> (String, String) {
	let tree = fa_parser::parse(source);
	let checked = check(&tree, Target::JavaScript);
	let [diagnostic] = checked.diagnostics.as_slice() else {
		panic!("not one diagnostic: {:?}", checked.diagnostics);
	};
	let span = diagnostic.span;
	(
		source[span.start..span.end].to_string(),
		diagnostic.message.clone(),
	)
}

#[test]
fn a_diagnostic_on_a_group_covers_its_parentheses() {
	let (text, _) = pointed_text("if 1 + (2) {\n\tconsole.log(3)\n}\n");
	assert_eq!(text, "1 + (2)");
}

#[test]
fn a_misplaced_await_points_at_the_whole_expression() {
	let (text, message) =
		pointed_text("async function f = () => 1\nfunction g = () => { await f() }\n");
	assert_eq!(text, "await f()");
	assert!(message.contains("`async`"), "{message}");
}

#[test]
fn what_only_another_function_names_has_its_name() {
	let kept = "\
function _run = () => {
	state items = [1]
	derived size = items.length
	function read = (): Integer => size
	function _outer = () => {
		function relay = (): Integer => read()
		let _kept = [relay]
	}
}";
	let waiting = "\
async function _run = () => {
	state items = [1]
	state isEmpty = false
	function clear = (): Subscription => watch { if isEmpty { items = [] } }
	async function show = () => {
		await Task.yield()
		console.log(items)
	}
	async function _outer = () => {
		let _block = clear()
		await show()
	}
}";
	let function = "\
function _run = () => {
	state count = 1
	function follow = (): Subscription => watch { console.log(count) }
	function _outer = () => {
		function relay = (): Subscription => follow()
		function _deep = () => { let _kept = [relay] }
	}
}";
	let names = [
		(kept, "`size`"),
		(waiting, "`items`"),
		(function, "`count`"),
	];
	for (source, name) in names {
		let (_, message) = pointed_text(source);
		assert!(message.contains(name), "{message}");
	}
}

#[test]
fn an_integer_type_is_named_as_the_documentation_writes_it() {
	let source = "let a: Int8 = 1\nlet b: Integer<min = 0> = 1\nlet c: UInt8<max = 100> = 1\nlet d: Int16<min = -32768> = 1\nconsole.log(a, b, c, d)\n";
	for target in [Target::JavaScript, Target::Native] {
		let program = program_for(source, target);
		let names: Vec<String> = program
			.entry
			.locals
			.iter()
			.map(|local| match local.value_type {
				Type::Integer(integer) => integer.name(target),
				other => panic!("not an integer: {other:?}"),
			})
			.collect();
		assert_eq!(
			names,
			["Int8", "Integer<min = 0>", "UInt8<max = 100>", "Int16"]
		);
	}
}

#[test]
fn a_message_quotes_one_line_of_code_at_most() {
	let (text, message) = pointed_text("function f = (x: Int16): Int8 => (\n\tx\n)\n");
	assert!(text.contains('\n'), "{text}");
	assert_eq!(
		message,
		"This value may not fit in an `Int8`: narrow it with a test first"
	);
	let (_, message) = pointed_text("function f = (x: Int16): Int8 => x\n");
	assert!(message.starts_with("`x` may not fit"), "{message}");
}

#[test]
fn a_value_that_may_not_fit_in_a_clause_is_told_to_state_its_range() {
	let (_, message) = pointed_text(
		"predicate small = (i: UInt8) => i < 10\nfunction f = (i: UInt8) where small(i + 1) => i\n",
	);
	assert_eq!(
		message,
		"`i + 1` may not fit in a `UInt8`: state its range in an earlier `where`"
	);
}

#[test]
fn mixed_integer_types_ask_for_a_type_without_naming_one() {
	let (_, message) = pointed_text("let x: Int8 = -1\nlet y: UInt16 = 65535\nlet z = x + y\n");
	assert_eq!(
		message,
		"These integers have types of which none contains the others: write the type of the result"
	);
}

#[test]
fn a_bound_beyond_the_javascript_integers_is_refused_only_on_javascript() {
	let source = "let big: Integer<max = 9007199254740992> = 1\nconsole.log(big)\n";
	let (text, message) = pointed_text(source);
	assert_eq!(text, "max = 9007199254740992");
	assert!(
		message.contains("outside the range of `Integer`"),
		"{message}"
	);
	let native = program_for(source, Target::Native);
	let Type::Integer(big) = native.entry.locals[0].value_type else {
		panic!("not an integer");
	};
	assert_eq!(big.name(Target::Native), "Integer<max = 9007199254740992>");
}

#[test]
fn an_arithmetic_result_has_the_type_it_is_checked_against() {
	let source = "function read = (): Int8 => 1\nlet a = read()\nlet wide: Int16 = a + a\nlet same = a + a\nlet total = a + a + a\nconsole.log(wide, same, total, a * a > 0)\n";
	let program = program(source);
	let int8 = Type::Integer(IntegerBase::Int8.whole(Target::JavaScript));
	let int16 = Type::Integer(IntegerBase::Int16.whole(Target::JavaScript));
	let wide = value_of(&program, 1);
	assert_eq!(
		(wide.value_type, overflow(wide)),
		(int16, Overflow::Impossible)
	);
	let same = value_of(&program, 2);
	assert_eq!(
		(same.value_type, overflow(same)),
		(int8, Overflow::Possible)
	);
	let ExpressionKind::Arithmetic { left, .. } = &value_of(&program, 3).kind else {
		panic!("not arithmetic");
	};
	assert_eq!(left.value_type, javascript_integer());
	assert_eq!(overflow(left), Overflow::Impossible);
}

#[test]
fn maps_and_sets_require_type_parameters() {
	for name in ["Map", "Set", "GrowingMap", "GrowingSet"] {
		let (_, message) = pointed_text(&format!("let x: {name} = 1\n"));
		assert!(message.contains("type parameters"), "{message}");
	}
}

#[test]
fn a_diagnostic_on_a_chain_covers_the_whole_chain() {
	let (text, _) = pointed_text("if 1 + (2 + 3) {\n\tconsole.log(3)\n}\n");
	assert_eq!(text, "1 + (2 + 3)");
	let (text, _) = pointed_text("if (1 + 2) + 3 {\n\tconsole.log(3)\n}\n");
	assert_eq!(text, "(1 + 2) + 3");
	let (text, _) = pointed_text("let x: Integer = true and (true or false)\n");
	assert_eq!(text, "true and (true or false)");
}

/// Every graph of calls between three functions, each with an inferred result, a written result
/// or a block body: the functions with an inferred result that reach themselves, through any
/// function, get `EFF020`, and nothing else.
#[test]
fn every_inferred_function_that_calls_itself_gets_eff020() {
	let names = ["a", "b", "c"];
	for edges in 0..512_u32 {
		let calls = |from: usize, to: usize| edges & (1 << (from * 3 + to)) != 0;
		// 0: inferred, 1: written, 2: block body
		for kinds in 0..27_u32 {
			let kind = |function: usize| kinds / 3_u32.pow(function as u32) % 3;
			let mut reaches = [[false; 3]; 3];
			for (from, row) in reaches.iter_mut().enumerate() {
				for (to, cell) in row.iter_mut().enumerate() {
					*cell = calls(from, to);
				}
			}
			for middle in 0..3 {
				for from in 0..3 {
					for to in 0..3 {
						reaches[from][to] |= reaches[from][middle] && reaches[middle][to];
					}
				}
			}
			let mut source = String::new();
			for (from, name) in names.iter().enumerate() {
				let called: String = (0..3)
					.filter(|&to| calls(from, to))
					.map(|to| format!("\t{}()\n", names[to]))
					.collect();
				source.push_str(&match kind(from) {
					0 => format!(
						"function {name} = () => if 1 < 2 {{\n{called}\t1\n}} else {{\n\t1\n}}\n"
					),
					1 => format!("function {name} = (): Integer => {{\n{called}\t1\n}}\n"),
					_ => format!("function {name} = () => {{\n{called}}}\n"),
				});
			}
			source.push_str("a()\nb()\nc()\n");
			let tree = fa_parser::parse(&source);
			let checked = check(&tree, Target::JavaScript);
			// the condition `1 < 2` is always true: a warning
			let mut found: Vec<usize> = checked
				.diagnostics
				.iter()
				.filter(|diagnostic| diagnostic.is_error())
				.map(|diagnostic| {
					assert_eq!(diagnostic.code, Some("EFF020"), "{source}");
					source[..diagnostic.span.start].matches("function ").count() - 1
				})
				.collect();
			found.sort();
			let expected: Vec<usize> = (0..3)
				.filter(|&function| kind(function) == 0 && reaches[function][function])
				.collect();
			assert_eq!(found, expected, "{source}");
			assert_eq!(checked.program.is_some(), expected.is_empty(), "{source}");
		}
	}
}

#[test]
fn the_sum_of_two_literals_cannot_overflow() {
	let program = program("let sum = 1 + 2\nconsole.log(sum)\n");
	assert_eq!(overflow(value_of(&program, 0)), Overflow::Impossible);
}

#[test]
fn a_let_keeps_the_interval_of_its_value() {
	let program = program("let a = 1000\nlet b = a * a\nconsole.log(b)\n");
	assert_eq!(overflow(value_of(&program, 1)), Overflow::Impossible);
}

#[test]
fn a_mutable_value_keeps_the_interval_of_its_value_until_it_is_written() {
	let program = program("mutable count = 1\nlet next = count + 1\nconsole.log(next)\n");
	assert_eq!(overflow(value_of(&program, 1)), Overflow::Impossible);
}

#[test]
fn a_result_that_may_overflow_is_known_by_its_type_only() {
	let source =
		"function read = (): Integer => 1\nlet a = read() + 1\nlet b = a - 1\nconsole.log(b)\n";
	let program = program(source);
	assert_eq!(overflow(value_of(&program, 0)), Overflow::Possible);
	assert_eq!(overflow(value_of(&program, 1)), Overflow::Possible);
}

#[test]
fn negating_a_literal_cannot_overflow() {
	let program = program("let a = 5\nlet b = -a\nconsole.log(b)\n");
	assert_eq!(overflow(value_of(&program, 1)), Overflow::Impossible);
}

#[test]
fn the_javascript_bound_is_an_error_only_for_javascript() {
	let source = "let next = 9007199254740991 + 1\nconsole.log(next)\n";
	let tree = fa_parser::parse(source);
	let checked = check(&tree, Target::JavaScript);
	assert!(checked.program.is_none());
	let codes: Vec<Option<&str>> = checked
		.diagnostics
		.iter()
		.map(|diagnostic| diagnostic.code)
		.collect();
	assert_eq!(codes, [Some("E-NUM-19")]);
	let native = program_for(source, Target::Native);
	assert_eq!(native.target, Target::Native);
	assert_eq!(overflow(value_of(&native, 0)), Overflow::Impossible);
}

#[test]
fn an_if_statement_has_no_value_and_its_else_if_is_a_block() {
	let program = program(
		"let a = 1\nif a > 1 {\n\tconsole.log(1)\n} else if a > 0 {\n\tconsole.log(0)\n}\n",
	);
	let Statement::Expression(statement) = &program.entry.block.statements[1] else {
		panic!("not an if");
	};
	assert_eq!(statement.value_type, Type::Void);
	let ExpressionKind::If { else_block, .. } = &statement.kind else {
		panic!("not an if");
	};
	let else_block = else_block.as_ref().expect("an else");
	assert!(
		matches!(&else_block.statements[..], [Statement::Expression(inner)] if matches!(inner.kind, ExpressionKind::If { .. }))
	);
}

#[test]
fn an_if_value_gives_its_value_through_the_results_of_its_blocks() {
	let program = program(
		"let flag = 1 < 2\nlet label = if flag { \"yes\" } else { \"no\" }\nconsole.log(label)\n",
	);
	let value = value_of(&program, 1);
	assert_eq!(value.value_type, Type::String);
	let ExpressionKind::If {
		then_block,
		else_block,
		..
	} = &value.kind
	else {
		panic!("not an if");
	};
	assert!(then_block.result.is_some());
	assert!(
		else_block
			.as_ref()
			.is_some_and(|block| block.result.is_some())
	);
}

#[test]
fn a_decided_condition_with_an_effect_keeps_what_it_runs() {
	let source = "function check = (): UInt8 => {\n\tconsole.log(7)\n\t1\n}\nassert check() >= 0\n";
	let (text, message) = pointed_text(source);
	assert_eq!(text, "check() >= 0");
	assert_eq!(
		message,
		"This condition is always true: only its effects matter"
	);
	let (_, message) = pointed_text("let small: UInt8 = 1\nassert small >= 0\n");
	assert_eq!(
		message,
		"This condition is always true: remove the `assert`"
	);
}

#[test]
fn a_failed_precondition_quotes_the_clause_and_points_at_the_call() {
	let declaration = "function next = (i: Integer) where i >= 0 => i + 1";
	let (text, message) = pointed_text(&format!(
		"{declaration}\nfunction run = (x: Integer) => next(x)\n"
	));
	assert_eq!(text, "next(x)");
	assert!(
		message.starts_with("This call does not prove `where i >= 0`, which `next` asks for"),
		"{message}"
	);

	let (text, message) = pointed_text(&format!("{declaration}\nnext(-1)\n"));
	assert_eq!(text, "next(-1)");
	assert_eq!(
		message,
		"This call breaks `where i >= 0`, which `next` asks for: it is always false here"
	);
}

#[test]
fn a_predicate_precondition_names_the_missing_bound_in_the_callers_terms() {
	let (text, message) = pointed_text(
		"predicate isPosition = (items: Array<Integer>, i: Integer) => i >= 0 and i < items.length
function read = (items: Array<Integer>, i: Integer): Integer where isPosition(items, i) => items[i]
function get = (values: Array<Integer>, index: Integer): Integer? => {
	if index < 0 { return none }
	read(values, index)
}
",
	);
	assert_eq!(text, "read(values, index)");
	assert!(message.contains("where isPosition(items, i)"), "{message}");
	assert!(message.contains("`index < values.length`"), "{message}");
}

#[test]
fn the_missing_bound_follows_named_arguments_and_keeps_offsets() {
	let (_, message) = pointed_text(
		"predicate hasNext = (items: Array<Integer>, i: Integer) => i >= 0 and i < items.length - 1
function read = (items: Array<Integer>, i: Integer): Integer where hasNext(items, i) => items[i + 1]
function get = (values: Array<Integer>, index: Integer): Integer? => {
	if index < 0 { return none }
	read(i = index, items = values)
}
",
	);
	assert!(message.contains("`index < values.length - 1`"), "{message}");
}

#[test]
fn clauses_on_function_types_apply_at_the_indirect_call() {
	let (text, message) = pointed_text(
		"type Positive = (n: Integer) => Integer where n > 0\nfunction useIt = (f: Positive) => f(0)\n",
	);
	assert_eq!(text, "f(0)");
	assert!(message.contains("where n > 0"), "{message}");
}

#[test]
fn a_failed_guarantee_quotes_the_clause_and_points_at_the_return() {
	let signature = "function natural = (_i: Integer): Integer ensures result >= 0 =>";
	let (text, message) = pointed_text(&format!("{signature} _i\n"));
	assert_eq!(text, "_i");
	assert_eq!(
		message,
		"This return does not prove `ensures result >= 0`, which `natural` guarantees: test it first or `assert` it"
	);

	let (text, message) = pointed_text(&format!("{signature} {{\n\treturn -1\n}}\n"));
	assert_eq!(text, "-1");
	assert_eq!(
		message,
		"This return breaks `ensures result >= 0`, which `natural` guarantees: it is always false here"
	);
}

#[test]
fn only_a_result_that_might_overflow_needs_a_check() {
	let program = program(
		"function read = (): Int8 => 10
let value = read()
let quotient = value // -1
let remainder = value %% 10
let power = value ** 2",
	);
	assert_eq!(overflow(value_of(&program, 1)), Overflow::Possible);
	assert_eq!(overflow(value_of(&program, 2)), Overflow::Impossible);
	assert_eq!(overflow(value_of(&program, 3)), Overflow::Possible);
}

#[test]
fn a_power_can_fit_the_native_integer_alone() {
	let program = program_for("let big: Integer = 2 ** 60", Target::Native);
	assert_eq!(overflow(value_of(&program, 0)), Overflow::Impossible);
}

#[test]
fn an_unhandled_arithmetic_error_points_to_the_value_to_test() {
	let (text, message) = pointed_text("function divide = (d: Integer) => 7 // d");
	assert_eq!(text, "d");
	assert!(
		message.contains("`DivisionByZero`") && message.contains("`if d != 0`"),
		"{message}"
	);

	let (text, message) = pointed_text("function raise = (n: Integer) => 2 ** n");
	assert_eq!(text, "n");
	assert!(
		message.contains("`ArithmeticError`") && message.contains("`if n >= 0`"),
		"{message}"
	);
}

#[test]
fn an_incomplete_match_names_the_first_gap() {
	for (subject, branches, gap) in [
		("Integer", "..5 => 1, 6..9 => 2", "5"),
		("Integer", "..=100 => 1", "101.."),
		("Integer", "..0 => 1, 10.. => 2", "0..=9"),
		("Integer?", "..0 => 1, 0.. => 2", "none"),
		("Integer?", "none => 1, ..5 => 2", "5.."),
		("Boolean?", "true => 1, false => 2", "none"),
		("Boolean?", "none => 1, true => 2", "false"),
	] {
		let expression = format!("when number is {{ {branches} }}");
		let (text, message) =
			pointed_text(&format!("function f = (number: {subject}) => {expression}"));
		assert_eq!(text, expression);
		assert!(
			message.starts_with(&format!("`{gap}` is not handled")),
			"{message}"
		);
	}
}

#[test]
fn a_missing_string_alternative_is_named() {
	let (_, message) =
		pointed_text(r#"function f = (text: String?) => when text is { none => 0, "yes" => 1 }"#);
	assert!(message.starts_with("`String` is not handled"));
}

#[test]
fn diagnostics_put_none_last_and_name_a_conflict() {
	let (_, message) = pointed_text("function f = (value: None | String | Integer) => value + 1");
	assert!(message.contains("`Integer | String | None`"), "{message}");
	let (_, message) = pointed_text("type Number = Float | Integer");
	assert!(message.contains("both are numbers"), "{message}");
	assert!(message.contains("named union"), "{message}");
}

#[test]
fn a_member_is_an_integer_constant_of_its_declared_type() {
	let program = program(
		"type Color = Enum { red = 9, green = 1 }\ntype Tint = Color\nlet first = Tint.red\nlet second: Tint = .green\n",
	);
	let first = value_of(&program, 0);
	let second = value_of(&program, 1);
	let Type::Enumeration(id) = first.value_type else {
		panic!("expected an enumeration");
	};
	assert_eq!(program.types.enumeration(id).name, "Color");
	assert_eq!(second.value_type, first.value_type);
	assert_eq!((integer(first), integer(second)), (9, 1));
}

#[test]
fn a_missing_member_is_named_by_its_declaration() {
	let (_, message) = pointed_text(
		"type Color = Enum { red = 100, blue = 7 }\ntype Tint = Color\nfunction mark = (color: Tint) => when color is { Tint.red => 1 }\n",
	);
	assert!(
		message.starts_with("`Color.blue` is not handled"),
		"{message}"
	);
}

#[test]
fn an_unknown_member_lists_the_choices() {
	let (_, message) = pointed_text("type Color = Enum { red, green }\nlet color: Color = .blue\n");
	assert!(
		message.contains("`Color`") && message.contains("red, green"),
		"{message}"
	);
}

#[test]
fn diagnostics_name_complete_unions_and_individual_members() {
	let shape = "type Shape = Union { Point, Labelled = String, Circle = { radius: Float } }";
	for (written, expected) in [
		("Shape", "Shape"),
		("Shape?", "Shape?"),
		("Shape.Circle", "Shape.Circle"),
		("Shape.Circle | Shape.Point", "Shape.Point | Shape.Circle"),
	] {
		let (_, message) = pointed_text(&format!("{shape}\nlet value: {written} = true"));
		assert!(message.contains(&format!("`{expected}`")), "{message}");
	}
	let (_, message) = pointed_text(&format!(
		"{shape}\nfunction f = (shape: Shape) => when shape is {{ Shape.Point => 0 }}"
	));
	assert!(message.starts_with("`Shape.Labelled` is not handled"));
}

#[test]
fn an_unproven_index_suggests_the_missing_guard() {
	let (text, message) =
		pointed_text("function at = (items: Array<Integer>, index: UInt8) => items[index]");
	assert_eq!(text, "index");
	assert!(message.contains("if index < items.length"), "{message}");
}

#[test]
fn explicit_int64_wins_over_integer_on_both_targets() {
	let source = "let ordinary = 1
let wide: Int64 = 9007199254740993
let sum = ordinary + wide
console.log(sum)";
	for target in [Target::JavaScript, Target::Native] {
		let checked = program_for(source, target);
		assert_eq!(
			value_of(&checked, 2).value_type,
			Type::Integer(IntegerBase::Int64.whole(target))
		);
	}
}

#[test]
fn an_int64_must_be_proven_safe_before_becoming_a_javascript_integer() {
	for source in [
		"let a: Integer = 9007199254740992",
		"let x: Int64 = 9007199254740992
let a: Integer = x",
		"function value = (x: Int64): Integer => x",
		"function value = (a: Array<Int64>): Integer where a.length > 0 => a[0]",
	] {
		let tree = fa_parser::parse(source);
		assert!(!tree.has_errors(), "{source}");
		let javascript = check(&tree, Target::JavaScript);
		assert!(javascript.program.is_none(), "{source}");
		let native = check(&tree, Target::Native);
		assert!(
			native.program.is_some(),
			"{source}: {:?}",
			native.diagnostics
		);
	}
}

#[test]
fn integer_and_int64_arrays_are_distinct_even_with_coincident_ranges() {
	for source in [
		"let a: Array<Int64> = [1]
let b: Array<Integer> = a",
		"let a: Array<Integer> = [1]
let b: Array<Int64> = a",
	] {
		let tree = fa_parser::parse(source);
		for target in [Target::JavaScript, Target::Native] {
			let checked = check(&tree, target);
			assert_eq!(checked.diagnostics[0].code, Some("E-TYPE-1"), "{source}");
		}
	}
}

#[test]
fn an_unproven_string_index_names_the_method_and_points_to_the_index() {
	let (text, message) =
		pointed_text("function unit = (line: String, index: Integer) => line.codeUnitAt(index)");
	assert_eq!(text, "index");
	assert!(
		message.contains("`codeUnitAt`") && message.contains("`IndexError`"),
		"{message}"
	);
}

#[test]
fn explicit_methods_keep_the_receiver_type_and_ignore_the_larger_store() {
	let program = program(
		"let x: UInt8 = 250
let wrapped: Int64 = x.wrappingAdd(10)
let saturated: Integer = x.saturatingMul(2)
let checked: Int16 = try x.checkedSub(255)",
	);
	let byte = Type::Integer(IntegerBase::UInt8.whole(Target::JavaScript));
	for position in 1..=3 {
		assert_eq!(value_of(&program, position).value_type, byte);
	}
	assert_eq!(overflow(value_of(&program, 1)), Overflow::Wrap);
	assert_eq!(overflow(value_of(&program, 2)), Overflow::Saturate);
	let ExpressionKind::Fallback { left, right } = &value_of(&program, 3).kind else {
		panic!("a checked operation handles a missing result");
	};
	assert_eq!(overflow(left), Overflow::None);
	assert!(left.value_type.may_be_none());
	assert!(matches!(&right.kind, ExpressionKind::Throw(_)));
}

#[test]
fn constant_integer_bounds_follow_the_target() {
	let source = "let x: Integer<min = Integer.minValue + 1, max = Integer.maxValue - 1> = 0";
	for target in [Target::JavaScript, Target::Native] {
		let checked = program_for(source, target);
		let Type::Integer(actual) = checked.entry.locals[0].value_type else {
			panic!()
		};
		let (minimum, maximum) = target.integer_bounds();
		assert_eq!(actual.range(), ((minimum + 1).into(), (maximum - 1).into()));
	}
	let narrow = "let x: Integer<max = Integer.jsMaxSafeInteger + 1> = 0";
	program_for(narrow, Target::Native);
	assert_eq!(
		check(&fa_parser::parse(narrow), Target::JavaScript).diagnostics[0].code,
		Some("E-NUM-19")
	);
}

#[test]
fn an_explicit_copy_keeps_its_own_node_in_the_checked_program() {
	let program = program("let count = copy 42");
	let Statement::Declare { value, .. } = &program.entry.block.statements[0] else {
		panic!()
	};
	assert!(
		matches!(&value.kind, ExpressionKind::Copy(source) if matches!(source.kind, ExpressionKind::Integer(_)))
	);
}

#[test]
fn a_refusal_names_the_feature_and_its_later_level() {
	for (source, feature, level) in [
		("static count = 1", "static", 7),
		("use cfg = std.package", "std.package", 7),
		("function f = () => std.build.target", "std.build", 7),
		("use { target } = std.build", "std.build", 7),
		("use { build } = std", "std.build", 7),
		("use { test as settings } = std", "std.test", 7),
		("use { package { name } } = std", "std.package", 7),
		(
			"use tools = std\nlet testName = tools.test.timeout",
			"std.test",
			7,
		),
		("type Handle = std.c.Pointer", "std.c", 7),
		("type Bucket = Pool<Integer>", "Pool", 7),
		("use { Channel } = std.concurrency", "std.concurrency", 7),
		("type Rows = Columnar<Integer>", "Columnar", 7),
		("for parallel i in 0..3 { }", "parallel", 7),
	] {
		let (_, message) = pointed_text(source);
		assert!(message.contains(feature), "{message}");
		assert!(message.contains(&format!("level {level}")), "{message}");
	}
}

#[test]
fn a_malformed_construct_gets_a_correction() {
	for (source, correction) in [
		("let a: Never = 1", "No value satisfies `Never`"),
		("let fn = \"Fa\".toUpperCase", "wrap the call in a lambda"),
		("let fn = [1].push", "wrap the call in a lambda"),
		("let bad: (Int8, Int8) = (2, 1)", "Tuple<"),
		("let bad: Array = [1]", "Array<"),
		("let bad: Array<Integer, Boolean> = []", "one item type"),
		("let bad = { let a = 1 }", "do {"),
		("let bad: Fields = 1", "Fields {"),
		("let bad = { readonly a = 1 }", "object type"),
		("let bad = \"hi\".size", "has no member"),
		("let bad = 1[0]", "index"),
		("let ready = true\nlet bad = assert ready", "statement"),
	] {
		let (_, message) = pointed_text(source);
		assert!(message.contains(correction), "{message}");
	}
}

#[test]
fn the_implicit_arguments_are_an_array_of_strings() {
	let program = program("let args = arguments");
	let arguments = value_of(&program, 0);
	assert!(matches!(arguments.kind, ExpressionKind::Arguments));
	assert_eq!(
		program.types.array_item(arguments.value_type),
		Some(Type::String)
	);
}

#[test]
fn error_keeps_only_the_concrete_members_used_in_the_program() {
	let source = "
        type Issue<T> = Errors { Wrong = { value: T } }
        function show = (e: Error) => e.toString()
        function relay = <T>(value: T) => show(Issue.Wrong { value })
    ";
	for (calls, count) in [("", 0), ("relay(2)\nrelay(\"x\")", 2)] {
		let checked = program(&format!("{source}\n{calls}"));
		let show = checked.functions.iter().find(|f| f.name == "show").unwrap();
		let Type::Union(errors) = show.body.locals[0].value_type else {
			panic!("Error must cover all error members")
		};
		let problems = checked.types.alternatives(errors).iter().filter(
			|ty| matches!(ty, Type::Tagged(id) if checked.types.tagged(*id).union_name == "Issue"),
		);
		assert_eq!(problems.count(), count);
	}
}

#[test]
fn an_error_context_rejects_an_ordinary_value_by_name() {
	let source = "let invalid: Error = 1";
	let tree = fa_parser::parse(source);
	let checked = check(&tree, Target::JavaScript);
	let diagnostic = checked.diagnostics.iter().find(|d| d.is_error()).unwrap();
	assert_eq!(
		diagnostic.message,
		"Expected an `Error` here, but this is an `Integer`"
	);
}
