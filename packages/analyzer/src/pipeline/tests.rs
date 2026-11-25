//! The scheduler of the pipeline: its units, their priorities and order,
//! what a run publishes and reports.

use std::sync::Mutex;

use super::*;
use crate::CodebaseResolver;

/// The units of a graph as their sorted modules.
fn modules_of(units: &[UnitNode]) -> Vec<Vec<usize>> {
	units.iter().map(|unit| unit.modules.clone()).collect()
}

#[test]
fn a_cycle_is_one_unit_after_its_dependencies() {
	// 0 reads 1, 1 reads 0 (a cycle), 2 reads 0, 3 reads nothing
	let edges = vec![vec![1], vec![0], vec![0], vec![]];
	let units = units_of(&edges, &[1, 1, 1, 1]);
	assert_eq!(modules_of(&units), vec![vec![0, 1], vec![2], vec![3]]);
	assert_eq!(units[1].dependencies, vec![0]);
	assert_eq!(units[0].dependents, vec![1]);
	assert!(units[0].dependencies.is_empty());
	assert!(units[2].dependencies.is_empty() && units[2].dependents.is_empty());
}

#[test]
fn the_critical_chain_is_the_longest_chain_of_dependents() {
	// 1 reads 0, 2 reads 1, 3 reads 0; 4 alone
	let edges = vec![vec![], vec![0], vec![1], vec![0], vec![]];
	let units = units_of(&edges, &[10, 100, 5, 50, 60]);
	let critical = |module: usize| {
		units
			.iter()
			.find(|unit| unit.modules == [module])
			.unwrap()
			.critical
	};
	assert_eq!(critical(2), 5);
	assert_eq!(critical(1), 105);
	assert_eq!(critical(3), 50);
	// through 1 and 2 (105), not 3 (50)
	assert_eq!(critical(0), 115);
	assert_eq!(critical(4), 60);
}

#[test]
fn ready_units_come_by_critical_chain_then_order() {
	let mut ready = BinaryHeap::new();
	for (critical, order, unit) in [(5, 1, 0), (90, 3, 1), (90, 2, 2), (40, 0, 3)] {
		ready.push(Ready {
			critical,
			order: std::cmp::Reverse(order),
			unit,
		});
	}
	let popped: Vec<usize> = std::iter::from_fn(|| ready.pop().map(|ready| ready.unit)).collect();
	assert_eq!(popped, vec![2, 1, 3, 0]);
}

/// A package: a chain of large files `library/z1` ← `z2` ← `z3`, and a
/// small lone file `library/a0` (first in path order).
fn chain_package() -> Vec<(String, String)> {
	let padding: String = (0..40)
		.map(|index| format!("\tfunction f{index} = (x: Integer): Integer => x + {index}\n"))
		.collect();
	let file = |reads: Option<&str>| {
		let call = reads.map_or_else(|| "0".to_string(), |other| format!("{other}.f1(x)"));
		format!(
			"export namespace = {{\n{padding}\tfunction g = (x: Integer): Integer => {call}\n}}\n"
		)
	};
	vec![
		(
			"package.fa".to_string(),
			"export = {\n\tname = \"p\"\n\tversion = \"0.1.0\"\n}\n".to_string(),
		),
		(
			"library/a0.fa".to_string(),
			"export namespace = {\n\tfunction one = (): Integer => 1\n}\n".to_string(),
		),
		("library/z1.fa".to_string(), file(None)),
		("library/z2.fa".to_string(), file(Some("z1"))),
		("library/z3.fa".to_string(), file(Some("z2"))),
	]
}

/// Records the modules of the units, in the order they are analyzed.
struct Order(Mutex<Vec<String>>);

impl UnitSink for Order {
	fn unit(&self, session: &mut Session, files: &[FileId]) {
		let mut order = self.0.lock().unwrap();
		order.extend(files.iter().map(|&file| session.module(file).to_string()));
	}
}

