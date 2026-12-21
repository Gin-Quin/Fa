//! The intermediate representation of Fa: the only thing an engine reads.
//!
//! `design/intermediate-representation.md` specifies it.

mod names;
mod program;
mod text;
mod validation;
mod walk;

pub use program::{
	ArrayChange, BinaryOperator, Block, Builtin, Call, Callee, Constant, Field, Float64,
	FloatFunction, Function, FunctionId, Kind, Label, Local, LocalId, Location, MAXIMUM_NESTING,
	Member, Operand, Overflow, PathStep, Place, Program, Range, Record, Statement, Tagged, Type,
	UnaryOperator, Value, field_names, is_tuple, step, values_are_positions,
};

pub use text::{ParseError, parse, quoted_string};
pub use validation::{Rule, ValidationError, validate};
