//! The intermediate representation of Fa: the only thing an engine reads.
//!
//! `design/intermediate-representation.md` specifies it.

mod program;

pub use program::{
	BinaryOperator, Block, Builtin, Call, Callee, Constant, Function, FunctionId, Label, Local,
	LocalId, Location, Operand, Overflow, Program, Range, Statement, Type, UnaryOperator, Value,
};
