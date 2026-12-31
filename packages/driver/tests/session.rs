//! A session must answer like a compilation of the same files alone, after any edit. The other
//! tests read what it did again.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use fa_conformance::on_every_core;
use fa_driver::{Compilation, Project, Session, Target, Work, interpret, javascript, llvm, page};
use tempfile::TempDir;

/// A copy of a program whose files change, with the session that follows them.
struct Program {
	folder: TempDir,
	entry: String,
	session: Session,
	/// The first text of each file.
	files: BTreeMap<String, String>,
}

impl Program {
	fn new(source: &Path) -> Self {
		let files = fa_conformance::programs(source).into_iter().map(|path| {
			let name = path.strip_prefix(source).unwrap().to_str().unwrap();
			(name.to_owned(), fs::read_to_string(&path).unwrap())
		});
		Self::of(files)
	}

	fn of(files: impl Iterator<Item = (String, String)>) -> Self {
		let program = Self {
			folder: tempfile::tempdir().unwrap(),
			entry: "main.fa".to_owned(),
			session: Session::default(),
			files: files.collect(),
		};
		for (name, text) in &program.files {
			program.write(name, text);
		}
		program
	}

	fn conformance(name: &str) -> Self {
		let folder = "../../conformance/modules/level-2";
		Self::new(
			&Path::new(env!("CARGO_MANIFEST_DIR"))
				.join(folder)
				.join(name),
		)
	}

	fn components(name: &str) -> Self {
		let folder = "../../conformance/modules/level-6";
		Self::new(
			&Path::new(env!("CARGO_MANIFEST_DIR"))
				.join(folder)
				.join(name),
		)
	}

	fn compile_time(name: &str) -> Self {
		let folder = "../../conformance/modules/level-7";
		Self::new(
			&Path::new(env!("CARGO_MANIFEST_DIR"))
				.join(folder)
				.join(name),
		)
	}

	fn write(&self, name: &str, text: &str) {
		let path = self.folder.path().join(name);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, text).unwrap();
	}

	fn remove(&self, name: &str) {
		fs::remove_file(self.folder.path().join(name)).unwrap();
	}

	fn restore(&self, name: &str) {
		self.write(name, &self.files[name]);
	}

	fn compile(&mut self, target: Target, overflow_checks: bool) -> Result<Compilation, String> {
		let project = Project::standalone(&self.folder.path().join(&self.entry)).unwrap();
		let retained = project.compile_in(&mut self.session, target, overflow_checks);
		let retained = retained.map_err(|error| error.to_string())?;
		let alone = project.compile(target, overflow_checks).unwrap();
		compare(&alone, &retained, target)?;
		Ok(retained)
	}

	/// The output of the program or its diagnostics, the same for both targets.
	fn run(&mut self) -> String {
		let [first, second] = [Target::Bun, Target::Native].map(|target| {
			let compilation = self.compile(target, true);
			self.output(&compilation.unwrap_or_else(|message| panic!("{message}")))
		});
		assert_eq!(first, second);
		first
	}

	fn output(&self, compilation: &Compilation) -> String {
		let text = match &compilation.program {
			None => compilation.rendered_diagnostics(),
			Some(program) => {
				let mut output = Vec::new();
				let mut errors = Vec::new();
				interpret(program, &mut output, &mut errors);
				output.append(&mut errors);
				String::from_utf8(output).unwrap()
			}
		};
		let folder = format!("{}/", self.folder.path().display());
		text.replace(&folder, "")
	}

	/// The output of the executable, and how many units of machine code it needed.
	fn run_native(&mut self) -> (String, usize) {
		let executable = self.folder.path().join("program");
		let compilation = self.compile(Target::Native, true).unwrap();
		let native = compilation.program.unwrap();
		(self.session.executable(&native, false, &executable)).unwrap();
		let output = Command::new(&executable).output().unwrap().stdout;
		(
			String::from_utf8(output).unwrap(),
			self.session.work.generated,
		)
	}

	/// The files whose bodies the last compilation checked.
	fn checked(&self) -> Vec<&str> {
		let relative = |path: &PathBuf| path.strip_prefix(self.folder.path()).unwrap().to_owned();
		let checked = self.session.work.checked.iter();
		let known = checked.map(|path| {
			let path = relative(path);
			let (name, _) = self.files.get_key_value(path.to_str().unwrap()).unwrap();
			name.as_str()
		});
		known.collect()
	}
}

