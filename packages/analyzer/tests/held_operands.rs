//! The differential oracle of the held operands (`design/decisions.md`,
//! "Operands are held until their operation runs"): an expression whose
//! earlier operand is read by its operation is never accepted when its twin,
//! written with `use` for the earlier operand and `let` for the later one, is
//! refused; an operand stored when it is evaluated (an item of a literal) has
//! the verdict of its twin written with `let` for both. The pairs are
//! generated from a table: operation × earlier operand × what the later
//! operand does.

use std::sync::Arc;

use fa_analyzer::{Session, Severity};

const PRELUDE: &str = "type Team = { members: Array<Integer> }
function showRow = (row: Array<Integer>, index: Integer): Integer => row.length * 10 + index
function showText = (word: String, index: Integer): Integer => word.length * 10 + index
async function later = (): Integer<min = 0> => 0
";

#[derive(Clone, Copy, PartialEq)]
enum Shape {
	Array,
	String,
}

/// An earlier operand: its type, its declaration, its text, the root a
/// later operand changes, the root's type, and what the later operand does
/// to it (`None`: written inline, a parameter can't be replaced).
struct Operand {
	name: &'static str,
	shape: Shape,
	declaration: &'static str,
	text: &'static str,
	root: &'static str,
	root_type: &'static str,
	actions: [(&'static str, Option<&'static str>); 4],
}

const OPERANDS: [Operand; 4] = [
	Operand {
		name: "element",
		shape: Shape::Array,
		declaration: "mutable rows = [[1, 2, 3], [4]]",
		text: "rows[0]",
		root: "rows",
		root_type: "Array<Array<Integer>>",
		actions: [
			("reads", Some("rows.length")),
			("grows", Some("rows.push([5])")),
			("deletes", Some("rows.delete(0)")),
			("assigns", Some("rows[0] = [9]")),
		],
	},
	Operand {
		name: "field",
		shape: Shape::Array,
		declaration: "mutable team = Team { members = [1, 2, 3] }",
		text: "team.members",
		root: "team",
		root_type: "Team",
		actions: [
			("reads", Some("team.members.length")),
			("grows", Some("team.members.push(5)")),
			("deletes", Some("team.members.delete(0)")),
			("assigns", Some("team.members = [9]")),
		],
	},
	Operand {
		name: "variable",
		shape: Shape::Array,
		declaration: "mutable items = [1, 2, 3]",
		text: "items",
		root: "items",
		root_type: "Array<Integer>",
		actions: [
			("reads", Some("items.length")),
			("grows", Some("items.push(5)")),
			("deletes", Some("items.delete(0)")),
			("assigns", None),
		],
	},
	Operand {
		name: "string",
		shape: Shape::String,
		declaration: "mutable words = [\"first word long enough for the heap\", \"second\"]",
		text: "words[0]",
		root: "words",
		root_type: "Array<String>",
		actions: [
			("reads", Some("words.length")),
			("grows", Some("words.push(\"third\")")),
			("deletes", Some("words.delete(0)")),
			("assigns", Some("words[0] = \"other\"")),
		],
	},
];

/// An operation: its form per type of the earlier operand (`{0}` the
/// earlier operand, `{1}` the later one), and whether the earlier operand
/// is stored when it is evaluated, or written after the later one (the
/// evaluation order is the written order, named arguments included).
struct Operation {
	name: &'static str,
	array: Option<&'static str>,
	string: Option<&'static str>,
	stores: bool,
	later_first: bool,
}

const OPERATIONS: [Operation; 10] = [
	Operation {
		name: "named",
		array: Some("showRow(row = {0}, index = {1})"),
		string: Some("showText(word = {0}, index = {1})"),
		stores: false,
		later_first: false,
	},
	Operation {
		name: "named-later-first",
		array: Some("showRow(index = {1}, row = {0})"),
		string: Some("showText(index = {1}, word = {0})"),
		stores: false,
		later_first: true,
	},
	Operation {
		name: "equality",
		array: Some("{0} == [{1}, 2]"),
		string: Some("{0} == \"{{{1}}}\""),
		stores: false,
		later_first: false,
	},
	Operation {
		name: "inequality",
		array: Some("{0} != [{1}, 2]"),
		string: Some("{0} != \"{{{1}}}\""),
		stores: false,
		later_first: false,
	},
	Operation {
		name: "template",
		array: Some("\"{{{0}}} {{{1}}}\""),
		string: Some("\"{{{0}}} {{{1}}}\""),
		stores: false,
		later_first: false,
	},
	Operation {
		name: "argument",
		array: Some("showRow({0}, {1})"),
		string: Some("showText({0}, {1})"),
		stores: false,
		later_first: false,
	},
	Operation {
		name: "index",
		array: Some("try {0}[{1}]"),
		string: None,
		stores: false,
		later_first: false,
	},
	Operation {
		name: "from",
		array: Some("Array<Integer>.from({0}, capacity = {1}).length"),
		string: None,
		stores: false,
		later_first: false,
	},
	Operation {
		name: "spread",
		array: Some("[...{0}, {1}].length"),
		string: None,
		stores: false,
		later_first: false,
	},
	Operation {
		name: "literal",
		array: Some("[{0}, [{1}]].length"),
		string: Some("[{0}, \"{{{1}}}\"].length"),
		stores: true,
		later_first: false,
	},
];

