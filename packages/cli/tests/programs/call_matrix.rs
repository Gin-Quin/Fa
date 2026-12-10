//! Deterministic constrained pairwise matrix of calls and started tasks:
//! who is called, how it is reached, how it runs, what its parameter is and
//! what it is given. The oracle is derived from the row (what the callee
//! measures, whether the caller's place sees the change), independently of
//! the engines; the rows that fail today are listed in the ratchet
//! `tests/call-matrix/expected-failures.txt`.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use fa_analyzer::Severity;

use super::reference_matrix::{engines, pairwise};

const CALLEES: [&str; 5] = ["declared", "local", "lambda", "generic", "method"];
const REACHES: [&str; 5] = ["name", "let", "parameter", "adapter", "field"];
const RUNS: [&str; 5] = ["plain", "await", "kept-start", "detached-start", "start-do"];
const PARAMETERS: [&str; 4] = ["read", "mutates", "variadic-mutates", "default"];
const SIZES: [u8; 5] = [5, 5, 5, 4, 9];
const ARGUMENTS: [&str; 9] = [
	"integer",
	"string",
	"array",
	"object",
	"wider-object",
	"optional",
	"union",
	"state",
	"temporary",
];

/// callee × reach × run × parameter × argument.
#[derive(Clone, Copy)]
struct Row([u8; 5]);

impl Row {
	fn name(self) -> String {
		let [callee, reach, run, parameter, argument] = self.0.map(usize::from);
		format!(
			"{} {} {} {} {}",
			CALLEES[callee], REACHES[reach], RUNS[run], PARAMETERS[parameter], ARGUMENTS[argument]
		)
	}

	/// A lambda has no name, and `let` refuses one (`E-DECL-6`); a method is
	/// called on its receiver only (an instance method value is not a form of
	/// the language).
	fn feasible(self) -> bool {
		let [callee, reach, ..] = self.0;
		match callee {
			2 => reach >= 2,
			4 => reach == 0,
			_ => true,
		}
	}

	fn changes(self) -> bool {
		matches!(self.0[3], 1 | 2)
	}

	fn asynchronous(self) -> bool {
		matches!(self.0[2], 1..=3)
	}

	/// The codes `fa check` must give the row, from the documented rules: a
	/// primitive parameter is not changed (`EFF005`), nor replaced (`EFF006`),
	/// nor a variadic one's item (`EFF016`); a temporary is not changed
	/// (`EF012`), nor borrowed by a kept task (`CONC018`); a detached task
	/// doesn't change a place of its starter (`REF021`, "A detached task owns
	/// values, never the starter's places" in `design/decisions.md`).
	fn refused(self) -> Vec<&'static str> {
		let [_, reach, run, parameter, argument] = self.0;
		if self.changes() && matches!(argument, 0 | 1 | 5 | 6) {
			if parameter == 2 {
				vec!["EFF016", "EFF005"]
			} else {
				vec!["EFF005", "EFF006"]
			}
		} else if self.changes() && argument == 8 {
			vec!["EF012"]
		} else if self.changes() && run == 3 {
			vec!["REF021"]
		} else if run == 2 && argument == 8 && !matches!(reach, 2 | 3) {
			vec!["CONC018"]
		} else {
			Vec::new()
		}
	}

	/// What the program prints: the callee's result (printed by the task when
	/// detached) and the measure of the caller's place after the call.
	fn expected(self) -> Vec<String> {
		let argument = self.0[4];
		let initial = [5, 3, 3, 5, 5, 5, 3, 3, 5][usize::from(argument)];
		let changed = [6, 4, 4, 6, 6, 6, 7, 4, 6][usize::from(argument)];
		// a temporary has no place left
		let after = if argument == 8 {
			"-".to_string()
		} else if self.changes() {
			changed.to_string()
		} else {
			initial.to_string()
		};
		if self.0[2] == 3 {
			vec![format!("task {initial}"), format!("- {after}")]
		} else {
			vec![format!("{initial} {after}")]
		}
	}
}

