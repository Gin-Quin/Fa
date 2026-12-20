use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use fa_ir::{Callee, FunctionId, Program, Rule, Statement, parse, validate};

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

fn two_declarations_of_one_local() -> Program {
	let mut program = parse(include_str!("programs/forward-call.ir")).unwrap();
	let body = &mut program.functions[0].body.statements;
	body.push(body[0].clone());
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
		(DeclaredOnce, two_declarations_of_one_local()),
		(KnownCallee, call_to_a_missing_function()),
	] {
		let reported = only_error(&program);
		assert_eq!(reported, rule);
		covered.insert(reported);
	}
	assert_eq!(covered.len(), 20);
}