fn compare(alone: &Compilation, retained: &Compilation, target: Target) -> Result<(), String> {
	same(
		&alone.rendered_diagnostics(),
		&retained.rendered_diagnostics(),
	)?;
	let (first, second) = match (&alone.program, &retained.program) {
		(Some(first), Some(second)) => (first, second),
		(None, None) => return Ok(()),
		_ => return Err("only one gives a program".to_owned()),
	};
	same(&first.to_string(), &second.to_string())?;
	let generate = |program| match target {
		Target::Bun => javascript(program).unwrap(),
		Target::Web => page(program).unwrap(),
		Target::Native => llvm(program).unwrap(),
	};
	same(&generate(first), &generate(second))
}

fn same(first: &str, second: &str) -> Result<(), String> {
	let mut lines = first.lines().zip(second.lines());
	match lines.find(|(first, second)| first != second) {
		Some((first, second)) => Err(format!("alone:\n{first}\nin the session:\n{second}")),
		None if first.len() == second.len() => Ok(()),
		None => Err(format!("alone:\n{first}\nin the session:\n{second}")),
	}
}

#[test]
fn a_private_function_changes_without_a_check_of_its_callers() {
	let mut program = Program::conformance("private-helpers");
	assert_eq!(program.run(), "1 21 3\n");
	program.write(
		"first.fa",
		&program.files["first.fa"].replace("=> 1", "=> 2"),
	);
	assert_eq!(program.run(), "2 22 3\n");
	assert_eq!(program.checked(), ["first.fa"]);
	assert_eq!(program.session.work.lowered, 2);
	assert_eq!(program.run(), "2 22 3\n");
	assert_eq!(program.session.work, Work::default());
	program.restore("first.fa");
	assert_eq!(program.run(), "1 21 3\n");
}

#[test]
fn an_executable_keeps_the_objects_of_unchanged_files() {
	let mut program = Program::conformance("private-helpers");
	assert_eq!(program.run_native(), ("1 21 3\n".to_owned(), 3));
	let changed = program.files["first.fa"].replace("=> 1", "=> 2");
	program.write("first.fa", &changed);
	assert_eq!(program.run_native(), ("2 22 3\n".to_owned(), 1));
	assert_eq!(program.run_native(), ("2 22 3\n".to_owned(), 0));
	program.restore("first.fa");
	assert_eq!(program.run_native(), ("1 21 3\n".to_owned(), 0));
}

#[test]
fn a_predicate_reaches_the_caller_of_an_unchanged_contract() {
	let mut program = Program::conformance("contract");
	program.write("main.fa", "console.log(folder.sampleAt([3], 0))\n");
	assert_eq!(program.run(), "3\n");
	let strict = program.files["isPosition.fa"].replace(">= 0", "> 0");
	for text in [strict.clone(), format!("-- A comment.\n{strict}")] {
		program.write("isPosition.fa", &text);
		let refusal = program.run();
		assert!(
			refusal.starts_with("main.fa:1:13: error[E-CONTRACT-1]"),
			"{refusal}"
		);
	}
	program.restore("isPosition.fa");
	assert_eq!(program.run(), "3\n");
}

#[test]
fn a_neighbor_disappears_and_comes_back() {
	let mut program = Program::conformance("shadowing");
	assert_eq!(program.run(), "5 11\n");
	program.remove("tools/count.fa");
	let refusal = program.run();
	assert!(
		refusal.starts_with("tools/reader.fa:1:22: error[E-DECL-1]"),
		"{refusal}"
	);
	program.restore("tools/count.fa");
	assert_eq!(program.run(), "5 11\n");
}

#[test]
fn an_alias_counts_as_the_path_that_it_stands_for() {
	let caller = |before| {
		format!(
			"use previous = folder.{before}\n\
			export function = (input: Integer): Integer => {{ previous(input) + 1 }}\n"
		)
	};
	let first = "export function = (input: Integer): Integer => { input }\n";
	let index = "export namespace = {\n\tuse one = folder.one\n\tuse three = folder.three\n}\n";
	let files = [
		("one.fa", first.to_owned()),
		("two.fa", caller("one")),
		("three.fa", caller("two")),
		("index.fa", index.to_owned()),
		(
			"main.fa",
			"use { three } = folder.index\nconsole.log(three(4))\n".to_owned(),
		),
	];
	let mut program = Program::of(
		files
			.map(|(name, text)| (name.to_owned(), text))
			.into_iter(),
	);
	assert_eq!(program.run(), "6\n");
	let wider = first.replace("input: Integer", "input: Integer, more: Integer = 5");
	program.write("one.fa", &wider.replace("{ input }", "{ input + more }"));
	assert_eq!(program.run(), "11\n");
	assert_eq!(program.checked(), ["index.fa", "one.fa", "two.fa"]);
	program.write("index.fa", &index.replace("folder.three", "folder.two"));
	assert_eq!(program.run(), "10\n");
	assert_eq!(program.checked(), ["index.fa", "main.fa"]);
}