/// What the callee measures of the place `place`, and how it changes it.
fn measure_and_change(argument: u8, place: &str) -> (String, String) {
	match argument {
		0 => (place.into(), format!("{place} += 1")),
		1 => (format!("{place}.length"), format!("{place} += \"x\"")),
		2 | 7 => (format!("{place}.length"), format!("{place}.push(4)")),
		3 | 4 | 8 => (format!("{place}.count"), format!("{place}.count += 1")),
		5 => (
			format!("({place} ?? 0)"),
			format!("{place} = ({place} ?? 0) + 1"),
		),
		_ => (
			format!("(when {place} is {{ Integer => {place}, String => {place}.length }})"),
			format!("{place} = 7"),
		),
	}
}

fn source(row: Row, id: usize) -> String {
	let [callee, reach, run, parameter, argument] = row.0;
	let counter = format!("Counter{id}");
	let wide = format!("Wide{id}");
	let kind = match argument {
		0 => "Integer".to_string(),
		1 => "String".to_string(),
		2 | 7 => "Array<Integer>".to_string(),
		5 => "Integer?".to_string(),
		6 => "Integer | String".to_string(),
		_ => counter.clone(),
	};
	let (measure, change) = measure_and_change(argument, "value");
	let asynchronous = if row.asynchronous() { "async " } else { "" };
	let pause = if row.asynchronous() {
		"\n\tawait Task.yield()"
	} else {
		""
	};
	let report = if run == 3 {
		"\n\tconsole.log(\"task {result}\")"
	} else {
		""
	};
	let capture = match callee {
		1 => " + offset.length - 1",
		4 => " + self.base",
		_ => "",
	};
	// the callee: its parameters, the type a function value of it has, its body
	let marker = if callee == 3 { "_marker: Item, " } else { "" };
	let marker_type = if callee == 3 { "marker: Boolean, " } else { "" };
	// the callee measures its parameter before it changes it
	let (parameters, effects, body) = match parameter {
		1 => (
			format!("value: {kind}"),
			" mutates value",
			format!("let result = {measure}{capture}\n\t{change}"),
		),
		2 => (
			format!("...values: {kind}"),
			" mutates values",
			format!(
				"mutable result = 0{capture}\n\tfor value in values {{\n\t\tresult += {measure}\n\t\t{change}\n\t}}"
			),
		),
		3 => (
			format!("value: {kind}, extra: Integer = 0"),
			"",
			format!("let result = {measure} + extra{capture}"),
		),
		_ => (
			format!("value: {kind}"),
			"",
			format!("let result = {measure}{capture}"),
		),
	};
	let body = format!("{{{pause}\n\t{body}{report}\n\tresult\n}}");
	let signature = format!("({marker}{parameters}): Integer{effects}");
	// a function value has no defaults; an adapter widens the result, and
	// narrows the parameter to the wider object it is given
	let mut value_parameters = match parameter {
		2 => format!("...values: {kind}"),
		3 => format!("value: {kind}, extra: Integer"),
		_ => format!("value: {kind}"),
	};
	if reach == 3 && argument == 4 {
		value_parameters = value_parameters.replace(&counter, &wide);
	}
	let result_type = if reach == 3 { "Integer?" } else { "Integer" };
	let function_type =
		format!("{asynchronous}({marker_type}{value_parameters}) => {result_type}{effects}");
	let mut text = format!(
		"type {counter} = {{ count: Integer, label: String }}\ntype {wide} = {{ count: Integer, label: String, extra: Array<Integer> }}\n"
	);
	let value = match callee {
		0 => {
			text.push_str(&format!(
				"{asynchronous}function callee{id} = {signature} => {body}\n"
			));
			format!("callee{id}")
		}
		2 => format!(
			"{asynchronous}{signature} => {}",
			body.replace("\n", "\n\t")
		),
		3 => {
			text.push_str(&format!(
				"{asynchronous}function callee{id} = <Item>{signature} => {body}\n"
			));
			format!("callee{id}<Boolean>")
		}
		4 => {
			text.push_str(&format!(
				"type Host{id} = {{\n\tbase: Integer\n\t{asynchronous}function callee = (self, {}): Integer{effects} => {}\n}}\n",
				&signature[1..signature.find(')').unwrap()],
				body.replace("\n", "\n\t")
			));
			"host.callee".to_string()
		}
		_ => "callee".to_string(),
	};
	// the argument the caller gives, and the call of a function value
	let input = if argument == 8 {
		format!("{counter} {{ count = 5, label = \"t{{1}}\" }}")
	} else {
		"input".to_string()
	};
	let marker_argument = if callee == 3 { "true, " } else { "" };
	let value_call = |function: &str, given: &str| {
		let extra = if parameter == 3 { ", 0" } else { "" };
		format!("{function}({marker_argument}{given}{extra})")
	};
	// how it runs: the statements making `call`, then the result
	let site = |call: String| -> String {
		let result = if reach == 3 { "result ?? -1" } else { "result" };
		match run {
			1 => format!("\tlet result = await {call}\n\t{result}"),
			2 => format!("\tlet task = start {call}\n\tlet result = await task\n\t{result}"),
			3 => format!("\tstart {call}\n{}\t0", "\tawait Task.yield()\n".repeat(4)),
			4 => {
				format!("\tlet task = start do {{ {call} }}\n\tlet result = await task\n\t{result}")
			}
			_ => format!("\tlet result = {call}\n\t{result}"),
		}
	};
	// the caller's place (a temporary has none)
	let mut exercise = match argument {
		0 => "\tmutable input = 5\n".to_string(),
		1 => "\tmutable input = \"ab{1}\"\n".to_string(),
		2 => "\tmutable input = [1, 2, 3]\n".to_string(),
		3 => format!("\tmutable input = {counter} {{ count = 5, label = \"c{{1}}\" }}\n"),
		4 => format!(
			"\tmutable input = {wide} {{ count = 5, label = \"w{{1}}\", extra = [1, 2] }}\n"
		),
		5 => "\tmutable input: Integer? = 5\n".to_string(),
		6 => "\tmutable input: Integer | String = \"ab{1}\"\n".to_string(),
		7 => "\tstate input = [1, 2, 3]\n".to_string(),
		_ => String::new(),
	};
	match callee {
		1 => exercise.push_str(&format!(
			"\tlet offset = [\"{{0}}\"]\n\t{asynchronous}function callee = {signature} => {}\n",
			body.replace("\n", "\n\t")
		)),
		4 => exercise.push_str(&format!("\tlet host = Host{id} {{ base = 0 }}\n")),
		_ => {}
	}
	let call = match reach {
		0 => format!(
			"{}({marker_argument}{input})",
			value.replace("<Boolean>", "")
		),
		1 => {
			exercise.push_str(&format!("\tlet callback = {value}\n"));
			value_call("callback", &input)
		}
		4 => {
			exercise.push_str(&format!("\tlet holder = {{ callback = {value} }}\n"));
			value_call("holder.callback", &input)
		}
		_ => {
			// through a parameter of a relay, which makes the call
			let relay_parameter = if argument == 4 && reach == 3 {
				&wide
			} else {
				&kind
			};
			let relay_effects = if row.changes() { " mutates value" } else { "" };
			let relay_async = if run == 0 { "" } else { "async " };
			text.push_str(&format!("type Callback{id} = {function_type}\n"));
			text.push_str(&format!(
				"{relay_async}function relay{id} = (callback: Callback{id}, value: {relay_parameter}): Integer{relay_effects} => {{\n{}\n}}\n",
				site(value_call("callback", "value"))
			));
			let wait = if run == 0 { "" } else { "await " };
			format!("{wait}relay{id}({value}, {input})")
		}
	};
	// the site's last line is its result
	let site = if matches!(reach, 2 | 3) {
		format!("\tlet outcome = {call}")
	} else {
		let site = site(call);
		let (statements, result) = site.rsplit_once('\n').unwrap();
		format!("{statements}\n\tlet outcome = {}", result.trim())
	};
	exercise.push_str(&site);
	exercise.push('\n');
	let shown = if run == 3 { "-" } else { "{outcome}" };
	let after = if argument == 8 {
		"-".to_string()
	} else {
		format!("{{{}}}", measure_and_change(argument, "input").0)
	};
	let exercise_async = if run == 0 { "" } else { "async " };
	text.push_str(&format!(
		"{exercise_async}function exercise{id} = (): String => {{\n{exercise}\t\"{shown} {after}\"\n}}\n"
	));
	text
}

