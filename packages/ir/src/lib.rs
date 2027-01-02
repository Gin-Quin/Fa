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
	ArrayChange, ArrayStorage, Assertion, BinaryOperator, Block, Builtin, Call, Callee, Cell,
	Constant, Field, FieldOrigin, Float64, FloatFunction, Foreign, ForeignCode, Function,
	FunctionId, FunctionType, Identities, Kind, Label, Layouts, LengthUse, Libraries, Local,
	LocalId, Location, MAXIMUM_NESTING, Member, ModuleId, Observation, Operand, Outside, Overflow,
	Ownership, Parallel, Parameter, Passing, PathStep, Place, Platform, PlatformFile, Program,
	Range, Record, RecordFields, Recursive, Reference, Selected, Selection, SourcePath, SourceStep,
	Start, Statement, StringOperation, Tagged, TaskType, Test, TestMode, Type, UnaryOperator,
	Value, VariadicItem, field_names, is_tuple, step, values_are_positions,
};

/// Display the source name without a root dot or the number of its declaration.
pub fn tag_label(tag: &str) -> &str {
	let label = tag.split_once('%').map_or(tag, |(label, _)| label);
	label.strip_prefix('.').unwrap_or(label)
}

pub use text::{ParseError, parse};
pub use validation::{Rule, ValidationError, validate, validate_after, validate_for_evaluation};