#[test]
fn a_reexport_gives_another_function() {
	let mut program = Program::conformance("reexport");
	assert_eq!(program.run(), "hello Anna hello Ada 3\n");
	let greeting = program.files["greet.fa"].clone();
	program.write("bye.fa", &greeting.replace("hello", "bye"));
	assert_eq!(program.run(), "hello Anna hello Ada 3\n");
	let index = program.files["index.fa"].replace("folder.greet", "folder.bye");
	program.write("index.fa", &index);
	assert_eq!(program.run(), "bye Anna bye Ada 3\n");
	program.write("bye.fa", "export function = (user: folder.User => 1\n");
	assert!(program.run().starts_with("bye.fa:1:"));
	program.write("bye.fa", &greeting.replace("hello", "goodbye"));
	assert_eq!(program.run(), "goodbye Anna goodbye Ada 3\n");
}

#[test]
fn a_generic_body_changes_every_specialization() {
	let mut program = Program::conformance("generic-exports");
	assert_eq!(program.run(), "hello 10\n");
	let logged = program.files["tools/id.fa"]
		.replace("=> input", "=> {\n\tconsole.log(\"call\")\n\tinput\n}");
	program.write("tools/id.fa", &logged);
	assert_eq!(program.run(), "call\ncall\nhello 10\n");
}

#[test]
fn the_place_of_a_default_follows_its_declaration() {
	let mut program = Program::conformance("parameter-location");
	let stop = |line| {
		format!(
			"stop: integer overflow: 2147483648 doesn't fit in Int32\n  at example.fa:{line}:39\n"
		)
	};
	assert_eq!(program.run(), stop(2));
	let moved = format!("-- A comment.\n{}", program.files["example.fa"]);
	program.write("example.fa", &moved);
	assert_eq!(program.run(), stop(3));
	let unchecked = program.compile(Target::Bun, false).unwrap();
	assert_eq!(program.output(&unchecked), "-2147483648\n");
	program.compile(Target::Bun, true).unwrap();
	assert_eq!(program.session.work, Work::default());
}

#[test]
fn a_layout_changes_with_the_target_under_an_unchanged_reader() {
	let mut program = Program::conformance("reexport");
	program.compile(Target::Bun, true).unwrap();
	let wider = "export type = { age: Integer = 7, name: String }\n";
	program.write("User.fa", wider);
	let native = program.compile(Target::Native, true).unwrap();
	assert_eq!(program.output(&native), "hello Anna hello Ada 3\n");
	program.restore("User.fa");
	assert_eq!(program.run(), "hello Anna hello Ada 3\n");
	program.write("User.fa", wider);
	assert_eq!(program.run(), "hello Anna hello Ada 3\n");
	assert_eq!(
		program.checked(),
		["User.fa", "greet.fa", "index.fa", "main.fa"]
	);
}

#[test]
fn a_task_that_reads_more_is_refused_in_an_unchanged_caller() {
	let mut program = Program::of(
		[
			("Box.fa", "export type = { value: Integer }\n"),
			(
				"one.fa",
				"export function = async (value: Integer): Integer => value\n",
			),
			(
				"read.fa",
				"export function = async (box: folder.Box): Integer => box.value\n",
			),
			(
				"wrap.fa",
				"export function = (box: folder.Box): Task<Integer> => start folder.one(box.value)\n",
			),
			(
				"change.fa",
				"export function = async (box: folder.Box): Integer mutates box.value => {\n\
				\tlet task = folder.wrap(box)\n\tbox.value = 3\n\tawait task\n}\n",
			),
			(
				"main.fa",
				"mutable box: folder.Box = { value = 2 }\nconsole.log(folder.change(box), folder.read(box))\n",
			),
		]
		.map(|(name, text)| (name.to_owned(), text.to_owned()))
		.into_iter(),
	);
	assert_eq!(program.run(), "2 3\n");
	let reading = program.files["wrap.fa"].replace("one(box.value)", "read(box)");
	program.write("wrap.fa", &reading);
	let refusal = program.run();
	let expected = "change.fa:3:14: error[REF013]: `box` may be read by the task of line 2.";
	assert!(refusal.starts_with(expected), "{refusal}");
	program.restore("wrap.fa");
	assert_eq!(program.run(), "2 3\n");
}

