//! The object cache of development builds per unit (`units.rs`,
//! `facts.rs`): a unit's object is reused while its sources, the interfaces
//! it reads and the whole-program facts its lowering consulted are the
//! same. An edit that changes a fact rebuilds only the units that read it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use fa_analyzer::modules::CodebaseResolver;
use fa_codegen_llvm::{Options, SplitOptions, Target};

/// The files of the package: `counts` lowers maps of `Map<String, Int32>`
/// (it reads whether something keeps a reference into their values),
/// `double` has no map, `main` is given.
fn files(main: &str) -> Vec<(String, String)> {
	vec![
		(
			"package.fa".to_string(),
			"export = { name = \"cache\" }\n".to_string(),
		),
		(
			"library/counts.fa".to_string(),
			"export function = (): Int32 => {\n\tmutable counts = Map<String, Int32>.from([], capacity = 2)\n\tcounts[\"a\"] = 1\n\tcounts.get(\"a\") ?? 0\n}\n"
				.to_string(),
		),
		(
			"library/double.fa".to_string(),
			"export function = (x: Integer): Integer => x * 2\n".to_string(),
		),
		("application/main.fa".to_string(), main.to_string()),
	]
}

/// Builds the package per unit with the object cache; the modification
/// time of each cached object, by unit.
fn build(directory: &Path, main: &str) -> BTreeMap<String, SystemTime> {
	let files = files(main);
	build_files(directory, &files, &["counts", "double", "main"])
}

fn build_files(
	directory: &Path,
	files: &[(String, String)],
	names: &[&str],
) -> BTreeMap<String, SystemTime> {
	build_with_version(directory, files, names, None)
}

/// [`build_files`] with the objects keyed by another compiler version.
fn build_with_version(
	directory: &Path,
	files: &[(String, String)],
	names: &[&str],
	cache_version: Option<&'static str>,
) -> BTreeMap<String, SystemTime> {
	let mut session = fa_analyzer::session::Session::new();
	session.set_target(Target::Native.analysis_target());
	session.set_resolver(Box::new(CodebaseResolver::from_texts(files, None)));
	let run = fa_analyzer::pipeline::Options {
		entry: Some("application/main".to_string()),
		..fa_analyzer::pipeline::Options::default()
	};
	let cache = directory.join("objects");
	let split = SplitOptions {
		lto: false,
		cache: Some(cache.clone()),
		runtime_cache: Some(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fa-runtime")),
		cache_version,
		..SplitOptions::default()
	};
	let (report, outcome) = fa_codegen_llvm::compile_package(
		&mut session,
		&run,
		Target::Native,
		&Options {
			leak_check: true,
			..Options::default()
		},
		&split,
		&directory.join("main.objects"),
		&directory.join("main"),
		&fa_codegen_llvm::Libraries::default(),
	);
	assert!(
		matches!(outcome, fa_codegen_llvm::PackageOutcome::Built(_)),
		"{outcome:?}: {:?}",
		report
			.modules
			.iter()
			.flat_map(|module| module.diagnostics.iter().map(|d| d.message.clone()))
			.collect::<Vec<_>>()
	);
	let mut times = BTreeMap::new();
	for entry in std::fs::read_dir(&cache).unwrap().flatten() {
		let name = entry.file_name().to_string_lossy().to_string();
		if !name.ends_with(".o") {
			continue;
		}
		let unit = names
			.iter()
			.copied()
			.find(|unit| name.contains(unit))
			.unwrap_or("other");
		let modified = entry.metadata().unwrap().modified().unwrap();
		// the newest object of each unit
		let newest = times.entry(unit.to_string()).or_insert(modified);
		*newest = (*newest).max(modified);
	}
	times
}

/// The units whose newest object is newer than before.
fn rebuilt(
	before: &BTreeMap<String, SystemTime>,
	after: &BTreeMap<String, SystemTime>,
) -> Vec<String> {
	after
		.iter()
		.filter(|(unit, time)| before.get(*unit) != Some(time))
		.map(|(unit, _)| unit.clone())
		.collect()
}

#[test]
fn a_changed_fact_rebuilds_only_the_units_that_read_it() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fa-object-cache");
	let _ = std::fs::remove_dir_all(&directory);
	std::fs::create_dir_all(&directory).unwrap();
	let plain =
		"export function = () => {\n\tconsole.log(library.counts(), library.double(2))\n}\n";
	let first = build(&directory, plain);
	assert_eq!(
		first.keys().cloned().collect::<Vec<_>>(),
		["counts", "double", "main"]
	);
	// nothing changed: every object from the cache
	std::thread::sleep(std::time::Duration::from_millis(20));
	let again = build(&directory, plain);
	assert!(rebuilt(&first, &again).is_empty(), "{first:?} {again:?}");
	// `main` changes without changing a fact: `main` only
	let other =
		"export function = () => {\n\tconsole.log(library.double(2), library.counts())\n}\n";
	std::thread::sleep(std::time::Duration::from_millis(20));
	let edited = build(&directory, other);
	assert_eq!(rebuilt(&again, &edited), ["main"]);
	// `main` keeps a reference into maps of `Map<String, Int32>` (a lambda
	// reads one): the fact `counts` read changes, `double` stays cached
	let referencing = "export function = () => {\n\tmutable other = Map<String, Int32>.from([], capacity = 2)\n\tother[\"x\"] = 1\n\tconsole.log(library.counts(), library.double(2), [1].map((x) => (other.get(\"x\") ?? 0) + x))\n}\n";
	std::thread::sleep(std::time::Duration::from_millis(20));
	let referenced = build(&directory, referencing);
	assert_eq!(rebuilt(&edited, &referenced), ["counts", "main"]);
	// back: `main` from the cache (its source and facts as before), `counts`
	// built again (one object per unit's key: the latest facts' one)
	std::thread::sleep(std::time::Duration::from_millis(20));
	let back = build(&directory, other);
	assert_eq!(rebuilt(&referenced, &back), ["counts"]);
}

