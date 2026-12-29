//! Applications that start with a component, for the target `web`. Bun runs their pages with
//! `support/document.js`, which stands for the document of a browser.

use std::fs;
use std::path::Path;
use std::process::Command;

use fa_driver::{Compilation, Package, Target, interpret, packages, page};
use tempfile::TempDir;

const CONFIGURATION: (&str, &str) = ("package.fa", "export = { name = \"shop\" }\n");

/// A package made of these files.
fn package(files: &[(&str, &str)]) -> TempDir {
	let folder = tempfile::tempdir().unwrap();
	for (name, text) in files {
		let path = folder.path().join(name);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, text).unwrap();
	}
	folder
}

fn load(folder: &TempDir, target: Target) -> Package {
	let mut found = packages(folder.path(), None, target).unwrap().unwrap();
	found.remove(0)
}

fn compile(files: &[(&str, &str)], target: Target) -> (TempDir, Compilation) {
	let folder = package(files);
	let package = load(&folder, target);
	let entry = package.application().unwrap().unwrap();
	let compilation = package
		.project(entry)
		.unwrap()
		.compile(target, true)
		.unwrap();
	(folder, compilation)
}

fn errors(files: &[(&str, &str)], target: Target) -> String {
	let (folder, compilation) = compile(files, target);
	assert!(compilation.program.is_none());
	let directory = format!("{}/", folder.path().display());
	compilation.rendered_diagnostics().replace(&directory, "")
}

/// What the page prints while a person does these things.
fn output(files: &[(&str, &str)], events: &str) -> String {
	let (folder, compilation) = compile(files, Target::Web);
	let program = (compilation.program.as_ref())
		.unwrap_or_else(|| panic!("{}", compilation.rendered_diagnostics()));
	let events = format!("{}\n{events}", page(program).unwrap());
	run(&folder, &events)
}

/// What Bun prints when it runs this script after the document.
fn run(folder: &TempDir, script: &str) -> String {
	let document = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/document.js");
	let document = fs::read_to_string(document).unwrap();
	let path = folder.path().join("page.js");
	fs::write(&path, format!("{document}\n{script}")).unwrap();
	let bun = fa_driver::bun().expect("Bun");
	let output = Command::new(bun).arg(&path).output().unwrap();
	let text = String::from_utf8(output.stdout).unwrap();
	text + &String::from_utf8(output.stderr).unwrap()
}

/// The first lines of what a page prints, before the place of an error in its script.
fn starts(output: &str, expected: &str) {
	assert!(output.starts_with(expected), "{output}");
}

const COUNTER: &str = "use { Button, Column, Heading, Row, Text, TextInput } = std.ui

