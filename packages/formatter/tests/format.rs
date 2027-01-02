//! The layout and the canonical forms of the formatter, on small examples.

use fa_formatter::{Options, format, format_with, is_formatted};
use fa_parser::parse;

/// Format `source`, check the result against `expected`, and check that formatting it again
/// changes nothing.
fn assert_formats(source: &str, expected: &str) {
	let formatted = format(source).unwrap_or_else(|errors| {
		panic!("refused:\n{source}\n{}", errors[0].message);
	});
	assert_eq!(
		formatted, expected,
		"\n--- source\n{source}\n--- formatted\n{formatted}"
	);
	assert_eq!(
		format(&formatted).as_deref(),
		Ok(formatted.as_str()),
		"not idempotent"
	);
}

/// The comments of a source, without their spaces.
fn comments(source: &str) -> Vec<String> {
	let tree = parse(source);
	tree.comments
		.iter()
		.map(|span| source[span.start..span.end].split_whitespace().collect())
		.collect()
}

/// Format `source` and check that every comment is kept, that the code means the same, and
/// that formatting is idempotent.
fn assert_keeps_comments(source: &str) -> String {
	let options = Options {
		rewrites: false,
		..Options::default()
	};
	let formatted = format_with(source, &options).expect("the source should be formatted");
	let tree = parse(&formatted);
	assert!(
		!tree.has_errors(),
		"the formatted code has errors:\n{formatted}\n{:?}",
		tree.diagnostics
	);
	assert_eq!(tree.to_string(), parse(source).to_string(), "\n{formatted}");
	assert_eq!(comments(&formatted), comments(source), "\n{formatted}");
	assert_eq!(
		format_with(&formatted, &options).as_deref(),
		Ok(formatted.as_str()),
		"not idempotent"
	);
	formatted
}

/* --------------------------------- Layout --------------------------------- */

#[test]
fn indents_with_tabs_and_spaces_operators() {
	assert_formats(
		"function   add=(a:Integer,b:Integer):Integer=>{\n    let c=a+b*2\n  c-1\n}\n",
		"function add = (a: Integer, b: Integer): Integer => {\n\tlet c = a + b * 2\n\tc - 1\n}\n",
	);
}

#[test]
fn spaces_out_a_subtraction() {
	assert_formats("let q = a-1\n", "let q = a - 1\n");
}

#[test]
fn keeps_at_most_one_blank_line() {
	assert_formats(
		"\n\nlet a = 1\n\n\n\nlet b = 2\nlet c = 3\n\n\n",
		"let a = 1\n\nlet b = 2\nlet c = 3\n",
	);
	assert_formats(
		"if a {\n\n\tb()\n\n\n\tc()\n\n}\n",
		"if a {\n\tb()\n\n\tc()\n}\n",
	);
}

#[test]
fn breaks_a_long_call_one_argument_per_line() {
	assert_formats(
		"let result = compute(firstArgumentWithALongName, secondArgumentWithALongName, thirdArgumentWithALongName)\n",
		"let result = compute(\n\tfirstArgumentWithALongName\n\tsecondArgumentWithALongName\n\tthirdArgumentWithALongName\n)\n",
	);
}

#[test]
fn breaks_long_parameters() {
	assert_formats(
		"function register = (name: String, email: String, age: Integer, address: Address, phone: String) => {\n\tsave()\n}\n",
		"function register = (\n\tname: String\n\temail: String\n\tage: Integer\n\taddress: Address\n\tphone: String\n) => {\n\tsave()\n}\n",
	);
}

#[test]
fn joins_short_lists_and_calls() {
	assert_formats("let sum = add(\n\t1\n\t2\n)\n", "let sum = add(1, 2)\n");
	assert_formats("let a = [ 1,2 , 3 ]\n", "let a = [1, 2, 3]\n");
}

#[test]
fn keeps_objects_and_lists_written_over_several_lines() {
	assert_formats(
		"let point: Point = {\n\tx = 1, y = 2\n}\nlet b = [\n\t1\n\t2\n]\n",
		"let point: Point = {\n\tx = 1\n\ty = 2\n}\nlet b = [\n\t1\n\t2\n]\n",
	);
	assert_formats(
		"let point: Point = { x = 1,\n\ty = 2 }\n",
		"let point: Point = { x = 1, y = 2 }\n",
	);
}

#[test]
fn keeps_the_arrow_break_when_a_conditional_block_wraps() {
	let condition =
		"if number > 10 { none } else if number > 5 { Choice.Empty } else if number > 0";
	let result = "Choice.Number { value = Int32(number) }";
	let fallback = r#"else { Choice.Text { text = "text {number}" } }"#;
	for (prefix, indent, suffix) in [
		("function choose = (number: Integer): Choice? =>", "\t", ""),
		("let result = load() catch error =>", "\t", ""),
		(
			"let result = when value is {\n\tChoice.Number as { number } =>",
			"\t\t",
			"\n\telse => none\n}",
		),
	] {
		let source = format!("{prefix} {condition} {{ {result} }} {fallback}{suffix}\n");
		let expected = format!(
			"{prefix}\n{indent}{condition} {{\n{indent}\t{result}\n{indent}}} {fallback}{suffix}\n"
		);
		assert_formats(&source, &expected);
		assert_eq!(assert_keeps_comments(&source), expected);
	}
}

#[test]
fn keeps_the_arrow_break_when_a_nested_argument_wraps() {
	let first = "Wide { hidden = 42, slot = Detail { before = 9, public = 3 } }";
	let second = "slot = Detail { before = 8, public = 3 }";
	let source =
		format!("export function = () => show({first}, Wide {{ hidden = 41, {second} }})\n");
	let expected = format!(
		"export function = () =>\n\tshow({first}, Wide {{\n\t\thidden = 41\n\t\t{second}\n\t}})\n"
	);
	assert_formats(&source, &expected);
	assert_eq!(assert_keeps_comments(&source), expected);
}

#[test]
fn measures_the_arrow_and_the_body_at_their_respective_columns() {
	let prefix = "function show = () =>";
	for width in [99, 100, 101, 117, 118, 119] {
		let empty = format!("{prefix} show(Item {{ value = \"\" }})");
		let value = "x".repeat(width - empty.len());
		let source = format!("{prefix} show(Item {{ value = \"{value}\" }})\n");
		let formatted = assert_keeps_comments(&source);
		assert_eq!(formatted.starts_with(&format!("{prefix}\n")), width > 100);
		assert_eq!(
			formatted.contains("Item {\n"),
			width > 100 + prefix.len() + 1 - 4
		);
		assert_formats(&source, &formatted);
	}
}

