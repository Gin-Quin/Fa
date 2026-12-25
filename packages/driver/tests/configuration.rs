use std::fs;
use std::path::PathBuf;

use fa_driver::{Configuration, Target};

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
fn computed_configuration_merges_written_fields_and_the_overrides_of_the_target() {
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
	name = folder.label
	targets = [platform()]
	entry = "application/server.fa"
	build = { minify = false }
	overrides = {
		bun = { build = { overflowChecks = true } }
		native = { build = { output = "binaries" } }
	}
}"#,
			),
			("packages/tool/label.fa", "export = \"tool\"\n"),
		],
	);
	let config =
		Configuration::load(&root.join("packages/tool"), Some(&root), Target::JavaScript).unwrap();
	assert_eq!(config.name, "tool");
	assert_eq!(config.entry, "application/cli.fa");
	assert_eq!(config.output, "builds");
	assert_eq!(config.overflow_checks, Some(true));
	assert_eq!(config.include, ["library/**/*.test.fa"]);
	assert_eq!(config.timeout_ms, 90);
	assert_eq!(config.targets, ["bun"]);

	let native =
		Configuration::load(&root.join("packages/tool"), Some(&root), Target::Native).unwrap();
	assert_eq!(native.entry, "application/server.fa");
	assert_eq!(native.output, "binaries");
	assert_eq!(native.overflow_checks, Some(false));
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
		let error = Configuration::load(&root, None, Target::JavaScript).unwrap_err();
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
	let all = fa_driver::packages(&root, None, Target::JavaScript)
		.unwrap()
		.unwrap();
	assert_eq!(all.len(), 2);
	let selected = fa_driver::packages(&root, Some("worker"), Target::JavaScript)
		.unwrap()
		.unwrap();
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
	let closest = fa_driver::packages(
		&root.join("packages/tools/foo/library/nested"),
		None,
		Target::JavaScript,
	)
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
		fa_driver::packages(&root, None, Target::JavaScript)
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
		fa_driver::packages(&root, None, Target::JavaScript)
			.unwrap_err()
			.contains("CFG006")
	);
}

#[test]
fn package_settings_can_use_the_workspace_namespace_and_local_helpers() {
	let root = project(
		"configuration-workspace-namespace",
		&[
			(
				"workspace.fa",
				"export = { targets = copy folder.shared.targets }\n",
			),
			(
				"shared.fa",
				"export = { targets = [\"bun\"], output = \"generated\" }\n",
			),
			(
				"packages/tool/package.fa",
				"export = { name = folder.label, build = { output = workspace.shared.output } }\n",
			),
			("packages/tool/label.fa", "export = \"tool\"\n"),
		],
	);
	let config =
		Configuration::load(&root.join("packages/tool"), Some(&root), Target::JavaScript).unwrap();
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
	build = copy custom
}
export = copy settings
"#,
		)],
	);
	let config = Configuration::load(&root, None, Target::JavaScript).unwrap();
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
	let error = Configuration::load(&root, None, Target::JavaScript).unwrap_err();
	assert!(error.contains("E-TYPE-1"), "{error}");
}

#[test]
fn a_workspace_annotation_can_omit_fields_including_the_package_name() {
	let root = project(
		"configuration-optional",
		&[
			(
				"workspace.fa",
				"let common: WorkspaceConfiguration = { entry = \"application/task.fa\" }\nexport = copy common\n",
			),
			(
				"packages/job/package.fa",
				"export = { name = \"job\", description = none }\n",
			),
		],
	);
	let config =
		Configuration::load(&root.join("packages/job"), Some(&root), Target::JavaScript).unwrap();
	assert_eq!(config.entry, "application/task.fa");
}

