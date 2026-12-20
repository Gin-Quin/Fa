//! The direct translation of section 3 of `design/javascript-output.md`: one JavaScript
//! statement per statement of the IR.

use fa_ir::{
	BinaryOperator, Block, Builtin, Call, Callee, Constant, FunctionId, Location, Operand,
	Overflow, Program, Statement, Type, UnaryOperator, Value,
};

use crate::tree::{self, Expression, Helper, Operator};

pub fn module(program: &Program) -> tree::Module {
	let entry = program.entry;
	// A `return` cannot stand at the top level of a module, and a call needs a function.
	let returns = any_statement(&program.function(entry).body, &|statement| {
		matches!(statement, Statement::Return(_))
	});
	let called = program
		.functions
		.iter()
		.any(|function| any_statement(&function.body, &|statement| calls(statement, entry)));
	let entry_is_function = returns || called;
	let functions = (0..program.functions.len())
		.map(|index| FunctionId(index as u32))
		.filter(|id| *id != entry || entry_is_function)
		.map(|id| function(program, id))
		.collect();
	let top_level = if entry_is_function {
		tree::Function {
			id: entry,
			body: vec![tree::Statement::Expression(Expression::Call {
				callee: tree::Callee::Function(entry),
				arguments: Vec::new(),
			})],
		}
	} else {
		function(program, entry)
	};
	tree::Module {
		functions,
		top_level,
	}
}

fn function(program: &Program, id: FunctionId) -> tree::Function {
	let function = program.function(id);
	tree::Function {
		id,
		body: Translator { function }.block(&function.body),
	}
}

fn any_statement(block: &Block, predicate: &dyn Fn(&Statement) -> bool) -> bool {
	block.statements.iter().any(|statement| {
		predicate(statement)
			|| match statement {
				Statement::If {
					then_block,
					else_block,
					..
				} => any_statement(then_block, predicate) || any_statement(else_block, predicate),
				Statement::Loop { body, .. } => any_statement(body, predicate),
				_ => false,
			}
	})
}

fn calls(statement: &Statement, function: FunctionId) -> bool {
	let call = match statement {
		Statement::Call(call)
		| Statement::Declare {
			value: Some(Value::Call(call)),
			..
		}
		| Statement::Assign {
			value: Value::Call(call),
			..
		} => call,
		_ => return false,
	};
	call.callee == Callee::Function(function)
}

struct Translator<'program> {
	function: &'program fa_ir::Function,
}