fn run(files: &[(String, String)], threads: usize, seed: u64) -> (Session, Report, Vec<String>) {
	let mut session = Session::new();
	session.set_resolver(Box::new(CodebaseResolver::from_texts(files, None)));
	let options = Options {
		threads: Some(threads),
		seed,
		measure: true,
		..Options::default()
	};
	let order = Order(Mutex::new(Vec::new()));
	let report = analyze_package(&mut session, &options, None, &order);
	(session, report, order.0.into_inner().unwrap())
}

#[test]
fn one_thread_runs_the_longest_chain_first() {
	for seed in [0, 3, 99] {
		let (_, _, order) = run(&chain_package(), 1, seed);
		assert_eq!(
			order,
			["library/z1", "library/z2", "library/z3", "library/a0"],
			"seed {seed}"
		);
	}
}

#[test]
fn imported_generic_shared_handles_keep_their_array_payload() {
	let files = vec![
		("library/holder.fa".to_string(), "use { Mutex } = std.concurrency\nexport function = <Item>(_value: Item): Mutex<Item | none> => Mutex<Item | none> { value = none }\n".to_string()),
		("library/forward.fa".to_string(), "use { Mutex } = std.concurrency\nexport function = <Element>(value: Element): Mutex<Element | none> => holder(value)\n".to_string()),
		("application/main.fa".to_string(), "export function = () => { let cell = library.forward([1,2,3])\nlet guard = cell.tryLock()\nconsole.log(guard?.value?.length ?? 0) }\n".to_string()),
	];
	for (threads, seed) in [(1, 0), (2, 7), (2, 99)] {
		let (_, report, _) = run(&files, threads, seed);
		let errors: Vec<_> = report
			.modules
			.iter()
			.flat_map(|module| module.diagnostics.iter())
			.filter(|diagnostic| diagnostic.severity == crate::Severity::Error)
			.map(|diagnostic| (&diagnostic.code.id, &diagnostic.message))
			.collect();
		assert!(
			errors.is_empty(),
			"threads={threads}, seed={seed}: {errors:?}"
		);
	}
}

#[test]
fn a_run_publishes_every_interface_and_reports_in_path_order() {
	let (session, report, order) = run(&chain_package(), 4, 0);
	let modules: Vec<&str> = report
		.modules
		.iter()
		.map(|module| module.module.as_str())
		.collect();
	assert_eq!(
		modules,
		["library/a0", "library/z1", "library/z2", "library/z3"]
	);
	assert_eq!(order.len(), 4);
	for module in &report.modules {
		assert!(
			module.analyzed
				&& module
					.diagnostics
					.iter()
					.all(|diagnostic| diagnostic.code.id == "W-DECL-2"),
			"{module:?}"
		);
		assert!(report.interface(&session, &module.module).is_some());
	}
	let stats = &report.stats;
	assert_eq!((stats.units, stats.threads), (4, 4));
	assert!(stats.busy >= stats.analysis && stats.analysis > Duration::ZERO);
	if cfg!(target_os = "linux") {
		assert!(stats.scheduled.is_some());
	}
}

#[test]
fn the_report_is_the_same_whatever_the_threads_and_seed() {
	let render = |report: &Report| -> Vec<String> {
		report
			.modules
			.iter()
			.flat_map(|module| {
				module
					.diagnostics
					.iter()
					.map(|diagnostic| format!("{} {}", module.module, diagnostic.message))
			})
			.collect()
	};
	let mut files = chain_package();
	// errors, and a cycle
	files.push((
		"library/b1.fa".to_string(),
		"export namespace = {\n\tfunction f = (x: Integer): Integer => b2.f(x) + missing\n}\n"
			.to_string(),
	));
	files.push((
		"library/b2.fa".to_string(),
		"export namespace = {\n\tfunction f = (x: Integer): Integer => if x > 0 { b1.f(x - 1) } else { \"no\" }\n}\n"
			.to_string(),
	));
	let (_, expected, _) = run(&files, 1, 0);
	assert!(!render(&expected).is_empty());
	assert_eq!(expected.stats.largest.1, 2, "the cycle is one unit");
	for threads in [2, 8] {
		for seed in [0, 5, 77] {
			let (_, found, _) = run(&files, threads, seed);
			assert_eq!(
				render(&expected),
				render(&found),
				"{threads} threads, seed {seed}"
			);
			assert_eq!(expected.init_order, found.init_order);
		}
	}
}

