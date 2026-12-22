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
