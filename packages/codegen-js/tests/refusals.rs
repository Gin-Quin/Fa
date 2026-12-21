use fa_codegen_js::{Refused, Style, Unsupported, generate};
use fa_ir::{Range, Type};

fn refusal(text: &str) -> Unsupported {
	let program = fa_ir::parse(text).unwrap();
	assert_eq!(fa_ir::validate(&program), Ok(()));
	generate(&program, Style::Presented).unwrap_err()
}

#[test]
fn a_local_outside_int53_is_refused_with_its_function_and_its_name() {
	let text = "file \"main.fa\"\nentry %entry\n\nfunction %entry(): Void {\n\tlocal wide: NativeInteger = 1\n\tcall console.log(wide)\n}\n";
	let refusal = refusal(text);
	assert_eq!(
		refusal,
		Unsupported {
			function: "%entry".to_string(),
			refused: Refused::Local {
				name: "wide".to_string(),
				value_type: Box::new(Type::Integer(Range::NATIVE_INTEGER)),
			},
		}
	);
	assert_eq!(
		refusal.to_string(),
		"the local `wide` of the function `%entry` has the type NativeInteger: JavaScript generation requires integers within Int53"
	);
}

#[test]
fn a_result_outside_int53_is_refused() {
	let text = "file \"main.fa\"\nentry %entry\n\nfunction wide(): NativeInteger {\n\treturn 1\n}\n\nfunction %entry(): Void {\n}\n";
	assert_eq!(
		refusal(text).to_string(),
		"the result of the function `wide` has the type NativeInteger: JavaScript generation requires integers within Int53"
	);
}

#[test]
fn a_constant_outside_int53_is_exact_wherever_it_stands() {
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
		let program = fa_ir::parse(&text).unwrap();
		fa_ir::validate(&program).unwrap();
		let output = generate(&program, Style::Direct).unwrap();
		assert!(output.contains("9007199254740993n"), "{output}");
	}
}

#[test]
fn a_returned_constant_outside_int53_is_refused() {
	let text = "file \"main.fa\"\nentry %entry\n\nfunction big(): Integer<0, 9007199254740993> {\n\treturn 9007199254740993\n}\n\nfunction %entry(): Void {\n}\n";
	assert_eq!(
		refusal(text).refused,
		Refused::Result(Box::new(Type::Integer(Range::new(0, 9007199254740993_i64))))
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
			value_type: Box::new(Type::Integer(Range::new(-9007199254740992_i64, 0))),
		}
	);
}

#[test]
fn an_optional_of_an_integer_outside_int53_is_refused() {
	let text = "file \"main.fa\"\nentry %entry\n\nfunction %entry(): Void {\n\tlocal wide: NativeInteger? = none\n\tcall console.log(wide)\n}\n";
	assert_eq!(
		refusal(text).to_string(),
		"the local `wide` of the function `%entry` has the type NativeInteger?: JavaScript generation requires integers within Int53"
	);
}

#[test]
fn an_integer_outside_int53_in_a_nested_record_is_refused() {
	let text = r#"file "main.fa" entry main
	function main(): Void { local wide: { inner: { count: NativeInteger? }? } }"#;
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
	function main(): Void { local value: { shape: Shape.Length(NativeInteger)? } }"#;
	assert!(matches!(refusal(text).refused, Refused::Local { .. }));
}

#[test]
fn a_wide_integer_in_an_array_is_refused() {
	let text = r#"file "main.fa" entry main
	function main(): Void { local value: { items: Array<NativeInteger>? } }"#;
	assert!(matches!(refusal(text).refused, Refused::Local { .. }));
}

#[test]
fn a_wide_integer_in_an_array_error_is_refused() {
	let text = r#"file "main.fa" entry main
	function main(): Void throws Array<NativeInteger> { }"#;
	assert!(matches!(refusal(text).refused, Refused::Errors(_)));
}

#[test]
fn wide_array_indices_are_converted_explicitly() {
	for statement in [
		"call array.delete(items, 9007199254740992)",
		"items = slice(items, 0, 9007199254740992)",
	] {
		let text = format!(
			"file \"main.fa\" entry main function main(): Void {{ local items: Array<Int53> = array() {statement} }}"
		);
		let program = fa_ir::parse(&text).unwrap();
		fa_ir::validate(&program).unwrap();
		let output = generate(&program, Style::Direct).unwrap();
		assert!(output.contains("Number(9007199254740992n)"), "{output}");
	}
}
