//! The checked program: what the checker gives to the lowering.
//!
//! Every name is resolved, every expression has its type and every form of the syntax that means
//! the same thing has one shape. The lowering reads this tree and never the syntax tree, so the
//! meaning of the syntax is decided in this crate and nowhere else.

use fa_parser::SourceSpan;

/// No block and no expression of a checked program nests deeper than this. A chain counts one
/// level per link, as it nests: per operator of `a + b < c`, per `if` of `else if`. Every later
/// stage walks the checked program with plain recursion and relies on this bound.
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
	/// The types that other types hold, which [`Type::Optional`] names, and the object types,
	/// which [`Type::Object`] names.
	pub types: Types,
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
	/// `Never` when it is written, or when the body is an expression that never completes.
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

/// A parameter, a declaration or a loop counter (empty name for an omitted binding).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
	pub name: String,
	pub value_type: Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Type {
	Integer(IntegerType),
	Float,
	Boolean,
	String,
	/// The type whose only value is `none`.
	None,
	/// `T?`: the values of `T`, which is never an optional nor `None`, and `none`.
	Optional(TypeId),
	/// An object: its fields in order, held by [`Types`]. A tuple is an object whose fields are
	/// named by their positions, `0`, `1`, … ([`Types::is_tuple`]).
	Object(ObjectId),
	/// The type of an expression that gives no value.
	Void,
	/// The result of a function that never returns, and the type of a call of it: it never
	/// completes, so no value ever exists.
	Never,
}

impl Type {
	pub fn is_number(self) -> bool {
		matches!(self, Type::Integer(_) | Type::Float)
	}

	/// Whether a value of this type can exist: every type but `Void` and `Never`.
	pub fn has_values(self) -> bool {
		!matches!(self, Type::Void | Type::Never)
	}

	/// Whether a value of this type can be `none`.
	pub fn may_be_none(self) -> bool {
		matches!(self, Type::None | Type::Optional(_))
	}
}

/// The position of a type in [`Types`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TypeId(u32);

/// The position of an object type in [`Types`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ObjectId(u32);

/// A field of an object type: a name and a type that has values.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Field {
	pub name: String,
	pub value_type: Type,
	pub readonly: bool,
	/// The syntax node of the default expression, used only while checking literals.
	pub(crate) default: Option<usize>,
}

impl Field {
	/// A field that may change and has no default: one that a literal gives, an item of a tuple.
	pub fn new(name: String, value_type: Type) -> Field {
		Field {
			name,
			value_type,
			readonly: false,
			default: None,
		}
	}
}

/// The types that other types hold and the object types, each once, including defaults and `readonly`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Types {
	held: Vec<Type>,
	objects: Vec<Vec<Field>>,
}

impl Types {
	/// Stores copy values. Defaults and `readonly` belong to the written type and do not
	/// affect the values it can hold.
	pub(crate) fn same_values(&self, first: Type, second: Type) -> bool {
		match (first, second) {
			_ if first == second => true,
			(Type::Optional(first), Type::Optional(second)) => {
				self.same_values(self.get(first), self.get(second))
			}
			(Type::Object(first), Type::Object(second)) => {
				let first = self.fields(first);
				let second = self.fields(second);
				first.len() == second.len()
					&& first.iter().zip(second).all(|(left, right)| {
						left.name == right.name
							&& self.same_values(left.value_type, right.value_type)
					})
			}
			_ => false,
		}
	}

	/// The identifier of a type, which the store holds from then on.
	pub fn add(&mut self, value_type: Type) -> TypeId {
		TypeId(position_of(&mut self.held, value_type))
	}

	pub fn get(&self, id: TypeId) -> Type {
		self.held[id.0 as usize]
	}

	/// The identifier of the object type with these fields, in this order.
	pub fn add_object(&mut self, fields: Vec<Field>) -> ObjectId {
		ObjectId(position_of(&mut self.objects, fields))
	}

	pub fn fields(&self, id: ObjectId) -> &[Field] {
		&self.objects[id.0 as usize]
	}

	/// Whether the object type is a tuple: its fields are named by their positions. A name of the
	/// source never starts with a digit.
	pub fn is_tuple(&self, id: ObjectId) -> bool {
		self.fields(id)
			.first()
			.is_some_and(|field| field.name == "0")
	}
}

/// The position of an item in a list that holds each item once, added if needed.
fn position_of<Item: PartialEq>(items: &mut Vec<Item>, item: Item) -> u32 {
	let position = match items.iter().position(|held| *held == item) {
		Some(position) => position,
		None => {
			items.push(item);
			items.len() - 1
		}
	};
	position as u32
}

/// An integer type: a range, and the type it refines. Two integer types are the same type when
/// they have the same base and the same range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IntegerType {
	pub base: IntegerBase,
	pub minimum: i64,
	pub maximum: i64,
}

