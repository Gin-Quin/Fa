//! The data of a program. `design/intermediate-representation.md` specifies every type of this
//! file, section by section.

/// A program: its functions, and the one that runs first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
	pub functions: Vec<Function>,
	/// The function that holds the top-level statements of the source.
	pub entry: FunctionId,
}

impl Program {
	/// The function of a valid program. Panics when the identifier is outside the program.
	pub fn function(&self, function: FunctionId) -> &Function {
		&self.functions[function.index()]
	}
}

/// The position of a function in [`Program::functions`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FunctionId(pub u32);

impl FunctionId {
	pub fn index(self) -> usize {
		self.0 as usize
	}
}

/// The position of a local in [`Function::locals`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalId(pub u32);

impl LocalId {
	pub fn index(self) -> usize {
		self.0 as usize
	}
}

/// The most blocks a function nests inside one another, its body not counted. The engines walk
/// blocks recursively and rely on this bound.
pub const MAXIMUM_NESTING: usize = 512;

/// The label of a loop, unique in its function.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Label(pub u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
	pub name: String,
	/// The source file the function comes from, for the messages of the runtime checks.
	pub file: String,
	/// The parameters are the first locals, in order.
	pub parameter_count: usize,
	pub result: Type,
	pub locals: Vec<Local>,
	pub body: Block,
}

impl Function {
	/// The local of a valid function. Panics when the identifier is outside the function.
	pub fn local(&self, local: LocalId) -> &Local {
		&self.locals[local.index()]
	}

	pub fn parameters(&self) -> &[Local] {
		&self.locals[..self.parameter_count]
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
	pub name: String,
	pub value_type: Type,
}

/// A named field, in the order of the record type.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Field {
	pub name: String,
	pub value_type: Type,
}

impl Field {
	/// The position of this field in another record, trying the same position first.
	pub fn position_in(&self, fields: &[Field], position: usize) -> Option<usize> {
		if fields
			.get(position)
			.is_some_and(|field| field.name == self.name)
		{
			Some(position)
		} else {
			field_names(fields).position(|name| name == self.name)
		}
	}
}

/// Whether the record whose fields have these names is a tuple: its fields are named by their
/// positions, `0`, `1`, … in order. The field of an object is named by an identifier of the
/// source, which never starts with a digit, so the names alone tell a tuple from an object, and a
/// record without fields is an object. Every form written differently for a tuple asks here.
pub fn is_tuple<Name: AsRef<str>>(names: impl IntoIterator<Item = Name>) -> bool {
	let mut names = names.into_iter().enumerate().peekable();
	names.peek().is_some() && names.all(|(position, name)| name.as_ref() == position.to_string())
}

/// The names of the fields, for [`is_tuple`].
pub fn field_names(fields: &[Field]) -> impl Iterator<Item = &str> {
	fields.iter().map(|field| field.name.as_str())
}

/// The text of a step into the field `index` of a record, after the place it follows: `.x` into
/// an object, `[0]` into a tuple. The text form and JavaScript write a path alike.
pub fn step(fields: &[Field], index: usize) -> String {
	if is_tuple(field_names(fields)) {
		format!("[{index}]")
	} else {
		format!(".{}", fields[index].name)
	}
}

/// A type is a tree: it prints without its program, and two types are equal when they are
/// written alike.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Type {
	Integer(Range),
	Float64,
	Boolean,
	String,
	/// An object, or a tuple when the fields are named by their positions: see [`is_tuple`].
	Record(Vec<Field>),
	/// The type whose only value is `none`.
	None,
	/// Alternatives in kind order, with at most one of each kind.
	Union(Vec<Type>),
	/// Only the result of a function that returns nothing.
	Void,
	/// Only the result of a function that never returns: a call of it ends its path.
	Never,
}

/// The order of alternatives in a union. Integers and floats share one kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
	Number,
	Boolean,
	String,
	Tuple,
	Object,
	None,
}

impl Type {
	pub fn kind(&self) -> Option<Kind> {
		Some(match self {
			Type::Integer(_) | Type::Float64 => Kind::Number,
			Type::Boolean => Kind::Boolean,
			Type::String => Kind::String,
			Type::Record(fields) if is_tuple(field_names(fields)) => Kind::Tuple,
			Type::Record(_) => Kind::Object,
			Type::None => Kind::None,
			Type::Union(_) | Type::Void | Type::Never => return None,
		})
	}

	/// Flatten and order the alternatives. Leave repeated kinds for ValidUnion.
	pub fn union(types: impl IntoIterator<Item = Type>) -> Type {
		fn collect(value_type: Type, alternatives: &mut Vec<Type>) {
			match value_type {
				Type::Union(types) => {
					for member in types {
						collect(member, alternatives);
					}
				}
				other => alternatives.push(other),
			}
		}
		let mut alternatives = Vec::new();
		for value_type in types {
			collect(value_type, &mut alternatives);
		}
		if alternatives.len() == 1 {
			return alternatives.pop().unwrap();
		}
		alternatives.sort_by_key(Type::kind);
		Type::Union(alternatives)
	}

