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
	ArrayChange, ArrayStorage, Assertion, BinaryOperator, Block, Builtin, Call, Callee, Constant,
	Field, FieldOrigin, Float64, FloatFunction, Function, FunctionId, FunctionType, Kind, Label,
	Layouts, Local, LocalId, Location, MAXIMUM_NESTING, Member, ModuleId, Operand, Overflow,
	Ownership, Parameter, PathStep, Place, Program, Range, Record, RecordFields, Recursive,
	Selected, Selection, Statement, StringOperation, Tagged, Test, TestMode, Type, UnaryOperator,
	Value, VariadicItem, field_names, is_tuple, step, values_are_positions,
};

/// Display the source name without a root dot or a generated owner number.
pub fn tag_label(tag: &str) -> &str {
	if let Some((_, label)) = tag.strip_prefix('%').and_then(|tag| tag.split_once('.')) {
		return label;
	}
	tag.strip_prefix('.').unwrap_or(tag)
}

pub use text::{ParseError, parse};
pub use validation::{Rule, ValidationError, validate, validate_for_evaluation};