#[test]
fn a_field_that_an_unchanged_worker_changes_lets_two_workers_wait_for_each_other() {
	let mut program = Program::of(
		[
			(
				"Shop.fa",
				"export type = Worker {\n\
				\tstock: folder.Stock?\n\
				\tasync function open = (self): Integer => 1\n\
				}\n",
			),
			(
				"Stock.fa",
				"export type = Worker {\n\
				\tshop: folder.Shop?\n\
				\tfunction attach = (self, shop: folder.Shop) mutates self => { self.shop = shop }\n\
				\tasync function refill = (self): Integer => (await self.shop?.open()) ?? 2\n\
				}\n",
			),
			(
				"main.fa",
				"let stock = folder.Stock { shop = none }\n\
				let shop = folder.Shop { stock }\n\
				console.log(await shop.open())\n",
			),
		]
		.map(|(name, text)| (name.to_owned(), text.to_owned()))
		.into_iter(),
	);
	assert_eq!(program.run(), "1\n");
	let waiting = "(await self.stock?.refill()) ?? 1";
	let waiting = program.files["Shop.fa"].replace("=> 1", &format!("=> {waiting}"));
	program.write("Shop.fa", &waiting);
	let refusal = program.run();
	let expected = "Stock.fa:4:17: error[CONC026]: These workers could wait for each other";
	assert!(refusal.starts_with(expected), "{refusal}");
	program.restore("Shop.fa");
	assert_eq!(program.run(), "1\n");
}

#[test]
fn a_function_that_names_a_lent_value_refuses_the_call_of_an_unchanged_file() {
	let mut program = Program::of(
		[
			(
				"store.fa",
				"export namespace = {\n\
				\tmutable names = [\"a\"]\n\
				\tfunction change = () mutates names => folder.gather(names)\n\
				}\n",
			),
			(
				"gather.fa",
				"export function = (...lists: Array<String>) mutates lists => {\n\
				\tfor list in lists { list.push(\"b\") }\n\
				\tfolder.show()\n\
				}\n",
			),
			(
				"show.fa",
				"export function = () => console.log(\"changed\")\n",
			),
			(
				"main.fa",
				"folder.store.change()\nconsole.log(folder.store.names)\n",
			),
		]
		.map(|(name, text)| (name.to_owned(), text.to_owned()))
		.into_iter(),
	);
	assert_eq!(program.run(), "changed\n[\"a\", \"b\"]\n");
	let reading =
		"use { names as other } = folder.store\nexport function = () => console.log(other)\n";
	program.write("show.fa", reading);
	let refusal = program.run();
	let expected = "store.fa:3:40: error[REF013]: The call can also reach this mutable argument";
	assert!(refusal.starts_with(expected), "{refusal}");
	program.restore("show.fa");
	assert_eq!(program.run(), "changed\n[\"a\", \"b\"]\n");
}

#[test]
fn an_unchanged_function_follows_what_its_caller_makes_reactive() {
	let mut program = Program::of(
		[
			(
				"grow.fa",
				"export function = (numbers: Array<Integer>) mutates numbers => { numbers.push(1) }\n",
			),
			(
				"size.fa",
				"export function = (numbers: Array<Integer>): Integer => 0\n",
			),
			(
				"main.fa",
				"mutable numbers = [1]\nstate count = 1\n\
				watch { console.log(count, numbers.length, folder.size(numbers)) }\n\
				folder.grow(numbers)\n",
			),
		]
		.map(|(name, text)| (name.to_owned(), text.to_owned()))
		.into_iter(),
	);
	assert_eq!(program.run(), "1 1 0\n");
	let reactive = program.files["main.fa"].replace("mutable", "state");
	program.write("main.fa", &reactive);
	assert_eq!(program.run(), "1 1 0\n1 2 0\n");
	assert_eq!(program.checked(), ["main.fa"]);
	assert_eq!(program.run_native().0, "1 1 0\n1 2 0\n");
	// The functions that receive the same sources keep their machine code.
	program.write("main.fa", &reactive.replace("[1]", "[1, 2]"));
	assert_eq!(program.run_native(), ("1 2 0\n1 3 0\n".to_owned(), 1));
	program.restore("main.fa");
	assert_eq!(program.run(), "1 1 0\n");
	assert_eq!(program.checked(), ["main.fa"]);
}

