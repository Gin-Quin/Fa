use fa_ir::{
	Block, Builtin, Callee, Constant, FunctionId, Label, LocalId, Operand, Program, Rule,
	Statement, Value, parse, validate,
};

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
	call.arguments[0] = Operand::Place(LocalId(9).into());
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
	call.arguments[0] = Operand::Place(LocalId(9).into());
	check(&program, &[Rule::UsedInScope]);
}

#[test]
fn unused_locals_still_need_a_declaration() {
	let mut program = example();
	program.functions[0].body.statements.clear();
	check(&program, &[Rule::DeclaredInOrder]);
}

#[test]
fn excess_parameters_do_not_require_reading_past_the_local_table() {
	let mut program = example();
	program.functions[1].parameter_count = usize::MAX;
	check(&program, &[Rule::DeclaredInOrder]);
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
fn a_tuple_names_its_items_by_their_positions_from_zero_in_order() {
	for names in [["1", "0"], ["1", "2"], ["0", "x"], ["x", "1"]] {
		let mut program = parse(
			r#"file "main.fa" entry main function main(): Void {
			local pair: (Int53, Int53)
		}"#,
		)
		.unwrap();
		let fa_ir::Type::Record(fields) = &mut program.functions[0].locals[0].value_type else {
			panic!()
		};
		for (field, name) in fields.iter_mut().zip(names) {
			field.name = name.into();
		}
		// Each field that is neither a position in order nor an identifier is reported.
		let digits = names
			.iter()
			.filter(|name| name.starts_with(char::is_numeric));
		check(&program, &vec![Rule::ValidRecord; digits.count()]);
	}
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
fn enumeration_values_equal_to_their_positions_are_implicit() {
	let program = parse(
		r#"file "x" entry main function main(): Void {
			local color: Enum { red = 0, green = 1 }
		}"#,
	)
	.unwrap();
	assert!(program.to_string().contains("Enum { red, green }"));
	assert_eq!(parse(&program.to_string()).unwrap(), program);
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
	*right = Operand::Place(LocalId(u32::MAX).into());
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
	check(&program, &[Rule::DeclaredInOrder]);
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
	let mut deeper = program.clone();
	let Statement::Loop { body, .. } = &mut deeper.functions[0].body.statements[0] else {
		panic!()
	};
	*body = Block {
		statements: vec![Statement::Loop {
			label: Label(512),
			body: std::mem::take(body),
		}],
	};
	check(&deeper, &[Rule::BoundedNesting]);
	let error = parse(&nested_loops(513)).unwrap_err();
	assert_eq!(
		error.to_string(),
		"514:11: blocks are nested deeper than 512"
	);
}

#[test]
fn return_before_a_closing_brace_on_its_line_has_no_operand() {
	let compact = parse(
		r#"file "x" entry main function main(): Void { if true { return } else { return } }"#,
	)
	.unwrap();
	assert_eq!(validate(&compact), Ok(()));
	let Statement::If { then_block, .. } = &compact.functions[0].body.statements[0] else {
		panic!()
	};
	assert_eq!(then_block.statements, [Statement::Return(None)]);
	assert_eq!(parse(&compact.to_string()).unwrap(), compact);
}

fn programs() -> Vec<Program> {
	std::fs::read_dir("tests/programs")
		.unwrap()
		.map(|entry| parse(&std::fs::read_to_string(entry.unwrap().path()).unwrap()).unwrap())
		.collect()
}

fn assert_round_trip(program: &Program) {
	assert_eq!(validate(program), Ok(()), "{program}");
	assert_eq!(
		parse(&program.to_string()).as_ref(),
		Ok(program),
		"{program}"
	);
}

