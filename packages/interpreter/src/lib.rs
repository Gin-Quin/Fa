//! The interpreter of Fa: it runs the intermediate representation, and every other engine
//! must behave like it. `design/intermediate-representation.md` gives the meaning of a program.

use std::cmp::Ordering;
use std::io::Write;
use std::panic::resume_unwind;
use std::thread;

use fa_ir::{
	BinaryOperator, Block, Builtin, Call, Callee, Constant, Function, Label, LocalId, Operand,
	Overflow, Program, Statement, Type, UnaryOperator, Value,
};

const MAXIMUM_DEPTH: usize = 40_000;
// x86-64 debug frames measured with objdump: 2,944 bytes per call and body, 1,120 per nested block.
const STACK_SIZE: usize = MAXIMUM_DEPTH * 1_472 * 2;

/// Runs a program that passed `fa_ir::validate`, and gives its exit status.
pub fn run(
	program: &Program,
	standard_output: &mut (dyn Write + Send),
	standard_error: &mut (dyn Write + Send),
) -> i32 {
	let output = Output {
		standard_output,
		standard_error,
	};
	let worker = thread::Builder::new().stack_size(STACK_SIZE);
	let result = thread::scope(|scope| {
		worker
			.spawn_scoped(scope, move || interpret(program, output))
			.map(thread::ScopedJoinHandle::join)
	});
	match result {
		Ok(Ok(status)) => status,
		Ok(Err(payload)) => resume_unwind(payload),
		Err(_) => {
			let _ = writeln!(standard_error, "error: cannot start the interpreter thread");
			1
		}
	}
}

fn interpret(program: &Program, mut output: Output) -> i32 {
	let entry = Frame {
		program,
		output: &mut output,
		function: program.function(program.entry),
		depth: 0,
		locals: Vec::new(),
	};
	match entry.execute() {
		Ok(_) => 0,
		Err(status) => status,
	}
}

struct Output<'writer> {
	standard_output: &'writer mut (dyn Write + Send),
	standard_error: &'writer mut (dyn Write + Send),
}

impl Output<'_> {
	fn write(&mut self, destination: Builtin, line: String) -> Result<(), i32> {
		let writer = match destination {
			Builtin::ConsoleLog => &mut self.standard_output,
			Builtin::ConsoleError => &mut self.standard_error,
		};
		writer.write_all(line.as_bytes()).map_err(|_| 1)
	}

	fn stop(&mut self, reason: String, location: &str) -> i32 {
		let message = format!("stop: {reason}\n  at {location}\n");
		match self.write(Builtin::ConsoleError, message) {
			Ok(()) => 101,
			Err(status) => status,
		}
	}
}

struct Frame<'program, 'writer> {
	program: &'program Program,
	output: &'program mut Output<'writer>,
	function: &'program Function,
	depth: usize,
	locals: Vec<Option<Constant>>,
}

enum Flow {
	Completed,
	Break(Label),
	Continue(Label),
	Return(Option<Constant>),
}

impl Frame<'_, '_> {
	fn enter(&mut self) -> Result<(), i32> {
		if self.depth == MAXIMUM_DEPTH {
			return Err(self
				.output
				.stop("call stack overflow".into(), &self.function.file));
		}
		self.depth += 1;
		Ok(())
	}

	fn execute(mut self) -> Result<Option<Constant>, i32> {
		self.enter()?;
		self.locals.resize(self.function.locals.len(), None);
		match self.block(&self.function.body)? {
			Flow::Completed => Ok(None),
			Flow::Return(value) => Ok(value),
			Flow::Break(_) | Flow::Continue(_) => unreachable!(),
		}
	}

	fn block(&mut self, block: &Block) -> Result<Flow, i32> {
		self.enter()?;
		let mut flow = Flow::Completed;
		for statement in &block.statements {
			flow = self.statement(statement)?;
			if !matches!(flow, Flow::Completed) {
				break;
			}
		}
		self.depth -= 1;
		Ok(flow)
	}

	fn statement(&mut self, statement: &Statement) -> Result<Flow, i32> {
		match statement {
			Statement::Declare { local, value: None } => self.locals[local.index()] = None,
			Statement::Declare {
				local,
				value: Some(value),
			}
			| Statement::Assign { local, value } => {
				self.locals[local.index()] = Some(self.evaluate(*local, value)?);
			}
			Statement::Call(call) => {
				self.call(call)?;
			}
			Statement::If {
				condition,
				then_block,
				else_block,
			} => {
				return self.block(if boolean(self.read(condition)) {
					then_block
				} else {
					else_block
				});
			}
			Statement::Loop { label, body } => loop {
				match self.block(body)? {
					Flow::Completed => {}
					Flow::Continue(target) if target == *label => {}
					Flow::Break(target) if target == *label => break,
					flow => return Ok(flow),
				}
			},
			Statement::Break(label) => return Ok(Flow::Break(*label)),
			Statement::Continue(label) => return Ok(Flow::Continue(*label)),
			Statement::Return(value) => {
				return Ok(Flow::Return(
					value.as_ref().map(|operand| self.read(operand).clone()),
				));
			}
		}
		Ok(Flow::Completed)
	}