impl Translator<'_> {
	fn block(&self, block: &Block) -> Vec<tree::Statement> {
		block
			.statements
			.iter()
			.map(|statement| self.statement(statement))
			.collect()
	}

	fn statement(&self, statement: &Statement) -> tree::Statement {
		match statement {
			Statement::Declare { local, value } => tree::Statement::Declare {
				local: *local,
				value: value.as_ref().map(|value| self.value(value)),
			},
			Statement::Assign { local, value } => tree::Statement::Assign {
				local: *local,
				value: self.value(value),
			},
			Statement::Call(call) => tree::Statement::Expression(self.call(call)),
			Statement::If {
				condition,
				then_block,
				else_block,
			} => tree::Statement::If {
				condition: self.operand(condition),
				then_block: self.block(then_block),
				else_block: self.block(else_block),
			},
			Statement::Loop { label, body } => tree::Statement::While {
				label: *label,
				condition: Expression::Boolean(true),
				body: self.block(body),
			},
			Statement::Break(label) => tree::Statement::Break(*label),
			Statement::Continue(label) => tree::Statement::Continue(*label),
			Statement::Return(value) => {
				tree::Statement::Return(value.as_ref().map(|value| self.operand(value)))
			}
		}
	}

	fn value(&self, value: &Value) -> Expression {
		match value {
			Value::Use(operand) => self.operand(operand),
			Value::Unary {
				operator,
				operand,
				overflow,
			} => self.unary(*operator, operand, overflow),
			Value::Binary {
				operator,
				left,
				right,
				overflow,
			} => self.binary(*operator, left, right, overflow),
			Value::Call(call) => self.call(call),
		}
	}

	fn unary(&self, operator: UnaryOperator, operand: &Operand, overflow: &Overflow) -> Expression {
		let value = self.operand(operand);
		match operator {
			UnaryOperator::Negate => match overflow {
				// `0 - a` and not `-a`, which makes `-0` from `0`.
				Overflow::Impossible => {
					Expression::binary(Operator::Subtract, Expression::Integer(0), value)
				}
				Overflow::Stop {
					type_name,
					location,
				} => self.checked(Helper::Negate, vec![value], type_name, *location),
			},
			UnaryOperator::Not => Expression::Not(Box::new(value)),
			UnaryOperator::ToText if self.is_string(operand) => value,
			UnaryOperator::ToText => Expression::Call {
				callee: tree::Callee::String,
				arguments: vec![value],
			},
		}
	}

	fn binary(
		&self,
		operator: BinaryOperator,
		left: &Operand,
		right: &Operand,
		overflow: &Overflow,
	) -> Expression {
		let (left, right) = (self.operand(left), self.operand(right));
		if let Overflow::Stop {
			type_name,
			location,
		} = overflow
		{
			// The validator allows `or stop` on arithmetic only.
			let helper = match operator {
				BinaryOperator::Add => Helper::Add,
				BinaryOperator::Subtract => Helper::Subtract,
				_ => Helper::Multiply,
			};
			return self.checked(helper, vec![left, right], type_name, *location);
		}
		let operator = match operator {
			BinaryOperator::Add => Operator::Add,
			BinaryOperator::Subtract => Operator::Subtract,
			// `+ 0` turns the `-0` of a product into the one zero of Fa.
			BinaryOperator::Multiply => {
				let product = Expression::binary(Operator::Multiply, left, right);
				return Expression::binary(Operator::Add, product, Expression::Integer(0));
			}
			BinaryOperator::Equal => Operator::Equal,
			BinaryOperator::NotEqual => Operator::NotEqual,
			BinaryOperator::Less => Operator::Less,
			BinaryOperator::LessOrEqual => Operator::LessOrEqual,
			BinaryOperator::Greater => Operator::Greater,
			BinaryOperator::GreaterOrEqual => Operator::GreaterOrEqual,
			BinaryOperator::Concatenate => Operator::Concatenate,
		};
		Expression::binary(operator, left, right)
	}

	/// A call of the helper that runs the operation and stops the program outside the safe
	/// integers, with the type name and the place for the message.
	fn checked(
		&self,
		helper: Helper,
		mut arguments: Vec<Expression>,
		type_name: &str,
		location: Location,
	) -> Expression {
		let place = format!(
			"{}:{}:{}",
			self.function.file, location.line, location.column
		);
		arguments.push(Expression::String(type_name.to_string()));
		arguments.push(Expression::String(place));
		Expression::Call {
			callee: tree::Callee::Helper(helper),
			arguments,
		}
	}

	fn call(&self, call: &Call) -> Expression {
		let callee = match call.callee {
			Callee::Function(function) => tree::Callee::Function(function),
			Callee::Builtin(builtin) => tree::Callee::Builtin(builtin),
		};
		let arguments = if self.may_format(call) {
			vec![self.joined(&call.arguments)]
		} else {
			call.arguments
				.iter()
				.map(|argument| self.operand(argument))
				.collect()
		};
		Expression::Call { callee, arguments }
	}

	/// Bun reads `%d`, `%s` and the other directives in a string argument of a console call
	/// when more arguments follow it, where Fa writes the text as it is. One argument is never
	/// read so.
	fn may_format(&self, call: &Call) -> bool {
		let console = matches!(
			call.callee,
			Callee::Builtin(Builtin::ConsoleLog | Builtin::ConsoleError)
		);
		let followed = call.arguments.iter().rev().skip(1);
		console
			&& followed.into_iter().any(|argument| match argument {
				Operand::Constant(Constant::String(text)) => text.contains('%'),
				operand => self.is_string(operand),
			})
	}

	/// The arguments of a console call as one template, separated by one space as the console
	/// separates them.
	fn joined(&self, arguments: &[Operand]) -> Expression {
		let mut parts = Vec::new();
		for (index, argument) in arguments.iter().enumerate() {
			if index > 0 {
				tree::push_text(&mut parts, " ");
			}
			tree::push_value(&mut parts, self.operand(argument));
		}
		Expression::Template(parts)
	}

	fn is_string(&self, operand: &Operand) -> bool {
		match operand {
			Operand::Constant(constant) => matches!(constant, Constant::String(_)),
			Operand::Local(local) => self.function.local(*local).value_type == Type::String,
		}
	}

	fn operand(&self, operand: &Operand) -> Expression {
		match operand {
			Operand::Constant(Constant::Integer(value)) => Expression::Integer(*value),
			Operand::Constant(Constant::Boolean(value)) => Expression::Boolean(*value),
			Operand::Constant(Constant::String(text)) => Expression::String(text.clone()),
			Operand::Local(local) => Expression::Local(*local),
		}
	}
}