#[test]
fn respects_explicit_multiline_bodies_and_arrow_comments() {
	for separator in [" ", "\n\t", " -- keep\n\t"] {
		let source = format!("function call = () =>{separator}if ok {{\n\tyes\n}} else {{ no }}\n");
		let indent = if separator == " " { "" } else { "\t" };
		let expected = format!(
			"function call = () =>{separator}if ok {{\n{indent}\tyes\n{indent}}} else {{ no }}\n"
		);
		assert_formats(&source, &expected);
		assert_eq!(assert_keeps_comments(&source), expected);
	}
	assert_formats(
		"function call = () =>\n\tfetch()\n",
		"function call = () => fetch()\n",
	);
}

#[test]
fn keeps_arguments_separate_around_a_wrapped_record() {
	let text = "a".repeat(81);
	for (open, close) in [("", ""), ("read(", ")")] {
		let source =
			format!("outer({open}Item {{ text = \"{text}\", other = yes }}{close}, [2])\n");
		let expected = format!(
			"outer(\n\t{open}Item {{\n\t\ttext = \"{text}\"\n\t\tother = yes\n\t}}{close}\n\t[2]\n)\n"
		);
		assert_formats(&source, &expected);
		assert_eq!(assert_keeps_comments(&source), expected);
	}
}

#[test]
fn keeps_arguments_separate_around_a_wrapped_lambda_body() {
	let message = "x".repeat(81);
	let expected = format!(
		"let result = process(\n\t() =>\n\t\tshow(\"{message}\", [\n\t\t\t1\n\t\t])\n\t[2]\n)\n"
	);
	for list in ["[1]", "[\n\t1\n]"] {
		let source = format!("let result = process(() => show(\"{message}\", {list}), [2])\n");
		assert_formats(&source, &expected);
		assert_eq!(assert_keeps_comments(&source), expected);
	}
}

#[test]
fn keeps_operator_breaks_when_the_last_operand_wraps() {
	let text = "b".repeat(77);
	assert_formats(
		&format!("let total = \"a\" + if x {{ \"{text}\" }} else {{ \"c\" }}\n"),
		&format!("let total = \"a\"\n\t+ if x {{\n\t\t\"{text}\"\n\t}} else {{ \"c\" }}\n"),
	);
	let fields = ["a", "b", "c", "d", "e", "f"].map(|name| format!("{name} = 123456789"));
	assert_formats(
		&format!("let total = 1 + value(Item {{ {} }})\n", fields.join(", ")),
		&format!(
			"let total = 1\n\t+ value(Item {{\n\t\t{}\n\t}})\n",
			fields.join("\n\t\t")
		),
	);
}

#[test]
fn measures_operators_on_the_lines_where_they_print() {
	for length in [95, 96, 97] {
		let name = "x".repeat(length);
		let separator = if length > 96 { "\n\t" } else { " " };
		assert_formats(
			&format!("let value = do {{\n\ta\n}} + {name}\n"),
			&format!("let value = do {{\n\ta\n}}{separator}+ {name}\n"),
		);
	}
	assert_formats(
		"let value = a + do {\n\tb\n} + c\n",
		"let value = a\n\t+ do {\n\t\tb\n\t}\n\t+ c\n",
	);
	for source in [
		"let value = a + do {\n\tb\n}\n",
		"let value = a -- keep\n\t+ do {\n\t\tb\n\t}\n",
		"let value = do {\n\tb\n} < 3\n",
		"let value = read([\n\tb\n]) == expected\n",
	] {
		assert_eq!(assert_keeps_comments(source), source);
		assert_formats(source, source);
	}
}

#[test]
fn measures_lines_inside_an_attached_multiline_operand() {
	let name = "a".repeat(48);
	assert_formats(
		&format!("let total = a + do {{\n\tadd({name}, {name})\n}}\n"),
		&format!("let total = a + do {{\n\tadd(\n\t\t{name}\n\t\t{name}\n\t)\n}}\n"),
	);
}

#[test]
fn breaks_a_chain_around_a_multiline_link_on_the_first_pass() {
	let condition = "if one { first } else if two { second } else if three { third } else if four";
	let source = format!(
		"let values = data.map(first\n.map({condition} {{ fourth }} else {{ last }})\n.filter(check)).filter(check).count()\n"
	);
	let expected = format!(
		"let values = data\n\t.map(\n\t\tfirst\n\t\t\t.map(\n\t\t\t\t{condition} {{\n\t\t\t\t\tfourth\n\t\t\t\t}} else {{ last }}\n\t\t\t)\n\t\t\t.filter(check)\n\t)\n\t.filter(check)\n\t.count()\n"
	);
	assert_formats(&source, &expected);
	assert_eq!(assert_keeps_comments(&source), expected);
}

#[test]
fn keeps_short_chain_and_single_access_rules() {
	assert_formats(
		"data.map([\n\t1\n]).filter(check)\n",
		"data\n\t.map([\n\t\t1\n\t])\n\t.filter(check)\n",
	);
	for source in [
		"data.map([1]).filter(check)\n",
		"data.map([\n\t1\n]).length\n",
	] {
		assert_formats(source, source);
	}
}

#[test]
fn measures_a_multiline_arrow_body_at_its_nested_indentation() {
	let outer = "function choose = (ready: Boolean): Getter =>\n\tif ready {\n\t\t() =>";
	let end = "\n\t} else { () => 0 }\n";
	for width in [99, 100, 101] {
		let condition = "x".repeat(width - "        () => if  {".len());
		let source = format!("{outer} if {condition} {{\n\t\t\t1\n\t\t}} else {{ 2 }}{end}");
		let expected = if width > 100 {
			format!("{outer}\n\t\t\tif {condition} {{\n\t\t\t\t1\n\t\t\t}} else {{ 2 }}{end}")
		} else {
			source.clone()
		};
		assert_formats(&source, &expected);
		assert_eq!(assert_keeps_comments(&source), expected);
	}
}

#[test]
fn keeps_lines_inside_an_attached_arrow_body_independently_breakable() {
	let name = "v".repeat(48);
	for prefix in [
		"function choose = () =>",
		"let choice = load() catch error =>",
	] {
		let source = format!("{prefix} if ready {{\n\tadd({name}, {name})\n}} else {{ 0 }}\n");
		let expected =
			format!("{prefix} if ready {{\n\tadd(\n\t\t{name}\n\t\t{name}\n\t)\n}} else {{ 0 }}\n");
		assert_formats(&source, &expected);
		assert_eq!(assert_keeps_comments(&source), expected);
	}
}

#[test]
fn an_attached_multiline_body_still_breaks_its_enclosing_call() {
	let name = "v".repeat(68);
	let source = format!(
		"let result = call((x) => first\n.map((x) => if x {{ {name} }} else {{ no }})\n.filter(check), [2])\n"
	);
	let formatted = assert_keeps_comments(&source);
	assert!(formatted.starts_with("let result = call(\n\t(x) => first\n"));
	assert_formats(&source, &formatted);
}