export component = {
	property arguments: Array<String>
	state count = 1
	state name = \"Ada\"
	state items: Array<String> = []

	mount {
		console.log(\"mounted {arguments.length}\")
		() => console.log(\"closed\")
	}

	render {
		Column { gap = 8, children = [
			Heading { value = name, level = if count > 2 { 2 } else { 1 } }
			TextInput { text = name, onSubmit = () => items.push(name) }
			Row { children = [
				Button { text = \"add\", onClick = () => count += 1 }
				Text { value = \"{count}\" }
			] }
			for item in items { Text { value = item, fontWeight = \"bold\" } }
		] }
	}
}
";

#[test]
fn a_page_displays_its_component_and_follows_the_events() {
	let files = [CONFIGURATION, ("application/main.fa", COUNTER)];
	let events = "show();
click(\"add\");
click(\"add\");
write(\"Bob\");
press(\"a\");
press(\"Enter\");
show();
leave(true);
click(\"add\");
leave(false);
click(\"add\");";
	assert_eq!(
		output(&files, events),
		"mounted 0
<div gap=8px><div><h1>Ada</h1></div><input value=Ada></input><div gap=0px><button>add</button>\
<span>1</span></div></div>
<div gap=8px><div><h2>Bob</h2></div><input value=Bob></input><div gap=0px><button>add</button>\
<span>3</span></div><span fontWeight=bold>Bob</span></div>
closed
"
	);
}

/// The primitives of a package, with the files of their platform.
const MAP: [(&str, &str); 2] = [
	(
		"library/Map.fa",
		"export type Place = { name: String, note: String? }

export component = {
	property places: Array<Place>
	property onSelect: ((place: Place, others: Array<Place>) => Void)? = none
	property describe: (index: Integer) => String
}
",
	),
	(
		"library/Map.dom.js",
		"let map;

export const create = () => (map = document.createElement(\"map\"));
export const places = (map, places) => {
	map.textContent = places.map((place) => `${place.name}:${place.note}`).join(\" \");
};
export const onSelect = (map, onSelect) => (map.onSelect = onSelect);
export const describe = (map, describe) => (map.describe = describe);
export const destroy = () => console.log(\"destroy\");

globalThis.select = (place, others) => map.onSelect(place, others);
globalThis.describe = (index) => map.describe(index);
globalThis.isGiven = () => map.onSelect !== undefined;
",
	),
];

#[test]
fn a_package_implements_a_primitive_beside_it() {
	let map = MAP[0].1.replace("export type Place", "type Place");
	let main = "use { Map } = library
use { Button, Column } = std.ui

type Place = { name: String, note: String? }

export component = {
	state places: Array<Place> = [{ name = \"Rome\", note = \"old\" }, { name = \"Oslo\", note = none }]
	state isOpen = true
	state follows = true

	render {
		Column { children = [
			Button { text = \"close\", onClick = () => isOpen = false }
			Button { text = \"quiet\", onClick = () => follows = false }
			if isOpen {
				Map {
					places = places
					onSelect = if follows { select } else { none }
					describe = (index) => \"{index} of {places.length}\"
				}
			}
		] }
	}

	function select = (place: Place, others: Array<Place>) => do {
		places.push(place)
		for other in others { places.push(other) }
	}
}
";
	let files = [
		CONFIGURATION,
		("application/main.fa", main),
		("library/Map.fa", &map),
		MAP[1],
	];
	let events = "const shown = () => console.log(all(\"map\")[0]?.textContent);
shown();
const others = [{ name: \"Lima\", note: null }];
select({ name: \"Bern\", note: \"new\" }, others);
others[0].name = \"changed\";
shown();
console.log(describe(3), isGiven());
click(\"quiet\");
console.log(isGiven());
click(\"close\");
shown();";
	assert_eq!(
		output(&files, events),
		"Rome:old Oslo:undefined
Rome:old Oslo:undefined Bern:new Lima:undefined
3 of 4 true
false
destroy
undefined
"
	);
}

#[test]
fn a_page_sleeps_between_its_events_and_ends_its_tasks() {
	let main = "use { Button } = std.ui
use { sleep } = std.time

state count = 0

async function tick = () mutates count => {
	while count < 1000 {
		await sleep(10)
		count += 1
	}
}

export component = {
	mount { start tick() }

	render { Button { text = \"count\", onClick = () => count += 100 } }

	watch { console.log(\"{count}\") }
}
";
	let events = "setTimeout(() => {
	click(\"count\");
	setTimeout(() => leave(false), 50);
}, 15);";
	let files = [CONFIGURATION, ("application/main.fa", main)];
	let printed = output(&files, events);
	starts(&printed, "0\n1\n101\n102\n");
	assert!(printed.lines().count() < 100, "{printed}");
}

#[test]
fn the_renderer_starts_before_the_program() {
	let renderer = "export const start = (open, close) => {
	console.log(\"start\");
	globalThis.open = open;
	globalThis.close = close;
};
export const display = (element) => console.log(\"display\", element.name);
";
	let text = "export const create = () => ({ name: \"Text\" });
export const value = (text, value) => console.log(value);
export const fontWeight = () => {};
";
	let main = "use { Text } = std.ui

let first = Task.now()

export component = {
	render { Text { value = \"{first}\" } }
}
";
	let main = main.replace("Task.now()", "log()").replace(
		"export",
		"function log = (): Integer => {\n\tconsole.log(\"value\")\n\t1\n}\n\nexport",
	);
	let files = [
		(
			"package.fa",
			"export = { name = \"shop\", overrides = { web = { renderer = \"canvas\" } } }\n",
		),
		("application/main.fa", &main),
		("library/canvas/render.js", renderer),
		("library/canvas/Text.canvas.js", text),
	];
	assert_eq!(
		output(&files, "console.log(\"later\");\nopen();\nclose();"),
		"start\nlater\nvalue\n1\ndisplay Text\n"
	);
}

#[test]
fn a_stop_ends_the_page() {
	let main = "use { Button } = std.ui

export component = {
	state count = 9_007_199_254_740_989

	render {
		Button { text = \"next\", onClick = () => {
			count += 1
			console.log(\"{count}\")
		} }
	}
}
";
	let events = "click(\"next\");
click(\"next\");
try {
	click(\"next\");
} catch (error) {
	console.log(error.message);
}
click(\"next\");";
	let files = [CONFIGURATION, ("application/main.fa", main)];
	let printed = output(&files, events);
	starts(
		&printed,
		"9007199254740990\n9007199254740991\nThe program stopped with the status 101\n",
	);
	assert!(printed.contains("stop: "), "{printed}");
}

#[test]
fn an_application_says_what_its_component_needs() {
	let title = "use { Text } = std.ui

export component = {
	property title: String
	render { Text { value = title } }
}
";
	let entry = "application/main.fa";
	let message = errors(&[CONFIGURATION, (entry, title)], Target::Web);
	assert!(message.contains("main.fa:3:1: error[E-OBJ-2]"), "{message}");
	assert!(message.contains("nothing gives it `title`"), "{message}");

	let main = COUNTER;
	for target in [Target::Bun, Target::Native] {
		let message = errors(&[CONFIGURATION, (entry, main)], target);
		assert!(message.contains("error[CMP007]: This target"), "{message}");
	}
	for (renderer, expected) in [
		("dome", "No renderer is named `dome`"),
		("html", "The renderer `html` gives a value"),
		("ui", "No renderer is named `ui`"),
	] {
		let configuration = format!("export = {{ name = \"shop\", renderer = \"{renderer}\" }}\n");
		let files = [("package.fa", configuration.as_str()), (entry, main)];
		let message = errors(&files, Target::Web);
		assert!(message.contains(expected), "{message}");
	}
	let configuration = (
		"package.fa",
		"export = { name = \"shop\", renderer = \"dom\" }\n",
	);
	let message = errors(&[configuration, (entry, main)], Target::Bun);
	assert!(message.contains("displays in a page"), "{message}");
}

#[test]
fn a_file_of_the_platform_says_what_it_lacks() {
	let chart = "export component = { property size: Integer }\n";
	let main = "use { Chart } = library

export component = { render { Chart { size = 1 } } }
";
	let with = |file: Option<&str>| {
		let mut files = vec![
			CONFIGURATION,
			("application/main.fa", main),
			("library/Chart.fa", chart),
		];
		files.extend(file.map(|text| ("library/Chart.dom.js", text)));
		errors(&files, Target::Web)
	};
	let missing = with(None);
	assert!(missing.contains("Chart.fa:1:1: error[CMP004]"), "{missing}");
	assert!(missing.contains("add `Chart.dom.js`"), "{missing}");
	let size = with(Some("export const create = () => {};\n// size\n"));
	assert!(size.contains("Chart.dom.js:1:1: error[CMP005]"), "{size}");
	assert!(size.contains("a function `size`"), "{size}");
	let import = with(Some("const a = 1;\nimport { b } from \"b\";\n"));
	assert!(
		import.contains("Chart.dom.js:2:1: error[CMP005]"),
		"{import}"
	);
}

#[test]
fn a_page_without_a_component_runs_its_entry() {
	let main =
		"export function = (arguments: Array<String>) => console.log(\"{arguments.length}\")\n";
	let files = [CONFIGURATION, ("application/main.fa", main)];
	assert_eq!(output(&files, ""), "0\n");
}

#[test]
fn a_page_ignores_the_status_of_its_entry() {
	for (main, expected) in [
		("export function = (): Integer => 7\n", ""),
		(
			"use { sleep } = std.time

export async function = (): Integer => {
	await sleep(1)
	console.log(\"done\")
	7
}
",
			"done\n",
		),
		(
			"type Problem = Errors { Late }

export function = () throws Problem => throw Problem.Late
",
			"Problem.Late\n",
		),
	] {
		let files = [CONFIGURATION, ("application/main.fa", main)];
		let printed = output(&files, "");
		assert_eq!(printed.replace("error: ", ""), expected);
	}
}

#[test]
fn a_property_can_have_the_name_of_a_function_of_the_renderer() {
	let main = "use { Panel } = library

export component = { render { Panel { display = \"none\", start = 2 } } }
";
	let files = [
		CONFIGURATION,
		("application/main.fa", main),
		(
			"library/Panel.fa",
			"export component = {\n\tproperty display: String\n\tproperty start: Integer\n}\n",
		),
		(
			"library/Panel.dom.js",
			"export function create() { return document.createElement(\"div\"); }
export function display(panel, display) { panel.style.shown = display; }
export async function start(panel, start) { panel.style.start = start; }
",
		),
	];
	assert_eq!(
		output(&files, "show();"),
		"<div shown=none start=2></div>\n"
	);
}

#[test]
fn a_dependency_gives_the_renderer_and_its_primitives() {
	let folder = package(&[
		("workspace.fa", "export = {}\n"),
		(
			"packages/app/package.fa",
			"export = { name = \"app\", renderer = \"drawing\" }\n",
		),
		(
			"packages/app/dependencies.fa",
			"export = { drawing = \"../canvas\" }\n",
		),
		(
			"packages/app/application/main.fa",
			"use { Circle } = deps.drawing

export component = { render { Circle { radius = 3 } } }
",
		),
		(
			"packages/canvas/package.fa",
			"export = { name = \"fa-canvas\" }\n",
		),
		(
			"packages/canvas/library/render.js",
			"export const start = (open) => open();
export const display = (shape) => console.log(shape.radius);
",
		),
		(
			"packages/canvas/library/Circle.fa",
			"export component = { property radius: Integer }\n",
		),
		(
			"packages/canvas/library/Circle.fa-canvas.js",
			"export const create = () => ({});
export const radius = (circle, radius) => { circle.radius = radius; };
",
		),
	]);
	let mut found = packages(folder.path(), Some("app"), Target::Web)
		.unwrap()
		.unwrap();
	let compilation = found
		.remove(0)
		.project("application/main.fa")
		.unwrap()
		.compile(Target::Web, true)
		.unwrap();
	let program = (compilation.program.as_ref())
		.unwrap_or_else(|| panic!("{}", compilation.rendered_diagnostics()));
	assert_eq!(run(&folder, &page(program).unwrap()), "3\n");
}

/// An application with a renderer in Fa starts with its component on every target.
#[test]
fn a_renderer_in_fa_displays_the_component_of_an_application() {
	let files = [
		(
			"package.fa",
			"export = { name = \"shop\", renderer = \"lines\" }\n",
		),
		(
			"application/main.fa",
			"use { Text } = std.ui

export component = {
	property arguments: Array<String>
	mount { () => console.log(\"closed\") }
	render { Text { value = \"{arguments.length}\" } }
}
",
		),
		(
			"library/lines/render.fa",
			"use { Element } = std.ui

export async function = (element: Element): Void => {
	let display = start do {
		await @display(element, (_shown) => console.log(\"display\"))
	}
	await Task.yield()
	await Task.yield()
	display.cancel()
}
",
		),
		(
			"library/lines/Text.lines.fa",
			"export namespace = {
	function create = (_element: Integer) => {}
	function value = (_element: Integer, value: String) => console.log(value)
	function fontWeight = (_element: Integer, _weight: \"normal\" | \"bold\") => {}
}
",
		),
	];
	let expected = "0\ndisplay\nclosed\n";
	assert_eq!(output(&files, ""), expected);
	for target in [Target::Bun, Target::Native] {
		let (_folder, compilation) = compile(&files, target);
		let program = compilation.program.unwrap();
		let (mut printed, mut errors) = (Vec::new(), Vec::new());
		assert_eq!(interpret(&program, &mut printed, &mut errors), 0);
		assert_eq!(String::from_utf8(printed).unwrap(), expected);
	}
}

#[test]
fn a_blocking_call_stops_the_page() {
	let main = "use { sleep } = std.time

export function = () => sleep(1)
";
	let files = [CONFIGURATION, ("application/main.fa", main)];
	let printed = output(&files, "");
	starts(&printed, "stop: a page can't wait without `await`");
}
