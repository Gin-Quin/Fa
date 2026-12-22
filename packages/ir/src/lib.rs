//! The intermediate representation of Fa: the only thing an engine reads.
//!
//! `design/intermediate-representation.md` specifies it.

mod names;
mod program;
mod text;
mod validation;
mod walk;

/// Signed workspace for every fixed integer, including the full unsigned 128-bit range.
pub use ethnum::I256 as Integer;
pub use num_bigint::BigInt;

pub use program::{
	ArrayChange, Assertion, BinaryOperator, Block, Builtin, Call, Callee, Constant, Field, Float64,
	FloatFunction, Function, FunctionId, FunctionType, Kind, Label, Local, LocalId, Location,
	MAXIMUM_NESTING, Member, Operand, Overflow, PathStep, Place, Program, Range, Record, Statement,
	StringOperation, Tagged, Test, TestMode, Type, UnaryOperator, Value, field_names, is_tuple,
	step, values_are_positions,
};

/// A root member uses a leading dot in the IR to distinguish it from a local.
pub fn tag_label(tag: &str) -> &str {
	tag.strip_prefix('.').unwrap_or(tag)
}

pub use text::{ParseError, escape, parse};
pub use validation::{Rule, ValidationError, validate, validate_for_evaluation};
