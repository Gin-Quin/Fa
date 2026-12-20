//! The JavaScript the generator writes, as a tree: only what the output of level 0 uses.

use fa_ir::{Builtin, FunctionId, Label, LocalId};

/// A function of the program, or the statements of the entry written at the top level.
pub struct Function {
	pub id: FunctionId,
	pub body: Vec<Statement>,
}

pub struct Module {
	/// The functions written as JavaScript functions, in the order of the program.
	pub functions: Vec<Function>,
	/// The statements at the top level: the body of the entry, or a call of it.
	pub top_level: Function,
}

pub enum Statement {
	Declare {
		local: LocalId,
		value: Option<Expression>,
	},
	Assign {
		local: LocalId,
		value: Expression,
	},
	Expression(Expression),
	If {
		condition: Expression,
		then_block: Vec<Statement>,
		else_block: Vec<Statement>,
	},
	While {
		label: Label,
		condition: Expression,
		body: Vec<Statement>,
	},
	Break(Label),
	Continue(Label),
	Return(Option<Expression>),
}

pub enum Expression {
	Local(LocalId),
	Integer(i128),
	Boolean(bool),
	String(String),
	Not(Box<Expression>),
	Binary {
		operator: Operator,
		left: Box<Expression>,
		right: Box<Expression>,
	},
	Conditional {
		condition: Box<Expression>,
		then_value: Box<Expression>,
		else_value: Box<Expression>,
	},
	Call {
		callee: Callee,
		arguments: Vec<Expression>,
	},
	Template(Vec<TemplatePart>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Operator {
	Add,
	Subtract,
	Multiply,
	/// `+` on two strings, kept apart from `Add` so that templates never take in a number sum.
	Concatenate,
	Equal,
	NotEqual,
	Less,
	LessOrEqual,
	Greater,
	GreaterOrEqual,
	And,
	Or,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Callee {
	Function(FunctionId),
	Builtin(Builtin),
	Helper(Helper),
	/// The global `String`, which converts without any effect.
	String,
}

/// The functions written at the end of the module, for the operations that check their result.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Helper {
	Add,
	Subtract,
	Multiply,
	Negate,
	Overflow,
}

pub enum TemplatePart {
	Text(String),
	Value(Expression),
}

/// Adds a value to the parts of a template. A constant is written as its text, which is the
/// text JavaScript gives it.
pub fn push_value(parts: &mut Vec<TemplatePart>, value: Expression) {
	match value {
		Expression::String(text) => push_text(parts, &text),
		Expression::Integer(integer) => push_text(parts, &integer.to_string()),
		Expression::Boolean(boolean) => push_text(parts, &boolean.to_string()),
		other => parts.push(TemplatePart::Value(other)),
	}
}

/// Adds a text to the parts of a template, after the text that ends them if there is one.
pub fn push_text(parts: &mut Vec<TemplatePart>, text: &str) {
	match parts.last_mut() {
		Some(TemplatePart::Text(previous)) => previous.push_str(text),
		_ => parts.push(TemplatePart::Text(text.to_string())),
	}
}

impl Expression {
	pub fn binary(operator: Operator, left: Expression, right: Expression) -> Expression {
		Expression::Binary {
			operator,
			left: Box::new(left),
			right: Box::new(right),
		}
	}

	/// The expression that is true when `self` is false. It removes a `!` rather than adds one.
	pub fn negated(self) -> Expression {
		match self {
			Expression::Not(operand) => *operand,
			other => Expression::Not(Box::new(other)),
		}
	}

	/// The operands, in the order JavaScript evaluates them.
	pub fn operands(&self) -> Vec<&Expression> {
		match self {
			Expression::Local(_)
			| Expression::Integer(_)
			| Expression::Boolean(_)
			| Expression::String(_) => Vec::new(),
			Expression::Not(operand) => vec![operand],
			Expression::Binary { left, right, .. } => vec![left, right],
			Expression::Conditional {
				condition,
				then_value,
				else_value,
			} => vec![condition, then_value, else_value],
			Expression::Call { arguments, .. } => arguments.iter().collect(),
			Expression::Template(parts) => parts
				.iter()
				.filter_map(|part| match part {
					TemplatePart::Text(_) => None,
					TemplatePart::Value(value) => Some(value),
				})
				.collect(),
		}
	}

	pub fn operands_mut(&mut self) -> Vec<&mut Expression> {
		match self {
			Expression::Local(_)
			| Expression::Integer(_)
			| Expression::Boolean(_)
			| Expression::String(_) => Vec::new(),
			Expression::Not(operand) => vec![operand],
			Expression::Binary { left, right, .. } => vec![left, right],
			Expression::Conditional {
				condition,
				then_value,
				else_value,
			} => vec![condition, then_value, else_value],
			Expression::Call { arguments, .. } => arguments.iter_mut().collect(),
			Expression::Template(parts) => parts
				.iter_mut()
				.filter_map(|part| match part {
					TemplatePart::Text(_) => None,
					TemplatePart::Value(value) => Some(value),
				})
				.collect(),
		}
	}

	/// The operands that run each time the expression runs, in order: all of them but the right
	/// side of `&&` and `||` and the two sides of a conditional.
	pub fn unconditional_operands(&self) -> Vec<&Expression> {
		match self {
			Expression::Binary {
				operator: Operator::And | Operator::Or,
				left,
				..
			} => vec![left],
			Expression::Conditional { condition, .. } => vec![condition],
			other => other.operands(),
		}
	}

	/// Every local the expression reads, each time it appears.
	pub fn reads(&self, found: &mut Vec<LocalId>) {
		if let Expression::Local(local) = self {
			found.push(*local);
		}
		for operand in self.operands() {
			operand.reads(found);
		}
	}

	/// Whether running the expression can be seen: a call other than `String`, or a check.
	pub fn has_effects(&self) -> bool {
		self.is_seen_call() || self.operands().into_iter().any(Expression::has_effects)
	}

	/// Whether the expression is itself a call whose running can be seen: any call but `String`.
	pub fn is_seen_call(&self) -> bool {
		matches!(self, Expression::Call { callee, .. } if *callee != Callee::String)
	}

	/// Replaces each read of `local` with `value`, which the caller gives for one read only.
	pub fn substitute(&mut self, local: LocalId, value: &mut Option<Expression>) {
		if matches!(self, Expression::Local(read) if *read == local)
			&& let Some(value) = value.take()
		{
			*self = value;
			return;
		}
		for operand in self.operands_mut() {
			operand.substitute(local, value);
		}
	}
}

impl Statement {
	/// The expressions of the statement itself, without those of its blocks.
	pub fn expressions(&self) -> Vec<&Expression> {
		match self {
			Statement::Declare { value, .. } => value.iter().collect(),
			Statement::Assign { value, .. } | Statement::Expression(value) => vec![value],
			Statement::If { condition, .. } | Statement::While { condition, .. } => {
				vec![condition]
			}
			Statement::Return(value) => value.iter().collect(),
			Statement::Break(_) | Statement::Continue(_) => Vec::new(),
		}
	}

	pub fn expressions_mut(&mut self) -> Vec<&mut Expression> {
		match self {
			Statement::Declare { value, .. } => value.iter_mut().collect(),
			Statement::Assign { value, .. } | Statement::Expression(value) => vec![value],
			Statement::If { condition, .. } | Statement::While { condition, .. } => {
				vec![condition]
			}
			Statement::Return(value) => value.iter_mut().collect(),
			Statement::Break(_) | Statement::Continue(_) => Vec::new(),
		}
	}

	pub fn blocks(&self) -> Vec<&Vec<Statement>> {
		match self {
			Statement::If {
				then_block,
				else_block,
				..
			} => vec![then_block, else_block],
			Statement::While { body, .. } => vec![body],
			_ => Vec::new(),
		}
	}

	pub fn blocks_mut(&mut self) -> Vec<&mut Vec<Statement>> {
		match self {
			Statement::If {
				then_block,
				else_block,
				..
			} => vec![then_block, else_block],
			Statement::While { body, .. } => vec![body],
			_ => Vec::new(),
		}
	}
}