/// The version of the objects before the key equality of unions
/// (`fa.key_equal_box.<unit>`): an object it cached lacks that symbol.
const BEFORE_UNION_KEY_EQUALITY: &str = concat!(
	env!("CARGO_PKG_VERSION"),
	"-split-7-platform-1-effects-1-errors-1-regions-1-packed-capacity-1-frame-1-sync-payload-1-region-string-view-1-region-edges-1-inline-length-4-template-size-1-coroutine-decimal-1-frozen-ascii-2-array-capacities-1-strings-review-6-map-probes-3-key32-sentinel-3-map-headers-3-map-positive-probes-1-map-scalar64-1-map-generic-layout-2-unique-sections-1-reference-results-8-links-inline-merge-2-links-strings-merge-1-reference-views-1-array-extents-1-growing-bulk-cache-1-arithmetic-width-1"
);

#[test]
fn objects_of_an_earlier_compiler_are_never_reused() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fa-object-cache-upgrade");
	let _ = std::fs::remove_dir_all(&directory);
	std::fs::create_dir_all(&directory).unwrap();
	let names = ["counts", "double", "main"];
	let plain =
		files("export function = () => {\n\tconsole.log(library.counts(), library.double(2))\n}\n");
	let other =
		files("export function = () => {\n\tconsole.log(library.double(2), library.counts())\n}\n");
	// the cache the previous compiler filled: none of its objects is reused
	let earlier = build_with_version(&directory, &plain, &names, Some(BEFORE_UNION_KEY_EQUALITY));
	std::thread::sleep(std::time::Duration::from_millis(20));
	let upgraded = build_files(&directory, &plain, &names);
	assert_eq!(
		rebuilt(&earlier, &upgraded),
		names,
		"{earlier:?} {upgraded:?}"
	);
	// an earlier cache, then one unit edited: the others are not reused
	// either (an object of each compiler is never mixed in one program)
	let directory = directory.join("edited");
	std::fs::create_dir_all(&directory).unwrap();
	let earlier = build_with_version(&directory, &plain, &names, Some(BEFORE_UNION_KEY_EQUALITY));
	std::thread::sleep(std::time::Duration::from_millis(20));
	let edited = build_files(&directory, &other, &names);
	assert_eq!(rebuilt(&earlier, &edited), names, "{earlier:?} {edited:?}");
}

