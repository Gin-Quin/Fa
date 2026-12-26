//! Check the promises made by range analysis against the reference interpreter.
use std::fmt::Write;
use std::panic;
use std::sync::Arc;

use fa_conformance::on_every_core;
use fa_driver::{Target, compile, interpret};
use fa_ir::{
	BinaryOperator, Block, Builtin, Call, Callee, Constant, Local, Operand, Overflow, Statement,
	Value,
};

struct Random(u64);

impl Random {
	fn pick<T: Copy>(&mut self, choices: &[T]) -> T {
		self.0 ^= self.0 << 13;
		self.0 ^= self.0 >> 7;
		self.0 ^= self.0 << 17;
		choices[(self.0 % choices.len() as u64) as usize]
	}

	fn condition(&mut self, depth: usize) -> String {
		if depth > 0 {
			match self.pick(&["not", "and", "or", "", ""]) {
				"" => {}
				"not" => return format!("not ({})", self.condition(depth - 1)),
				operator => {
					return format!(
						"({}) {operator} ({})",
						self.condition(depth - 1),
						self.condition(depth - 1)
					);
				}
			}
		}
		let operator = self.pick(&["<", "<=", ">", ">=", "==", "!="]);
		let bound = self.pick(&["-128", "0", "1", "10", "127", "255", "start", "fuel"]);
		self.pick(&[
			"flag",
			"flag == active",
			"0 <= value < 10",
			&format!("value {operator} {bound}"),
			&format!("value {operator} (if flag {{ value = 256\n {bound} }} else {{ 0 }})"),
		])
		.to_owned()
	}

	fn change(&mut self) -> &'static str {
		self.pick(&[
			"value += 1",
			"value -= fuel",
			"value = start",
			"value = value * 2",
			"value = value + start",
			"flag = not flag",
			"flag = value < 0 or flag",
			"value = if flag { value - 1 } else if active { 0 } else { value + 1 }",
			"if value < 0 { return value }",
			"if flag { continue }",
			"if value == 10 { break }",
		])
	}

	fn repetition(&mut self, nested: bool) -> String {
		let counter = if nested { "fuelInner" } else { "fuel" };
		let rounds = self.pick(&[2, 3, 5, 8]);
		let header = if self.pick(&[true, false]) {
			format!("while {counter} > 0 {{")
		} else {
			format!("loop {{\n if {counter} <= 0 {{ break }}")
		};
		let condition = self.condition(2);
		let first = self.change();
		let second = self.change();
		let third = self.change();
		let middle = if !nested && self.pick(&[true, false]) {
			self.repetition(true)
		} else {
			self.pick(&[
				"flag = not flag",
				"assert value >= 0 or active",
				"value -= 1",
			])
			.to_owned()
		};
		let guard = self.pick(&[
			"0 <= value <= 255",
			"value >= 0 and value < 256",
			"not (value < 0 or value > 255)",
			"0 <= value < 128",
			"value >= 0",
			"flag",
			"0 <= value < 256",
			"value < 10 and value >= 0",
		]);
		format!(
			"mutable {counter} = {rounds}
{header}
 {counter} -= 1
 if {condition} {{ {first} }} else if flag {{ {second} }} else {{ {third} }}
 {middle}
 if {guard} {{
  let small: UInt8 = value
  value = small + 1
 }}
}}"
		)
	}

	fn program(&mut self, target: Target) -> String {
		let (minimum, maximum) = target.integer_bounds();
		let mut source = String::new();
		let mut calls = String::new();
		for name in ["first", "second"] {
			let (integer, lower, upper) = self.pick(&[
				("Integer", minimum, maximum),
				("Int8", -128, 127),
				("UInt8", 0, 255),
				("Int16", -32768, 32767),
				("Integer<min = -3, max = 10>", -3, 10),
			]);
			let repetition = self.repetition(false);
			let exit = self.pick(&[
				"return value",
				"if value < -128 or value > 127 { return start }\n let result: Int8 = value\n return result",
				"assert value >= 0 and value <= 255\n let result: UInt8 = value\n return result",
				"let result: Int8 = value + 1\n return result",
			]);
			writeln!(
				source,
				"function {name} = (start: {integer}, active: Boolean): Integer => {{
 mutable flag = active
 mutable value: Integer = start
 {repetition}
 {exit}
}}"
			)
			.unwrap();
			for (argument, active) in [(0, true), (lower, false), (upper, true), (1, false)] {
				writeln!(calls, "{name}({argument}, {active})").unwrap();
			}
		}
		source + &calls
	}
}

