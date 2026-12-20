//! The checked program: what the checker gives to the lowering.
//!
//! Every name is resolved, every expression has its type and every form of the syntax that means
//! the same thing has one shape. The lowering reads this tree and never the syntax tree, so the
//! meaning of the syntax is decided in this crate and nowhere else.

use fa_parser::SourceSpan;

/// No block and no expression of a checked program nests deeper than this. A chain of `n`
/// operands, of `n` comparisons or of `n` `else if` counts `n` levels. Every later stage
/// walks the checked program with plain recursion and relies on this bound.
pub const MAXIMUM_DEPTH: usize = 256;

/// What the program is compiled for. It sets the bounds of `Integer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
	JavaScript,
	Native,
}

impl Target {
	/// The smallest and the largest `Integer`. A JavaScript number is exact up to 2^53 − 1.
	pub fn integer_bounds(self) -> (i128, i128) {
		match self {
			Target::JavaScript => (-((1 << 53) - 1), (1 << 53) - 1),
			Target::Native => (i64::MIN as i128, i64::MAX as i128),
		}
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
	pub target: Target,
	/// The functions, in the order of the source.
	pub functions: Vec<Function>,
	/// The top-level statements, in the order of the source.
	pub entry: Body,
}

/// The position of a function in [`Program::functions`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FunctionId(pub u32);

/// The position of a local in [`Body::locals`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
	pub name: String,
	/// The parameters are the first locals of the body, in order.
	pub parameter_count: usize,
	pub result: Type,
	/// The result of the block is the result of the function, when the block completes.
	pub body: Body,
}

/// The code of a function or of the top level, with every value it declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Body {
	pub locals: Vec<Local>,
	pub block: Block,
}

/// A parameter, or a value declared with `let` or `mutable`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
	pub name: String,
	pub value_type: Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Type {
	Integer,
	Boolean,
	String,
	/// The type of an expression that gives no value.
	Void,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
	pub statements: Vec<Statement>,
	/// The value of the block: its last expression, when the block is used as a value.
	pub result: Option<Box<Expression>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Statement {
	/// `let` or `mutable`: the local starts to exist with this value.
	Declare {
		local: LocalId,
		value: Expression,
	},
	Assign {
		local: LocalId,
		value: Expression,
	},
	/// An expression whose value is not used.
	Expression(Expression),
	While {
		condition: Expression,
		body: Block,
	},
	Loop {
		body: Block,
	},
	/// Leaves the innermost loop.
	Break,
	/// Starts the next round of the innermost loop.
	Continue,
	Return(Option<Expression>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expression {
	pub kind: ExpressionKind,
	pub value_type: Type,
	pub span: SourceSpan,
}

/// The operands of every kind are evaluated in the order of their fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpressionKind {
	Integer(i128),
	Boolean(bool),
	String(String),
	/// A string with expressions: each part becomes text in the written order, then they are
	/// joined.
	Template(Vec<TemplatePart>),
	Local(LocalId),
	Negate {
		operand: Box<Expression>,
		overflow: Overflow,
	},
	Arithmetic {
		operator: ArithmeticOperator,
		left: Box<Expression>,
		right: Box<Expression>,
		overflow: Overflow,
	},
	/// `+` between two strings.
	Concatenate {
		left: Box<Expression>,
		right: Box<Expression>,
	},
	/// `a < b <= c`, and `a == b` as a chain of one comparison. Each operand is evaluated once,
	/// and none after the first comparison that is false.
	Comparison {
		first: Box<Expression>,
		rest: Vec<(ComparisonOperator, Expression)>,
	},
	Not(Box<Expression>),
	/// The right side is evaluated only when the left side is true.
	And {
		left: Box<Expression>,
		right: Box<Expression>,
	},
	/// The right side is evaluated only when the left side is false.
	Or {
		left: Box<Expression>,
		right: Box<Expression>,
	},
	Call {
		callee: Callee,
		arguments: Vec<Expression>,
	},
	/// When the expression has a value, each block gives it with its result, or never completes.
	If {
		condition: Box<Expression>,
		then_block: Block,
		else_block: Option<Block>,
	},
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TemplatePart {
	Text(String),
	Expression(Expression),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArithmeticOperator {
	Add,
	Subtract,
	Multiply,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComparisonOperator {
	Equal,
	NotEqual,
	Less,
	LessOrEqual,
	Greater,
	GreaterOrEqual,
}

/// Whether the exact result of an arithmetic operation can be outside the bounds of its type.
/// A result that is always outside is an error of the program, so it is never in a checked
/// program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Overflow {
	/// The checker proved that the result fits: no check at run time.
	Impossible,
	/// The result is checked at run time, and the program stops when it does not fit.
	Possible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Callee {
	Function(FunctionId),
	Builtin(Builtin),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Builtin {
	ConsoleLog,
	ConsoleError,
}
