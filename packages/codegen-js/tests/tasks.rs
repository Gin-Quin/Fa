//! What only the JavaScript output of tasks shows: the entries of a test file, the limits of the
//! host and the names that the runtime reads.

use std::fs;
use std::path::Path;

use fa_codegen_js::{Style, generate};
use fa_conformance::{Run, run_with_bun};

fn javascript(text: &str, style: Style) -> String {
	let program = fa_ir::parse(text).unwrap();
	fa_ir::validate(&program).unwrap();
	generate(&program, style).unwrap()
}

/// Runs the program in both styles, after the first line of JavaScript.
fn run(name: &str, first_line: &str, program: &str) -> [Run; 2] {
	[(Style::Direct, "direct"), (Style::Presented, "presented")].map(|(style, suffix)| {
		let javascript = javascript(program, style);
		let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.{suffix}.mjs"));
		fs::write(&file, format!("{first_line}\n{javascript}")).unwrap();
		run_with_bun(&file)
	})
}

fn check(name: &str, first_line: &str, program: &str, expected: (i32, &str, &str)) {
	for result in run(name, first_line, program) {
		assert_eq!(result.standard_output, expected.1, "{name}");
		assert_eq!(result.standard_error, expected.2, "{name}");
		assert_eq!(result.exit, Some(expected.0), "{name}");
	}
}

#[test]
fn each_async_test_is_the_root_of_its_own_run() {
	let program = r#"file "tasks.test.fa"
entry %entry
test "waits" %test0 at 1:1
test "asserts" %test1 at 2:1
test "fails" %test2 at 3:1
test "plain" %test3 at 4:1

async function %test0(): Void {
	defer_drain()
	start works()
	call console.log("waits")
}

async function %test1(): Void {
	defer_drain()
	call time.sleep(1)
	assertion_failed "ready"(false) at 2:9
}

async function %test2(): Void throws String {
	defer_drain()
	start works()
	throw "lost"
}

function %test3(): Void {
	call console.log("plain")
}

async function works(): Void {
	call time.sleep(1)
	call console.log("works")
}

function %entry(): Void {
}
"#;
	let assertion = "stop: assertion failed: ready\n  value: false\n  at tasks.test.fa:2:9\n";
	for (index, expected) in [
		(0, "waits\nworks\n", ""),
		(1, "", assertion),
		(1, "works\n", "error: lost\n"),
		(0, "plain\n", ""),
	]
	.into_iter()
	.enumerate()
	{
		let select = format!("process.argv[2] = \"{index}\";");
		check(&format!("test{index}"), &select, program, expected);
	}
}

#[test]
fn a_limit_of_the_host_stops_the_program_in_every_turn() {
	let deep = r#"file "main.fa"
entry main

async function main(): Void {
	call down()
}

async function down(): Void {
	call down()
}
"#;
	check("deep", "", deep, (101, "", "stop: stack overflow\n"));
	let grows = r#"file "main.fa"
entry main

async function main(): Void {
	call time.sleep(1)
	local text: String = "0123456789"
	loop @0 {
		text = concatenate(text, text)
	}
}
"#;
	check("grows", "", grows, (101, "", "stop: out of memory\n"));
}

#[test]
fn a_name_of_the_program_never_hides_what_the_runtime_reads() {
	let program = r#"file "main.fa"
entry main

async function main(): Void {
	local performance: Int53 = 1
	call time.sleep(1)
	block time.sleep(1)
	local yield: Int53 = call Symbol()
	local task: Task<Int53> = start setTimeout()
	call task.wait(task)
	local %start: Int53 = call task.result(task)
	call console.log(performance, yield, %start)
}

function Symbol(): Int53 {
	return 2
}

function setTimeout(): Int53 {
	return 3
}
"#;
	check("names", "", program, (0, "1 2 3\n", ""));
}

#[test]
fn a_timer_that_rings_early_ends_no_sleep() {
	let early = "const wait = setTimeout; let timers = 0;
globalThis.setTimeout = (run, delay) => { timers += 1; return wait(run, delay / 2); };
const now = performance.now(); process.on(\"exit\", () => {
	console.log(performance.now() - now >= 40, timers > 1);
});";
	let program = r#"file "main.fa"
entry main

async function main(): Void {
	call time.sleep(40)
}
"#;
	check("early", early, program, (0, "true true\n", ""));
}

/// With two threads for the actions, the others would have to share the one that is taken.
#[test]
fn a_new_worker_leaves_the_thread_of_an_action_that_computes() {
	let two = "Object.defineProperty(navigator, \"hardwareConcurrency\", { value: 2 });";
	let program = r#"file "main.fa"
entry main

function keep(own computer: Worker<"Computer@1f", { }>, own duration: Int53): Void {
	block time.sleep(duration)
	call console.log(duration)
}

async function main(): Void {
	defer_drain()
	local %0: { } = record()
	local first: Worker<"Computer@1f", { }> = record(%0)
	act keep(copy(first), 1000)
	local count: Int53 = 0
	loop @0 {
		local %1: Boolean = equal(count, 4)
		if %1 {
			break @0
		}
		local %2: { } = record()
		local other: Worker<"Computer@1f", { }> = record(%2)
		local %3: Task<Void> = act keep(copy(other), copy(count))
		call task.wait(%3)
		call task.result(%3)
		count = add(count, 1)
	}
}
"#;
	check("lanes", two, program, (0, "0\n1\n2\n3\n1000\n", ""));
}

#[test]
fn a_program_without_a_running_task_holds_no_scheduler() {
	let program = r#"file "main.fa"
entry main

async function never(): Void {
}

function main(): Void {
	block time.sleep(1)
	local performance: Int53 = 1
	call console.log(performance)
}
"#;
	let javascript = javascript(program, Style::Presented);
	assert!(!javascript.contains("$tasks"), "{javascript}");
	assert!(javascript.contains("$pause(1);"), "{javascript}");
}