#[test]
fn the_origins_of_a_type_are_kept_sorted_once_each() {
	let origins = Origins::default();
	let ty = TypeId(77);
	let order = |a: DeclKey, b: DeclKey| a.0.cmp(&b.0);
	origins.add(ty, &[DeclKey(5), DeclKey(1)], order);
	origins.add(ty, &[DeclKey(3), DeclKey(5)], order);
	let found: Vec<u32> = origins.get(ty).unwrap().iter().map(|key| key.0).collect();
	assert_eq!(found, vec![1, 3, 5]);
	assert!(origins.get(TypeId(78)).is_none());
	let copy = origins.snapshot();
	assert_eq!(copy.get(ty).unwrap().len(), 3);
}

/// Wraps a resolver and optionally returns `None` on any read of a module after the first.
struct CountingResolver {
	inner: CodebaseResolver,
	drop_second_read: bool,
	reads: Mutex<FxHashMap<String, usize>>,
}

impl CountingResolver {
	fn new(files: &[(String, String)], drop_second_read: bool) -> Self {
		Self {
			inner: CodebaseResolver::from_texts(files, None),
			drop_second_read,
			reads: Mutex::new(FxHashMap::default()),
		}
	}
}

impl crate::modules::ModuleResolver for CountingResolver {
	fn role(&self, module: &str) -> FileRole {
		self.inner.role(module)
	}

	fn name(&self, module: &str) -> Option<String> {
		self.inner.name(module)
	}

	fn lookup(&self, from: &str, name: &str) -> Option<crate::modules::ModuleEntry> {
		self.inner.lookup(from, name)
	}

	fn member(&self, folder: &str, name: &str) -> Option<crate::modules::ModuleEntry> {
		self.inner.member(folder, name)
	}

	fn source(&self, module: &str) -> Option<Arc<str>> {
		let mut reads = self.reads.lock().unwrap();
		let count = reads.entry(module.to_string()).or_insert(0);
		*count += 1;
		if self.drop_second_read && *count > 1 {
			return None;
		}
		self.inner.source(module)
	}

	fn path(&self, module: &str) -> String {
		self.inner.path(module)
	}

	fn modules(&self) -> Vec<String> {
		self.inner.modules()
	}
}

#[test]
fn parse_counts_separate_scan_cache_and_successful_reparses() {
	let source = "export namespace = {\n\tfunction one = (): Integer => 1\n}\n".to_string();
	let files = vec![
		(
			"package.fa".to_string(),
			"export = {\n\tname = \"p\"\n\tversion = \"0.1.0\"\n}\n".to_string(),
		),
		("library/first.fa".to_string(), source.clone()),
		("library/second.fa".to_string(), source.clone()),
	];
	let one_tree_bytes =
		parse_module(FileId::new(0), "library/first", Arc::from(source), None).tree_bytes();
	let options = Options {
		threads: Some(1),
		tree_budget: Some(one_tree_bytes),
		..Options::default()
	};

	// Budget holds exactly one tree: 2 scanned, 1 taken from cache, 1 parsed again.
	let mut session = Session::new();
	session.set_resolver(Box::new(CountingResolver::new(&files, false)));
	let report = analyze_package(&mut session, &options, None, &NoSink);
	assert_eq!(report.stats.scan_parsed, 2);
	assert_eq!(report.stats.trees_cached, 1);
	assert_eq!(report.stats.parsed_again, 1);
	assert_eq!(report.stats.tree_cache_bytes, one_tree_bytes);

	// When the second source read returns None, it is not counted as a reparse.
	let mut session = Session::new();
	session.set_resolver(Box::new(CountingResolver::new(&files, true)));
	let report = analyze_package(&mut session, &options, None, &NoSink);
	assert_eq!(report.stats.scan_parsed, 2);
	assert_eq!(report.stats.trees_cached, 1);
	assert_eq!(report.stats.parsed_again, 0);
	assert_eq!(report.stats.tree_cache_bytes, one_tree_bytes);
}