	pub fn alternatives(&self) -> &[Type] {
		match self {
			Type::Union(types) => types,
			other => std::slice::from_ref(other),
		}
	}

	/// Whether a local can have this type: every type but the results `Void` and `Never`.
	pub fn has_values(&self) -> bool {
		!matches!(self, Type::Void | Type::Never)
	}

	/// Whether `none` is a value of the type.
	pub fn has_none(&self) -> bool {
		self.alternatives().contains(&Type::None)
	}

	pub fn present(&self) -> Option<&Type> {
		self.alternatives()
			.iter()
			.find(|member| **member != Type::None)
	}

	/// The fields of a record or optional record, including the items of a tuple.
	pub fn fields(&self) -> Option<&[Field]> {
		match self.present() {
			Some(Type::Record(fields)) => Some(fields),
			_ => None,
		}
	}

	/// Whether a value of the type `source` goes where `self` is expected. Any two integer
	/// types agree. Each expected field must be given by name. An optional may narrow to its
	/// inner type or to `None`, and `none` can go wherever the type allows it.
	///
	/// When the expected type is narrower (a smaller range, no `none`, only `none`), the checker
	/// proved that the value is inside it, and the interpreter verifies it. A constant is exact
	/// and is checked against the range instead.
	pub fn accepts(&self, source: &Type) -> bool {
		self.compatible(source, Type::has_none)
	}

	pub(crate) fn comparable(&self, other: &Type) -> bool {
		self.accepts_for_equality(other) || other.accepts_for_equality(self)
	}

	/// Whether equality can use the fields of this type: what `accepts` allows, and
	/// `none` beside any value, including inside a record.
	pub fn accepts_for_equality(&self, other: &Type) -> bool {
		self.compatible(other, |_| true)
	}

	fn compatible(&self, other: &Type, allows_none: fn(&Type) -> bool) -> bool {
		match (self.present(), other.present()) {
			(Some(Type::Integer(_)), Some(Type::Integer(_))) => true,
			(Some(Type::Record(expected)), Some(Type::Record(given))) => {
				let tuple = is_tuple(field_names(expected));
				tuple == is_tuple(field_names(given))
					&& (!tuple || expected.len() == given.len())
					&& expected.iter().enumerate().all(|(index, field)| {
						field.position_in(given, index).is_some_and(|position| {
							field
								.value_type
								.compatible(&given[position].value_type, allows_none)
						})
					})
			}
			(Some(expected), Some(given)) => expected == given,
			(None, _) => allows_none(other),
			(_, None) => allows_none(self),
		}
	}
}

/// The integers from `minimum` to `maximum`, bounds included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Range {
	pub minimum: i128,
	pub maximum: i128,
}

impl Range {
	pub const INT8: Range = Range::new(i8::MIN as i128, i8::MAX as i128);
	pub const INT16: Range = Range::new(i16::MIN as i128, i16::MAX as i128);
	pub const INT32: Range = Range::new(i32::MIN as i128, i32::MAX as i128);
	/// The integers a JavaScript number holds exactly: the `Integer` of the JavaScript targets.
	pub const INT53: Range = Range::new(-((1 << 53) - 1), (1 << 53) - 1);
	pub const INT64: Range = Range::new(i64::MIN as i128, i64::MAX as i128);
	pub const UINT8: Range = Range::new(0, u8::MAX as i128);
	pub const UINT16: Range = Range::new(0, u16::MAX as i128);
	pub const UINT32: Range = Range::new(0, u32::MAX as i128);

	/// The ranges that have a name in the text form.
	pub const NAMED: [(&'static str, Range); 8] = [
		("Int8", Range::INT8),
		("Int16", Range::INT16),
		("Int32", Range::INT32),
		("Int53", Range::INT53),
		("Int64", Range::INT64),
		("UInt8", Range::UINT8),
		("UInt16", Range::UINT16),
		("UInt32", Range::UINT32),
	];

	pub const fn new(minimum: i128, maximum: i128) -> Range {
		Range { minimum, maximum }
	}

	pub fn contains(self, value: i128) -> bool {
		self.minimum <= value && value <= self.maximum
	}

	/// Whether every integer of `other` is in this range.
	pub fn includes(self, other: Range) -> bool {
		self.minimum <= other.minimum && other.maximum <= self.maximum
	}
}

/// A local followed by zero or more field positions. A step selects a field of a record, or of
/// an optional record that the checker proved present: the interpreter verifies it there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
	pub local: LocalId,
	pub path: Vec<usize>,
}

impl From<LocalId> for Place {
	fn from(local: LocalId) -> Self {
		Self {
			local,
			path: Vec::new(),
		}
	}
}