/// The rows the rules accept, which cover every pair they hold (the regular
/// tier: the first 24), then the refused ones, which cover the others.
fn rows(full: bool) -> Vec<Row> {
	let accepted = |row| Row(row).feasible() && Row(row).refused().is_empty();
	let limit = if full { usize::MAX } else { 24 };
	let mut rows = pairwise(SIZES, accepted, limit);
	rows.extend(pairwise(
		SIZES,
		|row| Row(row).feasible() && !accepted(row),
		usize::MAX,
	));
	rows.into_iter().map(Row).collect()
}

/// Runs `cases` as one program on every engine, and the synchronous ones
/// evaluated at compile time ("static"): the engines that ran, and those
/// that failed or printed something else than the oracle.
fn run_cases(
	cases: &[(usize, Row, String)],
	scratch: &Path,
	index: usize,
) -> (BTreeSet<&'static str>, BTreeSet<&'static str>) {
	let (mut text, mut statics) = (String::new(), String::new());
	let (mut lines, mut static_lines) = (Vec::new(), Vec::new());
	for (id, row, source) in cases {
		text.push_str(source);
		lines.extend(row.expected());
		if row.0[2] == 0 {
			statics.push_str(&format!(
				"{source}static result{id} = @exercise{id}()\nconsole.log(result{id})\n"
			));
			static_lines.extend(row.expected());
		}
	}
	for (id, row, _) in cases {
		let wait = if row.0[2] == 0 { "" } else { "await " };
		text.push_str(&format!("console.log({wait}exercise{id}())\n"));
	}
	let path = scratch.join(format!("{index}.fa"));
	fs::write(&path, &text).unwrap();
	let printed = |outcome: &Result<String, String>| {
		outcome
			.as_ref()
			.is_ok_and(|stdout| stdout.lines().eq(lines.iter().map(String::as_str)))
	};
	let mut ran = BTreeSet::new();
	let mut failed = BTreeSet::new();
	for (engine, outcome) in engines(&path, &text, scratch, index) {
		ran.insert(engine);
		if !printed(&outcome) {
			eprintln!("call matrix: {}: {engine}: {outcome:?}", path.display());
			failed.insert(engine);
		}
	}
	if !statics.is_empty() {
		let path = scratch.join(format!("{index}-static.fa"));
		fs::write(&path, &statics).unwrap();
		let expected = super::Expected {
			target: "bun",
			..super::Expected::default()
		};
		let outcome = super::run(&path, &expected, scratch, index + 9);
		ran.insert("static");
		if outcome.exit != 0
			|| !outcome
				.stdout
				.lines()
				.eq(static_lines.iter().map(String::as_str))
		{
			eprintln!("call matrix: {}: static: {outcome:?}", path.display());
			failed.insert("static");
		}
	}
	(ran, failed)
}

