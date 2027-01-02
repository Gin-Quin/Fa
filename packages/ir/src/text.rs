use std::fmt::{self, Display, Formatter};

use crate::{BinaryOperator, Builtin, FloatFunction, LengthUse, StringOperation, UnaryOperator};

mod parser;
mod printer;
mod tokens;

pub use parser::parse;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
	pub line: u32,
	pub column: u32,
	pub message: String,
}

impl Display for ParseError {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		write!(output, "{}:{}: {}", self.line, self.column, self.message)
	}
}

macro_rules! OperationNames {
	($operator:ty, $($variant:ident $(($function:path))? => $name:literal),*) => {
		impl $operator {
			fn named(name: &str) -> Option<Self> {
				match name {
					$($name => Some(Self::$variant $(($function))?),)*
					_ => None,
				}
			}
		}

		impl Display for $operator {
			fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
				output.write_str(match self {
					$(Self::$variant $(($function))? => $name,)*
				})
			}
		}
	};
}

OperationNames!(Builtin,
	ConsoleLog => "console.log",
	ConsoleError => "console.error",
	TablePut => "table.put",
	TableTake => "table.take",
	ArrayPush => "array.push",
	ArrayAppend => "array.append",
	ArrayReserve => "array.reserve",
	ArrayInsert => "array.insert",
	ArrayDelete => "array.delete",
	ArrayTake => "array.take",
	ArrayPop => "array.pop",
	ArraySort => "array.sort",
	ArraySwap => "array.swap",
	ArrayReverse => "array.reverse",
	PoolAdd => "pool.add",
	TaskWait => "task.wait",
	TaskIsCancelled => "task.is_cancelled",
	TaskResult => "task.result",
	TaskCancel => "task.cancel",
	TaskFirst => "task.first",
	TaskFirstFailed => "task.first_failed",
	TaskBegin => "task.begin",
	TaskYield => "task.yield",
	TaskTicket => "task.ticket",
	TaskPark => "task.park",
	TaskWake => "task.wake",
	TaskTurn => "task.turn",
	TaskIsClosing => "task.is_closing",
	Sleep => "time.sleep",
	ObserverWatch => "observer.watch",
	ObserverDerive => "observer.derive",
	ObserverRefresh => "observer.refresh",
	ObserverEnd => "observer.end",
	WorkerRead => "worker.read"
);

OperationNames!(StringOperation,
	UpperCase => "upper_case",
	LowerCase => "lower_case",
	Trim => "trim",
	TrimStart => "trim_start",
	TrimEnd => "trim_end",
	Utf8Length => "utf8_length",
	WellFormed => "well_formed",
	CodePoints => "code_points",
	Characters => "characters",
	Split => "split",
	Join => "join",
	Replace => "replace",
	ReplaceAll => "replace_all",
	Repeat => "repeat",
	PadStart => "pad_start",
	PadEnd => "pad_end"
);

OperationNames!(UnaryOperator,
	Length(LengthUse::Value) => "length",
	Length(LengthUse::Bound) => "bound",
	Length(LengthUse::Walk) => "walk",
	EncodeUtf8 => "encode_utf8",
	DecodeUtf8 => "decode_utf8",
	DecodeUtf8Lossy => "decode_utf8_lossy",
	ToBytes => "to_bytes",
	BytesToArray => "bytes_to_array",
	Negate => "negate",
	BitNot => "bit_not",
	Not => "not",
	ToFloat => "to_float",
	ToPercentage => "to_percentage",
	ToInteger => "to_integer",
	ToBigInt => "to_bigint",
	ToText => "to_text",
	ParseInteger => "parse_integer",
	ParseFloat => "parse_float",
	FlagBits => "flag_bits",
	FlagNames => "flag_names",
	FloatFunction(FloatFunction::Floor) => "floor",
	FloatFunction(FloatFunction::Ceiling) => "ceiling",
	FloatFunction(FloatFunction::Truncate) => "truncate",
	FloatFunction(FloatFunction::Round) => "round",
	FloatFunction(FloatFunction::SquareRoot) => "square_root",
	FloatFunction(FloatFunction::Absolute) => "absolute",
	FloatFunction(FloatFunction::IsNan) => "is_nan",
	FloatFunction(FloatFunction::IsFinite) => "is_finite"
);

OperationNames!(BinaryOperator,
	KeyIndex => "key_index",
	IsLive => "is_live",
	SlotOf => "slot_of",
	Departures => "departures",
	Add => "add",
	FilledBytes => "filled_bytes",
	Subtract => "subtract",
	Multiply => "multiply",
	Divide => "divide",
	FloorDivide => "floor_divide",
	FloorRemainder => "floor_remainder",
	Power => "power",
	Minimum => "minimum",
	Maximum => "maximum",
	Equal => "equal",
	NotEqual => "not_equal",
	Less => "less",
	LessOrEqual => "less_or_equal",
	Greater => "greater",
	GreaterOrEqual => "greater_or_equal",
	Concatenate => "concatenate",
	BitAnd => "bit_and",
	BitOr => "bit_or",
	BitXor => "bit_xor",
	ShiftLeft => "shift_left",
	ShiftRight => "shift_right",
	FlagUnion => "flag_union",
	FlagDifference => "flag_difference",
	FlagSubset => "flag_subset",
	UnitAt => "unit_at",
	CodeUnitAt => "code_unit_at",
	CodePointAt => "code_point_at",
	Includes => "includes",
	StartsWith => "starts_with",
	EndsWith => "ends_with",
	IndexOf => "index_of",
	LastIndexOf => "last_index_of"
);

fn is_named_float(text: &str) -> bool {
	matches!(text, "NaN" | "Infinity" | "-Infinity")
}
