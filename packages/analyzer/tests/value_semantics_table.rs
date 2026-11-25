//! The table of value semantics: for every owning type, a structure stored
//! into a `mutable` whose copy is changed, then the source read in seven ways
//! (one file per way, one section per type). The files are cases of
//! `tests/cases/value-semantics/table-*.fa`: the analyzer harness checks them,
//! their `@` calls run them at compile time, and the runners of the engines run
//! them on Bun, Node, web, native, wasm and native-freestanding. This test
//! generates them and compares them with the files:
//! `FA_UPDATE_GOLDEN=1 cargo test -p fa-analyzer --test value_semantics_table`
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

const OWNERS: [Owner; 11] = [
	Owner {
		name: "array",
		type_name: "Array<Integer>",
		make: "[1, 2, 3]",
		change: |place| vec![format!("{place}.push(4)")],
		observe: |place| format!("{place}.length"),
		before: "3",
		after: "4",
	},
	Owner {
		name: "growingArray",
		type_name: "GrowingArray<Integer>",
		make: "[1, 2, 3]",
		change: |place| vec![format!("{place}.push(4)")],
		observe: |place| format!("{place}.length"),
		before: "3",
		after: "4",
	},
	Owner {
		name: "map",
		type_name: "Map<String, Integer>",
		make: r#"[("a", 1), ("b", 2), ("c", 3)]"#,
		change: |place| vec![format!(r#"{place}["d"] = 4"#)],
		observe: |place| format!("{place}.size"),
		before: "3",
		after: "4",
	},
	Owner {
		name: "set",
		type_name: "Set<Integer>",
		make: "[1, 2, 3]",
		change: |place| vec![format!("{place}.add(4)")],
		observe: |place| format!("{place}.size"),
		before: "3",
		after: "4",
	},
	Owner {
		name: "bytes",
		type_name: "Bytes",
		make: "Bytes.from([1, 2, 3])",
		change: |place| {
			vec![format!(
				"for index in 0..{place}.length {{ {place}[index] = 9 }}"
			)]
		},
		observe: |place| format!("{place}.get(0) ?? 0"),
		before: "1",
		after: "9",
	},
	Owner {
		name: "holder",
		type_name: "Holder",
		make: "Holder { items = [1, 2, 3], count = 1 }",
		change: |place| vec![format!("{place}.items.push(4)")],
		observe: |place| format!("{place}.items.length"),
		before: "3",
		after: "4",
	},
	Owner {
		name: "tuple",
		type_name: "(Array<Integer>, Integer)",
		make: "([1, 2, 3], 1)",
		change: |place| vec![format!("{place}[0].push(4)")],
		observe: |place| format!("{place}[0].length"),
		before: "3",
		after: "4",
	},
	Owner {
		name: "optional",
		type_name: "Array<Integer>?",
		make: "[1, 2, 3]",
		change: |place| vec![format!("if {place} is not none {{ {place}.push(4) }}")],
		observe: |place| format!("{place}?.length ?? 0"),
		before: "3",
		after: "4",
	},
	Owner {
		name: "shape",
		type_name: "Shape",
		make: "Shape.Group { items = [1, 2, 3] }",
		change: |place| {
			vec![
				format!("when {place} is {{"),
				format!("\tShape.Group => {{ {place}.items.push(4) }}"),
				"\tShape.Dot => {}".to_string(),
				"}".to_string(),
			]
		},
		observe: |place| format!("shapeSize({place})"),
		before: "3",
		after: "4",
	},
	Owner {
		name: "link",
		type_name: "Link",
		make: "Link { value = 1, next = Link { value = 2, next = none } }",
		change: |place| vec![format!("{place}.next = none")],
		observe: |place| format!("linkLength({place})"),
		before: "2",
		after: "1",
	},
	Owner {
		name: "note",
		type_name: "Note",
		make: r#"Note { text = "a text longer than twenty-three bytes", count = 1 }"#,
		change: |place| vec![format!(r#"{place}.text += "!""#)],
		observe: |place| format!("{place}.text.length"),
		before: "37",
		after: "38",
	},
];

const PRELUDE: &str = "type Holder = { items: Array<Integer>, count: Integer }
type Shape = Union { Group = { items: Array<Integer> }, Dot = { size: Integer } }
function shapeSize = (shape: Shape): Integer => when shape is {
	Shape.Group => shape.items.length
	Shape.Dot => shape.size
}
type Link = { value: Integer, next: Link? }
function linkLength = (link: Link): Integer => if link.next is not none { 1 + linkLength(link.next) } else { 1 }
type Note = { text: String, count: Integer }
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
	let object = format!(
		"\tlet box: {{ value: {}, count: Integer }} = {{ value = {}, count = 1 }}\n\tlet {{ value, count }} = box\n\tmutable other = value\n{}\t\"{} {} {{count}} {}\"\n",
		owner.type_name,
		owner.make,
		owner.change("other", "\t"),
		owner.show("value"),
		owner.show("box.value"),
		owner.show("other"),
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
	format!(
		"{}\nfunction {reader} = (): String => \"{}\"\nmutable {other} = {source}\n{}console.log({reader}(), {}) -- prints: {} {}\n",
		owner.declare(&source),
		owner.show(&source),
		owner.change(&other, ""),
		(owner.observe)(&other),
		owner.before,
		owner.after,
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

fn next_iteration(owner: &Owner) -> String {
	let body = format!(
		"\t{}\n\tmutable seen = \"\"\n\tfor round in 0..2 {{\n\t\tmutable other = source\n{}\t\tseen += \"[{} {}]\"\n\t}}\n\tseen\n",
		owner.declare("source"),
		owner.change("other", "\t\t"),
		owner.show("source"),
		owner.show("other"),
	);
	let printed = format!("[{0} {1}][{0} {1}]", owner.before, owner.after);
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
		"(c) through a tuple pattern and an object pattern",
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
		"(g) on the next iteration of a loop",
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
		text.push_str(&format!("\n-- {}\n{}", owner.type_name, section(owner)));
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
