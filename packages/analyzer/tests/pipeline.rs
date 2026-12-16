//! The determinism of the parallel pipeline on the features whose analysis
//! crosses files (design/parallel-pipeline.md, P10): relations, reactivity,
//! requirements, async functions and tasks, generic and recursive types,
//! the same object structure declared by many files, a cycle, errors. The
//! package is analyzed with 1, 2 and 8 threads under several schedule
//! seeds, then again for another target: the diagnostics, the published
//! interfaces, the initialization order and what is analyzed again must
//! be the same in every run, and the diagnostics the sequential analysis's.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use fa_analyzer::modules::Interface;
use fa_analyzer::pipeline::{self, NoSink, Report};
use fa_analyzer::types::{TypeKind, TypeStore};
use fa_analyzer::{CodebaseResolver, Diagnostic, Session};

/// The files of the package: the feature files, levels of files calling
/// earlier ones (each declares the same `Item` structure with a method),
/// a cycle, and `errors` files with errors.
fn package(levels: usize, errors: &[usize]) -> Vec<(String, String)> {
	let mut files: Vec<(String, String)> = [
		(
			"package.fa",
			"export = {\n\tname = \"p\"\n\tversion = \"0.1.0\"\n\ttargets = [\"bun\", \"native\"]\n}\n",
		),
		(
			"library/town.fa",
			"export namespace = {
	type Town = {
		people: Pool<Person> = []
		type Person = {
			name: String
			bestFriend: (Person in people)?
			bestFriendOf: Pool<people->bestFriend>
			friends: Pool<Person in people>
			friendOf: Pool<in people->friends>
		}
	}
	function count = (): Integer => {
		mutable town: Town = {}
		use ana = town.people.add({ name = \"Ana\" })
		use bao = town.people.add({ name = \"Bao\" })
		ana.bestFriend = bao
		ana.friends.add(bao)
		bao.bestFriendOf.size + bao.friendOf.size
	}
}
",
		),
		(
			"library/counter.fa",
			"export namespace = {
	type Counter = { label: String, state count: Integer }
	function next = (start: Integer): Integer => {
		mutable counter = Counter { label = \"clicks\", count = start }
		derived following = counter.count + town.count()
		counter.count = start * 2
		following
	}
}
",
		),
		(
			"library/greeting.fa",
			"export namespace = {
	type Logger = { info: (message: String) => Void }
	function greet = (name: String) requires logger: Logger => logger.info(\"Hello, {name}: {counter.next(2)}\")
}
",
		),
		(
			"library/fetch.fa",
			"export namespace = {
	type Response = { body: String }
	type FetchError = Errors { Missing = { url: String } }
	async function get = (url: String): Response throws FetchError => {
		if url == \"\" {
			throw FetchError.Missing { url }
		}
		Response { body = url }
	}
	async function both = (a: String, b: String): Integer => {
		let first = start get(a)
		let second = await get(b) catch error => Response { body = \"\" }
		let firstBody = await first catch error => Response { body = \"\" }
		firstBody.body.length + second.body.length + counter.next(1)
	}
}
",
		),
		(
			"library/tree.fa",
			"export namespace = {
	type Tree<Value> = { value: Value, children: Array<Tree<Value>> }
	function leaf = <Value>(value: Value): Tree<Value> => Tree { value, children = [] }
	function size = <Value>(tree: Tree<Value>): Integer => {
		mutable total = 1
		for child in tree.children {
			total += size(child)
		}
		total
	}
}
",
		),
	]
	.into_iter()
	.map(|(path, text)| (path.to_string(), text.to_string()))
	.collect();
	for index in 0..levels {
		let mut text = String::from("export namespace = {\n");
		text.push_str(&format!(
			"\ttype Item = {{\n\t\tid: Integer\n\t\tfunction score = (self): Integer => self.id * {}\n\t}}\n",
			index % 3 + 2
		));
		text.push_str(&format!("\tstatic base = {}\n", index % 4 + 1));
		text.push_str("\tfunction make = (seed: Integer): Item => Item { id = seed }\n");
		text.push_str("\tfunction compute = (x: Integer): Integer => {\n");
		text.push_str("\t\tmutable result = make(x).score() + base + tree.size(tree.leaf(x))\n");
		for used in [index / 2, index / 3]
			.into_iter()
			.filter(|&used| used < index)
			.collect::<BTreeSet<_>>()
		{
			text.push_str(&format!(
				"\t\tresult += m{used:02}.compute(x %% 7) + m{used:02}.make(x).score()\n"
			));
		}
		match index % 4 {
			0 => text.push_str("\t\tresult += counter.next(x)\n"),
			1 => text.push_str("\t\tresult += town.count()\n"),
			2 => text
				.push_str("\t\t@if std.build.target is \"native\" {\n\t\t\tresult += 1\n\t\t}\n"),
			_ => text.push_str("\t\tresult += ringA.call(x %% 3)\n"),
		}
		if errors.contains(&index) {
			text.push_str("\t\tlet wrong: Integer = \"text\"\n\t\tresult += missing\n");
		}
		text.push_str("\t\tresult %% 1000\n\t}\n}\n");
		files.push((format!("library/m{index:02}.fa"), text));
	}
	for (name, next, step) in [
		("ringA", "ringB", 1),
		("ringB", "ringC", 2),
		("ringC", "ringA", 3),
	] {
		files.push((
			format!("library/{name}.fa"),
			format!(
				"export namespace = {{\n\tfunction call = (x: Integer): Integer => if x <= 0 {{ 0 }} else {{ {next}.call(x - 1) + {step} }}\n}}\n"
			),
		));
	}
	let calls: String = (levels.saturating_sub(3)..levels)
		.map(|index| format!("\tconsole.log(library.m{index:02}.compute({index}))\n"))
		.collect();
	files.push((
		"application/main.fa".to_string(),
		format!(
			"export function = (arguments: Array<String>): Integer => {{
	provide library.greeting.Logger = {{ info = (message) => console.log(message) }}
	library.greeting.greet(\"Ana\")
{calls}	start do {{
		let total = await library.fetch.both(\"a\", \"bc\")
		console.log(total)
	}}
	0
}}
"
		),
	));
	files
}

/// A diagnostic, independent of the file ids of the session.
fn diagnostic(module: &str, diagnostic: &Diagnostic) -> String {
	format!(
		"{module} {} {}..{} {}\n",
		diagnostic.code.id,
		diagnostic.location.span.start,
		diagnostic.location.span.end,
		diagnostic.message
	)
}

/// What a run gives, as text: the diagnostics of each module, whether it
/// was analyzed and read the target, the hash of its published interface,
/// the initialization order, the entry.
fn outputs(session: &Session, report: &Report) -> String {
	let types = TypeStore::view(session.types.global());
	let mut out = String::new();
	for module in &report.modules {
		let hash = report
			.interface(session, &module.module)
			.map(|interface| interface.hash(&types));
		let _ = writeln!(
			out,
			"{} analyzed={} reads_target={} interface={hash:?}",
			module.module, module.analyzed, module.reads_target
		);
		for found in &module.diagnostics {
			out.push_str(&diagnostic(&module.module, found));
		}
	}
	let _ = writeln!(out, "init {:?}", report.init_order);
	let _ = writeln!(out, "entry {:?}", report.entry);
	out
}

/// The pipeline for `bun` then, for the modules that read the target, for
/// `native`, with a number of threads and a schedule seed.
fn parallel(files: &[(String, String)], threads: usize, seed: u64) -> (String, String) {
	let options = pipeline::Options {
		entry: Some("application/main".to_string()),
		threads: Some(threads),
		seed,
		// a small budget: most trees are parsed again when their unit runs
		tree_budget: Some(32 << 10),
		..pipeline::Options::default()
	};
	let mut session = Session::new();
	session.set_resolver(Box::new(CodebaseResolver::from_texts(files, None)));
	let report = pipeline::analyze_package(&mut session, &options, None, &NoSink);
	assert!(!report.cancelled);
	let first = outputs(&session, &report);
	let mut other = Session::sharing_types_of(&session);
	other.set_resolver(Box::new(CodebaseResolver::from_texts(files, None)));
	other.set_target("native");
	let retarget = pipeline::Options {
		retarget: true,
		..options
	};
	let again = pipeline::analyze_package(&mut other, &retarget, Some(&report), &NoSink);
	(first, outputs(&other, &again))
}

/// The diagnostics of the sequential analysis (one session, every file
/// kept), in the form of [`outputs`]' diagnostic lines.
fn sequential(files: &[(String, String)]) -> BTreeSet<String> {
	let mut session = Session::new();
	session.set_resolver(Box::new(CodebaseResolver::from_texts(files, None)));
	let program = session.analyze_package(Some("application/main"));
	program
		.files
		.iter()
		.chain(&program.tests)
		.flat_map(|&file| {
			let module = session.module(file).to_string();
			session
				.diagnostics(file)
				.iter()
				// the unused-value warning is tested by its own cases
				.filter(|found| found.code.id != "W-DECL-2")
				.map(|found| diagnostic(&module, found))
				.collect::<Vec<_>>()
		})
		.collect()
}

/// The diagnostic lines of [`outputs`].
fn diagnostic_lines(outputs: &str) -> BTreeSet<String> {
	outputs
		.lines()
		.filter(|line| {
			!line.contains(" analyzed=")
				&& !line.starts_with("init ")
				&& !line.starts_with("entry ")
				// the unused-value warning is tested by its own cases
				&& !line.contains("W-DECL-2")
		})
		.map(|line| format!("{line}\n"))
		.collect()
}

fn assert_deterministic(files: &[(String, String)]) -> (String, String) {
	let expected = parallel(files, 1, 0);
	for threads in [1, 2, 8] {
		for seed in [0, 1, 7, 12_345] {
			if (threads, seed) == (1, 0) {
				continue;
			}
			let found = parallel(files, threads, seed);
			assert_eq!(
				expected.0, found.0,
				"the first run differs ({threads} threads, seed {seed})"
			);
			assert_eq!(
				expected.1, found.1,
				"the run for another target differs ({threads} threads, seed {seed})"
			);
		}
	}
	assert_eq!(
		diagnostic_lines(&expected.0),
		sequential(files),
		"the pipeline and the sequential analysis disagree"
	);
	expected
}

#[test]
fn the_pipeline_is_deterministic_on_features_crossing_files() {
	let files = package(24, &[]);
	let (first, again) = assert_deterministic(&files);
	assert!(
		diagnostic_lines(&first).is_empty(),
		"unexpected diagnostics:\n{first}"
	);
	// every module published its interface
	assert!(!first.contains("interface=None"), "{first}");
	// the run for another target keeps the modules that don't read it
	assert!(again.contains("analyzed=false"), "{again}");
	assert!(again.contains("analyzed=true"), "{again}");
}

#[test]
fn the_diagnostics_of_the_pipeline_are_deterministic_with_errors() {
	let files = package(16, &[3, 9, 14]);
	let (first, _) = assert_deterministic(&files);
	assert!(first.contains("library/m03"), "{first}");
	assert!(first.contains("library/m09"), "{first}");
}

#[test]
fn a_second_target_analyzes_nothing_when_no_file_reads_it() {
	// async code (`await`, `start`) and calls of functions that never wait
	// don't read the target: only a blocking call of something that may
	// block does (review 27)
	let files: Vec<(String, String)> = [
		(
			"package.fa",
			"export = {\n\tname = \"p\"\n\tversion = \"0.1.0\"\n\ttargets = [\"bun\", \"native\"]\n}\n",
		),
		(
			"library/twice.fa",
			"export async function = (n: Integer): Integer => n * 2\n",
		),
		(
			"library/add.fa",
			"export function = (a: Integer, b: Integer): Integer => a + b\n",
		),
		(
			"application/main.fa",
			"export async function = () => {\n\tlet task = start library.twice(1)\n\tconsole.log(await task, await library.twice(2), library.add(1, 2))\n}\n",
		),
	]
	.into_iter()
	.map(|(path, text)| (path.to_string(), text.to_string()))
	.collect();
	let (first, again) = parallel(&files, 2, 0);
	assert!(
		diagnostic_lines(&first).is_empty(),
		"unexpected diagnostics:\n{first}"
	);
	assert!(!first.contains("reads_target=true"), "{first}");
	assert!(!again.contains("analyzed=true"), "{first}\n{again}");
}

#[test]
fn imported_key_loop_applications_are_checked_deterministically() {
	let files: Vec<_> = [
		("library/bump.fa", "export function = <Value, keys: Keys<Value>>(value: Value) => {\n\t@for key in keys {\n\t\tconsole.log(value[key] + 1)\n\t}\n}\n"),
		("library/other.fa", "type Mixed = { count: Integer, label: String }\nexport function = () => {\n\tlet value: Mixed = { count = 2, label = \"other\" }\n\tbump<Mixed, { count, label }>(value)\n}\n"),
		("application/main.fa", "type Mixed = { count: Integer, label: String }\nexport function = () => {\n\tlet value: Mixed = { count = 1, label = \"fruit\" }\n\tlibrary.bump<Mixed, { count, label }>(value)\n}\n"),
	].into_iter().map(|(path, source)| (path.to_string(), source.to_string())).collect();
	let (first, _) = assert_deterministic(&files);
	assert!(first.contains("TF011"), "{first}");
	assert!(first.contains("key `label`"), "{first}");
	assert!(first.contains("application/main.fa:4:"), "{first}");
}

#[test]
fn changing_a_callers_key_set_rechecks_the_unchanged_provider() {
	let mut files: Vec<_> = [
		("library/bump.fa", "export function = <Value, keys: Keys<Value>>(value: Value) => {\n\t@for key in keys {\n\t\tconsole.log(value[key] + 1)\n\t}\n}\n"),
		("application/main.fa", "type Mixed = { count: Integer, label: String }\nexport function = () => {\n\tlet value: Mixed = { count = 1, label = \"fruit\" }\n\tlibrary.bump<Mixed, { count, label }>(value)\n}\n"),
	].into_iter().map(|(path, source)| (path.to_string(), source.to_string())).collect();
	let mut session = Session::new();
	session.set_resolver(Box::new(CodebaseResolver::from_texts(&files, None)));
	let options = pipeline::Options {
		entry: Some("application/main".to_string()),
		threads: Some(2),
		..Default::default()
	};
	let first = pipeline::analyze_package(&mut session, &options, None, &NoSink);
	assert!(first.has_errors());
	files[1].1 = files[1]
		.1
		.replace("{ count, label }>(value)", "{ count }>(value)");
	session.set_resolver(Box::new(CodebaseResolver::from_texts(&files, None)));
	let dirty = std::iter::once("application/main".to_string()).collect();
	let options = pipeline::Options {
		dirty: Some(dirty),
		..options
	};
	let again = pipeline::analyze_package(&mut session, &options, Some(&first), &NoSink);
	assert!(!again.has_errors(), "{}", outputs(&session, &again));
}

#[test]
fn changing_an_imported_value_parameter_bound_rechecks_its_callers() {
	let mut files: Vec<_> = [
		(
			"library/repeat.fa",
			"export function = <times: Integer<min = 0, max = 10>>(text: String): String => text\n",
		),
		(
			"application/main.fa",
			"export function = () => console.log(library.repeat<8>(\"x\"))\n",
		),
	]
	.into_iter()
	.map(|(path, source)| (path.to_string(), source.to_string()))
	.collect();
	let mut session = Session::new();
	session.set_resolver(Box::new(CodebaseResolver::from_texts(&files, None)));
	let options = pipeline::Options {
		entry: Some("application/main".to_string()),
		threads: Some(2),
		..Default::default()
	};
	let first = pipeline::analyze_package(&mut session, &options, None, &NoSink);
	assert!(!first.has_errors(), "{}", outputs(&session, &first));
	files[0].1 = files[0].1.replace("max = 10", "max = 5");
	session.set_resolver(Box::new(CodebaseResolver::from_texts(&files, None)));
	let dirty = std::iter::once("library/repeat".to_string()).collect();
	let options = pipeline::Options {
		dirty: Some(dirty),
		..options
	};
	let again = pipeline::analyze_package(&mut session, &options, Some(&first), &NoSink);
	assert!(again.has_errors(), "{}", outputs(&session, &again));
	assert!(
		again
			.module("application/main")
			.is_some_and(|module| module.analyzed)
	);
	assert!(
		again
			.module("application/main")
			.unwrap()
			.diagnostics
			.iter()
			.any(|diagnostic| diagnostic.code.is_named("GN010"))
	);
}

fn empty_main() -> (String, String) {
	(
		"application/main.fa".into(),
		"export function = () => {}\n".into(),
	)
}

const OWNER: &str = "export type<Item> = {
	label: Integer
	function count = (self): Integer => {
		let items: Array<Item> = []
		let snapshot = copy items
		snapshot.length
	}
}
";

#[test]
fn copied_owner_parameters_survive_import_without_a_method_call() {
	let member = OWNER.replace("export type", "type Bucket");
	for (name, source, owner) in [
		("Bucket", OWNER.to_string(), "library.Bucket"),
		(
			"containers",
			format!("export namespace = {{\n{member}}}\n"),
			"library.containers.Bucket",
		),
		(
			"Bucket",
			OWNER.replace("label: Integer", "items: Array<Item>"),
			"library.Bucket",
		),
	] {
		let files = vec![
			(format!("library/{name}.fa"), source),
			(
				"application/inspect.fa".into(),
				format!(
					"export function = (bucket: {owner}<Task<Integer>>) => console.log(bucket)\n"
				),
			),
			empty_main(),
		];
		let (first, _) = assert_deterministic(&files);
		let diagnostics = diagnostic_lines(&first);
		assert_eq!(diagnostics.len(), 1, "{first}");
		assert!(first.contains("MEM003"), "{first}");
	}
}

#[test]
fn nested_owner_parameters_are_published_without_private_ones() {
	let bucket = OWNER.replace("export type<Item>", "type Bucket<Unused, Item>");
	for reverse in [false, true] {
		for public in [&bucket, &bucket.replace("copy items", "items")] {
			let private = format!(
				"type Hidden = {{\nlabel: String\n{bucket}}}\nnamespace local = {{\n{bucket}}}\n"
			);
			let visible = format!("type Shelf = {{\n#label: String\n-- public\n{public}}}\n");
			let direct = format!("export type = {{\nlabel: Integer\n{visible}}}\n");
			let ordered = if reverse {
				format!("{direct}{private}")
			} else {
				format!("{private}{direct}")
			};
			let namespace = format!(
				"export namespace = {{\nnamespace #hidden = {{\n{bucket}}}\nnamespace outer = {{\nnamespace inner = {{\n-- public\n{public}}}\n}}\n}}\n"
			);
			for source in [
				ordered,
				format!("{private}{}", visible.replace("type Shelf", "export type")),
				format!("{private}{namespace}"),
			] {
				let files = vec![("library/Outer.fa".into(), source.clone()), empty_main()];
				let check = |interface: &Interface, types: &TypeStore| {
					let start = source.find("-- public\n").unwrap() + "-- public\n".len();
					let (&key, owner) = interface
						.keys
						.iter()
						.find(|(_, key)| key.span.start as usize == start)
						.unwrap();
					let parameters = types.list_items(interface.type_parameters[&owner.node]);
					assert_eq!(parameters.len(), 2);
					let TypeKind::Param(unused) = types.kind(parameters[0]) else {
						unreachable!()
					};
					let TypeKind::Param(parameter) = types.kind(parameters[1]) else {
						unreachable!()
					};
					let binder = types.param(parameter);
					assert_eq!(types.param(unused).owner, binder.owner);
					assert_eq!((types.param(unused).index, binder.index), (0, 1));
					assert_eq!(interface.node_of(key), Some(owner.node));
					let line = source[..start].lines().count() as u32 + 5;
					let expected = public.contains("copy items").then_some((parameter, line));
					assert_eq!(
						interface.copied_params,
						expected.into_iter().collect(),
						"{source}"
					);
					(types.decl_hash(key), types.decl_hash(binder.owner))
				};
				let mut session = Session::new();
				session.set_resolver(Box::new(CodebaseResolver::from_texts(&files, None)));
				let program = session.analyze_package(Some("application/main"));
				assert!(!program.has_errors(&session), "{:?}", sequential(&files));
				let file = session.loaded_module("library/Outer").unwrap();
				session.forget_tree(file);
				let identity = check(
					session.interface(session.module_id(file)).unwrap(),
					&session.types,
				);
				let mut other = Session::new();
				other.types.syms.intern("perturb");
				let report = recheck(&mut other, &files, None, "library/Outer", 0);
				let interface = report.interface(&other, "library/Outer").unwrap();
				assert_eq!(
					check(interface, &TypeStore::view(other.types.global())),
					identity
				);
			}
		}
	}
}

fn recheck(
	session: &mut Session,
	files: &[(String, String)],
	prior: Option<&Report>,
	dirty: &str,
	step: usize,
) -> Report {
	session.set_resolver(Box::new(CodebaseResolver::from_texts(files, None)));
	let options = pipeline::Options {
		entry: Some("application/main".into()),
		threads: Some(2),
		tree_budget: Some(1),
		seed: step as u64,
		dirty: prior.map(|_| [dirty.into()].into_iter().collect()),
		..Default::default()
	};
	let report = pipeline::analyze_package(session, &options, prior, &NoSink);
	let (fresh, _) = parallel(files, 1, 0);
	assert_eq!(
		outputs(session, &report).replace("analyzed=false", "analyzed=true"),
		fresh
	);
	report
}

#[test]
fn editing_an_owner_copy_rechecks_only_its_importers() {
	let entry = "export function = () => {
	let bucket = library.Bucket<Task<Integer>> { label = 1 }
	console.log(bucket.count())
}
";
	let mut files = vec![
		("library/Bucket.fa".into(), OWNER.to_string()),
		("library/answer.fa".into(), "export = 42\n".into()),
		("library/other.fa".into(), "export = answer + 1\n".into()),
		("application/main.fa".into(), entry.into()),
	];
	let main = "application/main";
	let provider = "library/Bucket";
	let mut session = Session::new();
	let mut workers = Session::new();
	let mut previous = None;
	let moved = OWNER.replace("copy items", "items");
	let body = moved.replace("snapshot.length", "snapshot.length + 1");
	let hidden = OWNER.replace("export type", "type Hidden");
	let private_edit = hidden.replace("copy items", "items");
	let defaulted = OWNER.replacen("<Item>", "<Other, Item = Integer>", 1);
	let bound = defaulted.replace("Item =", "Item: Integer =");
	let task = defaulted.replace("Item = Integer", "Item = Task<Integer>");
	let edits = [
		(OWNER, &hidden, provider, true, true),
		(moved.as_str(), &hidden, provider, false, true),
		(body.as_str(), &hidden, provider, false, false),
		(OWNER, &hidden, provider, true, true),
		(OWNER, &private_edit, provider, true, false),
		(OWNER, &private_edit, main, true, true),
		(&defaulted, &private_edit, provider, false, true),
		(&bound, &private_edit, provider, false, true),
		(&task, &private_edit, provider, true, true),
	];
	for (step, (source, private, dirty, rejected, rechecked)) in edits.into_iter().enumerate() {
		files[0].1 = format!("{source}{private}");
		if dirty == main {
			files[3].1.insert(0, '\n');
		}
		let expected = sequential(&files);
		assert_eq!(expected.len(), usize::from(rejected), "{expected:?}");
		assert!(expected.iter().all(|line| line.contains("MEM003")));
		if step == 0 {
			session.set_resolver(Box::new(CodebaseResolver::from_texts(&files, None)));
			session.analyze_package(Some(main));
		} else {
			let index = if dirty == main { 3 } else { 0 };
			let changed = session.update(dirty, files[index].1.as_str().into());
			assert_eq!(
				changed.len(),
				usize::from(dirty == provider) + usize::from(rechecked)
			);
		}
		session.forget_tree(session.loaded_module(provider).unwrap());
		let diagnostics: BTreeSet<_> = session
			.diagnostics(session.loaded_module(main).unwrap())
			.iter()
			.map(|found| diagnostic(main, found))
			.collect();
		assert_eq!(diagnostics, expected);
		let report = recheck(&mut workers, &files, previous.as_ref(), dirty, step);
		let result = outputs(&workers, &report);
		assert_eq!(diagnostic_lines(&result), expected, "{result}");
		assert_eq!(report.module(main).unwrap().analyzed, rechecked);
		assert_eq!(report.module(provider).unwrap().analyzed, dirty == provider);
		assert_eq!(report.module("library/other").unwrap().analyzed, step == 0);
		previous = Some(report);
	}
}