#[test]
fn a_function_that_reads_more_refuses_the_block_of_an_unchanged_file() {
	let mut program = Program::of(
		[
			(
				"grow.fa",
				"export function = (numbers: Array<Integer>) mutates numbers => { numbers.push(1) }\n",
			),
			(
				"size.fa",
				"export function = (numbers: Array<Integer>): Integer => 0\n",
			),
			(
				"main.fa",
				"state numbers = [1]\nwatch {\n\tfolder.grow(numbers)\n\
				\tconsole.log(folder.size(numbers))\n}\n",
			),
		]
		.map(|(name, text)| (name.to_owned(), text.to_owned()))
		.into_iter(),
	);
	assert_eq!(program.run(), "0\n");
	let reading = program.files["size.fa"].replace("=> 0", "=> numbers.length");
	program.write("size.fa", &reading);
	let refusal = program.run();
	let expected = "main.fa:3:2: error[REA003]: This `watch` block changes `numbers` that it reads";
	assert!(refusal.starts_with(expected), "{refusal}");
	program.restore("size.fa");
	assert_eq!(program.run(), "0\n");
}

#[test]
fn a_function_that_waits_refuses_the_call_of_an_unchanged_page() {
	let load = "export async function = (): Integer => 1\n";
	let files = [
		("load.fa", load),
		(
			"show.fa",
			"export async function = (): Integer => await folder.load()\n",
		),
		("main.fa", "console.log(folder.show())\n"),
	];
	let files = files.map(|(name, text)| (name.to_owned(), text.to_owned()));
	let mut program = Program::of(files.into_iter());
	let mut errors = |load: &str| {
		program.write("load.fa", load);
		let compilation = program.compile(Target::Web, true).unwrap();
		compilation.rendered_diagnostics()
	};
	assert_eq!(errors(load), "");
	let waiting = "use { sleep } = std.time

export async function = (): Integer => {
	await sleep(1)
	1
}
";
	let refusal = errors(waiting);
	let expected = "main.fa:1:13: error[CONC020]: This call can wait (`show` → `load` → `sleep`)";
	assert!(refusal.contains(expected), "{refusal}");
	assert_eq!(errors(load), "");
}

#[test]
fn an_unreadable_file_interrupts_a_build() {
	let mut program = Program::conformance("private-helpers");
	assert_eq!(program.run(), "1 21 3\n");
	fs::write(program.folder.path().join("first.fa"), [0xff]).unwrap();
	let refusal = program.run();
	assert!(refusal.contains("cannot read module source"), "{refusal}");
	program.restore("first.fa");
	assert_eq!(program.run(), "1 21 3\n");
	assert_eq!(program.session.work, Work::default());
}

#[test]
fn entries_share_what_they_use_and_the_oldest_ones_are_forgotten() {
	let mut program = Program::conformance("private-helpers");
	let entry = |number| format!("entry{number}.test.fa");
	for number in 0..20 {
		let text = format!("test \"{number}\" {{ console.log(folder.second()) }}\n");
		program.write(&entry(number), &text);
		program.files.insert(entry(number), text);
	}
	let mut run = |number: usize| {
		program.entry = entry(number);
		let compilation = program.compile(Target::Native, true).unwrap();
		assert_eq!(compilation.program.unwrap().tests.len(), 1);
		let checked = program.checked().into_iter().map(str::to_owned).collect();
		(program.session.work.parsed, checked)
	};
	let unchanged = (0, Vec::new());
	assert_eq!(run(0).1, [&entry(0), "first.fa", "second.fa"]);
	assert_eq!(run(0), unchanged);
	for number in 1..20 {
		assert_eq!(run(number).1, [entry(number)]);
	}
	assert_eq!(run(19), unchanged);
	assert_eq!(run(0).1, [entry(0)]);
}

#[test]
fn a_cycle_of_values_ends_and_comes_back() {
	let mut program = Program::conformance("cycle");
	let cycle = program.run();
	assert_eq!(cycle.matches("error[MOD007]").count(), 2, "{cycle}");
	program.write("b.fa", "export = 1\n");
	assert_eq!(program.run(), "2\n");
	program.restore("b.fa");
	assert_eq!(program.run(), cycle);
	program.write("b.fa", "export = 1\n");
	assert_eq!(program.run(), "2\n");
}