#[test]
fn generated_call_matrix() {
	let full = std::env::var_os("FA_CALL_MATRIX_FULL").is_some();
	let started = std::time::Instant::now();
	let rows = rows(full);
	let scratch = Path::new(env!("CARGO_TARGET_TMPDIR")).join("call-matrix");
	fs::create_dir_all(&scratch).unwrap();
	let ratchet =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/call-matrix/expected-failures.txt");
	let listed: BTreeMap<(String, String), String> = fs::read_to_string(&ratchet)
		.unwrap_or_default()
		.lines()
		.filter(|line| !line.is_empty() && !line.starts_with('#'))
		.map(|line| {
			let mut fields = line.splitn(3, '\t');
			let row = fields.next().unwrap().to_string();
			let engine = fields.next().unwrap_or_default().to_string();
			((row, engine), fields.next().unwrap_or_default().to_string())
		})
		.collect();
	// (row, engine) judged by this run, and those that failed
	let mut ran = BTreeSet::new();
	let mut failures = BTreeSet::new();
	let mut accepted = Vec::new();
	for (id, row) in rows.iter().enumerate() {
		let text = source(*row, id);
		fs::write(scratch.join(format!("case-{id}.fa")), &text).unwrap();
		let (session, file) = fa_analyzer::analyze_source(&text);
		let errors: Vec<_> = session
			.diagnostics(file)
			.iter()
			.filter(|d| d.severity == Severity::Error)
			.map(|d| d.code.id)
			.collect();
		let allowed = row.refused();
		ran.insert((row.name(), "check".to_string()));
		if allowed.is_empty() && errors.is_empty() {
			accepted.push((id, *row, text));
		} else if errors.is_empty() || errors.iter().any(|code| !allowed.contains(code)) {
			eprintln!(
				"call matrix: case-{id}.fa ({}): expected {allowed:?}, got {errors:?}",
				row.name()
			);
			failures.insert((row.name(), "check".to_string()));
		}
	}
	// the rows the ratchet lists run alone, the others in batches of eight; a
	// failing batch runs again row by row, to name the failing rows
	let accepted_rows = accepted.len();
	let (known, fresh): (Vec<_>, Vec<_>) = accepted
		.into_iter()
		.partition(|(_, row, _)| listed.keys().any(|(name, _)| *name == row.name()));
	let mut groups: Vec<_> = known.into_iter().map(|case| vec![case]).collect();
	groups.extend(fresh.chunks(8).map(<[_]>::to_vec));
	let mut problems = Vec::new();
	for cases in groups {
		let mut results = vec![(
			cases.clone(),
			run_cases(&cases, &scratch, 20000 + cases[0].0 * 20),
		)];
		if cases.len() > 1 && !results[0].1.1.is_empty() {
			let batch = results.remove(0).1.1;
			results = cases
				.iter()
				.map(|case| {
					(
						vec![case.clone()],
						run_cases(std::slice::from_ref(case), &scratch, 30000 + case.0 * 20),
					)
				})
				.collect();
			for engine in batch {
				if results
					.iter()
					.all(|(_, (_, failed))| !failed.contains(engine))
				{
					problems.push(format!(
						"batch failure not reproduced row by row: {engine}, {}",
						scratch
							.join(format!("{}.fa", 20000 + cases[0].0 * 20))
							.display()
					));
				}
			}
		}
		for (cases, (engines, failed)) in results {
			for (_, row, _) in cases {
				ran.extend(
					engines
						.iter()
						.map(|engine| (row.name(), engine.to_string())),
				);
				failures.extend(failed.iter().map(|engine| (row.name(), engine.to_string())));
			}
		}
	}
	let every_row: BTreeSet<String> = self::rows(true).into_iter().map(Row::name).collect();
	// without LLVM, the native engines don't run
	let engines: BTreeSet<&String> = ran.iter().map(|(_, engine)| engine).collect();
	for key in &failures {
		if !listed.contains_key(key) {
			problems.push(format!("unlisted failure: {}\t{}", key.0, key.1));
		}
	}
	for key in listed.keys() {
		if ran.contains(key) && !failures.contains(key) {
			problems.push(format!("listed success: {}\t{}", key.0, key.1));
		} else if !every_row.contains(&key.0)
			|| (full && engines.contains(&key.1) && !ran.contains(key))
		{
			problems.push(format!("stale line: {}\t{}", key.0, key.1));
		}
	}
	if full && std::env::var_os("FA_UPDATE_CALL_MATRIX").is_some() {
		let mut text = String::from(
			"# The rows of the call matrix that fail today: row, engine, the entry of design/todo.md.\n# Regenerate with FA_CALL_MATRIX_FULL=1 FA_UPDATE_CALL_MATRIX=1 (keeps the entries); review the diff.\n",
		);
		for key in &failures {
			let entry = listed.get(key).map_or("unclassified", String::as_str);
			text.push_str(&format!("{}\t{}\t{entry}\n", key.0, key.1));
		}
		fs::write(&ratchet, text).unwrap();
	} else {
		assert!(
			problems.is_empty(),
			"call matrix ratchet ({}):\n{}",
			ratchet.display(),
			problems.join("\n")
		);
	}
	eprintln!(
		"call matrix: {} rows, {} accepted, {} failing (row, engine) in {:.1} s ({})",
		rows.len(),
		accepted_rows,
		failures.len(),
		started.elapsed().as_secs_f64(),
		if full {
			"every feasible pair"
		} else {
			"first pairwise rows, fixed seed"
		}
	);
}
