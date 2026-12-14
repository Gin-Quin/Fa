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
type Action = (Integer) => Integer
function applyAction = (action: Action, value: Integer): Integer => action(value)
";

#[derive(Clone, Copy, PartialEq)]
enum Shape {
	Array,
	String,
	Function,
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

const OPERANDS: [Operand; 5] = [
	Operand {
		name: "closure",
		shape: Shape::Function,
		declaration: "mutable actions: Array<Action> = [(n) => n + 1, (n) => n + 2]",
		text: "actions[0]",
		root: "actions",
		root_type: "Array<Action>",
		actions: [
			("reads", Some("actions.length")),
			("grows", Some("actions.push((n) => n)")),
			("deletes", Some("actions.delete(0)")),
			("assigns", Some("actions[0] = (n) => n")),
		],
	},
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
	/// The kinds of the walker (`View`) the row checks.
	covers: &'static [&'static str],
	array: Option<&'static str>,
	string: Option<&'static str>,
	function: Option<&'static str>,
	stores: bool,
	later_first: bool,
}

const OPERATIONS: [Operation; 20] = [
	Operation {
		name: "is-in",
		covers: &["IsIn"],
		array: Some("{0} is in [[{1}, 2]]"),
		string: Some("{0} is in [\"{{{1}}}\"]"),
		function: None,
		stores: false,
		later_first: false,
	},
	Operation {
		name: "is-in-later-first",
		covers: &["IsIn"],
		array: Some("({1}) is in (try {0})"),
		string: None,
		function: None,
		stores: false,
		later_first: true,
	},
	Operation {
		name: "receiver",
		covers: &["Access", "Call"],
		array: Some("{0}.includes({1})"),
		string: Some("{0}.startsWith(\"{{{1}}}\")"),
		function: None,
		stores: false,
		later_first: false,
	},
	Operation {
		name: "comparison",
		covers: &["Comparison"],
		array: None,
		string: Some("{0} < \"{{{1}}}\""),
		function: None,
		stores: false,
		later_first: false,
	},
	Operation {
		name: "concatenation",
		covers: &["Arithmetic"],
		array: None,
		string: Some("{0} + \"{{{1}}}\""),
		function: None,
		stores: false,
		later_first: false,
	},
	Operation {
		name: "range",
		covers: &["Range", "IsIn"],
		array: Some("{0}.length is in 1..({1})"),
		string: Some("{0}.length is in 1..({1})"),
		function: None,
		// a length is loaded when it is evaluated
		stores: true,
		later_first: false,
	},
	Operation {
		name: "copy",
		covers: &["Copy"],
		array: Some("copy {0} == [{1}, 2]"),
		string: Some("copy {0} == \"{{{1}}}\""),
		function: None,
		stores: true,
		later_first: false,
	},
	Operation {
		name: "copy-spread",
		covers: &["Copy", "Spread"],
		array: Some("[...copy {0}, {1}].length"),
		string: None,
		function: None,
		stores: true,
		later_first: false,
	},
	Operation {
		name: "callee",
		covers: &["Call"],
		array: None,
		string: None,
		function: Some("{0}({1})"),
		stores: false,
		later_first: false,
	},
	Operation {
		name: "function-argument",
		covers: &["Call"],
		array: None,
		string: None,
		function: Some("applyAction({0}, {1})"),
		stores: false,
		later_first: false,
	},
	Operation {
		name: "named",
		covers: &["Call"],
		array: Some("showRow(row = {0}, index = {1})"),
		string: Some("showText(word = {0}, index = {1})"),
		function: None,
		stores: false,
		later_first: false,
	},
	Operation {
		name: "named-later-first",
		covers: &["Call"],
		array: Some("showRow(index = {1}, row = try {0})"),
		string: Some("showText(index = {1}, word = try {0})"),
		function: None,
		stores: false,
		later_first: true,
	},
	Operation {
		name: "equality",
		covers: &["Equality"],
		array: Some("{0} == [{1}, 2]"),
		string: Some("{0} == \"{{{1}}}\""),
		function: None,
		stores: false,
		later_first: false,
	},
	Operation {
		name: "inequality",
		covers: &["Equality"],
		array: Some("{0} != [{1}, 2]"),
		string: Some("{0} != \"{{{1}}}\""),
		function: None,
		stores: false,
		later_first: false,
	},
	Operation {
		name: "template",
		covers: &["Template"],
		array: Some("\"{{{0}}} {{{1}}}\""),
		string: Some("\"{{{0}}} {{{1}}}\""),
		function: None,
		// a part is converted to its text when it is evaluated
		stores: true,
		later_first: false,
	},
	Operation {
		name: "argument",
		covers: &["Call"],
		array: Some("showRow({0}, {1})"),
		string: Some("showText({0}, {1})"),
		function: None,
		stores: false,
		later_first: false,
	},
	Operation {
		name: "index",
		covers: &["Index"],
		array: Some("try {0}[{1}]"),
		string: None,
		function: None,
		stores: false,
		later_first: false,
	},
	Operation {
		name: "from",
		covers: &["Call"],
		array: Some("Array<Integer>.from({0}, capacity = {1}).length"),
		string: None,
		function: None,
		stores: false,
		later_first: false,
	},
	Operation {
		name: "spread",
		covers: &["Array", "Spread"],
		array: Some("[...{0}, {1}].length"),
		string: None,
		function: None,
		stores: false,
		later_first: false,
	},
	Operation {
		name: "literal",
		covers: &["Array"],
		array: Some("[{0}, [{1}]].length"),
		string: Some("[{0}, \"{{{1}}}\"].length"),
		function: None,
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
		Shape::Function => operation.function?,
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
	// an element read after the later operand may be gone: `try` in both
	let attempt = if form.contains("try {0}") { "try " } else { "" };
	let first = format!("\t{keyword} first = {attempt}{}\n", operand.text);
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
				if std::env::var_os("FA_VERBOSE").is_some() {
					println!("{name}: {found:?}, twin {expected:?}");
				}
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
	assert_eq!(pairs, PAIRS, "the table generates every pair");
	assert!(
		failures.is_empty(),
		"{} of {pairs} pairs differ from their twin:\n{}",
		failures.len(),
		failures.join("\n")
	);
}

/// The pairs the table generates.
const PAIRS: usize = 315;

/// The kinds of the walker (`Walker::check`) that no row needs: what is not
/// one operation (its children are not operands: `open_operands`), the
/// leaves, the kinds with one operand (nothing runs between its evaluation
/// and its use), the other literals (the frame of an array literal), and
/// what is not a value.
const NOT_ONE_OPERATION: &[&str] = &[
	"Module",
	"Block",
	"Do",
	"If",
	"When",
	"While",
	"WhileLet",
	"For",
	"Loop",
	"Watch",
	"Test",
	"Function",
	"Lambda",
	"Catch",
	"Logic",
	"Fallback",
	"Declaration",
	"Use",
	"Reuse",
	"Assignment",
	"CompoundAssignment",
	"UpdateFields",
	"Destructuring",
];
const LEAVES: &[&str] = &[
	"Integer",
	"Float",
	"BigInt",
	"Boolean",
	"None",
	"String",
	"Name",
	"ImplicitMember",
	"EmptyGroup",
	"Continue",
	"Error",
	"Unsupported",
	"Link",
];
const ONE_OPERAND: &[&str] = &[
	"Group",
	"Await",
	"Start",
	"Try",
	"Throw",
	"Return",
	"Break",
	"Negate",
	"Not",
	"Percentage",
	"OptionalAccess",
	"Readonly",
	"Is",
	"Assert",
	"Provide",
];
const OTHER_LITERALS: &[&str] = &["Tuple", "Object", "TypedObject"];
const NOT_VALUES: &[&str] = &[
	"TypeDecl",
	"Namespace",
	"ExportValue",
	"ExportFunction",
	"ExportType",
	"ExportNamespace",
	"Parameters",
	"DestructuredParameter",
	"ObjectPattern",
	"ArrayPattern",
	"TuplePattern",
	"ErrorType",
	"Union",
	"Optional",
	"RefType",
	"Throws",
	"Requires",
	"Effect",
];
/// Kinds with two operands of function type and no row yet
/// (`design/tasks/Cover composition and partial application in held operands.md`).
const WITHOUT_ROW: &[&str] = &["Compose", "PartialApplication"];

#[test]
fn every_operation_kind_of_the_walker_has_a_row() {
	let source = include_str!("../src/check/mod.rs");
	let start = source
		.find("pub fn check(&mut self, n: NodeId")
		.expect("Walker::check");
	let end = start
		+ source[start..]
			.find("self.after_operand(n);")
			.expect("its end");
	let mut kinds: Vec<&str> = source[start..end]
		.split("View::")
		.skip(1)
		.map(|rest| {
			rest.split(|c: char| !c.is_alphanumeric())
				.next()
				.unwrap_or("")
		})
		.collect();
	kinds.sort_unstable();
	kinds.dedup();
	let rows: Vec<&str> = OPERATIONS
		.iter()
		.flat_map(|operation| operation.covers.iter().copied())
		.collect();
	let missing: Vec<&str> = kinds
		.into_iter()
		.filter(|kind| {
			![
				NOT_ONE_OPERATION,
				LEAVES,
				ONE_OPERAND,
				OTHER_LITERALS,
				NOT_VALUES,
				WITHOUT_ROW,
			]
			.iter()
			.any(|list| list.contains(kind))
				&& !rows.contains(kind)
		})
		.collect();
	assert!(
		missing.is_empty(),
		"kinds of Walker::check with no row in OPERATIONS nor a reason: {missing:?}"
	);
}
