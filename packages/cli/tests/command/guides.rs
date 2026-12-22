//! Assemble each package from the files readers copy out of the guide.

use std::path::PathBuf;
use std::process::Command;

use super::{fa, finish, folder, outcome};

fn example(name: &str, guide: &str, paths: &[&str], tests: usize) -> PathBuf {
	let guide = guide.replace("\r\n", "\n");
	let files: Vec<_> = paths
		.iter()
		.map(|&path| {
			let prefix = format!("```fa\n-- {path}\n");
			let (_, block) = guide
				.split_once(&prefix)
				.unwrap_or_else(|| panic!("missing {path}"));
			let (source, _) = block.split_once("```").expect("end of example");
			(path, source)
		})
		.collect();
	let root = folder(name, &files);
	assert_eq!(fa(&root, &["check"]), outcome(0, "", ""));
	let run = fa(&root, &["test"]);
	assert_eq!(run.status, 0, "{run:?}");
	assert_eq!(run.errors, "");
	assert_eq!(
		run.output
			.lines()
			.filter(|line| line.starts_with("pass "))
			.count(),
		tests,
		"{run:?}"
	);
	assert_eq!(fa(&root, &["build"]), outcome(0, "", ""));
	root
}

#[test]
fn the_greeting_runs_as_source_and_as_a_built_application() {
	let root = example(
		"guide-hello",
		include_str!("../../../../documentation/guides/hello-world.md"),
		&[
			"package.fa",
			"library/greet.fa",
			"library/greet.test.fa",
			"application/main.fa",
		],
		1,
	);
	let expected = outcome(0, "Hello, World!\n", "");
	assert_eq!(fa(&root, &["run"]), expected);
	let mut process = Command::new(fa_driver::bun().unwrap());
	process.arg(root.join("build/bun/main.js"));
	assert_eq!(finish(&mut process), expected);
}

#[test]
fn the_scores_guide_checks_input_and_reports_the_same_summary_on_both_engines() {
	let root = example(
		"guide-scores",
		include_str!("../../../../documentation/guides/build-your-application.md"),
		&[
			"package.fa",
			"library/Score.fa",
			"library/ScoreError.fa",
			"library/parseScores.fa",
			"library/parseScores.test.fa",
			"library/Summary.fa",
			"library/summarise.fa",
			"application/main.fa",
		],
		4,
	);
	for args in [
		&["run", "scores", "--"][..],
		&["compiler", "interpret", "application/main.fa"],
	] {
		assert_eq!(fa(&root, args), outcome(0, "No scores found.\n", ""));
		let mut records = args.to_vec();
		records.extend(["Ana,90", "Bao,70"]);
		assert_eq!(
			fa(&root, &records),
			outcome(
				0,
				"Scores:    2\nAverage:   80\nHighest:   Ana (90)\nLowest:    Bao (70)\n",
				""
			)
		);
		let mut invalid = args.to_vec();
		invalid.push("Ana,150");
		assert_eq!(
			fa(&root, &invalid),
			outcome(
				1,
				"",
				"error: ScoreError.OutOfRange { line = 1, value = 150 }\n"
			)
		);
	}
}
