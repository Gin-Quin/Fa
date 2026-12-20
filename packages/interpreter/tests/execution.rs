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
	assert_eq!(errors, b"stop: call stack overflow\n  at count.fa\n");
}

#[test]
fn flat_recursion_stops_when_the_last_block_exceeds_the_limit() {
	// The entry and 19,999 calls occupy 40,000 levels before the final if.
	assert_stack_overflow(countdown(19_999, 0));
}

#[test]
fn recursion_inside_fifty_nested_blocks_stops_at_the_same_limit() {
	// Each round keeps 52 levels open, so the 770th round crosses the limit.
	assert_stack_overflow(countdown(771, 50));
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
fn failing_to_write_a_stop_exits_with_status_one() {
	let mut output = Vec::new();
	let status = fa_interpreter::run(&validated(OVERFLOW), &mut output, &mut BrokenWriter);
	assert_eq!(status, 1);
	assert_eq!(output, b"before\ninside\n");
}