#[test]
fn splits_calls_before_a_sibling_would_wrap() {
	fn assert_split(statement: &str, length: usize, opening: &str) -> String {
		let source = statement.replace('@', &"x".repeat(length)) + "\n";
		let formatted = assert_keeps_comments(&source);
		assert!(formatted.contains(opening), "{formatted}");
		assert_formats(&source, &formatted);
		formatted
	}

	let lambdas = "let result = run(() => { 1 }, () => f(\"@\", [2]))";
	let tail = "let result = combine(count([\n 1\n ]) + add(\"@\", 1, 2), [2])";
	let arrow = "function transform = (ok: Boolean) => join(count([\n 1\n ]), if ok { \"@\" } else { \"\" }, [2])";
	let leading = "let result = run((x) => { x }, if ok { \"@\" } else { \"\" })";
	let chain = "let result = \"a\".repeat(count([\n 1\n])).repeat(call((a) => { a }, if ready { \"@\" } else { \"\" })).trim()";
	let nested = "let result = combine(run((x) => { x }, count([\n 1\n ])), [2])";
	let vertical = "let result = combine(count([\n if ok { \"@\".length } else { 0 }\n]), [2])";

	assert_split(lambdas, 86, "run(\n");
	let formatted = assert_split(tail, 80, "combine(\n");
	assert!(formatted.contains("])\n\t\t+ add("), "{formatted}");
	assert_split(arrow, 72, "join(\n");
	assert_split(leading, 75, "run(\n");
	assert_split(chain, 63, "call(\n");
	assert_split(nested, 0, "combine(\n");
	assert_split(vertical, 76, "combine(\n");
}

#[test]
fn measures_a_resumed_line_inside_a_chain_or_an_outer_call() {
	let join = |size| format!("join(count([\n 1\n ]), \"{}\", [2])", "x".repeat(size));
	assert_formats(
		&format!("let result = \"a\".repeat({}).trim()\n", join(84)),
		&format!(
			"let result = \"a\"\n\t.repeat(\n\t\tjoin(\n\t\t\tcount([\n\t\t\t\t1\n\t\t\t])\n\t\t\t\"{}\"\n\t\t\t[2]\n\t\t)\n\t)\n\t.trim()\n",
			"x".repeat(84)
		),
	);
	assert_formats(
		&format!("let result = combine(\n {}, [2])\n", join(88)),
		&format!(
			"let result = combine(\n\tjoin(\n\t\tcount([\n\t\t\t1\n\t\t])\n\t\t\"{}\"\n\t\t[2]\n\t)\n\t[2]\n)\n",
			"x".repeat(88)
		),
	);
}

#[test]
fn measures_resumed_lines_through_the_call_suffix() {
	for extra in 0..3 {
		for (prefix, length, suffix) in [
			("join(count([\n 1\n ]), \"", 90, "\", [2])"),
			("run((x) => { x }, \"", 82, "\").toString()"),
			("run((x) => { x }, if ok { \"", 71, "\" } else { \"\" })"),
		] {
			let source = format!(
				"let result = {prefix}{}{suffix}\n",
				"x".repeat(length + extra)
			);
			let formatted = assert_keeps_comments(&source);
			assert_eq!(
				formatted.starts_with("let result = run(\n")
					|| formatted.starts_with("let result = join(\n"),
				extra == 2,
				"{formatted}"
			);
			assert_formats(&source, &formatted);
		}
	}
}

#[test]
fn measures_each_joined_line_at_the_call_indentation() {
	for depth in [1, 2] {
		for width in [99, 100, 101] {
			let fixed = "]), .other, \"\", [".len() + depth * 4;
			let text = "x".repeat(width - fixed);
			let mut source = format!(
				"join(count([\n1\n2\n]), .other, \"{text}\", [\n3 -- keep\n]).toString()\n"
			);
			for _ in 0..depth {
				source = format!("do {{\n{source}}}\n");
			}
			let formatted = assert_keeps_comments(&source);
			assert_eq!(formatted.contains("join(\n"), width > 100, "{formatted}");
			assert!(formatted.contains("]),"), "{formatted}");
			assert!(formatted.contains(").toString()"), "{formatted}");
			assert_formats(&source, &formatted);
		}
	}
}

#[test]
fn the_selected_body_can_wrap_independently() {
	let name = "x".repeat(48);
	let source = format!("run((x) => {{ add({name}, {name}) }}, 30)\n");
	let expected = format!("run((x) => {{\n\tadd(\n\t\t{name}\n\t\t{name}\n\t)\n}}, 30)\n");
	assert_formats(&source, &expected);
	assert_eq!(assert_keeps_comments(&source), expected);
}

#[test]
fn keeps_a_split_call_when_the_selected_argument_wraps_before_its_body() {
	fn check(statement: &str, opening: &str) -> String {
		let source = format!("let result = {statement}\n");
		let formatted = assert_keeps_comments(&source);
		assert!(formatted.contains(opening), "{formatted}");
		assert_formats(&source, &formatted);
		formatted
	}

	let subject = "check(count([\n\t1\n]), [2])";
	let nested = format!("outer(when {subject} is {{ true => 1, else => 2 }})");
	check(&nested, "outer(\n");
	let deep = format!("take(\n when {subject} is {{ X => 0 }}\n)");
	check(&deep, "take(\n");
	let text = "a".repeat(84);
	let direct = format!("outer(when check([\"{text}\", \"text\"]) is {{ true => 1, else => 2 }})");
	check(&direct, "outer(\n");
	let name = "a".repeat(70);
	let nested = format!("outer((x) => {{ x }}, f((x: {{ a: V{name}, b: String }}) => {{ x }}))");
	let formatted = check(&nested, "outer(\n");
	assert!(formatted.contains("\tf(\n"), "{formatted}");
	assert!(formatted.contains(") => { x }\n\t)"), "{formatted}");
	let fields = "a: Integer, b: Integer, c: Integer, d: Integer, e: Integer, f: Integer, g: Integer, h: Integer, i: Integer, j: Integer";
	let signature = format!("useRow((row: {{ {fields} }}) => {{ row.a }})");
	check(&signature, "useRow(\n");
}

#[test]
fn rejoins_a_split_call_when_only_the_selected_body_breaks() {
	let text = "x".repeat(94);
	for body in [
		format!("[\n\t\"{text}\"\n]"),
		format!("() => {{ -- note\n\t\"{text}\"\n}}"),
	] {
		let source = format!("take(\n{body}\n)\n");
		let expected = format!("take({body})\n");
		assert_eq!(assert_keeps_comments(&source), expected);
		assert_formats(&source, &expected);
	}
	let short = "take(\n (\n x: Integer\n ) => { x }\n)\n";
	assert_formats(short, "take((x: Integer) => { x })\n");
	let subject = "take(\n when ok is { true => 1, else => 2 }\n)\n";
	assert_formats(subject, "take(when ok is {\n\ttrue => 1\n\telse => 2\n})\n");
}