/// Changes that keep a program valid but that its text must carry: names of every kind, files,
/// constants that need escapes or reach the bounds of level 0.
fn mutate(program: &mut Program) {
	let count = program.functions.len();
	for (index, function) in program.functions.iter_mut().enumerate() {
		if index % 2 == 1 {
			function.file = format!("other \"file\"\n{index}.fa");
		}
		for (number, local) in function.locals.iter_mut().enumerate() {
			local.name = match number % 3 {
				0 => format!("%{number}"),
				1 => format!("renamed.{number}"),
				_ => format!("%local_{number}"),
			};
		}
		replace_constants(&mut function.body);
	}
	program.functions.swap(0, count - 1);
	let swap = |identifier: &mut FunctionId| {
		if identifier.index() == 0 {
			identifier.0 = count as u32 - 1;
		} else if identifier.index() == count - 1 {
			identifier.0 = 0;
		}
	};
	swap(&mut program.entry);
	for function in &mut program.functions {
		each_function_reference(&mut function.body, &mut |identifier| swap(identifier));
	}
}

fn replace_constants(block: &mut Block) {
	for statement in &mut block.statements {
		match statement {
			Statement::Declare {
				value: Some(Value::Use(Operand::Constant(constant))),
				..
			}
			| Statement::Assign {
				value: Value::Use(Operand::Constant(constant)),
				..
			} => {
				if let Constant::String(text) = constant {
					*text = format!("{text}\u{1}\t\"\\\u{7f}\0🌟");
				}
			}
			Statement::Call(call)
				if matches!(
					call.callee,
					Callee::Builtin(Builtin::ConsoleLog | Builtin::ConsoleError)
				) =>
			{
				call.arguments
					.push(Operand::Constant(Constant::Integer(i64::MIN.into())));
				call.arguments
					.push(Operand::Constant(Constant::String("\r\n".into())));
			}
			Statement::If {
				then_block,
				else_block,
				..
			} => {
				replace_constants(then_block);
				replace_constants(else_block);
			}
			Statement::Loop { body, .. } => replace_constants(body),
			Statement::Catch { body, handler, .. } => {
				replace_constants(body);
				replace_constants(handler);
			}
			_ => {}
		}
	}
}

fn each_function_reference(block: &mut Block, change: &mut dyn FnMut(&mut FunctionId)) {
	for statement in &mut block.statements {
		match statement {
			Statement::Call(call)
			| Statement::Declare {
				value: Some(Value::Call(call)),
				..
			}
			| Statement::Assign {
				value: Value::Call(call),
				..
			} => {
				if let Callee::Function(identifier) = &mut call.callee {
					change(identifier);
				}
			}
			Statement::Drop {
				destructor: Some(id),
				..
			}
			| Statement::Expose {
				initializer: id, ..
			}
			| Statement::Declare {
				value: Some(Value::Closure(id, _) | Value::Module(id)),
				..
			}
			| Statement::Assign {
				value: Value::Closure(id, _) | Value::Module(id),
				..
			} => change(id),
			Statement::If {
				then_block,
				else_block,
				..
			} => {
				each_function_reference(then_block, change);
				each_function_reference(else_block, change);
			}
			Statement::Loop { body, .. } => each_function_reference(body, change),
			Statement::Catch { body, handler, .. } => {
				each_function_reference(body, change);
				each_function_reference(handler, change);
			}
			_ => {}
		}
	}
}

#[test]
fn a_valid_program_parses_back_from_its_text() {
	for mut program in programs() {
		assert_round_trip(&program);
		mutate(&mut program);
		assert_round_trip(&program);
	}
}

#[test]
fn float_constants_distinguish_zeros_and_identify_all_nans() {
	use fa_ir::Float64;
	assert_ne!(Float64::new(0.0), Float64::new(-0.0));
	assert_eq!(
		Float64::new(f64::NAN),
		Float64::new(f64::from_bits(u64::MAX))
	);
}

#[test]
fn data_positions_follow_items_and_fields_and_skip_empty_members() {
	let program = parse(include_str!("programs/tagged.ir")).unwrap();
	let function = program.function(program.entry);
	let mixed = &function
		.locals
		.iter()
		.find(|local| local.name == "mixed")
		.unwrap()
		.value_type;
	for (position, expected) in [
		"[0]",
		"[1]",
		".radius",
		"[Shape.Circle]",
		"[Shape.Labelled]",
	]
	.iter()
	.enumerate()
	{
		let (record, index) = mixed.field_step(position).unwrap();
		assert_eq!(&record.step(index), expected);
	}
	assert!(mixed.field_step(5).is_none());
}

