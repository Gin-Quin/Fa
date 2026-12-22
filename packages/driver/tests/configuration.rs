use std::fs;
use std::path::PathBuf;

use fa_driver::Configuration;

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
	let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
	let _ = fs::remove_dir_all(&path);
	fs::create_dir_all(&path).unwrap();
	for (file, source) in files {
		let full = path.join(file);
		fs::create_dir_all(full.parent().unwrap()).unwrap();
		fs::write(full, source).unwrap();
	}
	path
}

#[test]
fn computed_configuration_merges_written_fields_and_bun_overrides() {
	let root = project(
		"configuration",
		&[
			(
				"workspace.fa",
				r#"export = {
	build = { output = "builds", overflowChecks = false }
	test = { include = ["library/**/*.test.fa"], timeout = 60 }
	overrides = { bun = { entry = "application/cli.fa", test = { timeout = 90 } } }
}"#,
			),
			(
				"packages/tool/package.fa",
				r#"function platform = (): String => "bun"
export = {
	name = label
	targets = [platform()]
	entry = "application/server.fa"
	build = { minify = false }
	overrides = { bun = { build = { overflowChecks = true } } }
}"#,
			),
			("packages/tool/label.fa", "export = \"tool\"\n"),
		],
	);
	let config = Configuration::load(&root.join("packages/tool"), Some(&root)).unwrap();
	assert_eq!(config.name, "tool");
	assert_eq!(config.entry, "application/cli.fa");
	assert_eq!(config.output, "builds");
	assert_eq!(config.overflow_checks, Some(true));
	assert_eq!(config.include, ["library/**/*.test.fa"]);
	assert_eq!(config.timeout_ms, 90);
	assert_eq!(config.targets, ["bun"]);
}

#[test]
fn configuration_validates_nested_fields_targets_and_required_values() {
	let root = project("configuration-errors", &[]);
	for (text, code) in [
		("export = { version = \"1\" }", "STR001"),
		("export = { name = \"tool\", entry = none }", "E-TYPE-1"),
		(
			"export = { name = \"tool\", build = { cLibrary = { prefix = \"fa\" } } }",
			"STR001",
		),
		(
			"export = { name = \"tool\", target = [\"bun\"] }",
			"E-OBJ-1",
		),
		(
			"export = { name = \"tool\", targets = [\"bad\"] }",
			"E-TYPE-1",
		),
		(
			"export = { name = \"tool\", build = { output = 7 } }",
			"E-TYPE-1",
		),
		(
			"export = { name = \"tool\", test = { timeout = 0 } }",
			"E-TYPE-1",
		),
		(
			"export = { name = \"tool\", overrides = { bun = { unknown = true } } }",
			"E-OBJ-1",
		),
		("let name = \"tool\"", "MOD005"),
	] {
		fs::write(root.join("package.fa"), text).unwrap();
		let error = Configuration::load(&root, None).unwrap_err();
		assert!(error.contains(code), "{text}: {error}");
	}
}

#[test]
fn discovery_selects_the_closest_package_and_the_requested_workspace_member() {
	let root = project(
		"selection",
		&[
			("workspace.fa", "export = {}\n"),
			(
				"packages/tools/foo/package.fa",
				"export = { name = \"worker\", entry = \"application/start.fa\", test = { include = [\"library/**/*.test.fa\"] } }\n",
			),
			(
				"packages/tools/foo/application/start.fa",
				"export function = (): Integer => 8\n",
			),
			(
				"packages/tools/foo/application/skip.test.fa",
				"test \"ignored\" {}\n",
			),
			(
				"packages/tools/foo/library/nested/check.test.fa",
				"test \"selected\" {}\n",
			),
			(
				"packages/tools/foo/library/also.test.fa",
				"test \"selected\" {}\n",
			),
			("packages/tools/foo/scripts/report.fa", "console.log(1)\n"),
			(
				"packages/empty/package.fa",
				"export = { name = \"empty\" }\n",
			),
		],
	);
	let all = fa_driver::packages(&root, None).unwrap().unwrap();
	assert_eq!(all.len(), 2);
	let selected = fa_driver::packages(&root, Some("worker")).unwrap().unwrap();
	assert_eq!(selected.len(), 1);
	let worker = &selected[0];
	assert_eq!(
		worker.tests(),
		["library/also.test.fa", "library/nested/check.test.fa"]
	);
	assert_eq!(worker.scripts(), ["scripts/report.fa"]);
	let app = worker
		.project(worker.application().unwrap().unwrap())
		.unwrap();
	let compiled = app.compile(fa_driver::Target::JavaScript, true).unwrap();
	assert!(
		!compiled.has_errors(),
		"{}",
		compiled.rendered_diagnostics()
	);
	let code = compiled.program.unwrap();
	assert_eq!(
		fa_driver::interpret(&code, &mut Vec::new(), &mut Vec::new()),
		8
	);
	let closest = fa_driver::packages(&root.join("packages/tools/foo/library/nested"), None)
		.unwrap()
		.unwrap();
	assert_eq!(closest.len(), 1);
	assert_eq!(closest[0].config.name, "worker");
}