#[test]
fn breaks_a_long_object() {
	assert_formats(
		"let settings = Settings { host = \"localhost\", port = 8080, secure = false, timeout = 30, retries = 5 }\n",
		"let settings = Settings {\n\thost = \"localhost\"\n\tport = 8080\n\tsecure = false\n\ttimeout = 30\n\tretries = 5\n}\n",
	);
}

#[test]
fn breaks_a_long_chain_of_calls_before_each_dot() {
	assert_formats(
		"let names = users.filter((user) => user.isActive and user.age > 18).map((user) => user.name.toUpperCase())\n",
		"let names = users\n\t.filter((user) => user.isActive and user.age > 18)\n\t.map((user) => user.name.toUpperCase())\n",
	);
	assert_formats(
		"let names = users\n.filter((user) => user.isActive)\n\t.map((user) => user.name)\n",
		"let names = users\n\t.filter((user) => user.isActive)\n\t.map((user) => user.name)\n",
	);
}

#[test]
fn breaks_a_long_operation_before_its_operators() {
	assert_formats(
		"let isAllowed = user.isAdministrator or user.isOwnerOf(document) or document.sharedWith.includes(user.id)\n",
		"let isAllowed = user.isAdministrator\n\tor user.isOwnerOf(document)\n\tor document.sharedWith.includes(user.id)\n",
	);
}

#[test]
fn hugs_a_last_lambda_with_a_block() {
	assert_formats(
		"items.forEach((item) => {\nconsole.log(item)\n})\n",
		"items.forEach((item) => {\n\tconsole.log(item)\n})\n",
	);
	assert_formats(
		"setTimer((item) => {\nconsole.log(item)\n}, 30)\n",
		"setTimer((item) => {\n\tconsole.log(item)\n}, 30)\n",
	);
}

#[test]
fn hugs_a_list_or_an_object_written_over_several_lines() {
	assert_formats(
		"try await Task.all([\nstart load(a)\nstart load(b)\n])\n",
		"try await Task.all([\n\tstart load(a)\n\tstart load(b)\n])\n",
	);
	assert_formats(
		"configure({\nname = \"farm\"\n})\n",
		"configure({\n\tname = \"farm\"\n})\n",
	);
}

#[test]
fn breaks_the_parameters_before_the_return_type() {
	assert_formats(
		"function logRequest = <Context: { ...Request, ...Timestamp }>(request: Context): { ...Context, ...Logged } => {\n\trequest\n}\n",
		"function logRequest = <Context: { ...Request, ...Timestamp }>(\n\trequest: Context\n): { ...Context, ...Logged } => {\n\trequest\n}\n",
	);
}

#[test]
fn keeps_a_when_of_one_branch_on_one_line() {
	assert_formats(
		"type NoMatch<V> = when V is { String => Integer }\n",
		"type NoMatch<V> = when V is { String => Integer }\n",
	);
	assert_formats(
		"let a = when r is { Shape.Circle => 1, else => 2 }\n",
		"let a = when r is {\n\tShape.Circle => 1\n\telse => 2\n}\n",
	);
}

#[test]
fn moves_a_long_lambda_body_to_the_next_line() {
	assert_formats(
		"function createFarm = (name: CString): Pointer<Farm> => Pointer.allocate(Farm { name = name.toString() })\n",
		"function createFarm = (name: CString): Pointer<Farm> =>\n\tPointer.allocate(Farm { name = name.toString() })\n",
	);
}

#[test]
fn breaks_a_long_object_or_list_body_at_its_brackets() {
	// found by benchmarks/compiler/generate.ts: the body went to the next line, then stayed
	// after `=>` once formatted again
	assert_formats(
		"function make = (seed: Integer): Item => Item { id = seed, weight = seed %% 20, label = \"m0100-{seed}\", source99 = 99 }\n",
		"function make = (seed: Integer): Item => Item {\n\tid = seed\n\tweight = seed %% 20\n\tlabel = \"m0100-{seed}\"\n\tsource99 = 99\n}\n",
	);
	assert_formats(
		"function make = (seed: Integer): List<Integer> => [seed, seed + 1, seed + 2, seed + 3, seed + 4, seed + 5, seed + 6]\n",
		"function make = (seed: Integer): List<Integer> => [\n\tseed\n\tseed + 1\n\tseed + 2\n\tseed + 3\n\tseed + 4\n\tseed + 5\n\tseed + 6\n]\n",
	);
	assert_formats(
		"let items = values.map((value) => Item { id = value, weight = value %% 20, label = \"m0100-{value}\", source = 9, extra = 1 })\n",
		"let items = values.map(\n\t(value) => Item {\n\t\tid = value\n\t\tweight = value %% 20\n\t\tlabel = \"m0100-{value}\"\n\t\tsource = 9\n\t\textra = 1\n\t}\n)\n",
	);
	assert_formats(
		"function make = (seed: Integer): Item => Item { id = seed }\n",
		"function make = (seed: Integer): Item => Item { id = seed }\n",
	);
}

#[test]
fn keeps_a_one_line_block_of_one_statement() {
	assert_formats(
		"let label = if score >= 50 {   \"pass\" } else { \"fail\" }\n",
		"let label = if score >= 50 { \"pass\" } else { \"fail\" }\n",
	);
	assert_formats("if a { b() }\n", "if a { b() }\n");
	assert_formats("if a {\n\tb()\n}\n", "if a {\n\tb()\n}\n");
	assert_formats("for item in items { }\n", "for item in items {}\n");
}

#[test]
fn writes_when_branches_on_their_own_lines() {
	assert_formats(
		"let label = when shape is { Shape.Circle as { radius } => radius, else => 0 }\n",
		"let label = when shape is {\n\tShape.Circle as { radius } => radius\n\telse => 0\n}\n",
	);
}

#[test]
fn separates_implicit_members_with_commas_on_several_lines() {
	// a line starting with `.` continues the previous one
	assert_formats(
		"let colors: Array<Color> = [\n\t.red\n\t, .green\n]\nlet name = when color is { .red => \"red\", .green => \"green\" }\n",
		"let colors: Array<Color> = [\n\t.red,\n\t.green\n]\nlet name = when color is {\n\t.red => \"red\",\n\t.green => \"green\"\n}\n",
	);
}