#[test]
fn a_remote_escape_invalidates_cached_region_builders() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fa-region-object-cache");
	let _ = std::fs::remove_dir_all(&directory);
	std::fs::create_dir_all(&directory).unwrap();
	let mut files: Vec<(String, String)> = [
		("package.fa", "export = { name = \"regionCache\" }"),
		("library/model.fa", "export namespace = { type Tree = Union { Leaf = { text: String }, Branch = { left: Tree, right: Tree } } }"),
		("library/build.fa", "export function = (depth: Integer): model.Tree => if depth == 0 { model.Tree.Leaf { text = \"leaf\" } } else { model.Tree.Branch { left = build(depth - 1), right = build(depth - 1) } }"),
		("library/count.fa", "export function = (tree: model.Tree): Integer => when tree is {\nmodel.Tree.Leaf => 1\nmodel.Tree.Branch as { left, right } => count(left) + count(right)\n}"),
		("library/double.fa", "export function = (value: Integer): Integer => value * 2"),
		("application/main.fa", "export function = () => {\nconsole.log(library.count(library.build(3)))\nconsole.log(library.double(2))\n}"),
	].into_iter().map(|(path, text)| (path.into(), text.into())).collect();
	let names = ["model", "build", "count", "double", "main", "escape"];
	let first = build_files(&directory, &files, &names);
	let run = |expected| {
		let output = std::process::Command::new(directory.join("main"))
			.output()
			.unwrap();
		assert!(output.status.success(), "{output:?}");
		assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
		assert!(output.stderr.is_empty(), "{output:?}");
	};
	run("8\n4\n");
	std::thread::sleep(std::time::Duration::from_millis(20));
	let again = build_files(&directory, &files, &names);
	assert!(rebuilt(&first, &again).is_empty());
	files.push((
		"library/escape.fa".into(),
		"export function = (tree: model.Tree): Integer => {\nlet box = { tree }\nwhen box.tree is {\nmodel.Tree.Leaf => 0\nmodel.Tree.Branch => 1\n}\n}".into(),
	));
	files.iter_mut().find(|(path, _)| path == "application/main.fa").unwrap().1 = "export function = () => {\nconsole.log(library.count(library.build(3)))\nconsole.log(library.double(2))\nconsole.log(library.escape(library.build(0)))\n}".into();
	std::thread::sleep(std::time::Duration::from_millis(20));
	let escaped = build_files(&directory, &files, &names);
	let changed = rebuilt(&again, &escaped);
	assert!(changed.iter().any(|unit| unit == "build"), "{changed:?}");
	assert!(!changed.iter().any(|unit| unit == "double"), "{changed:?}");
	run("8\n4\n0\n");
}

#[test]
fn a_remote_array_escape_invalidates_cached_child_region_builders() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fa-child-region-object-cache");
	let _ = std::fs::remove_dir_all(&directory);
	std::fs::create_dir_all(&directory).unwrap();
	let mut files: Vec<(String, String)> = [
		("package.fa", "export = { name = \"childRegionCache\" }"),
		("library/model.fa", "export namespace = { type Tree = Union { Leaf = { value: Integer }, List = { items: Array<Tree> } } }"),
		("library/build.fa", "export function = (depth: Integer): model.Tree => if depth == 0 { model.Tree.Leaf { value = 1 } } else {\nmutable items: Array<model.Tree> = []\nitems.push(build(depth - 1))\nitems.push(build(depth - 1))\nmodel.Tree.List { items }\n}"),
		("library/count.fa", "export function = (tree: model.Tree): Integer => when tree is {\nmodel.Tree.Leaf => 1\nmodel.Tree.List as { items } => {\nmutable total = 0\nfor item in items { total += count(item) }\ntotal\n}\n}"),
		("library/double.fa", "export function = (value: Integer): Integer => value * 2"),
		("application/main.fa", "export function = () => {\nlet roots: Array<library.model.Tree> = [library.build(3), library.build(1)]\nmutable total = 0\nfor root in roots { total += library.count(root) }\nconsole.log(total)\nconsole.log(library.double(2))\n}"),
	].into_iter().map(|(path, text)| (path.into(), text.into())).collect();
	let names = ["model", "build", "count", "double", "main", "escape"];
	let first = build_files(&directory, &files, &names);
	// An exported recursive builder keeps its arena body as a private
	// symbol in the cached object. This verifies physical activation, not
	// merely the consultation of a positive frontend claim.
	let builder_has_arena = |times: &BTreeMap<String, SystemTime>| {
		std::fs::read_dir(directory.join("objects"))
			.unwrap()
			.flatten()
			.any(|entry| {
				let name = entry.file_name().to_string_lossy().to_string();
				name.ends_with(".o")
					&& name.contains("build")
					&& entry.metadata().unwrap().modified().unwrap() == times["build"]
					&& {
						let object = std::fs::read(entry.path()).unwrap();
						object
							.windows(b".arena".len())
							.any(|window| window == b".arena")
							&& object
								.windows(b"fa_array_init_region_local".len())
								.any(|window| window == b"fa_array_init_region_local")
					}
			})
	};
	assert!(builder_has_arena(&first));
	let run = |expected| {
		let output = std::process::Command::new(directory.join("main"))
			.output()
			.unwrap();
		assert!(output.status.success(), "{output:?}");
		assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
		assert!(output.stderr.is_empty(), "{output:?}");
	};
	run("10\n4\n");
	std::thread::sleep(std::time::Duration::from_millis(20));
	let again = build_files(&directory, &files, &names);
	assert!(rebuilt(&first, &again).is_empty());
	files.push((
		"library/escape.fa".into(),
		"export function = (): Array<model.Tree> => [build(0)]".into(),
	));
	let main = &mut files
		.iter_mut()
		.find(|(path, _)| path == "application/main.fa")
		.unwrap()
		.1;
	let end = main.rfind("\n}").unwrap();
	main.insert_str(
		end,
		"\nlet escaped = library.escape()\nconsole.log(escaped.length)",
	);
	let escaped = build_files(&directory, &files, &names);
	let changed = rebuilt(&again, &escaped);
	assert!(changed.iter().any(|unit| unit == "build"), "{changed:?}");
	assert!(!changed.iter().any(|unit| unit == "double"), "{changed:?}");
	assert!(!builder_has_arena(&escaped));
	run("10\n4\n1\n");
}

