//! The direct translation of section 3 of `design/javascript-output.md`: one JavaScript
//! statement per statement of the IR.

use fa_ir::{
	BinaryOperator, Block, Builtin, Call, Callee, Constant, FunctionId, LocalId, Location, Operand,
	Overflow, Program, Range, Statement, Type, UnaryOperator, Value,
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

fn calls(statement: &Statement, entry: FunctionId) -> bool {
	matches!(statement, Statement::Call(call) if call.callee == Callee::Function(entry))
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
				value: value.as_ref().map(|value| self.value(*local, value)),
			},
			Statement::Assign { local, value } => tree::Statement::Assign {
				local: *local,
				value: self.value(*local, value),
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

	fn value(&self, local: LocalId, value: &Value) -> Expression {
		match value {
			Value::Use(operand) => self.operand(operand),
			Value::Unary {
				operator,
				operand,
				overflow,
			} => self.unary(local, *operator, operand, overflow),
			Value::Binary {
				operator,
				left,
				right,
				overflow,
			} => self.binary(local, *operator, left, right, overflow),
			Value::Call(call) => self.call(call),
		}
	}

	fn unary(
		&self,
		local: LocalId,
		operator: UnaryOperator,
		operand: &Operand,
		overflow: &Overflow,
	) -> Expression {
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
				} => self.checked(local, Helper::Negate, vec![value], type_name, *location),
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
		local: LocalId,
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
			return self.checked(local, helper, vec![left, right], type_name, *location);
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

	/// The destination gives the bounds. The source type name is only for the message.
	fn checked(
		&self,
		local: LocalId,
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
		let Type::Integer(range) = self.function.local(local).value_type else {
			unreachable!("arithmetic requires an integer destination");
		};
		let explicit_bounds = range != Range::INT53;
		if explicit_bounds {
			arguments.push(Expression::Integer(range.minimum));
			arguments.push(Expression::Integer(range.maximum));
		}
		Expression::Call {
			callee: tree::Callee::Helper {
				helper,
				explicit_bounds,
			},
			arguments,
		}
	}

	fn call(&self, call: &Call) -> Expression {
		let callee = match call.callee {
			Callee::Function(function) => tree::Callee::Function(function),
			Callee::Builtin(builtin) => tree::Callee::Builtin(builtin),
		};
		let arguments = if self.needs_template(call) {
			vec![self.joined(&call.arguments)]
		} else {
			call.arguments
				.iter()
				.map(|argument| self.operand(argument))
				.collect()
		};
		Expression::Call { callee, arguments }
	}

	/// Bun prints at most 255 console arguments and interprets directives such as `%s`
	/// in a string followed by another argument. One joined string avoids both limits.
	fn needs_template(&self, call: &Call) -> bool {
		let console = matches!(
			call.callee,
			Callee::Builtin(Builtin::ConsoleLog | Builtin::ConsoleError)
		);
		let mut followed = call.arguments.iter().rev().skip(1);
		let may_format = |argument: &Operand| match argument {
			Operand::Constant(Constant::String(text)) => text.contains('%'),
			operand => self.is_string(operand),
		};
		console && (call.arguments.len() > 255 || followed.any(may_format))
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