#[test]
fn keeps_literals_as_written() {
	assert_formats(
		"let a = 0xFF\nlet b = 1_000_000\nlet c = 1.5e9\nlet d = 12n\nlet e = \"tab\\t{name} {{x}}\"\nlet f = 50%\n",
		"let a = 0xFF\nlet b = 1_000_000\nlet c = 1.5e9\nlet d = 12n\nlet e = \"tab\\t{name} {{x}}\"\nlet f = 50%\n",
	);
}

#[test]
fn keeps_a_multi_line_string() {
	assert_formats(
		"if a {\n  let message = \"First line\n  Second line\"\n}\n",
		"if a {\n\tlet message = \"First line\n  Second line\"\n}\n",
	);
}

#[test]
fn moves_a_text_with_its_margin() {
	// the closing quote and the lines take the indentation of the line where the text begins
	assert_formats(
		"if a {\nlet message = \"\n      First line\n        {name}\n\n      \"\n}\n",
		"if a {\n\tlet message = \"\n\tFirst line\n\t  {name}\n\n\t\"\n}\n",
	);
	assert_formats(
		"function text = (): String => {\n\"\na\n\tb\n\"\n}\n",
		"function text = (): String => {\n\t\"\n\ta\n\t\tb\n\t\"\n}\n",
	);
	assert_formats(
		"if a {\n\tshow(a, \"\n\t\t\tb\n\t\t\t\", c)\n}\n",
		"if a {\n\tshow(a, \"\n\tb\n\t\", c)\n}\n",
	);
	assert_formats("let a = \" \n\t\"\n", "let a = \"\n\"\n");
}

#[test]
fn keeps_the_value_of_a_text_with_a_margin() {
	// spaces at the end of a line, lines of spaces, and what follows the margin
	assert_formats(
		"if a {\nlet b = \"\n c  \n\t\n   \n \t\n d\n \"\n}\n",
		"if a {\n\tlet b = \"\n\tc  \n\n\t  \n\t\t\n\td\n\t\"\n}\n",
	);
	// the code between braces stays as it is written, a nested text included
	assert_formats(
		"if a {\nlet b = \"\n{c(\n  \"\n  d\n  \"\n)} e\nf\n\"\n}\n",
		"if a {\n\tlet b = \"\n\t{c(\n  \"\n  d\n  \"\n)} e\n\tf\n\t\"\n}\n",
	);
}

#[test]
fn normalizes_line_endings() {
	assert_formats("let a = 1\r\nlet b = 2\r\n", "let a = 1\nlet b = 2\n");
}

#[test]
fn never_glues_a_minus_to_a_number_or_a_minus() {
	assert_keeps_comments("let a = - 5\nlet b = - -x\nlet c = -(-x)\nlet d = -x\n");
	assert_formats("let a = - -x\n", "let a = - -x\n");
}

#[test]
fn formats_an_empty_source() {
	assert_formats("", "");
	assert_formats("\n\n", "");
}

#[test]
fn refuses_code_with_syntax_errors() {
	let errors = format("let a = (1 +\n").expect_err("a syntax error");
	assert!(!errors.is_empty());
	assert!(!is_formatted("let a = (\n"));
	assert!(is_formatted("let a = 1\n"));
}

#[test]
fn breaks_the_brackets_around_a_call_whose_hugged_argument_breaks() {
	// the second pass reads the record over several lines: it must print the same layout
	assert_formats(
		"console.log(siblingThroughDestructuredBinding(Paired { either = Pair { item = Item { count = 3 }, weight = 1 }, tasks = [start compute(1)] })) -- prints: 3\n",
		"console.log(\n\tsiblingThroughDestructuredBinding(Paired {\n\t\teither = Pair { item = Item { count = 3 }, weight = 1 }\n\t\ttasks = [start compute(1)]\n\t})\n) -- prints: 3\n",
	);
	assert_formats(
		"let nested = [f(Point {\n\tx = 1\n})]\n",
		"let nested = [\n\tf(Point {\n\t\tx = 1\n\t})\n]\n",
	);
	// a hugged last argument keeps the layout of the arguments before it
	let hugged = "let total = sum(same(Point {\n\tx = 1\n}), Point {\n\tx = 2\n})\n";
	assert_formats(hugged, hugged);
}

/* ------------------------------- Rewrites ------------------------------- */

#[test]
fn rewrites_a_percentage_call() {
	assert_formats(
		"let total = Percentage(width + margin)\nlet half = Percentage(50)\nlet same = Percentage((x))\n",
		"let total = (width + margin)%\nlet half = 50%\nlet same = (x)%\n",
	);
}

#[test]
fn rewrites_a_test_of_a_range_written_in_place() {
	assert_formats(
		"let a = score is 0..60\nlet b = score is not 0..=60\nlet c = score is in allowed\n",
		"let a = score is in 0..60\nlet b = score is not in 0..=60\nlet c = score is in allowed\n",
	);
	// the parentheses and the alternatives stay as they are
	assert_formats(
		"let a = byte is (45 | 48..=57)\nlet b = byte is not (45 | 48..=57) and ready\nlet c = byte is none | (2..)\nlet d = not (byte is (..5))\n",
		"let a = byte is in (45 | 48..=57)\nlet b = byte is not in (45 | 48..=57) and ready\nlet c = byte is in none | (2..)\nlet d = not (byte is in (..5))\n",
	);
	// a comment keeps its place
	assert_formats(
		"if score is -- the subject\n\t0..60 { }\n",
		"if score -- the subject\n\tis in 0..60 {}\n",
	);
	// a range inside a slice or a call is not the pattern, and a branch is a pattern without `in`
	for source in [
		"let a = item is in items[0..5]\n",
		"let b = item is in slice(0..5)\n",
		"let c = answer is 1 | 2\n",
		"let d = when score is {\n\t0..60 => 1\n\telse => 2\n}\n",
	] {
		assert_formats(source, source);
	}
}

#[test]
fn writes_the_parentheses_of_a_negative_literal_before_a_method() {
	assert_formats("let a = -2.4.abs()\n", "let a = (-2.4).abs()\n");
}

#[test]
fn writes_the_field_shorthand() {
	assert_formats(
		"let person = Person { name = name, age = 31 }\n",
		"let person = Person { name, age = 31 }\n",
	);
}

#[test]
fn removes_the_type_repeated_before_an_object_literal() {
	assert_formats(
		"let point: Point<Integer> = Point<Integer> { x = 1, y = 2 }\nlet other: Point = Origin { x = 1 }\n",
		"let point: Point<Integer> = { x = 1, y = 2 }\nlet other: Point = Origin { x = 1 }\n",
	);
	// a union member is built only by its name
	let member = "let circle: Shape.Circle = Shape.Circle { radius = 1 }\n";
	assert_formats(member, member);
}