#[test]
fn a_private_region_type_is_known_by_the_global_box_helpers() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let directory =
		PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fa-private-region-object-cache");
	let _ = std::fs::remove_dir_all(&directory);
	std::fs::create_dir_all(&directory).unwrap();
	let files: Vec<(String, String)> = [
		("package.fa", "export = { name = \"privateRegion\" }"),
		("library/work.fa", "type Tree = Union { Leaf = { value: Integer }, List = { items: Array<Tree> } }\nfunction build = (depth: Integer): Tree => if depth == 0 { Tree.Leaf { value = 1 } } else {\nmutable items: Array<Tree> = []\nitems.push(build(depth - 1))\nitems.push(build(depth - 1))\nTree.List { items }\n}\nfunction count = (tree: Tree): Integer => when tree is {\nTree.Leaf => 1\nTree.List as { items } => {\nmutable total = 0\nfor item in items { total += count(item) }\ntotal\n}\n}\nexport function = (depth: Integer): Integer => count(build(depth))\n"),
		("application/main.fa", "export function = () => console.log(library.work(3))"),
	].into_iter().map(|(path, text)| (path.into(), text.into())).collect();
	build_files(&directory, &files, &["work", "main"]);
	let active = std::fs::read_dir(directory.join("objects"))
		.unwrap()
		.flatten()
		.any(|entry| {
			let name = entry.file_name().to_string_lossy().to_string();
			name.ends_with(".o")
				&& name.contains("work")
				&& std::fs::read(entry.path())
					.unwrap()
					.windows(b".arena".len())
					.any(|window| window == b".arena")
		});
	assert!(active, "the private builder must actually use its region");
	let output = std::process::Command::new(directory.join("main"))
		.output()
		.unwrap();
	assert!(output.status.success(), "{output:?}");
	assert_eq!(String::from_utf8_lossy(&output.stdout), "8\n");
	assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn a_remote_capacity_read_invalidates_a_consulted_fact() {
	use fa_codegen_llvm::facts::{FactLog, ProgramFacts, ROOT_REGIONS};

	let mut files: Vec<(String, String)> = [
		("package.fa", "export = { name = \"capacityCache\" }"),
		("library/model.fa", "export namespace = { type Tree = Union { Leaf = { value: Integer }, List = { items: Array<Tree> } } }"),
		("library/build.fa", "export function = (depth: Integer): model.Tree => { if depth == 0 { return model.Tree.Leaf { value = 1 } }\nmutable items: Array<model.Tree> = []\nitems.push(build(depth - 1))\nmodel.Tree.List { items } }"),
		("library/read.fa", "export function = (tree: model.Tree): Integer => when tree is { model.Tree.Leaf => 1, model.Tree.List as { items } => items.length }"),
		("application/main.fa", "export function = () => console.log(library.read(library.build(3)))"),
	].into_iter().map(|(path, text)| (path.into(), text.into())).collect();
	let analyze = |files: &[(String, String)]| {
		let mut session = fa_analyzer::session::Session::new();
		session.set_resolver(Box::new(CodebaseResolver::from_texts(files, None)));
		let program = session.analyze_package(Some("application/main"));
		assert!(program.files.iter().all(|&file| {
			session
				.diagnostics(file)
				.iter()
				.all(|diagnostic| diagnostic.severity != fa_analyzer::Severity::Error)
		}));
		let mut facts = ProgramFacts::of_unit(&session, &program.files);
		facts.finish();
		facts
	};
	let unobserved = analyze(&files);
	let key = unobserved
		.set(ROOT_REGIONS)
		.unwrap()
		.iter()
		.find(|key| key.starts_with("capacity-unobserved\u{1f}"))
		.unwrap();
	let log = FactLog::default();
	assert!(unobserved.consulted(ROOT_REGIONS, Some(&log)).contains(key));
	let cached = log.to_text();
	assert!(FactLog::still_holds(&cached, Some(&unobserved)));
	let (_, reader) = files
		.iter_mut()
		.find(|(path, _)| path == "library/read.fa")
		.unwrap();
	*reader = reader.replace("items.length", "items.capacity");
	let observed = analyze(&files);
	assert!(!FactLog::still_holds(&cached, Some(&observed)));
	let log = FactLog::default();
	assert!(!observed.consulted(ROOT_REGIONS, Some(&log)).contains(key));
	assert!(!FactLog::still_holds(&log.to_text(), Some(&unobserved)));
	// Other proof answers remain reusable: the capacity observer does not
	// change the root's ownership and does not invalidate unrelated facts.
	let log = FactLog::default();
	for key in unobserved
		.set(ROOT_REGIONS)
		.unwrap()
		.iter()
		.filter(|key| !key.starts_with("capacity-unobserved\u{1f}"))
	{
		assert!(unobserved.consulted(ROOT_REGIONS, Some(&log)).contains(key));
	}
	assert!(FactLog::still_holds(&log.to_text(), Some(&observed)));
}

