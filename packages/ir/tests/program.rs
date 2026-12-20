use fa_ir::{Callee, FunctionId, LocalId, Program, Rule, Statement, parse, validate};

fn example() -> Program {
	parse(include_str!("programs/forward-call.ir")).unwrap()
}

fn check(program: &Program, expected: &[Rule]) {
	let errors = validate(program).unwrap_err();
	let rules: Vec<_> = errors.iter().map(|error| error.rule).collect();
	assert_eq!(rules, expected, "{errors:?}");
}

#[test]
fn missing_identifiers_are_printable_and_do_not_create_type_errors() {
	let mut program = example();
	program.entry = FunctionId(7);
	let Statement::Call(call) = &mut program.functions[0].body.statements[1] else {
		panic!()
	};
	call.callee = Callee::Function(FunctionId(8));
	call.arguments[0] = fa_ir::Operand::Local(LocalId(9));
	check(
		&program,
		&[Rule::EntryExists, Rule::KnownCallee, Rule::UsedInScope],
	);
	let text = program.to_string();
	assert!(text.contains("entry <function 7>"));
	assert!(text.contains("call <function 8>(<local 9>)"));
}

#[test]
fn a_missing_local_has_no_argument_type() {
	let mut program = example();
	let Statement::Call(call) = &mut program.functions[0].body.statements[1] else {
		panic!()
	};
	call.arguments[0] = fa_ir::Operand::Local(LocalId(9));
	check(&program, &[Rule::UsedInScope]);
}

#[test]
fn unused_locals_still_need_a_declaration() {
	let mut program = example();
	program.functions[0].body.statements.clear();
	check(&program, &[Rule::DeclaredOnce]);
}

#[test]
fn excess_parameters_do_not_require_reading_past_the_local_table() {
	let mut program = example();
	program.functions[1].parameter_count = usize::MAX;
	check(&program, &[Rule::DeclaredOnce]);
	assert!(program.to_string().contains("print(number: Int8)"));
}

#[test]
fn comments_and_spacing_do_not_change_a_program() {
	assert_eq!(
		example(),
		parse(
			r#"-- start
	entry main file"example.fa"
	function main ( ) : Void { local x:Int8=0 -- call
	call print ( x ) }function print(number:Int8):Void{call console.log(number)}"#
		)
		.unwrap()
	);
}

#[test]
fn errors_follow_functions_and_statements_in_source_order() {
	let program = parse(
		r#"file "" entry main
		function main(): Void { if 7 {} break @2 return
		}
		function convert(x: Void): Void { local text: String = to_text(x) }"#,
	)
	.unwrap();
	let errors = validate(&program).unwrap_err();
	let positions: Vec<_> = errors
		.iter()
		.map(|error| (error.function, error.rule))
		.collect();
	assert_eq!(
		positions,
		[
			(Some(FunctionId(0)), Rule::BooleanCondition),
			(Some(FunctionId(0)), Rule::LabelInScope),
			(Some(FunctionId(0)), Rule::NothingAfterExit),
			(Some(FunctionId(1)), Rule::NoVoidLocal),
			(Some(FunctionId(1)), Rule::OperandTypes),
		]
	);
}

#[test]
fn duplicate_names_resolve_to_the_first_definition() {
	let program = parse(
		r#"file "names" entry same
	function same(): Void {
		local x: Int8 = 0 local x: Boolean = true x = 1 call same()
	}
	function same(number: String): Void {}"#,
	)
	.unwrap();
	check(
		&program,
		&[Rule::UniqueLocalNames, Rule::UniqueFunctionNames],
	);
}

#[test]
fn ranges_and_escapes_have_a_single_printed_spelling() {
	let program = parse(
		r#"file "x" entry main function main(): Void {
		local x: Integer<-128,127> = 0
		call console.log("\u{000041}\u{1F31F}\u{0A}")
	}"#,
	)
	.unwrap();
	assert!(program.to_string().contains("local x: Int8 = 0"));
	assert!(program.to_string().contains(r#""A🌟\n""#));
}

#[test]
fn an_unknown_operand_does_not_invent_a_type() {
	let mut program = parse(
		r#"file "x" entry main function main(): Void {
		local result: Boolean = less("a", "b")
	}"#,
	)
	.unwrap();
	let Statement::Declare {
		value: Some(fa_ir::Value::Binary { right, .. }),
		..
	} = &mut program.functions[0].body.statements[0]
	else {
		panic!()
	};
	*right = fa_ir::Operand::Local(LocalId(u32::MAX));
	check(&program, &[Rule::UsedInScope]);
}

#[test]
fn a_void_local_cannot_be_used_as_a_value_or_converted_to_text() {
	let program = parse(
		r#"file "x" entry main function main(): Void {}
	function convert(x: Void): Void { x = x local text: String = to_text(x) }"#,
	)
	.unwrap();
	check(
		&program,
		&[Rule::NoVoidLocal, Rule::OperandTypes, Rule::OperandTypes],
	);
}

#[test]
fn local_diagnostics_follow_the_statements_that_declare_them() {
	let program = parse(
		r#"file "x" entry main function main(): Void {
		if "condition" {}
		local x: Void
		call console.log(y)
		local y: Integer<4, 1>
	}"#,
	)
	.unwrap();
	check(
		&program,
		&[
			Rule::BooleanCondition,
			Rule::NoVoidLocal,
			Rule::UsedInScope,
			Rule::ValidRange,
		],
	);
}

#[test]
fn redeclaring_a_parameter_is_an_error_but_the_parameter_keeps_its_value() {
	let mut program = example();
	program.functions[1].body.statements.insert(
		0,
		Statement::Declare {
			local: LocalId(0),
			value: None,
		},
	);
	check(&program, &[Rule::DeclaredOnce]);
}

#[test]
fn the_first_block_beyond_512_nested_loops_is_rejected_at_its_opening_brace() {
	fn nested_loops(depth: usize) -> String {
		let mut text = String::from("file \"x\" entry main function main(): Void {\n");
		for label in 0..depth {
			text.push_str(&format!("loop @{label} {{\n"));
		}
		text.push_str(&"}".repeat(depth + 1));
		text
	}

	let program = parse(&nested_loops(512)).unwrap();
	assert_eq!(validate(&program), Ok(()));
	let error = parse(&nested_loops(513)).unwrap_err();
	assert_eq!(
		error.to_string(),
		"514:11: blocks are nested deeper than 512"
	);
}