// After each unchecked arithmetic operation, print 1 inside loops and 0 elsewhere
// or for fuel updates. These are the only prints. A stop can cut a run short.
fn trace(block: &mut Block, locals: &[Local], inside_loop: bool) {
	for mut statement in std::mem::take(&mut block.statements) {
		let arithmetic = match &mut statement {
			Statement::Loop { body, .. } => {
				trace(body, locals, true);
				None
			}
			Statement::If {
				then_block,
				else_block,
				..
			} => {
				trace(then_block, locals, inside_loop);
				trace(else_block, locals, inside_loop);
				None
			}
			Statement::Declare {
				local,
				value: Some(value),
			}
			| Statement::Assign {
				place: fa_ir::Place { local, .. },
				value,
			} => match value {
				Value::Binary {
					operator:
						BinaryOperator::Add | BinaryOperator::Subtract | BinaryOperator::Multiply,
					overflow: Overflow::Impossible,
					..
				} => Some(*local),
				_ => None,
			},
			_ => None,
		};
		block.statements.push(statement);
		if let Some(local) = arithmetic {
			let counted = inside_loop && !locals[local.index()].name.starts_with("fuel");
			block.statements.push(Statement::Call(Call {
				callee: Callee::Builtin(Builtin::ConsoleLog),
				arguments: vec![Operand::Constant(Constant::Integer(
					i128::from(counted).into(),
				))],
			}));
		}
	}
}

fn run(source: &str, target: Target) -> Option<(usize, usize)> {
	let mut program = compile(source, "generated.fa", target).unwrap().program?;
	for function in program.functions.iter_mut().map(Arc::make_mut) {
		trace(&mut function.body, &function.locals, false);
	}
	fa_ir::validate(&program).unwrap();
	let mut output = Vec::new();
	let mut errors = Vec::new();
	let status = interpret(&program, &mut output, &mut errors);
	assert!(
		matches!(status, 0 | 101),
		"status {status}: {}",
		String::from_utf8_lossy(&errors)
	);
	let count = |marker| output.iter().filter(|&&byte| byte == marker).count();
	Some((count(b'\n'), count(b'1')))
}

#[test]
fn generated_facts_hold_at_runtime() {
	const PROGRAMS: usize = 3000;
	let indices: Vec<_> = (1..=PROGRAMS as u64).collect();
	let runs = on_every_core(&indices, |index| {
		let seed = index.wrapping_mul(0x75ac_3e97_dc34_1b29);
		let mut random = Random(seed);
		let target = random.pick(&[Target::Native, Target::JavaScript]);
		let source = random.program(target);
		panic::catch_unwind(|| run(&source, target))
			.unwrap_or_else(|_| panic!("seed {seed:#x} ({target:?})\n{source}"))
	});
	let mut accepted = 0;
	let mut operations = 0;
	let mut inside_loops = 0;
	for (total, in_loops) in runs.into_iter().flatten() {
		accepted += 1;
		operations += total;
		inside_loops += in_loops;
	}
	println!(
		"{accepted} accepted, {} refused, {operations} unchecked operations, {inside_loops} in loops excluding fuel",
		PROGRAMS - accepted
	);
	assert!(accepted * 4 >= PROGRAMS);
	assert!(inside_loops > 0);
}

/// Both spellings of every position must agree, including at the boundary
/// where the selected item itself is removed.
#[test]
fn removing_an_item_preserves_only_references_before_it() {
	for length in 1_i32..=5 {
		let items: Vec<_> = (10..10 + length).collect();
		for selected in -length..length {
			for removed in -length..length {
				let item = selected.rem_euclid(length) as usize;
				let start = removed.rem_euclid(length) as usize;
				let taken = format!("{}\n", items[start]);
				for read in ["items[index]", "items.get(index)"] {
					for (change, output) in [
						("items.delete(start)", ""),
						("console.log(items.take(start))", taken.as_str()),
					] {
						let source = format!(
							"mutable items = {items:?}\nlet index = {selected}\nuse current = {read}\n\
							 let start = {removed}\n{change}\nconsole.log(current)"
						);
						let expected = (item < start).then(|| format!("{output}{}\n", items[item]));
						check_removal(&source, expected.as_deref());
					}
				}
			}
		}
	}
}

fn check_removal(source: &str, expected: Option<&str>) {
	for target in [Target::JavaScript, Target::Native] {
		let result = compile(source, "removal.fa", target).unwrap();
		let Some(expected) = expected else {
			assert!(result.program.is_none(), "{source}");
			assert!(
				matches!(result.diagnostics.as_slice(), [error]
					if error.code == Some("REF001") && error.span.start == source.rfind("current").unwrap()),
				"{source}\n{:?}",
				result.diagnostics
			);
			continue;
		};
		assert!(
			result.diagnostics.is_empty(),
			"{source}\n{:?}",
			result.diagnostics
		);
		let mut output = Vec::new();
		let mut errors = Vec::new();
		let status = interpret(&result.program.unwrap(), &mut output, &mut errors);
		assert_eq!(status, 0, "{source}\n{}", String::from_utf8_lossy(&errors));
		assert_eq!(output, expected.as_bytes(), "{source}");
	}
}
