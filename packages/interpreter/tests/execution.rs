use std::io::{self, Write};

use fa_ir::Program;

fn validated(source: &str) -> Program {
	let program = fa_ir::parse(source).unwrap();
	fa_ir::validate(&program).unwrap();
	program
}

fn countdown(calls: usize, nesting: usize) -> Program {
	let open = "if true {\n".repeat(nesting);
	let close = "}\n".repeat(nesting);
	validated(&format!(
		r#"
file "main.fa"
entry main

function main(): Void {{
	local result: Int53 = call count({calls})
	call console.log(result)
}}

file "count.fa"
function count(remaining: Int53): Int53 {{
	local last: Boolean = equal(remaining, 1)
	if last {{
		return 1
	}}
	local next: Int53 = subtract(remaining, 1)
	local total: Int53 = 0
	{open}
	total = call count(next)
	{close}
	total = add(total, 1)
	return total
}}
"#
	))
}

#[test]
fn ten_thousand_recursive_calls_run_to_completion() {
	let mut output = Vec::new();
	let mut errors = Vec::new();
	let status = fa_interpreter::run(&countdown(10_000, 0), &mut output, &mut errors);
	assert_eq!(status, 0);
	assert_eq!(output, b"10000\n");
	assert!(errors.is_empty());
}

fn assert_stack_overflow(program: Program) {
	let mut output = Vec::new();
	let mut errors = Vec::new();
	let status = fa_interpreter::run(&program, &mut output, &mut errors);
	assert_eq!(status, 101);
	assert!(output.is_empty());
	assert_eq!(errors, b"stop: stack overflow\n");
}

#[test]
fn flat_recursion_reaches_the_limit_without_exceeding_it() {
	// The body of the entry, 19,998 bodies and the final if open exactly 20,000 blocks.
	let mut output = Vec::new();
	let mut errors = Vec::new();
	let status = fa_interpreter::run(&countdown(19_998, 0), &mut output, &mut errors);
	assert_eq!(status, 0);
	assert_eq!(output, b"19998\n");
	assert!(errors.is_empty());
}

#[test]
fn flat_recursion_stops_when_the_last_block_exceeds_the_limit() {
	// The body of the entry and 19,999 bodies open 20,000 blocks before the final if.
	assert_stack_overflow(countdown(19_999, 0));
}

#[test]
fn recursion_inside_fifty_nested_blocks_stops_at_the_same_limit() {
	// Each round keeps 51 blocks open: the final if of the 393rd round is the 19,995th block,
	// the body of the 394th would be the 20,045th.
	assert_stack_overflow(countdown(394, 50));
}

#[test]
fn recursion_inside_fifty_nested_blocks_below_the_limit_completes() {
	let mut output = Vec::new();
	let mut errors = Vec::new();
	let status = fa_interpreter::run(&countdown(393, 50), &mut output, &mut errors);
	assert_eq!(status, 0);
	assert_eq!(output, b"393\n");
}

const OVERFLOW: &str =
	include_str!("../../../conformance/ir/level-0/multiply-stops-with-the-exact-product.ir");

#[test]
fn a_stop_keeps_earlier_output_and_ends_the_caller_too() {
	let mut output = Vec::new();
	let mut errors = Vec::new();
	let status = fa_interpreter::run(&validated(OVERFLOW), &mut output, &mut errors);
	assert_eq!(status, 101);
	assert_eq!(output, b"before\ninside\n");
	let message = concat!(
		"stop: integer overflow: 999999998000000001 doesn't fit in Integer\n",
		"  at numbers.fa:12:17\n",
	);
	assert_eq!(errors, message.as_bytes());
}

struct BrokenWriter;

impl Write for BrokenWriter {
	fn write(&mut self, _: &[u8]) -> io::Result<usize> {
		Err(io::ErrorKind::BrokenPipe.into())
	}

	fn flush(&mut self) -> io::Result<()> {
		Ok(())
	}
}

#[test]
fn a_failed_write_ends_execution_before_the_overflow() {
	let mut errors = Vec::new();
	let status = fa_interpreter::run(&validated(OVERFLOW), &mut BrokenWriter, &mut errors);
	assert_eq!(status, 1);
	assert!(errors.is_empty());
}

#[test]
fn a_stop_exits_with_its_status_when_its_message_cannot_be_written() {
	let mut output = Vec::new();
	let status = fa_interpreter::run(&validated(OVERFLOW), &mut output, &mut BrokenWriter);
	assert_eq!(status, 101);
	assert_eq!(output, b"before\ninside\n");
}

const DOUBLING: &str = include_str!("programs/doubling-a-string-without-end-runs-out-of-memory.ir");

#[test]
fn running_out_of_memory_is_one_line_after_the_earlier_output() {
	let mut output = Vec::new();
	let mut errors = Vec::new();
	let status = fa_interpreter::run(&validated(DOUBLING), &mut output, &mut errors);
	assert_eq!(status, 101);
	assert_eq!(output, b"before\n");
	assert_eq!(errors, b"stop: out of memory\n");
}

#[test]
fn running_out_of_memory_exits_with_its_status_when_its_message_cannot_be_written() {
	let mut output = Vec::new();
	let status = fa_interpreter::run(&validated(DOUBLING), &mut output, &mut BrokenWriter);
	assert_eq!(status, 101);
	assert_eq!(output, b"before\n");
}

#[test]
fn deep_calls_of_a_function_with_many_locals_run_out_of_memory() {
	let locals: String = (0..1_000)
		.map(|index| format!("\tlocal unused_{index}: Int53 = 0\n"))
		.collect();
	let program = validated(&format!(
		r#"
file "main.fa"
entry main

function main(): Void {{
	call deep()
}}

function deep(): Void {{
{locals}	call deep()
}}
"#
	));
	let mut output = Vec::new();
	let mut errors = Vec::new();
	let status = fa_interpreter::run(&program, &mut output, &mut errors);
	assert_eq!(status, 101);
	assert!(output.is_empty());
	assert_eq!(errors, b"stop: out of memory\n");
}