#[test]
fn a_renderer_follows_the_files_of_the_primitives() {
	let mut program = Program::components("renderers");
	let first = program.run();
	let chart = program.files["views/Chart.list.fa"].replace("point {point}", "{point}!");
	program.write("views/Chart.list.fa", &chart);
	assert_eq!(
		program.run(),
		first.replace("point 3", "3!").replace("point 1", "1!")
	);
	program.remove("views/Chart.list.fa");
	assert!(program.run().contains("error[CMP004]"));
	program.restore("views/Chart.list.fa");
	assert_eq!(program.run(), first);
	let card = program.files["views/Card.fa"].replace("value = title", "value = \"= {title}\"");
	program.write("views/Card.fa", &card);
	assert_eq!(program.run(), first.replace("Sales", "= Sales"));
	assert_eq!(program.run_native().0, first.replace("Sales", "= Sales"));
}

#[test]
fn a_display_follows_its_components() {
	let mut program = Program::components("display");
	let main = "use { screen } = folder
use { Players } = folder.cases

export async function = () => {
	await screen.show(\"players\", Players {}, [\"toggle\"])
}
";
	program.write("main.fa", main);
	let first = program.run();
	let mut change = |name: &str, before: &str, after: &str| {
		assert!(program.files[name].contains(before));
		let changed = program.files[name].replace(before, after);
		program.write(name, &changed);
		let output = program.run();
		program.restore(name);
		assert_eq!(program.run(), first);
		output
	};
	let players = "cases/Players.fa";
	assert!(change(players, "second {plays}", "third {plays}").contains("third 1"));
	assert!(change(players, "mount {", "watch {").contains("error[REA003]"));
	assert!(change(players, "state plays", "let plays").contains("error["));
	assert!(change("trace/Text.trace.fa", "destroy", "drop").contains("remove"));
	let silent = "await @display(element, (_) => {})";
	let render = "await @display(element, (shown) => console.log(\"display {shown}\"))";
	assert!(!change("trace/render.fa", render, silent).contains("display 3"));
	assert!(!change("trace/render.fa", render, "await Task.yield()").contains("display"));
}

#[test]
fn an_element_that_nothing_renders_follows_its_properties() {
	let main = "use { Card } = folder

function show = () => {
	let card = Card { title = \"a\" }
	console.log(\"{card.title}\")
}
show()
";
	let card = "use { Text } = std.ui

export component = {
	property title: String

	render { Text { value = \"one\" } }
}
";
	let files = [("main.fa", main), ("Card.fa", card)];
	let files = files.map(|(name, text)| (name.to_owned(), text.to_owned()));
	let mut program = Program::of(files.into_iter());
	assert_eq!(program.run(), "a\n");
	program.write("Card.fa", &card.replace("title: String", "title: Integer"));
	assert!(program.run().contains("main.fa:4:"));
	program.write(
		"Card.fa",
		&card.replace("String", "String\n\tproperty size: Integer"),
	);
	assert!(program.run().contains("error[E-OBJ-2]"));
	program.restore("Card.fa");
	assert_eq!(program.run(), "a\n");
	// The callers do not depend on what the component displays.
	program.write("Card.fa", &card.replace("\"one\"", "\"two\""));
	assert_eq!(program.run(), "a\n");
	assert_eq!(program.checked(), ["Card.fa"]);
}

#[test]
fn a_page_follows_the_files_of_its_platform() {
	let main = "use { Chart } = folder

export component = { render { Chart { size = 1 } } }
";
	let chart = "export component = { property size: Integer }\n";
	let platform = "export const create = () => 1;
export const size = () => 2;
";
	let files = [
		("main.fa", main),
		("Chart.fa", chart),
		("Chart.dom.js", platform),
	];
	let files = files.map(|(name, text)| (name.to_owned(), text.to_owned()));
	let mut program = Program::of(files.into_iter());
	let mut written = |name: &str, text: &str| {
		program.write(name, text);
		let compilation = program.compile(Target::Web, true).unwrap();
		match &compilation.program {
			Some(program) => page(program).unwrap(),
			None => compilation.rendered_diagnostics(),
		}
	};
	let first = written("main.fa", main);
	assert!(first.contains("const size = () => 2;"));
	let changed = written("Chart.dom.js", &platform.replace('2', "3 -- 4"));
	assert!(changed.contains("const size = () => 3 -- 4;"));
	let changed = written("Chart.dom.js", &platform.replace('2', "3 -- 5"));
	assert!(changed.contains("const size = () => 3 -- 5;"));
	let missing = written("Chart.dom.js", "export const create = () => 1;\n");
	assert!(missing.contains("error[CMP005]"));
	assert!(
		written(
			"Chart.dom.js",
			&(platform.to_owned() + "export const destroy = 1;\n")
		)
		.contains("$file0.destroy(")
	);
	assert_eq!(written("Chart.dom.js", platform), first);
	// Without a root, nothing displays: an element then has other fields.
	let plain = "use { Chart } = folder

let chart = Chart { size = 1 }
console.log(\"{chart.size}\")
";
	assert!(!written("main.fa", plain).contains("$file"));
	assert_eq!(written("main.fa", main), first);
}

#[test]
fn a_constant_reaches_every_file_that_uses_it() {
	let mut program = Program::compile_time("constants-of-files");
	let first = program.run();
	assert!(first.starts_with("6 3 3 [\"a\", \"b\"]\n"), "{first}");
	let square = program.files["square.fa"].replace("x * x", "x * x + 1");
	program.write("square.fa", &square);
	assert!(program.run().starts_with("8 3 3 "));
	let count = program.files["main.fa"].replace("Count = 3", "Count = 5");
	program.write("main.fa", &count);
	assert!(program.run().starts_with("main.fa:7:20: error[E-NUM-6]"));
	program.restore("main.fa");
	let limits = program.files["limits.fa"].replace("\"b\"", "\"b\", \"c\"");
	program.write("limits.fa", &limits);
	assert!(program.run().ends_with("c of 13 17\nscript or program\n"));
	for name in ["square.fa", "limits.fa"] {
		program.restore(name);
	}
	assert_eq!(program.run(), first);
}

#[test]
fn a_file_read_while_compiling_is_read_again() {
	let main = "use { notes } = folder\n\nconsole.log(notes.text)\n";
	let notes = "export namespace = {
	static text = @readFile(\"notes.txt\")
	static count = @readDirectory(\"pages\").length
}
";
	let files = [("main.fa", main), ("notes.fa", notes), ("notes.txt", "one")];
	let files = files.map(|(name, text)| (name.to_owned(), text.to_owned()));
	let mut program = Program::of(files.into_iter());
	program.write("pages/first.txt", "");
	assert_eq!(program.run(), "one\n");
	program.write("notes.txt", "two");
	assert_eq!(program.run(), "two\n");
	program.remove("notes.txt");
	assert!(program.run().contains("notes.fa:2:26: error[META009]"));
	program.write("notes.txt", "one");
	assert_eq!(program.run(), "one\n");
	program.write("main.fa", &main.replace("text", "count"));
	assert_eq!(program.run(), "1\n");
	program.write("pages/second.txt", "");
	assert_eq!(program.run(), "2\n");
}

#[test]
fn a_type_named_in_another_file_changes_its_name() {
	let points = "type Point = { x: Integer }
export namespace = {
	let zero: Point = { x = 0 }
}
";
	let main = "type First = { a: { x: Integer } }
type Second = { b: { x: Integer } }
let p = folder.points.zero
provide First = First { a = { x = 1 } }
provide Second = Second { b = { x = 2 } }
console.log(folder.name(), folder.sum(), p.x)
";
	let name = "function tag = <name: String>(): String => name
export function = (): String => tag<@typeToString(Array<{ x: Integer }>)>()
";
	let sum = "type First = { a: { x: Integer } }
type Second = { b: { x: Integer } }
export function = (): Integer requires first: First, second: Second => first.a.x + second.b.x
";
	let files = [
		("main.fa", main),
		("points.fa", points),
		("name.fa", name),
		("sum.fa", sum),
	];
	let files = files.map(|(name, text)| (name.to_owned(), text.to_owned()));
	let mut program = Program::of(files.into_iter());
	assert_eq!(program.run(), "Array<Point> 3 0\n");
	program.write("points.fa", &points.replace("Point", "Place"));
	assert_eq!(program.run(), "Array<Place> 3 0\n");
}

#[test]
fn random_edits_give_the_answers_of_a_new_project() {
	let programs: Vec<_> = (0..4)
		.flat_map(|seed| {
			let programs = fa_conformance::module_programs().into_iter();
			programs.map(move |program| (program, seed))
		})
		.collect();
	let results = on_every_core(&programs, |(source, seed)| {
		let mut program = Program::new(source);
		let mut entries = vec!["main.fa".to_owned()];
		for name in ["first.test.fa", "second.test.fa"] {
			let text = format!("test \"{name}\" {{\n{}}}\n", program.files["main.fa"]);
			program.write(name, &text);
			program.files.insert(name.to_owned(), text);
			entries.push(name.to_owned());
		}
		let mut random = Random(seed * 7919 + source.as_os_str().len() as u64 + 1);
		let mut edits = Vec::new();
		let mut partial = 0;
		for _ in 0..24 {
			edits.push(edit(&mut program, &mut random));
			program.entry = entries[random.below(entries.len())].clone();
			for target in [Target::Bun, Target::Native] {
				let result = program.compile(target, true);
				let compilation = result.map_err(|message| {
					let files = edits.join("\n");
					let place = format!("{} seed {seed} {}", source.display(), program.entry);
					format!("{place}\n{files}\n{message}")
				})?;
				let loaded = compilation.source_map.file_count();
				partial += usize::from(program.session.work.checked.len() < loaded);
			}
		}
		Ok(partial)
	});
	let partial: usize = results.iter().flatten().sum();
	let failures: Vec<String> = results.into_iter().filter_map(Result::err).collect();
	assert!(
		failures.is_empty(),
		"{} differ:\n{}",
		failures.len(),
		failures.join("\n\n")
	);
	assert!(partial > 1000, "only {partial} compilations reused a file");
}

struct Random(u64);

impl Random {
	fn below(&mut self, limit: usize) -> usize {
		self.0 ^= self.0 << 13;
		self.0 ^= self.0 >> 7;
		self.0 ^= self.0 << 17;
		(self.0 >> 8) as usize % limit
	}
}

/// Changes a file, or gives it its first text again, and describes the edit.
fn edit(program: &mut Program, random: &mut Random) -> String {
	let names: Vec<_> = program.files.keys().cloned().collect();
	let name = &names[random.below(names.len())];
	let path = program.folder.path().join(name);
	let Ok(text) = fs::read_to_string(&path) else {
		program.restore(name);
		return format!("restore {name}");
	};
	if text != program.files[name] && random.below(2) == 0 {
		program.restore(name);
		return format!("restore {name}");
	}
	let is_entry = name == "main.fa" || name.ends_with(".test.fa");
	if !is_entry && random.below(12) == 0 {
		program.remove(name);
		return format!("remove {name}");
	}
	let mut lines: Vec<_> = text.lines().map(str::to_owned).collect();
	let line = random.below(lines.len().max(1));
	match random.below(6) {
		0 => lines.insert(0, "-- edit".to_owned()),
		1 if lines.len() > 1 => {
			lines.remove(line);
		}
		2 if lines.len() > 1 => lines.swap(line, 0),
		3 => {
			let types = ["Integer", "String", "Int32", "Float", "Boolean"];
			let from = types[random.below(types.len())];
			let text = lines
				.join("\n")
				.replace(from, types[random.below(types.len())]);
			lines = text.lines().map(str::to_owned).collect();
		}
		4 => replace_word(&mut lines, random),
		_ => {
			let digits = |line: &String| line.bytes().filter(u8::is_ascii_digit).count();
			let count: usize = lines.iter().map(digits).sum();
			let mut chosen = random.below(count.max(1));
			for line in &mut lines {
				*line = line
					.chars()
					.map(|letter| match letter.to_digit(10) {
						Some(digit) => {
							let is_chosen = chosen == 0;
							chosen = chosen.wrapping_sub(1);
							let digit = if is_chosen { (digit + 1) % 10 } else { digit };
							char::from_digit(digit, 10).unwrap()
						}
						None => letter,
					})
					.collect();
			}
		}
	}
	let text = lines.join("\n") + "\n";
	program.write(name, &text);
	format!("write {name}:\n{text}")
}

/// Puts a word of the file in the place of another one.
fn replace_word(lines: &mut [String], random: &mut Random) {
	let is_letter = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
	let text = lines.join("\n");
	let words: Vec<_> = text
		.split(|letter| !is_letter(letter))
		.filter(|word| word.starts_with(|letter: char| letter.is_ascii_alphabetic()))
		.collect();
	if words.is_empty() {
		return;
	}
	let from = words[random.below(words.len())];
	let to = words[random.below(words.len())];
	let line = random.below(lines.len());
	lines[line] = lines[line].replacen(from, to, 1);
}