#[test]
fn generic_methods_keep_their_own_copy_conditions_on_returned_private_types() {
	let record =
		"{ label: Integer\nfunction clone = <Item>(self, item: Item): Item => copy item\n}\n";
	let returned =
		format!("type Hidden = {record}export function = (): Hidden => Hidden {{ label = 1 }}\n");
	for (name, source, value) in [
		("make", returned, "library.make()"),
		(
			"Bucket",
			format!("export type = {record}"),
			"library.Bucket { label = 1 }",
		),
	] {
		let files = vec![
			(format!("library/{name}.fa"), source),
			(
				"application/main.fa".into(),
				format!(
					"export async function = () => {{\nlet bucket = {value}\nlet task = bucket.clone(start do {{ 1 }})\nconsole.log(await task catch _ => 0)\n}}\n"
				),
			),
		];
		let (first, _) = assert_deterministic(&files);
		assert_eq!(diagnostic_lines(&first).len(), 1, "{first}");
		assert!(
			first.contains("MEM003") && first.contains("`clone` copies its `Item` (line 2"),
			"{first}"
		);
	}
}

#[test]
fn containers_keep_nested_copy_witnesses_private_across_edits() {
	let provider = "library/Outer";
	let reader = "application/read";
	let main = "application/main";
	let bucket = OWNER.replace("export type", "type Bucket");
	for wrapper in ["Shelf?", "(Shelf?)", "Shelf | None", "Array<Shelf>"] {
		let copy = format!(
			"type Shelf = {{\nlabel: String\n{bucket}}}\ntype Alias = {wrapper}\nexport type = Alias\n"
		);
		let moved = copy.replace("copy items", "items");
		let body = moved.replace("snapshot.length", "snapshot.length + 1");
		let mut files = vec![
			(format!("{provider}.fa"), copy.clone()),
			(
				format!("{reader}.fa"),
				"export function = (_x: library.Outer) => {}\n".into(),
			),
			empty_main(),
		];
		let mut session = Session::new();
		let mut workers = Session::new();
		let mut previous = None;
		let mut initial = None;
		for (step, source) in [&copy, &moved, &body, &copy].into_iter().enumerate() {
			files[0].1 = source.clone();
			if step == 0 {
				session.set_resolver(Box::new(CodebaseResolver::from_texts(&files, None)));
				session.analyze_package(Some(main));
			} else {
				assert_eq!(session.update(provider, source.as_str().into()).len(), 1);
			}
			let file = session.loaded_module(provider).unwrap();
			session.forget_tree(file);
			let interface = session.interface(session.module_id(file)).unwrap();
			assert!(interface.copied_params.is_empty(), "{wrapper}");
			let hash = interface.hash(&session.types);
			assert_eq!(*initial.get_or_insert(hash), hash);
			let report = recheck(&mut workers, &files, previous.as_ref(), provider, step);
			let interface = report.interface(&workers, provider).unwrap();
			assert!(interface.copied_params.is_empty());
			assert_eq!(
				interface.hash(&TypeStore::view(workers.types.global())),
				hash
			);
			assert!(!report.has_errors());
			assert_eq!(report.module(reader).unwrap().analyzed, step == 0);
			assert_eq!(report.module(main).unwrap().analyzed, step == 0);
			previous = Some(report);
		}
	}
}