#[test]
fn writes_an_anonymous_structure_parameter() {
	assert_formats(
		"function greet = ({ name, greeting = \"Hello\" }: { name: String, greeting: String }) => {\n\tconsole.log(\"{greeting}, {name}!\")\n}\n",
		"function greet = ({ name: String, greeting: String = \"Hello\" }) => {\n\tconsole.log(\"{greeting}, {name}!\")\n}\n",
	);
	// a named type, or a renamed field, stays destructured
	assert_formats(
		"function f = ({ x, y }: Point, { a as b }: { a: Integer }) => x\n",
		"function f = ({ x, y }: Point, { a as b }: { a: Integer }) => x\n",
	);
}

#[test]
fn keeps_the_tree_without_the_rewrites() {
	let options = Options {
		rewrites: false,
		..Options::default()
	};
	let source = "let a = Percentage(x)\nlet b = s is 0..60\nlet c = { id = id }\n";
	assert_eq!(format_with(source, &options).as_deref(), Ok(source));
}

/* ------------------------------- Comments ------------------------------- */

#[test]
fn keeps_leading_and_trailing_comments() {
	assert_formats(
		"-- first\n\n---\nDocumentation.\n---\nfunction add = (a: Integer, b: Integer) => a + b   -- the sum\n-- last\n",
		"-- first\n\n---\nDocumentation.\n---\nfunction add = (a: Integer, b: Integer) => a + b -- the sum\n-- last\n",
	);
}

#[test]
fn aligns_the_comments_that_end_consecutive_lines() {
	assert_formats(
		"let count = 8 -- items\nlet maximum = 1000 -- per queue\nlet t = 30 -- ms\n",
		"let count = 8      -- items\nlet maximum = 1000 -- per queue\nlet t = 30         -- ms\n",
	);
	// already aligned, with more spaces than needed
	assert_formats(
		"let a = 1         -- one\nlet bb = 2    -- two\n",
		"let a = 1  -- one\nlet bb = 2 -- two\n",
	);
	// in a block, the fields of an object
	assert_formats(
		"let pool = {\n\tcount = 8\n\tmaximum = 1000 -- queued\n\ttimeout = 30 -- ms\n}\n",
		"let pool = {\n\tcount = 8\n\tmaximum = 1000 -- queued\n\ttimeout = 30   -- ms\n}\n",
	);
}

#[test]
fn a_blank_line_or_a_line_without_comment_ends_the_aligned_comments() {
	assert_formats(
		"let a = 1 -- one\nlet bbbb = 2 -- two\n\nlet c = 3 -- three\nlet d = 4\nlet eeeee = 5 -- five\nlet f = 6 -- six\n",
		"let a = 1    -- one\nlet bbbb = 2 -- two\n\nlet c = 3 -- three\nlet d = 4\nlet eeeee = 5 -- five\nlet f = 6     -- six\n",
	);
	// nor a change of indentation (the alignment would depend on the width of a tab)
	assert_formats(
		"if a { -- open\n\tb() -- call\n\tccc() -- other\n}\n",
		"if a { -- open\n\tb()   -- call\n\tccc() -- other\n}\n",
	);
	// a comment on its own line is not at the end of a line of code
	assert_formats(
		"let a = 1 -- one\n-- alone\nlet bbbb = 2 -- two\n",
		"let a = 1 -- one\n-- alone\nlet bbbb = 2 -- two\n",
	);
	// nor a comment followed by code, nor a comment over several lines
	assert_formats(
		"let a = f(x --- x ---, y) -- one\nlet bbbbbbbbbbbbbbbbbbbbbbbbb = 2 -- two\n",
		"let a = f(x, --- x --- y)         -- one\nlet bbbbbbbbbbbbbbbbbbbbbbbbb = 2 -- two\n",
	);
}

#[test]
fn keeps_the_blank_line_that_separates_a_comment_from_a_declaration() {
	assert_formats(
		"-- for maintainers\n\n\nfunction add = (a: Integer) => a\n",
		"-- for maintainers\n\nfunction add = (a: Integer) => a\n",
	);
}

#[test]
fn reindents_a_block_comment() {
	assert_formats(
		"if a {\n        ---\n        A block comment\n            indented more\n        ---\n        b()\n}\n",
		"if a {\n\t---\n\tA block comment\n\t    indented more\n\t---\n\tb()\n}\n",
	);
}

#[test]
fn keeps_a_comment_after_an_opening_bracket() {
	assert_formats(
		"for item, index in 0..3 { -- error: E-LOOP-3\n\tconsole.log(item)\n}\n",
		"for item, index in 0..3 { -- error: E-LOOP-3\n\tconsole.log(item)\n}\n",
	);
	assert_formats("if a { -- nothing\n}\n", "if a { -- nothing\n}\n");
	assert_formats("let a = f( -- nothing\n)\n", "let a = f( -- nothing\n)\n");
}

#[test]
fn keeps_the_comments_of_lists_and_calls() {
	let formatted = assert_keeps_comments(
		"let a = [1, -- one\n\t2 --- two ---, 3]\nlet b = f(\n\t-- before\n\tx, -- after x\n\ty\n\t-- at the end\n)\n",
	);
	assert_eq!(
		formatted,
		"let a = [\n\t1 -- one\n\t2 --- two ---\n\t3\n]\nlet b = f(\n\t-- before\n\tx -- after x\n\ty\n\t-- at the end\n)\n"
	);
}

#[test]
fn keeps_the_comments_inside_expressions() {
	assert_keeps_comments("let total = first + -- the first\n\tsecond + --- inline --- third\n");
	assert_keeps_comments(
		"let names = users -- all\n\t.filter((user) => user.isActive) -- active\n\t.map((user) => user.name)\n",
	);
	assert_keeps_comments("let a = -- the value\n\t5\n");
	assert_keeps_comments(
		"function f = (a: Integer -- a\n, b: Integer) -- after\n\t=> -- arrow\n\ta + b\n",
	);
	assert_keeps_comments(
		"let x = when a is { -- subject\n\t1 => b -- one\n\t-- other\n\telse => c\n} -- end\n",
	);
	assert_keeps_comments(
		"if a { b } -- then\nelse { c }\n"
			.replace("\nelse", " else")
			.as_str(),
	);
	assert_keeps_comments("let { a, -- a\n\tb } = c\n");
	assert_keeps_comments("type T = { -- t\n\ta: Integer -- a\n\t--- b --- b: String\n}\n");
	assert_keeps_comments("let s = \"{a}\" ---a------b---\n");
}

#[test]
fn keeps_the_comments_of_an_empty_block() {
	assert_keeps_comments("function f = () => {\n\t-- nothing yet\n}\n");
	assert_keeps_comments("let f = when a is {\n\t-- nothing yet\n}\n");
	assert_keeps_comments("-- only a comment\n");
	assert_keeps_comments("--- only a block comment ---");
}

/* ------------------------------ Generic lists ------------------------------ */

