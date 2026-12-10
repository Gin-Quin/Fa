//! The table of value semantics: for every owning type, a structure stored
//! into a `mutable` whose copy is changed, then the source read in seven ways
//! (one file per way, one section per type). The files are cases of
//! `tests/cases/value-semantics/table-*.fa`: the analyzer harness checks them,
//! their `@` calls run them at compile time, and the runners of the engines run
//! them on Bun, Node, web, native, wasm and native-freestanding. This test
//! generates them and compares them with the files:
//! `FA_UPDATE_GOLDEN=1 cargo test -p fa-analyzer --test main value_semantics_table::`
//! rewrites them (review the diff).

use std::fs;
use std::path::Path;

/// An owning type: how to make a value, change it, and observe the change.
struct Owner {
	name: &'static str,
	type_name: &'static str,
	make: &'static str,
	change: fn(&str) -> Vec<String>,
	observe: fn(&str) -> String,
	before: &'static str,
	after: &'static str,
}

impl Owner {
	/// `let <binding> = <make>`, annotated unless the literal names its type.
	fn declare(&self, binding: &str) -> String {
		let base = self.type_name.split('<').next().unwrap_or(self.type_name);
		if self.make.starts_with(&format!("{base} "))
			|| self.make.starts_with(&format!("{}.", self.type_name))
		{
			format!("let {binding} = {}", self.make)
		} else {
			format!("let {binding}: {} = {}", self.type_name, self.make)
		}
	}

	/// The lines changing `place`, each indented by `indent`.
	fn change(&self, place: &str, indent: &str) -> String {
		(self.change)(place)
			.iter()
			.map(|line| format!("{indent}{line}\n"))
			.collect()
	}

	/// The interpolation of the observation of `place` in a string.
	fn show(&self, place: &str) -> String {
		format!("{{{}}}", (self.observe)(place))
	}
}

/// Writes 9 into every item of an array place.
fn write_items(place: &str) -> Vec<String> {
	vec![format!("for item in {place} {{ item = 9 }}")]
}

/// Reads the first item of an array place.
fn first_item(place: &str) -> String {
	format!("{place}.get(0) ?? 0")
}

