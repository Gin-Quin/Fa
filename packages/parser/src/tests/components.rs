use super::helpers::{assert_error_message, assert_module, assert_statement};

#[test]
fn a_component_holds_declarations() {
	assert_module(
		"component Counter = {
	property initial: Integer = 0
	mutable property value: String

	state count = initial
	mount { start() }
	render { Text { value = \"{count}\" } }
}",
		"component Counter = {\n\tproperty initial: Integer = 0\n\tmutable property value: String\n\tstate count = initial\n\tmount {\n\tstart()\n}\n\trender {\n\tText {\n\tvalue = \"{count}\"\n}\n}\n};",
	);
}

#[test]
fn an_exported_component_has_no_name() {
	assert_module("export component = {}", "export component = {\n\t\n};");
	assert_error_message("export component Counter = {}", "Expected `=`");
}

#[test]
fn the_words_of_a_component_keep_their_other_uses() {
	assert_statement("component = 1", "component = 1");
	assert_statement(
		"let property = render(mount)",
		"let property = render(mount)",
	);
	assert_statement("mutable property = 2", "mutable property = 2");
	assert_statement("html.render(mail)", "html.render(mail)");
}

#[test]
fn a_property_has_a_type() {
	assert_error_message(
		"component Counter = { property initial = 0 }",
		"write `property initial: Type`",
	);
	assert_error_message("component Counter = 3", "component");
}
