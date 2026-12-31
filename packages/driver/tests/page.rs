//! Applications that start with a component, for the target `web`. Bun runs their pages with
//! `support/document.js`, which stands for the document of a browser.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use fa_driver::{Compilation, Package, Project, Target, interpret, packages, page};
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
	let events = "const print = console.log;
console.log = (text) => {
	print(text);
	if (text === \"1\") setTimeout(() => click(\"count\"));
	if (text === \"102\") setTimeout(() => leave(false), 50);
};";
	let files = [CONFIGURATION, ("application/main.fa", main)];
	let printed = output(&files, events);
	starts(&printed, "0\n1\n101\n102\n");
	assert!(printed.lines().count() < 100, "{printed}");
}

#[test]
fn a_page_follows_a_worker_between_its_events() {
	let main = "use { Button } = std.ui
use { sleep } = std.time

type Stock = Worker {
	state available: Integer

	async function reserve = (self) mutates self => {
		let left = self.available
		await sleep(5)
		self.available = left - 1
	}
}

let stock = Stock { available = 2 }

export component = {
	watch { console.log(\"left {stock.available}\") }

	render {
		Button {
			text = \"reserve\"
			onClick = () => { start stock.reserve() }
		}
	}
}
";
	let events = "const print = console.log;
console.log = (text) => {
	print(text);
	if (text === \"left 0\") setTimeout(() => leave(false), 20);
};
click(\"reserve\");
click(\"reserve\");";
	let files = [CONFIGURATION, ("application/main.fa", main)];
	starts(&output(&files, events), "left 2\nleft 1\nleft 0\n");
}

/// The other thread runs the script again, without the elements nor the start of the page.
#[test]
fn a_page_answers_while_its_worker_computes() {
	let main = "use { Button, Row } = std.ui
use { now } = std.time

type Computer = Worker {
	state ended: Integer = 0

	function compute = (self, duration: Integer) mutates self => {
		let begin = now()
		while now() - begin < duration {}
		assert duration > 10
		self.ended += 1
	}
}

let computer = Computer {}

export component = {
	state clicks = 0

	mount { start computer.compute(500) }
	watch { console.log(\"clicks {clicks}, ended {computer.ended}\") }

	render {
		Row { children = [
			Button { text = \"click\", onClick = () => clicks += 1 }
			Button { text = \"stop\", onClick = () => { start computer.compute(1) } }
		] }
	}
}
";
	let events = "const print = console.log;
console.log = (text) => {
	print(text);
	if (text === \"clicks 1, ended 1\") setTimeout(() => click(\"stop\"));
};
setTimeout(() => click(\"click\"), 20);
setTimeout(() => click(\"click\"), 2000);";
	let files = [CONFIGURATION, ("application/main.fa", main)];
	let printed = output(&files, events);
	starts(
		&printed,
		"clicks 0, ended 0\nclicks 1, ended 0\nclicks 1, ended 1\n",
	);
	assert!(
		printed.contains("assertion failed: duration > 10"),
		"{printed}"
	);
	// Nothing runs any more after the stop.
	assert!(!printed.contains("clicks 2"), "{printed}");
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
fn a_mutable_property_can_not_hold_the_arguments() {
	let main = COUNTER.replace("property arguments", "mutable property arguments");
	let message = errors(
		&[CONFIGURATION, ("application/main.fa", &main)],
		Target::Web,
	);
	assert!(
		message.contains("nothing gives it `arguments`"),
		"{message}"
	);
}

#[test]
fn a_page_has_no_files_nor_processes() {
	let main = "use { Directory, File } = std.fs
use { Process } = std.process

export component = { render { std.ui.Text { content = \"Hello\" } } }
";
	let message = errors(&[CONFIGURATION, ("application/main.fa", main)], Target::Web);
	for (place, name) in [
		("1:7", "fs.Directory"),
		("1:18", "fs.File"),
		("2:7", "process.Process"),
	] {
		let expected = format!(
			"application/main.fa:{place}: error[MOD020]: A page has no `std.{name}`: use another target"
		);
		assert!(message.contains(&expected), "{message}");
	}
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

/// Each line that ends with a comment has one error, with these names on the way to the wait. The
/// code of another function gives no name to a value of its file.
const WAITS: &str = "use { sleep } = std.time

async function save = (): Void => await sleep(1)
async function next = (count: Integer): Integer => count + 1
async function run = (callback: () => Void = later): Void => callback()
async function twice = (callback: async () => Void): Void => {
	await callback()
	await callback()
}
function later = (): Void => { start save() }
async function through = (): Void => later()
async function both = (): Void => {
	let first = start save()
	await first
}
async function count = (limit: Integer): Void => {
	if limit > 0 { await count(limit - 1) }
}
async function handler = (): (() => Void) => () => later()
async function inside = (): Void => {
	save() -- save sleep
}
async function shown = (): Void => {
	state count = 0
	watch {
		console.log(count)
		() => later()
	}
}
function wrap = (callback: () => Void): (() => Void) => () => callback()
async function first = (): Void => await second()
async function second = (): Void => await third()
async function third = (): Void => await both()
type Counter = {
	count: Integer

	async function read = (self): Integer => {
		await save()
		self.count
	}
}
mutable chosen: async () => Void = inside
let counter = Counter { count = 1 }

export async function = () => {
	sleep(1) -- sleep
	save() -- save sleep
	console.log(next(1))
	run(() => {})
	run(() => later()) -- later save sleep
	run() -- later save sleep
	run(if next(1) > 1 { later } else { () => {} }) -- later save sleep
	run(wrap(later)) -- later save sleep
	shown() -- shown later save sleep
	first() -- first second third … sleep
	twice(async () => {}) -- twice callback
	later()
	through() -- through later save sleep
	both() -- both save sleep
	count(2)
	handler()
	inside()
	console.log(counter.read()) -- read save sleep
	chosen() -- 
	await save()
	start save()
}
";

#[test]
fn a_page_refuses_the_blocking_calls_that_can_wait() {
	let lines = (1..).zip(WAITS.lines());
	let expected: String = lines
		.filter_map(|(line, text)| {
			let (code, names) = text.split_once(" -- ")?;
			let call = code.find("counter.").unwrap_or(code.len() - code.trim_start().len());
			let way = match names {
				"" => String::new(),
				names => format!(" (`{}`)", names.replace(' ', "` → `").replace("`…`", "…")),
			};
			Some(format!(
				"application/main.fa:{line}:{}: error[CONC020]: This call can wait{way}, and a page has no other thread: `await` it, or `start` a task\n",
				call + 1,
			))
		})
		.collect();
	let files = [CONFIGURATION, ("application/main.fa", WAITS)];
	assert_eq!(errors(&files, Target::Web), expected);
	for target in [Target::Bun, Target::Native] {
		assert!(compile(&files, target).1.program.is_some());
	}
}

#[test]
fn a_page_refuses_a_blocking_call_whose_destructor_waits() {
	let resources = "use { sleep } = std.time

async function save = (): Void => await sleep(1)

export namespace = {
	type Held = {
		id: Integer

		function destroy = (self) => { start save() }
	}

	function make = (id: Integer): Held => Held { id }
}
";
	let main = "use { make } = folder.resources

async function run = (): Void => {
	let held = make(7)
	console.log(held.id)
}

run()
";
	let folder = package(&[("main.fa", main), ("resources.foreign.fa", resources)]);
	let project = Project::standalone(&folder.path().join("main.fa")).unwrap();
	let compilation = project.compile(Target::Web, true).unwrap();
	let directory = format!("{}/", folder.path().display());
	starts(
		&compilation.rendered_diagnostics().replace(&directory, ""),
		"main.fa:8:1: error[CONC020]: This call can wait (`run` → `destroy` → `save` → `sleep`)",
	);
}

#[test]
fn a_test_can_wait_without_await_for_every_target() {
	let test = "use { sleep } = std.time

test \"waits\" {
	sleep(1)
}
";
	let folder = package(&[CONFIGURATION, ("application/main.test.fa", test)]);
	let package = load(&folder, Target::Web);
	let entries = package.check_entries().unwrap();
	assert_eq!(entries, ["application/main.test.fa"]);
	let project = package.project(entries[0]).unwrap();
	let compilation = project.compile(Target::Web, true).unwrap();
	assert!(compilation.program.is_some());
}

#[test]
fn a_blocking_call_that_waits_by_an_unknown_function_stops_the_page() {
	let main = "use { sleep } = std.time

type Action = { run: () => Void }

async function run = (action: Action): Void => action.run()

export function = () => run({ run = () => { start sleep(1) } })
";
	let files = [CONFIGURATION, ("application/main.fa", main)];
	let printed = output(&files, "");
	starts(&printed, "stop: a page can't wait without `await`");
}

#[test]
fn a_task_that_only_yields_leaves_its_turn_to_the_events() {
	let main = "use { Button } = std.ui

state turns = 0

async function work = () mutates turns => {
	loop {
		turns += 1
		await Task.yield()
	}
}

export component = {
	mount { start work() }

	render {
		Button { text = \"show\", onClick = () => console.log(\"{turns > 0}\") }
	}
}
";
	let events = "setTimeout(() => {
	click(\"show\");
	leave(false);
	console.log(\"left\");
}, 5);";
	let files = [CONFIGURATION, ("application/main.fa", main)];
	assert_eq!(output(&files, events), "true\nleft\n");
}

/// A field that writes its text without spaces, and a component that refuses long texts.
const SHORT: [(&str, &str); 4] = [
	CONFIGURATION,
	(
		"application/main.fa",
		"use { Field } = library
use { Column, Text, TextInput } = std.ui

component Short = {
	mutable property text: String

	watch { if text.length > 3 { text = \"abc\" } }

	render { TextInput { text = text } }
}

export component = {
	state name = \"abc\"
	state title = \" a\"
	state size = 1

	render {
		Column { children = [
			Short { text = name }
			Field { text = title, size = size }
			Text { value = \"{name} {title} {size}\" }
		] }
	}
}
",
	),
	(
		"library/Field.fa",
		"export component = {
	mutable property text: String
	mutable property size: Integer
}
",
	),
	(
		"library/Field.dom.js",
		"let field;

export const create = () => (field = document.createElement(\"field\"));
export const text = (field, text, set) => {
	console.log(`text [${text}]`);
	field.write = set;
	if (text !== text.trim()) set(text.trim());
};
export const size = (field, size, set) => {
	console.log(`size ${size}`);
	field.resize = set;
};

globalThis.write2 = (text) => field.write(text);
globalThis.resize = (size) => field.resize(size);
",
	),
];

#[test]
fn a_field_shows_what_the_state_holds() {
	let events = "show();
write(\"abcd\");
show();
write(\"ab\");
show();
write2(\"b \");
show();
resize(1);
resize(2);";
	assert_eq!(
		output(&SHORT, events),
		"text [ a]
size 1
<div gap=0px><input value=abc></input><field></field><span>abc a 1</span></div>
<div gap=0px><input value=abc></input><field></field><span>abc a 1</span></div>
<div gap=0px><input value=ab></input><field></field><span>ab a 1</span></div>
text [b ]
<div gap=0px><input value=ab></input><field></field><span>ab b 1</span></div>
size 1
size 2
"
	);
}

/// A window whose platform closes the program during an event, or gives values of a class.
const WINDOW: [(&str, &str); 3] = [
	(
		"library/Window.fa",
		"type Place = { name: String, note: String? }

export component = {
	property onEvent: (place: Place) => Void
	property compute: (value: Integer) => Integer
}
",
	),
	(
		"library/win/render.js",
		"let quit;

export const start = (open, close) => {
	quit = close;
	open();
};
export const display = () => {};
globalThis.quit = () => quit();
",
	),
	(
		"library/Window.win.js",
		"/* Not exported:
export const create = 1;
*/
class Place {
	constructor(name, note) {
		this.name = name;
		this.note = note;
	}
}
let window;
export const create = () => (window = {});
export const onEvent = (window, onEvent) => (window.onEvent = onEvent);
export const compute = (window, compute) => (window.compute = compute);
export const destroy = () => console.log(\"destroy\");
globalThis.fire = (name) => window.onEvent(new Place(name, null));
globalThis.compute = (value) => window.compute(value);
",
	),
];

const WINDOW_CONFIGURATION: (&str, &str) = (
	"package.fa",
	"export = { name = \"shop\", renderer = \"win\" }\n",
);

const WINDOW_MAIN: &str = "use { Window } = library
use { sleep } = std.time

state isOpen = true

async function tick = () => {
	loop {
		await sleep(200)
		console.log(\"tick\")
	}
}

watch {
	console.log(\"open {isOpen}\")
	() => console.log(\"end of the module\")
}

export component = {
	state events = 0

	mount {
		start tick()
		() => console.log(\"cleanup\")
	}

	render {
		Window {
			onEvent = (place) => {
				console.log(\"{place.name} {place.note ?? \"nothing\"}\")
				events += 1
				if place.name == \"last\" { isOpen = false }
			}
			compute = (value) => events + value * 4_503_599_627_370_496
		}
	}
}
";

fn window(events: &str) -> String {
	let mut files = vec![WINDOW_CONFIGURATION, ("application/main.fa", WINDOW_MAIN)];
	files.extend(WINDOW);
	output(&files, events)
}

#[test]
fn a_page_closes_with_its_module_values() {
	assert_eq!(
		window("fire(\"a\");\nquit();\nfire(\"b\");\nquit();"),
		"open true\na nothing\ncleanup\ndestroy\nend of the module\n"
	);
}

#[test]
fn a_page_closed_during_an_event_ends_after_it() {
	let events = "const log = console.log;
console.log = (text) => {
	log(text);
	if (text === \"open false\") quit();
};
fire(\"last\");
fire(\"after\");";
	assert_eq!(
		window(events),
		"open true\nlast nothing\nend of the module\nopen false\ncleanup\ndestroy\nend of the module\n"
	);
}

#[test]
fn a_stop_in_an_answer_ends_the_page() {
	let events = "fire(\"a\");
console.log(compute(1));
try {
	compute(2);
} catch (error) {
	console.log(error.message);
}
fire(\"b\");";
	let printed = window(events);
	starts(
		&printed,
		"open true
a nothing
4503599627370497
The program stopped with the status 101
",
	);
	assert!(
		!printed.contains("tick") && !printed.contains("b nothing"),
		"{printed}"
	);
}

#[test]
fn two_packages_with_the_same_file_keep_their_own_values() {
	let dot = "export component = { property size: Integer }\n";
	let platform = "let count = 0;
export const create = () => document.createElement(`dot${++count}`);
export const size = () => {};
";
	let main = "use { Dot, other } = library
use { Column } = std.ui

export component = {
	render { Column { children = [Dot { size = 1 }, other.Dot { size = 1 }] } }
}
";
	let files = [
		CONFIGURATION,
		("application/main.fa", main),
		("library/Dot.fa", dot),
		("library/Dot.dom.js", platform),
		("library/other/Dot.fa", dot),
		("library/other/Dot.dom.js", platform),
	];
	assert_eq!(
		output(&files, "show();"),
		"<div gap=0px><dot1></dot1><dot1></dot1></div>\n"
	);
}

#[test]
fn a_component_calls_the_instances_of_its_generic_functions() {
	let main = "use { Button, Column, Text } = std.ui

export component = {
	state count = 0
	function shown = <T>(value: T): String => \"{value} {count}\"

	mount { console.log(shown(true)) }
	watch { console.log(shown(\"watch\")) }

	render {
		Column { children = [
			Text { value = shown(1.5) }
			Button { text = \"add\", onClick = () => {
				count += 1
				console.log(shown(3))
			} }
		] }
	}
}
";
	let files = [CONFIGURATION, ("application/main.fa", main)];
	assert_eq!(
		output(&files, "show();\nclick(\"add\");\nshow();"),
		"watch 0
true 0
<div gap=0px><span>1.5 0</span><button>add</button></div>
3 1
watch 1
<div gap=0px><span>1.5 1</span><button>add</button></div>
"
	);
}

/// A process that ends with the test, even when the test fails.
struct Ended(std::process::Child);

impl Drop for Ended {
	fn drop(&mut self) {
		let _ = self.0.kill();
		let _ = self.0.wait();
	}
}

/// A page and a server of one workspace give each other the values of a type that they share.
#[test]
fn a_page_exchanges_values_with_a_server() {
	let server = "use { Note } = deps.shared
use { Json } = std.json
use { Response, Server } = std.http

export async function = () => {
	mutable server = Server { port = 0, host = \"127.0.0.1\" }
	server.post(\"/notes\", (request) => {
		let note: Note = Json.parse(request.body) catch error => return Response.badRequest(error.message)
		Response.json([Note { text = \"first\" }, note], status = 201)
	})
	await server.listen((port) => console.log(port)) catch error => console.error(error)
}
";
	let page_entry = "use { Note } = deps.shared
use { Json } = std.json

export component = {
	state notes: Array<Note> = []

	async function add = (text: String): Void => {
		let answer = await std.http.post(\"/notes\", Json.stringify(Note { text, isDone = true }))
			catch error => {
				console.log(error)
				return
			}
		notes = Json.parse(answer.body) catch error => {
			console.log(answer.status, error.message)
			return
		}
		console.log(answer.status, notes)
	}

	mount { start add(\"second\") }

	render { std.ui.Text { value = \"{notes.length} notes\" } }
}
";
	let application = |name: &str| format!("export = {{ name = \"{name}\" }}\n");
	let folder = package(&[
		("workspace.fa", "export = {}\n"),
		(
			"dependencies.fa",
			"export = { shared = \"packages/shared\" }\n",
		),
		("packages/shared/package.fa", &application("shared")),
		(
			"packages/shared/library/Note.fa",
			"export type = { text: String, isDone: Boolean = false }\n",
		),
		("packages/api/package.fa", &application("api")),
		("packages/api/application/main.fa", server),
		("packages/web/package.fa", &application("web")),
		("packages/web/application/main.fa", page_entry),
	]);
	let compiled = |name, target| {
		let mut found = packages(folder.path(), Some(name), target)
			.unwrap()
			.unwrap();
		let project = found.remove(0).project("application/main.fa").unwrap();
		let compilation = project.compile(target, true).unwrap();
		assert!(
			compilation.program.is_some(),
			"{}",
			compilation.rendered_diagnostics()
		);
		compilation.program.unwrap()
	};
	let script = fa_codegen_js::generate(
		&compiled("api", Target::Bun),
		fa_codegen_js::Style::Presented,
	);
	let page_script = page(&compiled("web", Target::Web)).unwrap();
	let path = folder.path().join("server.js");
	fs::write(&path, script.unwrap()).unwrap();
	let mut server = Ended(
		Command::new(fa_driver::bun().expect("Bun"))
			.arg(&path)
			.stdout(Stdio::piped())
			.spawn()
			.unwrap(),
	);
	let mut port = String::new();
	BufReader::new(server.0.stdout.take().unwrap())
		.read_line(&mut port)
		.unwrap();
	let origin = format!(
		"const fetchUrl = fetch;
globalThis.fetch = (path, options) => fetchUrl(`http://127.0.0.1:{}${{path}}`, options);
",
		port.trim()
	);
	let output = run(&folder, &(origin + &page_script));
	assert_eq!(
		output,
		"201 [{ text = \"first\", isDone = false }, { text = \"second\", isDone = true }]\n"
	);
}