const LATER: [&str; 5] = ["reads", "grows", "deletes", "assigns", "awaits"];

/// `form` with `{0}` and `{1}` replaced, `{{` and `}}` unescaped.
fn fill(form: &str, earlier: &str, later: &str) -> String {
	form.replace("{0}", "\u{0}")
		.replace("{1}", "\u{1}")
		.replace("{{", "{")
		.replace("}}", "}")
		.replace('\u{0}', earlier)
		.replace('\u{1}', later)
}

/// The expression and its twin, as two programs.
fn programs(operation: &Operation, operand: &Operand, later: &str) -> Option<(String, String)> {
	let form = match operand.shape {
		Shape::Array => operation.array?,
		Shape::String => operation.string?,
	};
	let mut throws = form.contains("try ");
	let (function, call) = match later {
		"awaits" => (String::new(), "await later()".to_string()),
		_ => match operand.actions.iter().find(|(name, _)| *name == later)?.1 {
			None => (
				String::new(),
				format!("do {{\n\t\t{} = [9]\n\t\t0\n\t}}", operand.root),
			),
			Some(action) => {
				let failing = later == "assigns" && action.split('=').next()?.contains('[');
				throws |= failing;
				let (clause, attempt) = if failing {
					(" throws IndexError", "try ")
				} else {
					("", "")
				};
				let mutates = if later == "reads" {
					String::new()
				} else {
					format!(" mutates {}", operand.root)
				};
				(
					format!(
						"function act = ({root}: {ty}): Integer<min = 0>{clause}{mutates} => {{\n\t{attempt}{action}\n\t0\n}}\n",
						root = operand.root,
						ty = operand.root_type,
					),
					format!("{attempt}act({})", operand.root),
				)
			}
		},
	};
	let program = |body: String| {
		let (clause, ending) = if throws {
			(" throws IndexError", " catch _ => console.log(\"failed\")")
		} else {
			("", "")
		};
		format!(
			"{PRELUDE}{function}async function run = (): Void{clause} => {{\n\t{}\n{body}}}\nawait run(){ending}\n",
			operand.declaration
		)
	};
	let expression = program(format!(
		"\tconsole.log({})\n",
		fill(form, operand.text, &call)
	));
	let keyword = if operation.stores { "let" } else { "use" };
	let first = format!("\t{keyword} first = {}\n", operand.text);
	let second = format!("\tlet second = {call}\n");
	let declarations = if operation.later_first {
		second + &first
	} else {
		first + &second
	};
	let twin = program(format!(
		"{declarations}\tconsole.log({})\n",
		fill(form, "first", "second")
	));
	Some((expression, twin))
}

/// The errors of a program, but `E-ERR-10` (a `try` the analysis proves
/// unneeded, the same in both programs of a pair).
fn errors(source: &str) -> Vec<&'static str> {
	let mut session = Session::new();
	session.set_target("bun");
	let file = session.set_source("main", Arc::from(source));
	session.analyze_file(file);
	let mut codes: Vec<&'static str> = session
		.diagnostics(file)
		.iter()
		.filter(|diagnostic| diagnostic.severity == Severity::Error)
		.map(|diagnostic| diagnostic.code.id)
		.filter(|&code| code != "E-ERR-10")
		.collect();
	codes.sort_unstable();
	codes.dedup();
	codes
}

#[test]
fn held_operands_are_never_looser_than_their_twin() {
	let mut failures = Vec::new();
	let mut pairs = 0;
	for operation in &OPERATIONS {
		for operand in &OPERANDS {
			for later in LATER {
				let Some((expression, twin)) = programs(operation, operand, later) else {
					continue;
				};
				pairs += 1;
				let name = format!("{}-{}-{later}", operation.name, operand.name);
				let (found, expected) = (errors(&expression), errors(&twin));
				// a stored operand has its `let` twin's verdict; a read one is
				// refused at least whenever its `use` twin is
				let wrong = if operation.stores {
					found.is_empty() != expected.is_empty()
				} else {
					found.is_empty() && !expected.is_empty()
				};
				if wrong {
					failures.push(format!(
						"{name}: {found:?}, twin {expected:?}\n{expression}\n{twin}"
					));
				}
			}
		}
	}
	assert_eq!(pairs, 185, "the table generates every pair");
	assert!(
		failures.is_empty(),
		"{} of {pairs} pairs differ from their twin:\n{}",
		failures.len(),
		failures.join("\n")
	);
}