#[test]
fn enclosing_type_keys_survive_provider_edits() {
	let provider = "library/Farm";
	let main = "application/main";
	let farm = "export type = {
	failure: Error?
	type Error = Errors { Empty }
	function read = (self): Integer => 1
}
";
	let shifted = format!("type Hidden = {{ value: Integer }}\n{farm}");
	let changed = shifted.replace("Integer => 1", "String => \"one\"");
	let mut files = vec![
		("library/Farm.fa".into(), farm.to_string()),
		("library/answer.fa".into(), "export = 42\n".into()),
		("library/other.fa".into(), "export = answer + 1\n".into()),
		(
			"application/main.fa".into(),
			"export function = () => console.log(library.Farm {}.read())\n".into(),
		),
	];
	let mut session = Session::new();
	session.types.syms.intern("perturb");
	let mut previous = None;
	let mut original = None;
	for (step, text) in [farm, &shifted, &changed, &shifted, farm]
		.into_iter()
		.enumerate()
	{
		files[0].1 = text.into();
		let report = recheck(&mut session, &files, previous.as_ref(), provider, step);
		assert!(!report.has_errors(), "{}", outputs(&session, &report));
		assert_eq!(
			report.module(main).unwrap().analyzed,
			matches!(step, 0 | 2 | 3)
		);
		assert_eq!(report.module("library/other").unwrap().analyzed, step == 0);
		let types = TypeStore::view(session.types.global());
		let interface = report.interface(&session, provider).unwrap();
		for path in ["Farm", "Farm.Error", "Farm.read", "Farm.read.self"] {
			let (&key, declaration) = interface
				.keys
				.iter()
				.find(|(key, _)| {
					let data = types.decl_key_data(**key);
					types
						.sym_list(data.names)
						.iter()
						.map(|&name| types.syms.resolve(name))
						.eq(path.split('.'))
				})
				.unwrap();
			let data = types.decl_key_data(key);
			assert_eq!(types.module_path(data.module), provider);
			assert_eq!(data.disambiguator, 0);
			assert_eq!(interface.node_of(key), Some(declaration.node));
			if path == "Farm.read" {
				let (first, node) = *original.get_or_insert((key, declaration.node));
				assert_eq!(first, key);
				assert_eq!(declaration.node == node, matches!(step, 0 | 4));
			}
		}
		previous = Some(report);
	}
}