#[test]
fn a_stack_overflow_exits_with_its_status_when_its_message_cannot_be_written() {
	let mut output = Vec::new();
	let status = fa_interpreter::run(&countdown(19_999, 0), &mut output, &mut BrokenWriter);
	assert_eq!(status, 101);
	assert!(output.is_empty());
}

#[test]
fn an_internal_error_exits_with_its_status_when_its_message_cannot_be_written() {
	let program = validated(
		r#"
file "main.fa"
entry main

function main(): Void {
	call console.log("before")
	local result: UInt8 = subtract(0, 1)
	call console.log("after")
}
"#,
	);
	let mut output = Vec::new();
	let status = fa_interpreter::run(&program, &mut output, &mut BrokenWriter);
	assert_eq!(status, 70);
	assert_eq!(output, b"before\n");
}

#[test]
fn console_error_writes_exact_lines_and_nothing_follows_a_stop() {
	let program = validated(
		r#"
file "main.fa"
entry main

function main(): Void {
	call console.error()
	call console.error(1, false, "s")
	local result: Int53 = add(9007199254740991, 1) or stop "Integer" at 4:2
	call console.error("after")
	call console.log("after")
}
"#,
	);
	let mut output = Vec::new();
	let mut errors = Vec::new();
	let status = fa_interpreter::run(&program, &mut output, &mut errors);
	assert_eq!(status, 101);
	assert!(output.is_empty());
	let message = concat!(
		"\n",
		"1 false s\n",
		"stop: integer overflow: 9007199254740992 doesn't fit in Integer\n",
		"  at main.fa:4:2\n",
	);
	assert_eq!(String::from_utf8(errors).unwrap(), message);
}

/// No valid program can break the promise of a `Float32` place: the validator refuses such a
/// constant. The interpreter verifies it all the same.
#[test]
fn a_float64_in_a_float32_place_is_an_internal_error() {
	let program = fa_ir::parse(
		r#"
file "main.fa"
entry main

function main(): Void {
	local single: Float32 = 0.1
	call console.log(single)
}
"#,
	)
	.unwrap();
	let mut output = Vec::new();
	let mut errors = Vec::new();
	let status = fa_interpreter::run(&program, &mut output, &mut errors);
	assert_eq!(status, 70);
	assert!(output.is_empty());
	let message = "internal error: 0.1 is outside Float32 (function main of main.fa)\n";
	assert_eq!(String::from_utf8(errors).unwrap(), message);
}

#[test]
fn arguments_are_a_fresh_array_each_time() {
	let program = validated(
		r#"
file "main.fa"
entry main

function main(): Int53 {
	local first: Array<String> = arguments()
	first[0] = "changed"
	local second: Array<String> = arguments()
	call console.log(first, second)
	return 7
}
"#,
	);
	let mut output = Vec::new();
	let mut errors = Vec::new();
	let args = ["a b".to_owned(), "🍉".to_owned()];
	let status = fa_interpreter::run_with_arguments(&program, &args, &mut output, &mut errors);
	assert_eq!(status, 7);
	assert_eq!(
		String::from_utf8(output).unwrap(),
		"[\"changed\", \"🍉\"] [\"a b\", \"🍉\"]\n"
	);
	assert!(errors.is_empty());
}

#[test]
fn evaluation_exports_structured_values_without_weakening_process_entries() {
	let program = fa_ir::parse(
		r#"
file "package.fa"
entry configuration

function configuration(): { name: String, modes: Array<String> } {
	local name: String = call label()
	local modes: Array<String> = array("bun")
	local result: { name: String, modes: Array<String> } = record(name, modes)
	return result
}

function label(): String {
	return "calculated"
}
"#,
	)
	.unwrap();
	assert!(fa_ir::validate(&program).is_err());
	fa_ir::validate_for_evaluation(&program).unwrap();
	let result = fa_interpreter::evaluate(&program, &mut Vec::new(), |value| {
		let mut fields = value.fields().unwrap();
		let (_, name) = fields.next().unwrap();
		let (_, modes) = fields.next().unwrap();
		(
			name.text().unwrap(),
			modes.items().unwrap().next().unwrap().text().unwrap(),
		)
	})
	.unwrap();
	assert_eq!(result, ("calculated".to_owned(), "bun".to_owned()));
}

#[test]
fn each_test_has_its_own_tasks_and_time() {
	let program = validated(
		r#"
file "tasks.test.fa"
entry %entry
test "first" %test0 at 1:1
test "second" %test1 at 9:1

async function %test0(): Void {
	defer_drain()
	start sleeps("detached", 10)
	stop "ends early" at 3:2
}

async function %test1(): Void {
	defer_drain()
	start sleeps("later", 20)
	start sleeps("sooner", 5)
	local closing: Boolean = call task.is_closing()
	call console.log("closing", closing)
}

function %entry(): Void {
}

async function sleeps(name: String, duration: Int53): Void {
	call time.sleep(duration)
	call console.log(name)
}
"#,
	);
	let outcomes = [0, 1, 1].map(|index| {
		let mut output = Vec::new();
		let mut errors = Vec::new();
		let status = fa_interpreter::run_test(&program, index, &mut output, &mut errors);
		(status, String::from_utf8(output).unwrap())
	});
	let second = || (0, "closing false\nsooner\nlater\n".to_string());
	assert_eq!(outcomes, [(101, String::new()), second(), second()]);
}