#[test]
fn data_requires_a_member_with_data_at_that_position() {
	for target in ["Shape.Point", "Shape.Point | Shape.Other"] {
		let mut program = parse(&format!(
			r#"file "main.fa" entry main
			function main(): Void {{
				local shape: {target} = tag(Shape.Point)
				call console.log(shape)
			}}"#
		))
		.unwrap();
		let Statement::Call(call) = &mut program.functions[0].body.statements[1] else {
			panic!()
		};
		call.arguments[0] = Operand::Place(fa_ir::Place {
			local: LocalId(0),
			path: vec![fa_ir::PathStep::Position(0)],
		});
		check(&program, &[Rule::ValidPath]);
	}
}

#[test]
fn a_tag_is_part_of_the_kind_and_its_data_follows_field_acceptance() {
	use fa_ir::{Tagged, Type};
	let member = |tag: &str, data: Type| Type::Tagged(Tagged::new(tag.into(), Some(data)));
	let wide = member("Id.User", Type::Integer(fa_ir::Range::INT53));
	let narrow = member("Id.User", Type::Integer(fa_ir::Range::INT8));
	let other = member("Id.Other", Type::String);
	assert!(wide.accepts(&narrow));
	assert!(!wide.accepts(&other));
	assert_eq!(
		Type::union([wide, other]).to_string(),
		"Id.Other(String) | Id.User(Int53)"
	);
}

#[test]
fn record_field_origins_round_trip_and_spreads_require_a_field() {
	let text = r#"file "settings.fa" entry main function main(): Void {
		local first: { x: Int8, y: Int8 } = record(default(1), 2)
		local copy: { x: Int8 } = record(spread(first.x))
	}"#;
	let program = parse(text).unwrap();
	validate(&program).unwrap();
	assert_eq!(program, parse(&program.to_string()).unwrap());
	let invalid = parse(&text.replace("spread(first.x)", "spread(1)")).unwrap();
	check(&invalid, &[Rule::OperandTypes]);
}

#[test]
fn a_local_cannot_claim_a_different_ownership_in_memory() {
	let program = parse(include_str!("programs/ownership.ir")).unwrap();
	for (index, ownership) in [
		(0, fa_ir::Ownership::Borrowed),
		(2, fa_ir::Ownership::Owned),
	] {
		let mut changed = program.clone();
		changed.functions[0].locals[index].ownership = ownership;
		let errors = validate(&changed).unwrap_err();
		assert!(errors.iter().any(|error| error.rule == Rule::Ownership));
	}
}

#[test]
fn a_missing_destructor_and_an_unknown_owner_are_printable() {
	let mut program = parse(include_str!("programs/ownership.ir")).unwrap();
	let body = &mut program.functions[0].body.statements;
	let Statement::Borrow { place, .. } = &mut body[2] else {
		panic!()
	};
	place.local = LocalId(26);
	let Statement::Drop { destructor, .. } = body.last_mut().unwrap() else {
		panic!()
	};
	*destructor = Some(FunctionId(17));
	check(&program, &[Rule::UsedInScope, Rule::KnownCallee]);
	let text = program.to_string();
	assert!(text.contains("<local 26>"));
	assert!(text.contains("<function 17>"));
}

#[test]
fn an_index_cannot_consume_a_local() {
	let mut program = parse(include_str!("programs/ownership.ir")).unwrap();
	let Statement::Borrow { place, .. } = &mut program.functions[0].body.statements[2] else {
		panic!()
	};
	place.path[0] = fa_ir::PathStep::Index(Operand::Move(LocalId(1).into()));
	check(&program, &[Rule::ValidPath]);
}
