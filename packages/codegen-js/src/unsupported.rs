//! A native `Integer` range or enumeration may exceed Int53. Explicit wide
//! integers and large constants use BigInt and do not have this restriction.

use std::fmt::{self, Display, Formatter};

use fa_ir::{Function, Program, Range, Type};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported {
	/// The name of the function that holds the refused construct.
	pub function: String,
	pub refused: Refused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
	Local { name: String, value_type: Box<Type> },
	Result(Box<Type>),
	Errors(Box<Type>),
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
		}
		output.write_str(": JavaScript generation requires integers within Int53")
	}
}

pub fn check(program: &Program) -> Result<(), Unsupported> {
	for (index, definition) in program.layouts.definitions().enumerate() {
		if outside_int53(definition) {
			return Err(Unsupported {
				function: format!("layout {index}"),
				refused: Refused::Result(Box::new(definition.clone())),
			});
		}
	}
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
		return Some(Refused::Result(Box::new(function.result.clone())));
	}
	if let Some(errors) = &function.errors
		&& outside_int53(errors)
	{
		return Some(Refused::Errors(Box::new(errors.clone())));
	}
	if let Some(local) = function
		.locals
		.iter()
		.find(|local| outside_int53(&local.value_type))
	{
		return Some(Refused::Local {
			name: local.name.clone(),
			value_type: Box::new(local.value_type.clone()),
		});
	}
	None
}

fn outside_int53(value_type: &Type) -> bool {
	match value_type {
		Type::Recursive(_) => false,
		Type::Selection(selection) => {
			outside_int53(&selection.owner) || outside_int53(&selection.item)
		}
		Type::Array(item, _) | Type::Set(item) | Type::Map(item) => outside_int53(item),
		Type::Function(signature) => signature
			.parameters
			.iter()
			.map(|parameter| &parameter.value_type)
			.chain(&signature.errors)
			.chain([&signature.result])
			.any(outside_int53),
		Type::Task(task) => ([&task.result].into_iter().chain(&task.errors)).any(outside_int53),
		Type::Union(types) => types.iter().any(outside_int53),
		Type::Integer(range) => !range.wide && !Range::INT53.includes(*range),
		Type::Enumeration(members) => members
			.iter()
			.any(|member| !Range::INT53.contains(member.value)),
		Type::Cell(cell) => outside_int53(&cell.contents.value_type),
		_ if let Some(fields) = value_type.fields() => {
			fields.iter().any(|field| outside_int53(&field.value_type))
		}
		_ => false,
	}
}
