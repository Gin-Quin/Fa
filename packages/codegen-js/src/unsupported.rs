//! JavaScript numbers represent every integer in `Int53` exactly. Refuse any type whose
//! range extends outside it and any constant outside it, even in an unused function.

use std::fmt::{self, Display, Formatter};

use fa_ir::{Block, Constant, Function, Operand, Program, Range, Statement, Type, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported {
	/// The name of the function that holds the refused construct.
	pub function: String,
	pub refused: Refused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
	Local {
		name: String,
		value_type: Type,
	},
	Result(Type),
	Errors(Type),
	/// An integer constant, outside the safe integers.
	Constant(i128),
}

impl Display for Unsupported {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		let function = &self.function;
		match &self.refused {
			Refused::Local { name, value_type } => write!(
				output,
				"the local `{name}` of the function `{function}` has the type {value_type}"
			)?,
			Refused::Result(value_type) => write!(
				output,
				"the result of the function `{function}` has the type {value_type}"
			)?,
			Refused::Errors(value_type) => {
				write!(output, "the function `{function}` throws {value_type}")?
			}
			Refused::Constant(value) => write!(
				output,
				"the constant {value} in the function `{function}` is outside Int53"
			)?,
		}
		output.write_str(": JavaScript generation requires integers within Int53")
	}
}

pub fn check(program: &Program) -> Result<(), Unsupported> {
	for function in &program.functions {
		if let Some(refused) = refused(function) {
			return Err(Unsupported {
				function: function.name.clone(),
				refused,
			});
		}
	}
	Ok(())
}

fn refused(function: &Function) -> Option<Refused> {
	if outside_int53(&function.result) {
		return Some(Refused::Result(function.result.clone()));
	}
	if let Some(errors) = &function.errors
		&& outside_int53(errors)
	{
		return Some(Refused::Errors(errors.clone()));
	}
	if let Some(local) = function
		.locals
		.iter()
		.find(|local| outside_int53(&local.value_type))
	{
		return Some(Refused::Local {
			name: local.name.clone(),
			value_type: local.value_type.clone(),
		});
	}
	let mut operands = Vec::new();
	collect_operands(&function.body, &mut operands);
	operands.into_iter().find_map(refused_operand)
}

fn refused_operand(operand: &Operand) -> Option<Refused> {
	match operand {
		Operand::Place(place) => place.indices().find_map(refused_operand),
		Operand::Constant(Constant::Integer(value)) if !Range::INT53.contains(*value) => {
			Some(Refused::Constant(*value))
		}
		_ => None,
	}
}

fn outside_int53(value_type: &Type) -> bool {
	match value_type {
		Type::Array(item) => outside_int53(item),
		Type::Union(types) => types.iter().any(outside_int53),
		Type::Integer(range) => !Range::INT53.includes(*range),
		Type::Enumeration(members) => members
			.iter()
			.any(|member| !Range::INT53.contains(member.value)),
		_ if let Some(fields) = value_type.fields() => {
			fields.iter().any(|field| outside_int53(&field.value_type))
		}
		_ => false,
	}
}

fn collect_operands<'program>(block: &'program Block, operands: &mut Vec<&'program Operand>) {
	for statement in &block.statements {
		match statement {
			Statement::Declare { value, .. } => value
				.iter()
				.for_each(|value| value_operands(value, operands)),
			Statement::Assign { place, value } => {
				operands.extend(place.indices());
				value_operands(value, operands);
			}
			Statement::Call(call) => operands.extend(&call.arguments),
			Statement::If {
				condition,
				then_block,
				else_block,
			} => {
				operands.push(condition);
				collect_operands(then_block, operands);
				collect_operands(else_block, operands);
			}
			Statement::Loop { body, .. } => collect_operands(body, operands),
			Statement::Catch { body, handler, .. } => {
				collect_operands(body, operands);
				collect_operands(handler, operands);
			}
			Statement::Return(value) => operands.extend(value),
			Statement::Throw(operand) => operands.push(operand),
			Statement::Break(_) | Statement::Continue(_) | Statement::Stop { .. } => {}
		}
	}
}

fn value_operands<'program>(value: &'program Value, operands: &mut Vec<&'program Operand>) {
	match value {
		Value::Use(operand) | Value::Is(operand, _) | Value::Unary { operand, .. } => {
			operands.push(operand)
		}
		Value::Binary { left, right, .. } => operands.extend([left, right]),
		Value::Slice(parts) => operands.extend(parts.iter()),
		Value::Tag(_, data) => operands.extend(data),
		Value::Array(fields) | Value::Record(fields) => operands.extend(fields),
		Value::Call(call) => operands.extend(&call.arguments),
	}
}