#[test]
fn a_remote_observer_rebuilds_exact_array_field_reservations() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let directory =
		PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fa-array-field-capacity-object-cache");
	let _ = std::fs::remove_dir_all(&directory);
	std::fs::create_dir_all(&directory).unwrap();
	let mut files: Vec<(String, String)> = [
		("package.fa", "export = { name = \"fieldCapacityCache\" }"),
		("library/model.fa", "export namespace = { type Bucket = { items: Array<Integer> } }"),
		("library/build.fa", "export function = (count: Integer): model.Bucket => { mutable bucket = model.Bucket { items = [] }\nfor index in 0..count { bucket.items.push(index) }\nbucket }"),
		("library/read.fa", "export function = (bucket: model.Bucket): Integer => bucket.items.length"),
		("library/double.fa", "export function = (value: Integer): Integer => value * 2"),
		("application/main.fa", "export function = () => { console.log(library.read(library.build(3)))\nconsole.log(library.double(2)) }"),
	].into_iter().map(|(path, text)| (path.into(), text.into())).collect();
	let names = ["model", "build", "read", "double", "main"];
	let run = |expected| {
		let output = std::process::Command::new(directory.join("main"))
			.output()
			.unwrap();
		assert!(output.status.success(), "{output:?}");
		assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
		assert!(output.stderr.is_empty(), "{output:?}");
	};
	let first = build_files(&directory, &files, &names);
	run("3\n4\n");
	let exact = std::fs::read_dir(directory.join("objects"))
		.unwrap()
		.flatten()
		.any(|entry| {
			let name = entry.file_name().to_string_lossy().into_owned();
			name.ends_with(".o")
				&& name.contains("build")
				&& std::fs::read(entry.path())
					.unwrap()
					.windows(b"fa_array_reserve".len())
					.any(|window| window == b"fa_array_reserve")
		});
	assert!(exact, "the builder must actually use exact reservation");
	std::thread::sleep(std::time::Duration::from_millis(20));
	let again = build_files(&directory, &files, &names);
	assert!(rebuilt(&first, &again).is_empty());
	let (_, reader) = files
		.iter_mut()
		.find(|(path, _)| path == "library/read.fa")
		.unwrap();
	*reader = reader.replace("items.length", "items.capacity");
	std::thread::sleep(std::time::Duration::from_millis(20));
	let observed = build_files(&directory, &files, &names);
	let changed = rebuilt(&again, &observed);
	assert!(changed.iter().any(|unit| unit == "build"), "{changed:?}");
	assert!(!changed.iter().any(|unit| unit == "double"), "{changed:?}");
	// A stale exact reservation would expose 3 through the new reader.
	run("4\n4\n");
}

#[test]
fn a_remote_capacity_read_rebuilds_compact_array_payloads() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let directory =
		PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fa-region-capacity-object-cache");
	let _ = std::fs::remove_dir_all(&directory);
	std::fs::create_dir_all(&directory).unwrap();
	let mut files: Vec<(String, String)> = [
		("package.fa", "export = { name = \"capacityCache\" }"),
		("library/model.fa", "export namespace = { type Tree = Union { Leaf = { value: Integer }, List = { items: Array<Tree> } } }"),
		("library/build.fa", "export function = (depth: Integer): model.Tree => { if depth == 0 { return model.Tree.Leaf { value = 1 } }\nmutable items: Array<model.Tree> = []\nitems.push(build(depth - 1))\nitems.push(build(depth - 1))\nmodel.Tree.List { items } }"),
		("library/read.fa", "export function = (tree: model.Tree): Integer => when tree is { model.Tree.Leaf => 0, model.Tree.List as { items } => items.length }"),
		("library/double.fa", "export function = (value: Integer): Integer => value * 2"),
		("application/main.fa", "export function = () => {\nconsole.log(library.read(library.build(1)))\nconsole.log(library.double(2))\n}"),
	].into_iter().map(|(path, text)| (path.into(), text.into())).collect();
	let names = ["model", "build", "read", "double", "main"];
	let run = |expected| {
		let output = std::process::Command::new(directory.join("main"))
			.output()
			.unwrap();
		assert!(output.status.success(), "{output:?}");
		assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
		assert!(output.stderr.is_empty(), "{output:?}");
	};
	let first = build_files(&directory, &files, &names);
	run("2\n4\n");
	std::thread::sleep(std::time::Duration::from_millis(20));
	let again = build_files(&directory, &files, &names);
	assert!(rebuilt(&first, &again).is_empty());
	let (_, reader) = files
		.iter_mut()
		.find(|(path, _)| path == "library/read.fa")
		.unwrap();
	*reader = reader.replace("items.length", "items.capacity");
	std::thread::sleep(std::time::Duration::from_millis(20));
	let observed = build_files(&directory, &files, &names);
	let changed = rebuilt(&again, &observed);
	assert!(changed.iter().any(|unit| unit == "build"), "{changed:?}");
	assert!(!changed.iter().any(|unit| unit == "double"), "{changed:?}");
	// The reader now observes the growth capacity of the builder's original
	// two-element buffer. Reusing its old, compacted payload would print 2.
	run("4\n4\n");
}