#[test]
fn generic_lists_have_no_inner_padding() {
	assert_formats(
		"let cache: Map<String,Array<Integer>> = load()\nlet pair = Pair<String,  Integer> { left = \"a\", right = 1 }\n",
		"let cache: Map<String, Array<Integer>> = load()\nlet pair = Pair<String, Integer> { left = \"a\", right = 1 }\n",
	);
	// the type of the literal is the annotation: it is removed, like in the parenthesized
	// spelling
	assert_formats(
		"let cache: Map<String, Integer> = Map<String, Integer> {}\n",
		"let cache: Map<String, Integer> = {}\n",
	);
	assert_formats(
		"type Pair<Left,Right> = { left: Left, right: Right }\n",
		"type Pair<Left, Right> = { left: Left, right: Right }\n",
	);
	assert_formats(
		"function first = <Item>  (items: Array<Item>): Item? => items.get(0)\nlet f = async <T,U>(x: T): U => g(x)\n",
		"function first = <Item>(items: Array<Item>): Item? => items.get(0)\nlet f = async <T, U>(x: T): U => g(x)\n",
	);
	assert_formats(
		"type Small = Page<size = 0,count = 9>\nlet n = first<Integer>([1])\nlet s = Set<Float>.from([1, 2])\n",
		"type Small = Page<size = 0, count = 9>\nlet n = first<Integer>([1])\nlet s = Set<Float>.from([1, 2])\n",
	);
	assert_formats(
		"export type<First, Second> = { first: First }\n",
		"export type<First, Second> = { first: First }\n",
	);
	assert_formats(
		"export async function = <Item>(url: String): Item => fetch(url)\n",
		"export async function = <Item>(url: String): Item => fetch(url)\n",
	);
	assert_formats(
		"type Storage<size: Integer> = Array<(size > 255)>\n",
		"type Storage<size: Integer> = Array<(size > 255)>\n",
	);
}

#[test]
fn generic_declarations_use_angle_brackets() {
	assert_formats(
		"type Pair<Left, Right> = { left: Left }\nfunction first = <Item>(items: Array<Item>) => items\nlet a: Array<Integer> = []\n",
		"type Pair<Left, Right> = { left: Left }\nfunction first = <Item>(items: Array<Item>) => items\nlet a: Array<Integer> = []\n",
	);
	for source in [
		"type Pair(Left, Right) = { left: Left }",
		"function first(Item) = (items: Array<Item>) => items",
	] {
		let errors = format(source).expect_err("the transition syntax has ended");
		assert!(errors.iter().any(|error| error.code == Some("GN031")));
	}
}

#[test]
fn long_generic_lists_stay_on_one_line() {
	// like the arguments of a type in parentheses; an item breaks inside
	assert_formats(
		"let table: Matrix<ElementOfTheMatrixWithALongName, numberOfRowsOfTheMatrix, numberOfColumnsOfTheMatrix> = load()\n",
		"let table: Matrix<ElementOfTheMatrixWithALongName, numberOfRowsOfTheMatrix, numberOfColumnsOfTheMatrix> = load()\n",
	);
	assert_formats(
		"type Shouted = TypeFromSchema<Schema.Union { items = [Schema.StringLiteral { value = \"hEllo\" }, Schema.StringLiteral { value = \"wOrld\" }] }>\n",
		"type Shouted = TypeFromSchema<Schema.Union {\n\titems = [Schema.StringLiteral { value = \"hEllo\" }, Schema.StringLiteral { value = \"wOrld\" }]\n}>\n",
	);
	// with a comment, the first item stays on the line of the `<` (a `<` followed by a new line
	// would be a comparison), and the comma stays: a line break doesn't separate two items
	let source = "type Pair<Left, -- the first one\n\tRight> = {}\n";
	let formatted = format(source).expect("formatted");
	assert_eq!(
		formatted,
		"type Pair<Left, -- the first one\n\tRight\n> = {}\n"
	);
	assert_eq!(format(&formatted).as_deref(), Ok(formatted.as_str()));
	assert_eq!(parse(&formatted).to_string(), parse(source).to_string());
}

#[test]
fn comments_in_generic_lists_are_kept() {
	assert_keeps_comments("type Pair<Left, -- the left one\n\tRight\n> = {}\n");
	assert_keeps_comments("type Pair<-- the items\n\tLeft, Right> = {}\n");
	assert_keeps_comments("let x: Map<String, --- keys --- Integer> = y\n");
}

#[test]
fn writes_generic_lists_on_the_line_of_their_angle_bracket() {
	assert_formats(
		"type Pair<Left,Right> = { left: Left, right: Right }\nfunction first = <Item>(items: Array<Item>): Item? => items.get(0)\nlet total = sum<Float>([1, 2])\n",
		"type Pair<Left, Right> = { left: Left, right: Right }\nfunction first = <Item>(items: Array<Item>): Item? => items.get(0)\nlet total = sum<Float>([1, 2])\n",
	);
	// the items of a generic list break, never the list after its `<`
	assert_formats(
		"type Lookup = Map<String, {\n\tid: Integer\n\tname: String\n}>\n",
		"type Lookup = Map<String, {\n\tid: Integer\n\tname: String\n}>\n",
	);
	assert_formats(
		"let page: Page<size = 0,count = 10> = first\nlet pairs: Array<Tuple<Integer, String>> = []\n",
		"let page: Page<size = 0, count = 10> = first\nlet pairs: Array<Tuple<Integer, String>> = []\n",
	);
	assert_formats(
		"function apply = (transform: <Value>(value: Value) => Value) => transform(1)\nexport function = async <Item>(items: Array<Item>) => items\n",
		"function apply = (transform: <Value>(value: Value) => Value) => transform(1)\nexport function = async <Item>(items: Array<Item>) => items\n",
	);
	assert_formats(
		"if count < limit {\n\tx\n}\n",
		"if count < limit {\n\tx\n}\n",
	);
}

#[test]
fn reserved_copy_formats_every_operand_spelling() {
	assert_formats(
		"let independent=copy source.items\n",
		"let independent = copy source.items\n",
	);
	assert_formats(
		"let independent=copy (a??b)\n",
		"let independent = copy (a ?? b)\n",
	);
	assert_formats(
		"copy(value)\ncopy[0]\ncopy [1,2]\ncopy -value\ncopy -2\ncopy\nsource.items\nsource.copy(value)\n",
		"copy (value)\ncopy [0]\ncopy [1, 2]\ncopy -value\ncopy -2\ncopy source.items\nsource.copy(value)\n",
	);
}