impl Place {
	pub fn value_type<'a>(&self, function: &'a Function) -> Option<&'a Type> {
		self.resolve(function, |_, _| {})
	}

	/// The path after the local name, shared by the IR and JavaScript printers.
	pub fn suffix(&self, function: &Function) -> String {
		let mut text = String::new();
		let resolved = self.resolve(function, |fields, index| {
			text.push_str(&step(fields, index));
		});
		if resolved.is_none() && !self.path.is_empty() {
			text.push_str(".<missing field>");
		}
		text
	}

	fn resolve<'a>(
		&self,
		function: &'a Function,
		mut visit: impl FnMut(&[Field], usize),
	) -> Option<&'a Type> {
		let mut current = &function.locals.get(self.local.index())?.value_type;
		for &index in &self.path {
			let fields = current.fields()?;
			let field = fields.get(index)?;
			visit(fields, index);
			current = &field.value_type;
		}
		Some(current)
	}
}

/// What an operation reads: a constant or a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operand {
	Constant(Constant),
	/// Reads the place, which copies its value.
	Place(Place),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Constant {
	Integer(i128),
	Float64(Float64),
	Boolean(bool),
	String(String),
	None,
}

impl Constant {
	pub fn value_type(&self) -> Type {
		match self {
			Self::Integer(value) => Type::Integer(Range::new(*value, *value)),
			Self::Float64(_) => Type::Float64,
			Self::Boolean(_) => Type::Boolean,
			Self::String(_) => Type::String,
			Self::None => Type::None,
		}
	}
}

/// Equality of constants preserves the sign of zero and treats every NaN as one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Float64(u64);

impl Float64 {
	pub fn new(value: f64) -> Self {
		Self(if value.is_nan() { f64::NAN } else { value }.to_bits())
	}

	pub fn value(self) -> f64 {
		f64::from_bits(self.0)
	}
}

/// One operation: the right side of a declaration or of an assignment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
	Use(Operand),
	Record(Vec<Operand>),
	Unary {
		operator: UnaryOperator,
		operand: Operand,
		overflow: Overflow,
	},
	Binary {
		operator: BinaryOperator,
		left: Operand,
		right: Operand,
		overflow: Overflow,
	},
	/// A call of a function that returns a value.
	Call(Call),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnaryOperator {
	Negate,
	Not,
	ToFloat,
	ToText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinaryOperator {
	Add,
	Subtract,
	Multiply,
	Divide,
	FloorDivide,
	FloorRemainder,
	Power,
	Equal,
	NotEqual,
	Less,
	LessOrEqual,
	Greater,
	GreaterOrEqual,
	Concatenate,
}

impl BinaryOperator {
	/// The validator checks a constant and the interpreter checks the value read.
	pub fn invalid_right_operand(self, value: i128) -> Option<&'static str> {
		match self {
			Self::FloorDivide | Self::FloorRemainder if value == 0 => Some("zero divisor"),
			Self::Power if value < 0 => Some("negative exponent"),
			_ => None,
		}
	}
}

/// What an arithmetic operation does when its exact result is outside the range of the place
/// that receives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Overflow {
	/// It cannot happen: the lowering proved it, and no check is generated.
	Impossible,
	/// The program stops. The message names the type as the source writes it.
	Stop {
		type_name: String,
		location: Location,
	},
}

/// A place of the source file of the function, both counted from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Location {
	pub line: u32,
	pub column: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
	pub callee: Callee,
	pub arguments: Vec<Operand>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Callee {
	Function(FunctionId),
	Builtin(Builtin),
}

/// The functions every engine provides. The list is closed: an engine matches on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Builtin {
	ConsoleLog,
	ConsoleError,
}

/// A scope: the locals declared in a block live until it ends.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
	pub statements: Vec<Statement>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Statement {
	/// The local starts to exist in the current block, with a value or without one.
	Declare {
		local: LocalId,
		value: Option<Value>,
	},
	Assign {
		place: Place,
		value: Value,
	},
	/// A call of a function that returns nothing.
	Call(Call),
	If {
		condition: Operand,
		then_block: Block,
		else_block: Block,
	},
	Loop {
		label: Label,
		body: Block,
	},
	Break(Label),
	Continue(Label),
	Return(Option<Operand>),
	Stop {
		reason: String,
		location: Location,
	},
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_single_alternative_is_its_own_type() {
		assert_eq!(Type::union([Type::Boolean]), Type::Boolean);
	}

	#[test]
	fn unions_flatten_and_follow_kind_order() {
		let inner = Type::union([Type::None, Type::String, Type::Boolean]);
		let union = Type::union([inner, Type::Record(vec![]), Type::Float64]);
		assert_eq!(union.to_string(), "Float64 | Boolean | String | { } | None");
	}

	#[test]
	fn two_numbers_stay_visible_to_the_validator() {
		let union = Type::union([Type::Float64, Type::Integer(Range::INT53)]);
		assert_eq!(union.alternatives().len(), 2);
	}
}