/// Every row writes a payload the source already has through the copy, and
/// reads that payload from the source: two owners sharing one storage differ
/// (a `Set` deletes a member it has, since an insertion may rebuild its table).
const OWNERS: [Owner; 12] = [
	Owner {
		name: "array",
		type_name: "Array<Integer>",
		make: "[1, 2, 3]",
		change: write_items,
		observe: first_item,
		before: "1",
		after: "9",
	},
	Owner {
		name: "growingArray",
		type_name: "GrowingArray<Integer>",
		make: "[1, 2, 3]",
		change: write_items,
		observe: first_item,
		before: "1",
		after: "9",
	},
	Owner {
		name: "map",
		type_name: "Map<String, Integer>",
		make: r#"[("a", 1), ("b", 2), ("c", 3)]"#,
		change: |place| vec![format!(r#"{place}["a"] = 9"#)],
		observe: |place| format!(r#"{place}.get("a") ?? 0"#),
		before: "1",
		after: "9",
	},
	Owner {
		name: "set",
		type_name: "Set<Integer>",
		make: "[1, 2, 3]",
		change: |place| vec![format!("{place}.delete(2)")],
		observe: |place| format!("{place}.includes(2)"),
		before: "true",
		after: "false",
	},
	Owner {
		name: "bytes",
		type_name: "Bytes",
		make: "Bytes.from([1, 2, 3])",
		change: |place| vec![format!("writeBytes({place})")],
		observe: first_item,
		before: "1",
		after: "9",
	},
	Owner {
		name: "holder",
		type_name: "Holder",
		make: "Holder { items = [1, 2, 3], count = 1 }",
		change: |place| write_items(&format!("{place}.items")),
		observe: |place| first_item(&format!("{place}.items")),
		before: "1",
		after: "9",
	},
	Owner {
		name: "tuple",
		type_name: "(Array<Integer>, Integer)",
		make: "([1, 2, 3], 1)",
		change: |place| write_items(&format!("{place}[0]")),
		observe: |place| first_item(&format!("{place}[0]")),
		before: "1",
		after: "9",
	},
	Owner {
		name: "optional",
		type_name: "Array<Integer>?",
		make: "[1, 2, 3]",
		change: |place| {
			vec![format!(
				"if {place} is not none {{ for item in {place} {{ item = 9 }} }}"
			)]
		},
		observe: |place| format!("optionalFirst({place})"),
		before: "1",
		after: "9",
	},
	Owner {
		name: "shape",
		type_name: "Shape",
		make: "makeShape(true)",
		change: |place| vec![format!("changeShape({place})")],
		observe: |place| format!("shapeFirst({place})"),
		before: "1",
		after: "9",
	},
	Owner {
		name: "group",
		type_name: "Shape.Group",
		make: "makeGroup()",
		change: |place| write_items(&format!("{place}.items")),
		observe: |place| format!("shapeFirst({place})"),
		before: "1",
		after: "9",
	},
	Owner {
		name: "link",
		type_name: "Link",
		make: "Link { value = 1, next = Link { value = 2, next = none } }",
		change: |place| {
			vec![format!(
				"if {place}.next is not none {{ {place}.next.value = 9 }}"
			)]
		},
		observe: |place| format!("{place}.next?.value ?? 0"),
		before: "2",
		after: "9",
	},
	Owner {
		name: "note",
		type_name: "Note",
		make: "Note { text = longText(20), count = 1 }",
		change: |place| vec![format!(r#"{place}.text += "!""#)],
		observe: |place| format!("{place}.text == longText(20)"),
		before: "true",
		after: "false",
	},
];

const PRELUDE: &str = "function writeBytes = (bytes: Bytes) mutates bytes => {
	for index in 0..bytes.length { bytes[index] = 9 }
}
type Holder = { items: Array<Integer>, count: Integer }
function optionalFirst = (items: Array<Integer>?): Integer => if items is not none { items.get(0) ?? 0 } else { 0 }
type Shape = Union { Group = { items: Array<Integer> }, Dot = { size: Integer } }
function makeShape = (group: Boolean): Shape => if group { Shape.Group { items = [1, 2, 3] } } else { Shape.Dot { size = 1 } }
function changeShape = (shape: Shape) mutates shape => {
	when shape is {
		Shape.Group => { for item in shape.items { item = 9 } }
		Shape.Dot => { shape.size = 9 }
	}
}
function makeGroup = (): Shape.Group => Shape.Group { items = [1, 2, 3] }
function shapeFirst = (shape: Shape): Integer => when shape is {
	Shape.Group => shape.items.get(0) ?? 0
	Shape.Dot => shape.size
}
type Link = { value: Integer, next: Link? }
type Note = { text: String, count: Integer }
function longText = (count: Integer<min = 0>): String => \"ab\".repeat(count)
";

/// A function returning its observations, printed at run time and at compile time.
fn checked(function: &str, body: &str, printed: &str) -> String {
	format!(
		"function {function} = (): String => {{\n{body}}}\nconsole.log({function}(), @{function}()) -- prints: {printed} {printed}\n"
	)
}

fn direct(owner: &Owner) -> String {
	let (before, after) = (owner.before, owner.after);
	let body = format!(
		"\t{}\n\tmutable other = source\n{}\t\"{} {}\"\n",
		owner.declare("source"),
		owner.change("other", "\t"),
		owner.show("source"),
		owner.show("other"),
	);
	checked(
		&format!("{}Direct", owner.name),
		&body,
		&format!("{before} {after}"),
	)
}

fn escaping_function(owner: &Owner) -> String {
	let body = format!(
		"\t{}\n\tmutable readers: GrowingArray<() => String> = []\n\treaders.push(() => \"{}\")\n\tmutable other = source\n{}\t\"{{readers[0]()}} {}\"\n",
		owner.declare("source"),
		owner.show("source"),
		owner.change("other", "\t"),
		owner.show("other"),
	);
	let printed = format!("{} {}", owner.before, owner.after);
	checked(&format!("{}Escaping", owner.name), &body, &printed)
}

fn pattern_binding(owner: &Owner) -> String {
	let printed = format!("{0} {0} 1 {1}", owner.before, owner.after);
	let tuple = format!(
		"\tlet pair: ({}, Integer) = ({}, 1)\n\tlet (source, count) = pair\n\tmutable other = source\n{}\tlet (again, _) = pair\n\t\"{} {} {{count}} {}\"\n",
		owner.type_name,
		owner.make,
		owner.change("other", "\t"),
		owner.show("source"),
		owner.show("again"),
		owner.show("other"),
	);
	// The wrapper is copied and its copy changed; the source is read only by
	// destructuring the original wrapper afterwards.
	let object = format!(
		"\tlet box: {{ value: {}, count: Integer }} = {{ value = {}, count = 1 }}\n\tmutable otherBox = box\n{}\tlet {{ value, count }} = box\n\t\"{} {} {{count}} {}\"\n",
		owner.type_name,
		owner.make,
		owner.change("otherBox.value", "\t"),
		owner.show("value"),
		owner.show("value"),
		owner.show("otherBox.value"),
	);
	format!(
		"{}\n{}",
		checked(&format!("{}TuplePattern", owner.name), &tuple, &printed),
		checked(&format!("{}ObjectPattern", owner.name), &object, &printed)
	)
}

fn field_function(owner: &Owner) -> String {
	let body = format!(
		"\t{}\n\tlet reader = Reader {{ read = () => \"{}\" }}\n\tmutable other = source\n{}\t\"{{reader.read()}} {}\"\n",
		owner.declare("source"),
		owner.show("source"),
		owner.change("other", "\t"),
		owner.show("other"),
	);
	let printed = format!("{} {}", owner.before, owner.after);
	checked(&format!("{}FieldFunction", owner.name), &body, &printed)
}

fn module_reader(owner: &Owner) -> String {
	let source = format!("{}Module", owner.name);
	let other = format!("{}ModuleOther", owner.name);
	let reader = format!("{}ModuleRead", owner.name);
	let copy = format!("{}ModuleCopy", owner.name);
	let (before, after) = (owner.before, owner.after);
	format!(
		"{}\nfunction {reader} = (): String => \"{}\"\nmutable {other} = {source}\n{}console.log({reader}(), {}) -- prints: {before} {after}\nfunction {copy} = (): String => {{\n\tmutable other = {source}\n{}\t\"{{{reader}()}} {}\"\n}}\nconsole.log({copy}(), @{copy}()) -- prints: {before} {after} {before} {after}\n",
		owner.declare(&source),
		owner.show(&source),
		owner.change(&other, ""),
		(owner.observe)(&other),
		owner.change("other", "\t"),
		owner.show("other"),
	)
}

fn other_branch(owner: &Owner) -> String {
	let function = format!("{}Branch", owner.name);
	let (before, after) = (owner.before, owner.after);
	format!(
		"function {function} = (flag: Boolean): String => {{\n\t{}\n\tmutable other = source\n{}\tif flag {{ \"{}\" }} else {{ \"{}\" }}\n}}\nconsole.log({function}(true), {function}(false), @{function}(false)) -- prints: {after} {before} {before}\n",
		owner.declare("source"),
		owner.change("other", "\t"),
		owner.show("other"),
		owner.show("source"),
	)
}

/// The store and the change happen on the first iteration, the only read of
/// the source on the second: the loop back edge alone keeps the source alive.
/// The reading arm comes first, so the store is the last use in source order.
fn next_iteration(owner: &Owner) -> String {
	let body = format!(
		"\t{}\n\tmutable changed = \"\"\n\tmutable original = \"\"\n\tfor round in 0..2 {{\n\t\tif round != 0 {{\n\t\t\toriginal = \"{}\"\n\t\t}} else {{\n\t\t\tmutable other = source\n{}\t\t\tchanged = \"{}\"\n\t\t}}\n\t}}\n\t\"{{original}} {{changed}}\"\n",
		owner.declare("source"),
		owner.show("source"),
		owner.change("other", "\t\t\t"),
		owner.show("other"),
	);
	let printed = format!("{} {}", owner.before, owner.after);
	checked(&format!("{}Loop", owner.name), &body, &printed)
}

/// Writes the section of one type.
type Section = fn(&Owner) -> String;

/// The file name, the way the source is read, and the section of each type.
const FORMS: [(&str, &str, Section); 7] = [
	(
		"direct",
		"(a) directly, after the change of the copy",
		direct,
	),
	(
		"escaping-function",
		"(b) through an escaping function created before the store",
		escaping_function,
	),
	(
		"pattern-binding",
		"(c) through a tuple pattern and an object pattern read after the change",
		pattern_binding,
	),
	(
		"field-function",
		"(d) through a function value stored in a field",
		field_function,
	),
	(
		"module-reader",
		"(e) from a function that reads a module-level binding",
		module_reader,
	),
	(
		"other-branch",
		"(f) in the other branch of an `if`",
		other_branch,
	),
	(
		"next-iteration",
		"(g) only on the next iteration of the loop that stores it",
		next_iteration,
	),
];

fn table(key: &str, way: &str, section: Section) -> String {
	let mut text = format!(
		"-- docs: memory-management.md, \"Copies, moves, unique values and shared handles\":\n-- storing a structure into a `mutable` and changing the copy leaves the source\n-- unchanged; the source is read {way}\n-- (generated by tests/value_semantics_table.rs: one section per owning type)\n\n{PRELUDE}"
	);
	if key == "field-function" {
		text.push_str("type Reader = { read: () => String }\n");
	}
	for owner in &OWNERS {
		text.push_str(&format!(
			"\n-- {}: {}\n{}",
			owner.name,
			owner.type_name,
			section(owner)
		));
	}
	text
}

#[test]
fn the_value_semantics_table_is_generated() {
	let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases/value-semantics");
	let update = std::env::var("FA_UPDATE_GOLDEN").is_ok_and(|value| value == "1");
	let mut stale = Vec::new();
	for (key, way, section) in FORMS {
		let path = directory.join(format!("table-{key}.fa"));
		let text = table(key, way, section);
		if update {
			fs::write(&path, &text).unwrap();
		} else if fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
			stale.push(path.display().to_string());
		}
	}
	assert!(
		stale.is_empty(),
		"these files differ from the generated table (FA_UPDATE_GOLDEN=1 rewrites them): {stale:?}"
	);
}