#[test]
fn contracts() {
	assert_formats(
		"function at=(items:Array<Integer>,i:Integer):Integer where i>=0 where i < items.length=>items[i]",
		"function at = (items: Array<Integer>, i: Integer): Integer\n\twhere i >= 0\n\twhere i < items.length\n=> items[i]\n",
	);
	assert_formats(
		"function f=() where ready ensures done=>{}",
		"function f = ()\n\twhere ready\n\tensures done\n=> {}\n",
	);
	assert_formats(
		"type Reader=(items:Array<Integer>,i:Integer)=>Integer\nwhere i>=0\nwhere i < items.length",
		"type Reader = (items: Array<Integer>, i: Integer) => Integer\n\twhere i >= 0\n\twhere i < items.length\n",
	);
	assert_formats(
		"type F=(n:Integer)=>Integer where n>=0 ensures result>=n",
		"type F = (n: Integer) => Integer where n >= 0 ensures result >= n\n",
	);
	assert_formats(
		"predicate valid=(n:Integer)=>n>0",
		"predicate valid = (n: Integer) => n > 0\n",
	);
	assert_formats(
		"export predicate=<Item>(x:Item)=>true",
		"export predicate = <Item>(x: Item) => true\n",
	);
	assert_keeps_comments("function f = () where ready -- first\n-- next\nensures done => true");
}

#[test]
fn long_function_type_with_contracts() {
	assert_formats(
		"type LongReader = (items: Array<Integer>, index: Integer) => Integer where index >= 0 where index < items.length",
		"type LongReader = (items: Array<Integer>, index: Integer) => Integer\n\twhere index >= 0\n\twhere index < items.length\n",
	);
	assert_keeps_comments("type F = () => Integer where ready -- first\n-- next\nensures done");
	assert_keeps_comments("type Readers = Array<((n: Integer) => Integer where n > 0)>");
}

#[test]
fn keeps_one_level_for_a_literal_that_ends_with_a_list() {
	// The list is written over several lines, and the other fields fit on the first line.
	let column = "let page = Column { gap = 8, children = [
	Text { value = \"Name\" }
	if isOpen { Text { value = name } }
] }
";
	assert_formats(column, column);
	assert_formats(
		"let page = Column {
	gap = 8
	children = [
		Text { value = \"Name\" }
	]
}
",
		"let page = Column { gap = 8, children = [
	Text { value = \"Name\" }
] }
",
	);
	// It holds for every named type, and at every level.
	let nested = "let page = Page { rows = [
	Row { cells = [
		\"a\"
		\"b\"
	] }
	Row { cells = [\"c\"] }
] }
";
	assert_formats(nested, nested);
}

#[test]
fn keeps_a_field_on_each_line_around_other_lists() {
	// The list is not the last field, the literal has no name, or another field takes several
	// lines.
	for source in [
		"let page = Column {
	children = [
		1
	]
	gap = 8
}
",
		"let page: Column = {
	children = [
		1
	]
}
",
		"let page = Column {
	style = {
		gap = 8
	}
	children = [
		1
	]
}
",
		"let page = Column {
	gap = 8 -- wide
	children = [
		1
	]
}
",
	] {
		assert_formats(source, source);
	}
	// A list that fits stays on one line, whatever the lines around it.
	let short = "let page = Column {
	gap = 8
	children = [1, 2]
}
";
	assert_formats(short, short);
}

#[test]
fn a_list_field_formats_the_same_twice() {
	let long = "y".repeat(55);
	let wide = "y".repeat(90);
	for (source, expected) in [
		(
			"let e = Column { gap = 8, children =
	[1, 2] }
"
			.to_string(),
			"let e = Column { gap = 8, children = [1, 2] }
"
			.to_string(),
		),
		(
			"let e = Column {

	children = [
		1
	]
}
"
			.to_string(),
			"let e = Column { children = [
	1
] }
"
			.to_string(),
		),
		(
			"let e = Column {
	gap = 8
	children = -- why
	[
		1
	]
}
"
			.to_string(),
			"let e = Column { gap = 8, children = [ -- why
	1
] }
"
			.to_string(),
		),
		(
			format!(
				"show(Page {{ header = Row {{ title = \"{long}\", children = [] }}, children = [
	text
] }})
"
			),
			format!(
				"show(Page {{
	header = Row {{
		title = \"{long}\"
		children = []
	}}
	children = [
		text
	]
}})
"
			),
		),
		(
			format!(
				"show(first, Row {{
	title = other
	children = [\"{wide}\", \"z\"]
}})
"
			),
			format!(
				"show(first, Row {{ title = other, children = [
	\"{wide}\"
	\"z\"
] }})
"
			),
		),
	] {
		assert_formats(&source, &expected);
	}
}

#[test]
fn a_component_is_printed_like_its_declarations() {
	assert_formats(
		"component  Counter={
property initial : Integer=0
  mutable   property value:String


state count=initial
mount{ start() }
render{ Text{value=\"{count}\"} }
}

export  component={ property value:String }
",
		"component Counter = {
	property initial: Integer = 0
	mutable property value: String

	state count = initial
	mount { start() }
	render { Text { value = \"{count}\" } }
}

export component = { property value: String }
",
	);
}

/* --------------------------- Conditions of types --------------------------- */

#[test]
fn conditions_of_types() {
	assert_formats(
		"type Month=Integer   where self is in 1 ..= 12\ntype Safe = Integer where(self!=0)and not(self is in 3..5|8)\n",
		"type Month = Integer where self is in 1..=12\ntype Safe = Integer where (self != 0) and not (self is in 3..5 | 8)\n",
	);
	assert_formats(
		"let month: Integer where self>=1 and self<=12=3\n",
		"let month: Integer where self >= 1 and self <= 12 = 3\n",
	);
}

/// These parentheses change the type or the code around it.
#[test]
fn keeps_the_parentheses_of_a_condition_inside_another_type() {
	for source in [
		"type Maybe = (Integer where self >= 0)?\n",
		"type Mixed = (Integer where self >= 0) | String\n",
		"type Months = Array<(Integer where self is in 1..=12)>\n",
		"type Counter = (Integer where self >= 0) => (Integer where self >= 1)\n",
		"function next = (n: Integer where self >= 0): (Integer where self >= 1) => n + 1\n",
		"function same = (n: Integer): Integer\n\twhere n >= 0\n=> n\n",
	] {
		assert_formats(source, source);
	}
}

#[test]
fn keeps_the_comments_of_a_condition() {
	assert_keeps_comments(
		"type Month = Integer -- a\n\twhere self >= 1 -- b\n\tand self <= 12 -- c\n",
	);
}

#[test]
fn breaks_a_long_condition_before_its_operators() {
	assert_formats(
		"type Code = Integer where self is in 100..=199 or self is in 200..=299 or self is in 300..=399 or self == 404\n",
		"type Code = Integer where self is in 100..=199\n\tor self is in 200..=299\n\tor self is in 300..=399\n\tor self == 404\n",
	);
}