#[test]
fn duplicate_names_and_nested_packages_are_rejected() {
	let root = project(
		"invalid-workspace",
		&[
			("workspace.fa", "export = {}\n"),
			("packages/a/package.fa", "export = { name = \"one\" }\n"),
			("packages/b/package.fa", "export = { name = \"one\" }\n"),
		],
	);
	assert!(
		fa_driver::packages(&root, None)
			.unwrap_err()
			.contains("CFG004")
	);
	let nested = root.join("packages/b/sub");
	fs::create_dir(&nested).unwrap();
	fs::write(
		nested.join("package.fa"),
		"export = { name = \"nested\" }\n",
	)
	.unwrap();
	assert!(
		fa_driver::packages(&root, None)
			.unwrap_err()
			.contains("CFG006")
	);
}

#[test]
fn package_settings_can_use_the_workspace_namespace_and_local_helpers() {
	let root = project(
		"configuration-workspace-namespace",
		&[
			("workspace.fa", "export = { targets = shared.targets }\n"),
			(
				"shared.fa",
				"export = { targets = [\"bun\"], output = \"generated\" }\n",
			),
			(
				"packages/tool/package.fa",
				"export = { name = label, build = { output = workspace.shared.output } }\n",
			),
			("packages/tool/label.fa", "export = \"tool\"\n"),
		],
	);
	let config = Configuration::load(&root.join("packages/tool"), Some(&root)).unwrap();
	assert_eq!(config.targets, ["bun"]);
	assert_eq!(config.output, "generated");
	assert_eq!(config.name, "tool");
}

#[test]
fn typed_configuration_helpers_get_defaults_and_target_literal_checks() {
	let root = project(
		"configuration-types",
		&[(
			"package.fa",
			r#"function platforms = (names: Array<Target>): Array<Target> => [...names, "bun"]
let custom: BuildOptions = { overflowChecks = true }
let settings: PackageConfiguration = {
	name = "tool"
	targets = platforms(["web"])
	build = custom
}
export = settings
"#,
		)],
	);
	let config = Configuration::load(&root, None).unwrap();
	assert_eq!(config.targets, ["web", "bun"]);
	assert_eq!(config.output, "build");
	assert_eq!(config.entry, "application/main.fa");
	assert_eq!(config.overflow_checks, Some(true));
	assert_eq!(config.include, ["**/*.test.fa"]);
	assert_eq!(config.timeout_ms, 5000);
	fs::write(
		root.join("package.fa"),
		"let bad: Target = \"invalid\"\nexport = { name = bad }",
	)
	.unwrap();
	let error = Configuration::load(&root, None).unwrap_err();
	assert!(error.contains("E-TYPE-1"), "{error}");
}

#[test]
fn a_workspace_annotation_can_omit_fields_including_the_package_name() {
	let root = project(
		"configuration-optional",
		&[
			(
				"workspace.fa",
				"let common: WorkspaceConfiguration = { entry = \"application/task.fa\" }\nexport = common\n",
			),
			(
				"packages/job/package.fa",
				"export = { name = \"job\", description = none }\n",
			),
		],
	);
	let config = Configuration::load(&root.join("packages/job"), Some(&root)).unwrap();
	assert_eq!(config.entry, "application/task.fa");
}