#[test]
fn remote_array_and_opaque_uses_invalidate_exact_extents() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fa-array-extent-cache");
	let _ = std::fs::remove_dir_all(&directory);
	std::fs::create_dir_all(&directory).unwrap();
	let mut files: Vec<(String, String)> = [
		("package.fa", "export = { name = \"extentCache\" }"),
		("library/model.fa", "export namespace = { type Cell = { value: Float } }"),
		("library/shape.fa", "function extent = (items: Array<model.Cell>): Integer => items.length\nexport function = (): Integer => { mutable items: Array<model.Cell> = [{ value = 1.0 }, { value = 2.0 }, { value = 3.0 }, { value = 4.0 }, { value = 5.0 }]\nfor item in items { item.value += 0.25 }\nitems.reserve(100)\nextent(items) }"),
		("library/probe.fa", "export function = (): Integer => 0"),
		("application/main.fa", "export function = () => console.log(library.shape() + library.probe())"),
	].into_iter().map(|(path, source)| (path.into(), source.into())).collect();
	let names = ["model", "shape", "probe", "main"];
	let run = |expected: &str| {
		let output = std::process::Command::new(directory.join("main"))
			.output()
			.unwrap();
		assert!(output.status.success(), "{output:?}");
		assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
		assert!(output.stderr.is_empty(), "{output:?}");
	};
	let first = build_files(&directory, &files, &names);
	run("5\n");
	let consulted = std::fs::read_dir(directory.join("objects"))
		.unwrap()
		.flatten()
		.filter(|entry| {
			let name = entry.file_name().to_string_lossy().into_owned();
			name.contains("shape") && name.ends_with(".facts")
		})
		.map(|entry| std::fs::read_to_string(entry.path()).unwrap())
		.collect::<String>();
	assert!(
		consulted.contains("proofs.claims\topaque\t0\n"),
		"{consulted}"
	);
	assert!(
		consulted
			.lines()
			.any(|line| line.starts_with("proofs.claims\ti\u{1f}array:") && line.ends_with("\t0")),
		"{consulted}"
	);
	let again = build_files(&directory, &files, &names);
	assert!(rebuilt(&first, &again).is_empty());
	let mut baseline = again;
	for (probe, expected) in [
		(
			"export function = (): Integer => { let items: Array<model.Cell> = []\nitems.length }",
			"5\n",
		),
		(
			"export function = (): Integer => { let parsed: Integer = std.json.Json.parse(\"1\") catch _error => 0\nparsed }",
			"6\n",
		),
	] {
		std::thread::sleep(std::time::Duration::from_millis(20));
		files
			.iter_mut()
			.find(|(path, _)| path == "library/probe.fa")
			.unwrap()
			.1 = probe.into();
		let changed = build_files(&directory, &files, &names);
		assert!(
			rebuilt(&baseline, &changed).contains(&"shape".to_string()),
			"{changed:?}"
		);
		run(expected);
		std::thread::sleep(std::time::Duration::from_millis(20));
		files
			.iter_mut()
			.find(|(path, _)| path == "library/probe.fa")
			.unwrap()
			.1 = "export function = (): Integer => 0".into();
		let restored = build_files(&directory, &files, &names);
		assert!(rebuilt(&changed, &restored).contains(&"shape".to_string()));
		run("5\n");
		baseline = restored;
	}
}

#[path = "../fingerprint.rs"]
mod fingerprint;