	fn read<'value>(&'value self, operand: &'value Operand) -> &'value Constant {
		match operand {
			Operand::Constant(value) => value,
			Operand::Local(local) => self.locals[local.index()]
				.as_ref()
				.expect("assigned before read"),
		}
	}

	fn call(&mut self, call: &Call) -> Result<Option<Constant>, i32> {
		let arguments = call.arguments.iter().map(|operand| self.read(operand));
		match call.callee {
			Callee::Function(identifier) => Frame {
				locals: arguments.cloned().map(Some).collect(),
				program: self.program,
				output: self.output,
				function: self.program.function(identifier),
				depth: self.depth,
			}
			.execute(),
			Callee::Builtin(destination) => {
				let mut line = arguments.map(text).collect::<Vec<_>>().join(" ");
				line.push('\n');
				self.output.write(destination, line)?;
				Ok(None)
			}
		}
	}

	fn evaluate(&mut self, local: LocalId, value: &Value) -> Result<Constant, i32> {
		use BinaryOperator::*;
		use Constant::{Boolean, String};
		use UnaryOperator::*;

		Ok(match value {
			Value::Use(operand) => self.read(operand).clone(),
			Value::Call(call) => self.call(call)?.expect("call returns a value"),
			Value::Unary {
				operator,
				operand,
				overflow,
			} => {
				let operand = self.read(operand);
				match operator {
					Negate => self.arithmetic(local, integer(operand).checked_neg(), overflow)?,
					Not => Boolean(!boolean(operand)),
					ToText => String(text(operand)),
				}
			}
			Value::Binary {
				operator,
				left,
				right,
				overflow,
			} => {
				let left = self.read(left);
				let right = self.read(right);
				match operator {
					Add => {
						self.arithmetic(local, integer(left).checked_add(integer(right)), overflow)?
					}
					Subtract => {
						self.arithmetic(local, integer(left).checked_sub(integer(right)), overflow)?
					}
					Multiply => {
						self.arithmetic(local, integer(left).checked_mul(integer(right)), overflow)?
					}
					Equal => Boolean(left == right),
					NotEqual => Boolean(left != right),
					Less => Boolean(compare(left, right).is_lt()),
					LessOrEqual => Boolean(compare(left, right).is_le()),
					Greater => Boolean(compare(left, right).is_gt()),
					GreaterOrEqual => Boolean(compare(left, right).is_ge()),
					Concatenate => String(text(left) + &text(right)),
				}
			}
		})
	}

	fn arithmetic(
		&mut self,
		local: LocalId,
		result: Option<i128>,
		overflow: &Overflow,
	) -> Result<Constant, i32> {
		let destination = self.function.local(local).value_type;
		let Type::Integer(range) = destination else {
			unreachable!()
		};
		if let Some(value) = result
			&& (*overflow == Overflow::Impossible || range.contains(value))
		{
			return Ok(Constant::Integer(value));
		}
		let (name, location) = match overflow {
			Overflow::Stop {
				type_name,
				location,
			} => (
				type_name.clone(),
				format!(
					"{}:{}:{}",
					self.function.file, location.line, location.column
				),
			),
			// A failed i128 operation still stops, even without source metadata.
			Overflow::Impossible => (destination.to_string(), self.function.file.clone()),
		};
		let value = result.map_or_else(|| "the result".into(), |number| number.to_string());
		let reason = format!("integer overflow: {value} doesn't fit in {name}");
		Err(self.output.stop(reason, &location))
	}
}

fn boolean(value: &Constant) -> bool {
	let Constant::Boolean(value) = value else {
		unreachable!()
	};
	*value
}

fn integer(value: &Constant) -> i128 {
	let Constant::Integer(value) = value else {
		unreachable!()
	};
	*value
}

fn compare(left: &Constant, right: &Constant) -> Ordering {
	match (left, right) {
		(Constant::Integer(left), Constant::Integer(right)) => left.cmp(right),
		(Constant::String(left), Constant::String(right)) => {
			left.encode_utf16().cmp(right.encode_utf16())
		}
		_ => unreachable!(),
	}
}

fn text(value: &Constant) -> String {
	match value {
		Constant::Integer(number) => number.to_string(),
		Constant::Boolean(boolean) => boolean.to_string(),
		Constant::String(string) => string.clone(),
	}
}