/// The integer types that a range refines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IntegerBase {
	Integer,
	Int8,
	Int16,
	Int32,
	UInt8,
	UInt16,
	UInt32,
}

impl IntegerBase {
	pub const ALL: [IntegerBase; 7] = [
		IntegerBase::Integer,
		IntegerBase::Int8,
		IntegerBase::Int16,
		IntegerBase::Int32,
		IntegerBase::UInt8,
		IntegerBase::UInt16,
		IntegerBase::UInt32,
	];

	pub fn name(self) -> &'static str {
		match self {
			IntegerBase::Integer => "Integer",
			IntegerBase::Int8 => "Int8",
			IntegerBase::Int16 => "Int16",
			IntegerBase::Int32 => "Int32",
			IntegerBase::UInt8 => "UInt8",
			IntegerBase::UInt16 => "UInt16",
			IntegerBase::UInt32 => "UInt32",
		}
	}

	/// The whole type, without refinement. Only the range of `Integer` depends on the target.
	pub fn whole(self, target: Target) -> IntegerType {
		let (minimum, maximum) = match self {
			IntegerBase::Integer => {
				let (minimum, maximum) = target.integer_bounds();
				(minimum as i64, maximum as i64)
			}
			IntegerBase::Int8 => (i8::MIN.into(), i8::MAX.into()),
			IntegerBase::Int16 => (i16::MIN.into(), i16::MAX.into()),
			IntegerBase::Int32 => (i32::MIN.into(), i32::MAX.into()),
			IntegerBase::UInt8 => (0, u8::MAX.into()),
			IntegerBase::UInt16 => (0, u16::MAX.into()),
			IntegerBase::UInt32 => (0, u32::MAX.into()),
		};
		IntegerType {
			base: self,
			minimum,
			maximum,
		}
	}
}

impl IntegerType {
	/// Every integer of the type, bounds included.
	pub fn range(self) -> (i128, i128) {
		(self.minimum.into(), self.maximum.into())
	}

	/// The name a stop prints, as the documentation writes the type: `Int8`,
	/// `Integer<min = 0, max = 200>`. A bound of the base is not written.
	pub fn name(self, target: Target) -> String {
		let whole = self.base.whole(target);
		let bounds: Vec<String> = [
			("min", self.minimum, whole.minimum),
			("max", self.maximum, whole.maximum),
		]
		.into_iter()
		.filter(|(_, bound, base)| bound != base)
		.map(|(name, bound, _)| format!("{name} = {bound}"))
		.collect();
		if bounds.is_empty() {
			self.base.name().to_string()
		} else {
			format!("{}<{}>", self.base.name(), bounds.join(", "))
		}
	}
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
	/// Replaces the place: the local itself for an empty path, else the field that each position
	/// selects in turn.
	Assign {
		local: LocalId,
		path: Vec<usize>,
		value: Expression,
	},
	/// An expression whose value is not used.
	Expression(Expression),
	/// A count through a range. The counter advances at each `continue` and, when the body
	/// completes, at its end.
	For {
		local: LocalId,
		range: Box<Range>,
		body: Block,
		body_completes: bool,
	},
	While {
		condition: Expression,
		body: Block,
	},
	/// Leaves the innermost loop. A `loop` used as a value takes the value; one used as a
	/// statement drops it.
	Break(Option<Expression>),
	/// Starts the next round of the innermost loop.
	Continue,
	Return(Option<Expression>),
	/// `assert`: the program stops when the condition is false, at the first character of
	/// `span`, the whole statement.
	Assert {
		condition: Expression,
		span: SourceSpan,
	},
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Range {
	pub start: Expression,
	pub end: Option<Expression>,
	pub inclusive: bool,
	pub span: SourceSpan,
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
	/// The bits of a binary64 constant, preserving the sign of zero.
	Float(u64),
	ToFloat(Box<Expression>),
	Boolean(bool),
	String(String),
	None,
	/// A string with expressions: each part becomes text in the written order, then they are
	/// joined.
	Template(Vec<TemplatePart>),
	/// A read of a local. Its type is the type of the local, or the type that the facts narrow
	/// an optional to: its inner type, or `None`.
	Local(LocalId),
	/// An object literal: each value, in the written order, with the position of its field in
	/// the type.
	Object(Vec<(usize, Expression)>),
	/// A read of the field at this position of an object.
	Field {
		object: Box<Expression>,
		field: usize,
	},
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
	/// `left ?? right`: the left side, an optional, unless it is `none`. The right side is
	/// evaluated only then.
	Fallback {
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
	/// A `do` block: its statements, then its result, which is its value.
	Do(Block),
	/// Repeats its body until a `break`, whose value is the value of the loop. A `loop` used as
	/// a statement has the type `Void`.
	Loop {
		body: Block,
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
	Divide,
	FloorDivide,
	FloorRemainder,
	Power,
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

/// Whether the exact result of an arithmetic operation can be outside the range of its type.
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
