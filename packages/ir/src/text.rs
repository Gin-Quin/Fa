use std::fmt::{self, Display, Formatter};

use crate::{BinaryOperator, UnaryOperator};

mod parser;
mod printer;
mod tokens;

pub use parser::parse;
pub use printer::quoted_string;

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
	($operator:ty, $($variant:ident => $name:literal),*) => {
		impl $operator {
			fn named(name: &str) -> Option<Self> {
				match name {
					$($name => Some(Self::$variant),)*
					_ => None,
				}
			}
		}

		impl Display for $operator {
			fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
				output.write_str(match self {
					$(Self::$variant => $name,)*
				})
			}
		}
	};
}

OperationNames!(UnaryOperator,
 Length => "length",
	Negate => "negate",
	Not => "not",
	ToFloat => "to_float",
	ToText => "to_text"
);

OperationNames!(BinaryOperator,
	Add => "add",
	Subtract => "subtract",
	Multiply => "multiply",
	Divide => "divide",
	FloorDivide => "floor_divide",
	FloorRemainder => "floor_remainder",
	Power => "power",
	Equal => "equal",
	NotEqual => "not_equal",
	Less => "less",
	LessOrEqual => "less_or_equal",
	Greater => "greater",
	GreaterOrEqual => "greater_or_equal",
	Concatenate => "concatenate"
);

fn is_named_float(text: &str) -> bool {
	matches!(text, "NaN" | "Infinity" | "-Infinity")
}
