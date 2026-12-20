use fa_codegen_js::{Refused, Style, Unsupported, generate};
use fa_ir::{Range, Type};

fn refusal(text: &str) -> Unsupported {
	let program = fa_ir::parse(text).unwrap();
	assert_eq!(fa_ir::validate(&program), Ok(()));
	generate(&program, Style::Presented).unwrap_err()
}

#[test]
fn a_local_of_another_integer_type_is_refused_with_its_function_and_its_name() {
	let text = "file \"main.fa\"\nentry %entry\n\nfunction %entry(): Void {\n\tlocal small: Int8 = 1\n\tcall console.log(small)\n}\n";
	let refusal = refusal(text);
	assert_eq!(
		refusal,
		Unsupported {
			function: "%entry".to_string(),
			refused: Refused::Local {
				name: "small".to_string(),
				value_type: Type::Integer(Range::INT8),
			},
		}
	);
	assert_eq!(
		refusal.to_string(),
		"the local `small` of the function `%entry` has the type Int8: the JavaScript of level 0 writes only the integers of Int53"
	);
}

#[test]
fn a_result_of_another_integer_type_is_refused() {
	let text = "file \"main.fa\"\nentry %entry\n\nfunction wide(): Int64 {\n\treturn 1\n}\n\nfunction %entry(): Void {\n}\n";
	assert_eq!(
		refusal(text).to_string(),
		"the result of the function `wide` has the type Int64: the JavaScript of level 0 writes only the integers of Int53"
	);
}

#[test]
fn an_integer_constant_outside_int53_is_refused_wherever_it_stands() {
	let message = "the constant 9007199254740993 in the function `%entry` is outside Int53: the JavaScript of level 0 writes only the integers of Int53";
	for statement in [
		"call console.log(9007199254740993)",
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