/// Copies the files of a fingerprint into `root`, laid out as in the
/// repository.
fn copy_backend(root: &Path) {
	fn copy(from: &Path, to: &Path) {
		if from.is_dir() {
			for entry in std::fs::read_dir(from).unwrap() {
				let entry = entry.unwrap();
				copy(&entry.path(), &to.join(entry.file_name()));
			}
		} else {
			std::fs::create_dir_all(to.parent().unwrap()).unwrap();
			std::fs::copy(from, to).unwrap();
		}
	}
	let _ = std::fs::remove_dir_all(root.join("../.."));
	for path in fingerprint::BACKEND.split_whitespace() {
		copy(
			&Path::new(env!("CARGO_MANIFEST_DIR")).join(path),
			&root.join(path),
		);
	}
}

/// The cache of whole modules is keyed by the code that turns a module into
/// an object (`build.rs`): an edit of the lowering keeps its objects (the
/// module's bitcode is in its key), an edit of the optimizer doesn't; the
/// caches of units and of the runtime miss after any edit of the backend.
#[test]
fn only_an_edit_of_the_emission_changes_whole_module_keys() {
	let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fingerprint/packages/codegen-llvm");
	copy_backend(&root);
	let fingerprints = || {
		(
			fingerprint::fingerprint(&root, fingerprint::BACKEND),
			fingerprint::fingerprint(&root, fingerprint::EMISSION),
		)
	};
	let (backend, emission) = fingerprints();
	assert_eq!(format!("{backend:016x}"), env!("FA_BACKEND_FINGERPRINT"));
	assert_eq!(format!("{emission:016x}"), env!("FA_EMISSION_FINGERPRINT"));
	let append = |file: &str| {
		let path = root.join(file);
		let mut text = std::fs::read_to_string(&path).unwrap();
		text.push_str("// an edit\n");
		std::fs::write(&path, text).unwrap();
	};
	append("src/lower/arrays.rs");
	let (lowered, same_emission) = fingerprints();
	assert_ne!(lowered, backend);
	assert_eq!(same_emission, emission);
	append("src/optimize.rs");
	let (optimized, edited_emission) = fingerprints();
	assert_ne!(optimized, lowered);
	assert_ne!(edited_emission, emission);
	append("../native-api/src/options.rs");
	let (options, options_emission) = fingerprints();
	assert_ne!(options, optimized);
	assert_ne!(options_emission, edited_emission);
	append("../native-api/src/artifact.rs");
	let (artifact, artifact_emission) = fingerprints();
	assert_ne!(artifact, options);
	assert_eq!(artifact_emission, options_emission);
	std::fs::remove_dir_all(root.join("../..")).unwrap();
}

/// The object cache of whole modules (`compile.rs`, `Options::object_cache`):
/// a module handed to LLVM as in an earlier compilation takes its object
/// from the cache instead of being optimized and emitted again.
mod whole_modules {
	use std::path::{Path, PathBuf};

	use fa_codegen_llvm::{Artifact, OptLevel, Options, Target, compile_file};

	const PROGRAM: &str = "mutable total = 0\nfor index in 0..10 {\n\ttotal += index\n}\nconsole.log(\"total: {total}\")\n";

	/// A fresh folder for a test: its program and its cache.
	fn folder(test: &str) -> PathBuf {
		let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
			.join("whole-module-cache")
			.join(test);
		let _ = std::fs::remove_dir_all(&folder);
		std::fs::create_dir_all(&folder).unwrap();
		folder
	}

	fn options(folder: &Path) -> Options {
		let cache: &'static Path = Box::leak(folder.join("objects").into_boxed_path());
		Options {
			leak_check: true,
			object_cache: Some(cache),
			..Options::default()
		}
	}

	/// Compiles `source`, always written at `folder/main.fa` (its path is in
	/// the module), into `folder/<output>`.
	fn build(
		folder: &Path,
		source: &str,
		target: Target,
		options: &Options,
		output: &str,
	) -> Artifact {
		let path = folder.join("main.fa");
		std::fs::write(&path, source).unwrap();
		compile_file(&path, target, options, &folder.join(output)).expect("it compiles")
	}

	fn printed(artifact: &Artifact) -> String {
		let output = fa_codegen_llvm::run(artifact, &[]).unwrap();
		assert!(output.status.success(), "{output:?}");
		String::from_utf8(output.stdout).unwrap()
	}

	/// The entries of the cache, with their bytes.
	fn entries(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
		let mut entries: Vec<_> = std::fs::read_dir(folder.join("objects"))
			.unwrap()
			.flatten()
			.map(|entry| (entry.path(), std::fs::read(entry.path()).unwrap()))
			.collect();
		entries.sort();
		entries
	}

