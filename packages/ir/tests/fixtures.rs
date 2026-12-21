use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use fa_ir::{
	Block, Callee, FunctionId, Label, MAXIMUM_NESTING, Program, Rule, Statement, parse, validate,
};

fn programs(folder: &str) -> Vec<(PathBuf, String)> {
	let mut files = Vec::new();
	for entry in fs::read_dir(format!("tests/{folder}")).unwrap() {
		let path = entry.unwrap().path();
		if path.extension().is_some_and(|extension| extension == "ir") {
			let text = fs::read_to_string(&path).unwrap();
			files.push((path, text));
		}
	}
	assert!(!files.is_empty(), "no programs in {folder}");
	files
}

#[test]
fn valid_programs_print_exactly_as_written() {
	for (path, text) in programs("programs") {
		let program = parse(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
		assert_eq!(validate(&program), Ok(()), "{}", path.display());
		assert_eq!(program.to_string(), text, "{}", path.display());
	}
}

#[test]
fn the_parser_reports_the_first_error_at_its_source_position() {
	for (path, text) in programs("parse_errors") {
		let expected = text
			.lines()
			.next()
			.unwrap()
			.strip_prefix("-- error: ")
			.unwrap();
		assert_eq!(
			parse(&text).unwrap_err().to_string(),
			expected,
			"{}",
			path.display()
		);
	}
}

fn only_error(program: &Program) -> Rule {
	let errors = validate(program).unwrap_err();
	assert_eq!(errors.len(), 1, "{errors:?}");
	errors[0].rule
}

#[test]
fn invalid_unions_built_in_memory() {
	use fa_ir::Type;
	for members in [
		vec![],
		vec![Type::Boolean],
		vec![Type::String, Type::Boolean],
		vec![Type::Boolean, Type::union([Type::String, Type::None])],
	] {
		let mut program =
			parse("file \"main.fa\" entry main function main(): Void { local x: String }").unwrap();
		program.functions[0].locals[0].value_type = Type::Union(members);
		assert_eq!(only_error(&program), Rule::ValidUnion);
	}
}

fn path_through_an_integer() -> Program {
	let mut program = parse(include_str!("programs/forward-call.ir")).unwrap();
	let Statement::Call(call) = &mut program.functions[0].body.statements[1] else {
		panic!()
	};
	let fa_ir::Operand::Place(place) = &mut call.arguments[0] else {
		panic!()
	};
	place.push_field(0);
	program
}

fn two_declarations_of_one_local() -> Program {
	let mut program = parse(include_str!("programs/forward-call.ir")).unwrap();
	let body = &mut program.functions[0].body.statements;
	body.push(body[0].clone());
	program
}

fn locals_declared_out_of_order() -> Program {
	let mut program = parse(include_str!("programs/forward-call.ir")).unwrap();
	let main = &mut program.functions[0];
	main.locals.push(main.locals[0].clone());
	main.locals[1].name = "y".into();
	main.body.statements.insert(
		0,
		Statement::Declare {
			local: fa_ir::LocalId(1),
			value: None,
		},
	);
	program
}

fn local_named_with_a_reserved_word() -> Program {
	let mut program = parse(include_str!("programs/forward-call.ir")).unwrap();
	program.functions[0].locals[0].name = "return".into();
	program
}

fn function_named_with_a_dot() -> Program {
	let mut program = parse(include_str!("programs/forward-call.ir")).unwrap();
	program.functions[1].name = "print.1".into();
	program
}

/// A body holding `depth` loops inside one another.
fn nested_loops(depth: u32) -> Program {
	let mut program = parse(include_str!("programs/forward-call.ir")).unwrap();
	let mut body = Block::default();
	for label in (0..depth).rev() {
		body = Block {
			statements: vec![Statement::Loop {
				label: Label(label),
				body,
			}],
		};
	}
	program.functions[1].body = body;
	program
}

fn call_to_a_missing_function() -> Program {
	let mut program = parse(include_str!("programs/forward-call.ir")).unwrap();
	let Statement::Call(call) = &mut program.functions[0].body.statements[1] else {
		panic!("expected a call to print")
	};
	call.callee = Callee::Function(FunctionId(7));
	program
}

#[test]
fn every_rule_has_a_program_that_breaks_only_that_rule() {
	use Rule::*;
	let mut covered = HashSet::new();
	for rule in [
		UniqueFunctionNames,
		EntryExists,
		UniqueLocalNames,
		NoVoidLocal,
		ValidRange,
		ValidEnumeration,
		ValidFields,
		ValidUnion,
		ValidTag,
		ValidPath,
		ValidRecord,
		ValidArray,
		ReadOnlyParameterFields,
		UsedInScope,
		AssignedBeforeRead,
		OperandTypes,
		ResultType,
		OverflowOnArithmeticOnly,
		BooleanCondition,
		CallArguments,
		CallResult,
		UniqueLabels,
		LabelInScope,
		NothingAfterExit,
		ReturnValue,
		AlwaysReturns,
		ErrorTypes,
	] {
		for (path, text) in programs(&format!("invalid/{rule}")) {
			let program =
				parse(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
			let reported = only_error(&program);
			assert_eq!(reported, rule, "{}", path.display());
			covered.insert(reported);
		}
	}
	for (rule, program) in [
		(ValidPath, path_through_an_integer()),
		(DeclaredInOrder, two_declarations_of_one_local()),
		(DeclaredInOrder, locals_declared_out_of_order()),
		(ValidNames, local_named_with_a_reserved_word()),
		(ValidNames, function_named_with_a_dot()),
		(KnownCallee, call_to_a_missing_function()),
		(BoundedNesting, nested_loops(MAXIMUM_NESTING as u32 + 1)),
	] {
		let reported = only_error(&program);
		assert_eq!(reported, rule);
		covered.insert(reported);
	}
	assert_eq!(covered.len(), 31);
}