#[test]
fn typed_configuration_inherits_unwritten_fields_and_preserves_explicit_defaults() {
	let root = project(
		"typed-configuration-workspace",
		&[
			(
				"workspace.fa",
				r#"export = {
	entry = "application/custom.fa"
	targets = ["bun"]
	build = { output = "dist", overflowChecks = false }
	test = { include = ["library/**/*.test.fa"], timeout = 90 }
}"#,
			),
			(
				"packages/inherit/settings.fa",
				r#"let options: BuildOptions = { minify = false, overflowChecks = true }
export = copy options"#,
			),
			(
				"packages/inherit/package.fa",
				r#"let config: PackageConfiguration = {
	name = "inherit"
	build = copy folder.settings
	test = { include = ["tests/*.test.fa"] }
}
export = copy config"#,
			),
			(
				"packages/explicit/package.fa",
				r#"let config: PackageConfiguration = {
	name = "explicit"
	entry = "application/main.fa"
	targets = ["web", "bun", "native"]
	build = { output = "build" }
	test = { timeout = 5000, include = ["**/*.test.fa"] }
}
export = copy config"#,
			),
		],
	);
	let inherited = Configuration::load(
		&root.join("packages/inherit"),
		Some(&root),
		Target::JavaScript,
	)
	.unwrap();
	assert_eq!(inherited.entry, "application/custom.fa");
	assert_eq!(inherited.targets, ["bun"]);
	assert_eq!(inherited.output, "dist");
	assert_eq!(inherited.overflow_checks, Some(true));
	assert_eq!(inherited.include, ["tests/*.test.fa"]);
	assert_eq!(inherited.timeout_ms, 90);

	let explicit = Configuration::load(
		&root.join("packages/explicit"),
		Some(&root),
		Target::JavaScript,
	)
	.unwrap();
	assert_eq!(explicit.entry, "application/main.fa");
	assert_eq!(explicit.targets, ["web", "bun", "native"]);
	assert_eq!(explicit.output, "build");
	assert_eq!(explicit.overflow_checks, Some(false));
	assert_eq!(explicit.include, ["**/*.test.fa"]);
	assert_eq!(explicit.timeout_ms, 5000);
}

#[test]
fn helpers_read_defaults_but_only_export_written_settings() {
	let root = project(
		"typed-configuration-helpers",
		&[
			(
				"workspace.fa",
				r#"export = {
	entry = "application/other.fa"
	build = { output = "dist" }
	test = { include = ["library/*.test.fa"], timeout = 40 }
	overrides = { bun = { test = { timeout = 60 } } }
}"#,
			),
			(
				"packages/tool/package.fa",
				r#"function settings = (base: BuildOptions): BuildOptions => BuildOptions {
	...copy base
	minify = false
}
let options: BuildOptions = {}
let config: PackageConfiguration = {
	name = options.output
	build = settings(options)
	overrides = { bun = { test = { include = ["cli/*.test.fa"] } } }
}
export = copy config"#,
			),
			(
				"packages/rest/package.fa",
				r#"function rename = (initial: PackageConfiguration): PackageConfiguration => {
	let { name, ...options } = copy initial
	return { name = name, ...options }
}
export = rename({ name = "rest" })"#,
			),
			(
				"packages/pattern/package.fa",
				r#"let original: PackageConfiguration = { name = "pattern", build = { overflowChecks = false } }
let { name as title, ...options } = copy original
export = { name = title, ...copy options }"#,
			),
			(
				"packages/project/package.fa",
				r#"function keepOutput = (options: BuildOptions): { output: String } => options
export = { name = "project", build = keepOutput({}) }"#,
			),
			(
				"packages/edit/package.fa",
				r#"function edit = (initial: PackageConfiguration): PackageConfiguration => {
	mutable config = copy initial
	config.build.output = initial.build.output
	config.test.include = ["edited/*.test.fa"]
	return config
}
export = edit({ name = "edit" })"#,
			),
		],
	);
	let tool =
		Configuration::load(&root.join("packages/tool"), Some(&root), Target::JavaScript).unwrap();
	assert_eq!(tool.name, "build");
	assert_eq!(tool.output, "dist");
	assert_eq!(tool.include, ["cli/*.test.fa"]);
	assert_eq!(tool.timeout_ms, 60);

	let rest =
		Configuration::load(&root.join("packages/rest"), Some(&root), Target::JavaScript).unwrap();
	assert_eq!(rest.entry, "application/other.fa");
	assert_eq!(rest.output, "dist");

	let pattern = Configuration::load(
		&root.join("packages/pattern"),
		Some(&root),
		Target::JavaScript,
	)
	.unwrap();
	assert_eq!(pattern.name, "pattern");
	assert_eq!(pattern.entry, "application/other.fa");
	assert_eq!(pattern.output, "dist");
	assert_eq!(pattern.include, ["library/*.test.fa"]);
	assert_eq!(pattern.overflow_checks, Some(false));
	assert_eq!(pattern.timeout_ms, 60);

	let projected = Configuration::load(
		&root.join("packages/project"),
		Some(&root),
		Target::JavaScript,
	)
	.unwrap();
	assert_eq!(projected.output, "dist");

	let edited =
		Configuration::load(&root.join("packages/edit"), Some(&root), Target::JavaScript).unwrap();
	assert_eq!(edited.entry, "application/other.fa");
	assert_eq!(edited.output, "build");
	assert_eq!(edited.include, ["edited/*.test.fa"]);
	assert_eq!(edited.timeout_ms, 60);
}