	#[test]
	fn a_second_compilation_takes_the_object_from_the_cache() {
		if !fa_codegen_llvm::llvm_available() {
			eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
			return;
		}
		for target in [Target::Native, Target::Wasm] {
			let folder = folder(&format!("hit-{}", target.name()));
			let options = options(&folder);
			let first = build(&folder, PROGRAM, target, &options, "first");
			assert!(!first.timings.cached, "an empty cache is a miss");
			assert_eq!(entries(&folder).len(), 1);
			let second = build(&folder, PROGRAM, target, &options, "second");
			assert!(second.timings.cached, "the same module is a hit");
			assert_eq!(
				second.timings.optimize,
				std::time::Duration::ZERO,
				"a hit runs no pass"
			);
			assert_eq!(
				std::fs::read(&first.output).unwrap(),
				std::fs::read(&second.output).unwrap(),
				"a hit links the same {} artifact",
				target.name()
			);
			assert_eq!(printed(&first), "total: 45\n");
			assert_eq!(printed(&second), "total: 45\n");
			// without the cache, the same artifact
			let uncached = Options {
				object_cache: None,
				..options
			};
			let third = build(&folder, PROGRAM, target, &uncached, "third");
			assert!(!third.timings.cached);
			assert_eq!(
				std::fs::read(&first.output).unwrap(),
				std::fs::read(&third.output).unwrap()
			);
		}
	}

	#[test]
	fn a_change_of_any_part_of_the_key_is_a_miss() {
		if !fa_codegen_llvm::llvm_available() {
			eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
			return;
		}
		let folder = folder("key");
		let options = options(&folder);
		assert!(
			!build(&folder, PROGRAM, Target::Native, &options, "base")
				.timings
				.cached
		);
		let changes: [(&str, &str, Target, Options); 6] = [
			(
				"source",
				&PROGRAM.replace("10", "11"),
				Target::Native,
				options,
			),
			("target", PROGRAM, Target::NativeFreestanding, options),
			(
				"optimization level",
				PROGRAM,
				Target::Native,
				Options {
					opt_level: OptLevel::O0,
					..options
				},
			),
			(
				"size",
				PROGRAM,
				Target::Native,
				Options {
					size: true,
					..options
				},
			),
			(
				"overflow checks",
				PROGRAM,
				Target::Native,
				Options {
					overflow_checks: false,
					..options
				},
			),
			(
				"leak check",
				PROGRAM,
				Target::Native,
				Options {
					leak_check: false,
					..options
				},
			),
		];
		for (index, (part, source, target, changed)) in changes.iter().enumerate() {
			let artifact = build(
				&folder,
				source,
				*target,
				changed,
				&format!("change-{index}"),
			);
			assert!(!artifact.timings.cached, "a change of the {part} is a miss");
		}
		assert_eq!(entries(&folder).len(), 7, "one entry per key");
		let again = build(&folder, PROGRAM, Target::Native, &options, "again");
		assert!(again.timings.cached, "the first entry is still there");
	}

	#[test]
	fn a_corrupted_or_truncated_entry_is_a_miss() {
		if !fa_codegen_llvm::llvm_available() {
			eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
			return;
		}
		let folder = folder("corrupted");
		let options = options(&folder);
		let first = build(&folder, PROGRAM, Target::Native, &options, "first");
		let expected = std::fs::read(&first.output).unwrap();
		let (path, bytes) = entries(&folder).remove(0);
		let middle = bytes.len() / 2;
		let mut flipped = bytes.clone();
		flipped[middle] ^= 0x40;
		let damages = [
			("truncated", bytes[..middle].to_vec()),
			("one flipped byte", flipped),
			("empty", Vec::new()),
		];
		for (index, (damage, damaged)) in damages.into_iter().enumerate() {
			std::fs::write(&path, damaged).unwrap();
			let artifact = build(
				&folder,
				PROGRAM,
				Target::Native,
				&options,
				&format!("damaged-{index}"),
			);
			assert!(!artifact.timings.cached, "a {damage} entry is a miss");
			assert_eq!(std::fs::read(&artifact.output).unwrap(), expected);
			assert_eq!(printed(&artifact), "total: 45\n");
			assert_eq!(
				std::fs::read(&path).unwrap(),
				bytes,
				"the miss writes the entry again"
			);
		}
		let leftovers: Vec<_> = entries(&folder).into_iter().map(|(path, _)| path).collect();
		assert_eq!(leftovers, [path], "no temporary file is left");
	}

	#[test]
	fn the_optimized_ir_is_never_taken_from_the_cache() {
		if !fa_codegen_llvm::llvm_available() {
			eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
			return;
		}
		let folder = folder("emit-ir");
		let options = options(&folder);
		build(&folder, PROGRAM, Target::Native, &options, "first");
		let with_ir = Options {
			emit_ir: true,
			..options
		};
		let artifact = build(&folder, PROGRAM, Target::Native, &with_ir, "second");
		assert!(!artifact.timings.cached);
		assert!(artifact.ir.is_some_and(|ir| ir.is_file()));
	}
}
