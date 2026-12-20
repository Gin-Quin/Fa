//! The intermediate representation of Fa: the only thing an engine reads.
//!
//! `design/intermediate-representation.md` specifies it.

mod names;
mod program;
mod text;
mod validation;
mod walk;

pub use program::{
	BinaryOperator, Block, Builtin, Call, Callee, Constant, Float64, Function, FunctionId, Label,
	Local, LocalId, Location, MAXIMUM_NESTING, Operand, Overflow, Program, Range, Statement, Type,
	UnaryOperator, Value,
};

pub use text::{ParseError, parse};
pub use validation::{Rule, ValidationError, validate};
