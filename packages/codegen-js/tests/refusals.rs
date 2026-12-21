use fa_codegen_js::{Refused, Style, Unsupported, generate};
use fa_ir::{Range, Type};

fn refusal(text: &str) -> Unsupported {
	let program = fa_ir::parse(text).unwrap();
	assert_eq!(fa_ir::validate(&program), Ok(()));
	generate(&program, Style::Presented).unwrap_err()
}

#[test]
fn a_local_outside_int53_is_refused_with_its_function_and_its_name() {
	let text = "file \"main.fa\"\nentry %entry\n\nfunction %entry(): Void {\n\tlocal wide: Int64 = 1\n\tcall console.log(wide)\n}\n";
	let refusal = refusal(text);
	assert_eq!(
		refusal,
		Unsupported {
			function: "%entry".to_string(),
			refused: Refused::Local {
				name: "wide".to_string(),
				value_type: Type::Integer(Range::INT64),
			},
		}
	);
	assert_eq!(
		refusal.to_string(),
		"the local `wide` of the function `%entry` has the type Int64: JavaScript generation requires integers within Int53"
	);
}

#[test]
fn a_result_outside_int53_is_refused() {
	let text = "file \"main.fa\"\nentry %entry\n\nfunction wide(): Int64 {\n\treturn 1\n}\n\nfunction %entry(): Void {\n}\n";
	assert_eq!(
		refusal(text).to_string(),
		"the result of the function `wide` has the type Int64: JavaScript generation requires integers within Int53"
	);
}

#[test]
fn an_integer_constant_outside_int53_is_refused_wherever_it_stands() {
	let message = "the constant 9007199254740993 in the function `%entry` is outside Int53: JavaScript generation requires integers within Int53";
	for statement in [
		"call console.log(9007199254740993)",
		"local list: Array<Int8> = array() list[9007199254740993] = 0",
		"local list: Array<Int8> = array() call console.log(list[9007199254740993])",
		"local %0: Boolean = less(1, 9007199254740993)",
		"if true {\n\t\tcall console.log(9007199254740993)\n\t}",
	] {
		let text = format!(
			"file \"main.fa\"\nentry %entry\n\nfunction %entry(): Void {{\n\t{statement}\n}}\n"
		);
		assert_eq!(refusal(&text).to_string(), message, "{statement}");
	}
}

#[test]
fn a_returned_constant_outside_int53_is_refused() {
	let text = "file \"main.fa\"\nentry %entry\n\nfunction big(): Integer<0, 9007199254740993> {\n\treturn 9007199254740993\n}\n\nfunction %entry(): Void {\n}\n";
	assert_eq!(
		refusal(text).refused,
		Refused::Result(Type::Integer(Range::new(0, 9007199254740993)))
	);
}

#[test]
fn a_parameter_one_below_the_safe_minimum_is_refused_even_when_unused() {
	let text = r#"file "main.fa"
entry main

function ignore(value: Integer<-9007199254740992, 0>): Void {
}

function main(): Void {
}
"#;
	assert_eq!(
		refusal(text).refused,
		Refused::Local {
			name: "value".to_string(),
			value_type: Type::Integer(Range::new(-9007199254740992, 0)),
		}
	);
}

#[test]
fn an_optional_of_an_integer_outside_int53_is_refused() {
	let text = "file \"main.fa\"\nentry %entry\n\nfunction %entry(): Void {\n\tlocal wide: Int64? = none\n\tcall console.log(wide)\n}\n";
	assert_eq!(
		refusal(text).to_string(),
		"the local `wide` of the function `%entry` has the type Int64?: JavaScript generation requires integers within Int53"
	);
}

#[test]
fn an_integer_outside_int53_in_a_nested_record_is_refused() {
	let text = r#"file "main.fa" entry main
	function main(): Void { local wide: { inner: { count: Int64? }? } }"#;
	assert!(matches!(refusal(text).refused, Refused::Local { .. }));
}

#[test]
fn an_enumeration_with_a_member_outside_int53_is_refused() {
	let text = r#"file "main.fa" entry main
	function main(): Void { local wide: { state: Enum { small = 0, large = 9007199254740992 }? } }"#;
	assert!(matches!(refusal(text).refused, Refused::Local { .. }));
}

#[test]
fn a_wide_integer_in_member_data_is_refused() {
	let text = r#"file "main.fa" entry main
	function main(): Void { local value: { shape: Shape.Length(Int64)? } }"#;
	assert!(matches!(refusal(text).refused, Refused::Local { .. }));
}

#[test]
fn a_wide_integer_in_an_array_is_refused() {
	let text = r#"file "main.fa" entry main
	function main(): Void { local value: { items: Array<Int64>? } }"#;
	assert!(matches!(refusal(text).refused, Refused::Local { .. }));
}

#[test]
fn a_wide_integer_in_an_array_error_is_refused() {
	let text = r#"file "main.fa" entry main
	function main(): Void throws Array<Int64> { }"#;
	assert!(matches!(refusal(text).refused, Refused::Errors(_)));
}

#[test]
fn wide_constants_in_array_operations_are_refused() {
	for statement in [
		"call array.delete(items, 9007199254740992)",
		"items = slice(items, 0, 9007199254740992)",
	] {
		let text = format!(
			"file \"main.fa\" entry main function main(): Void {{ local items: Array<Int53> = array() {statement} }}"
		);
		assert_eq!(refusal(&text).refused, Refused::Constant(9007199254740992));
	}
}
