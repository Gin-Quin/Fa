//! The code the interpreter runs: analyzed Fa, lowered by the analyzer.
//!
//! The analyzer turns the checked tree of a function (or of a compile-time
//! expression) into a [`Function`] the machine runs as it is: its [`Expr`]
//! nodes, children by index, where every decision of the analysis is
//! explicit: names are frame slots, globals or functions; calls name their
//! callee and give their arguments in parameter order; arithmetic carries
//! the range of its result under the target (decision D49); `when` is a chain
//! of tests; built-in methods are named by their prelude path (`Array#push`).
//!
//! Functions and module-level values are named by opaque keys
//! ([`FnKey`], [`GlobalKey`]) that the [`Host`](crate::Host) resolves on
//! demand, so a function is lowered only when compile-time code reaches it.

use std::sync::Arc;

use ethnum::I256;

use crate::value::{MemberKind, Value};

/// A function, as the host names it (the analyzer: file and node).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct FnKey(pub u32, pub u32);

/// A module-level value, as the host names it (the analyzer: file and node).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct GlobalKey(pub u32, pub u32);

/// A local of a function's frame.
pub type Slot = u32;

/// An expression of a [`Function`]: its index in [`Function::nodes`].
pub type Node = usize;

/// A lowered function (or a compile-time expression: no parameters, no
/// captures).
#[derive(Clone, Debug, Default)]
pub struct Function {
	/// Its name, for messages (`add`, `<lambda>`).
	pub name: String,
	/// Its parameters, in order: parameter `i` is bound to `params[i].slot`.
	pub params: Vec<Param>,
	/// The slots receiving the captured values of a closure, in the order of
	/// [`Expr::Closure::captures`].
	pub captures: Vec<Slot>,
	/// The number of slots of its frame.
	pub slots: u32,
	/// Its expressions: the children of an expression are indices into them.
	pub nodes: Vec<Expr>,
	/// Its body, in `nodes`: its value is the function's result (or `return`).
	pub body: Node,
}

/// A parameter of a lowered function.
#[derive(Clone, Debug)]
pub struct Param {
	/// The slot it is bound to.
	pub slot: Slot,
	/// Its default value, evaluated in the callee after the previous
	/// parameters are bound, when the call omits it.
	pub default: Option<Node>,
}

/// The kind of number an operation computes, with the range of its result
/// under the target being compiled (decision D49).
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Num {
	/// An integer: a result outside `min..=max` is an overflow (`META013`).
	Int { min: I256, max: I256 },
	/// `Float` (64 bits).
	Float,
	/// `Float32`: rounded after every operation.
	Float32,
	/// `Percentage`.
	Percentage,
}

/// An arithmetic operator.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ArithOp {
	Add,
	Subtract,
	Multiply,
	/// `/`: always a float.
	Divide,
	/// `//`: rounds toward negative infinity.
	IntegerDivide,
	/// `%%`: the remainder of `//` (the sign of the divisor).
	Remainder,
	Power,
}

/// An ordering operator.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CompareOp {
	Less,
	LessOrEqual,
	Greater,
	GreaterOrEqual,
}

/// A test of the type of a value (`is`, `when`).
#[derive(Clone, Debug, PartialEq)]
pub enum TypeTest {
	/// Every value.
	Any,
	/// `none`.
	None,
	/// A boolean.
	Boolean,
	/// An integer in a range.
	Integer { min: I256, max: I256 },
	/// A float.
	Float,
	/// A string.
	String,
	/// Binary data, distinct from an array.
	Bytes,
	/// An array.
	Array,
	/// A map.
	Map,
	/// A set.
	Set,
	/// A pool or a columnar.
	Pool,
	/// A tuple of this many items.
	Tuple(usize),
	/// An object with these fields, each passing its test.
	Object(Vec<(Arc<str>, TypeTest)>),
	/// A function.
	Function,
	/// A range.
	Range,
	/// This exact value (a literal type).
	Literal(Value),
	/// A member, by qualified name (`Shape.Circle`).
	Member(Arc<str>),
	/// Any error.
	Error,
	/// Any of these.
	Union(Vec<TypeTest>),
}

/// One item of a list literal or variadic argument.
#[derive(Clone, Debug)]
pub enum Item {
	/// A value.
	One(Node),
	/// `...collection`: its items.
	Spread(Node),
}

/// What fills one parameter at a call.
#[derive(Clone, Debug)]
pub enum Arg {
	/// A value.
	Value(Node),
	/// Omitted: the parameter's default.
	Default,
	/// The items collected by a variadic parameter.
	Variadic(Vec<Item>),
}

/// A step below the root of a place.
#[derive(Clone, Debug)]
pub enum Step {
	/// `.field`
	Field(Arc<str>),
	/// `[index]` (or `[key]` of a map).
	Index(Node),
	/// The checked dotted field path of a key-set loop.
	Key(Node),
}

/// An assignable place: a local and the steps below it.
#[derive(Clone, Debug)]
pub struct Place {
	/// The local.
	pub slot: Slot,
	/// The fields and items below it.
	pub steps: Vec<Step>,
}

/// One part of a string template.
#[derive(Clone, Debug)]
pub enum Part {
	/// Literal text.
	Text(Arc<str>),
	/// An interpolated value (its `toString`).
	Value(Node),
}

/// A lowered expression. Every evaluated node is one step of the budget
/// (decision D26).
#[derive(Clone, Debug)]
pub enum Expr {
	/// A constant.
	Const(Value),
	/// A local.
	Local(Slot),
	/// A module-level value (evaluated once by the host).
	Global(GlobalKey),
	/// Retain an immutable module value for this evaluation's lifetime.
	BorrowGlobal(GlobalKey),
	/// A named function as a value.
	Function(FnKey),
	/// A lambda or local function. Nonescaping closures retain places;
	/// escaping closures snapshot the data in these slots.
	Closure {
		function: FnKey,
		captures: Vec<Slot>,
		borrowed: bool,
	},
	/// Binds a local (a declaration): its value is `none`.
	Let(Slot, Node),
	/// Writes a place: its value is `none`.
	Assign(Place, Node),
	/// Reads a place (a compound assignment reads its target).
	Read(Place),
	/// Retain a place across a call; an optional lookup may give `none`.
	Borrow(Place, bool),
	/// Materialize the data designated by an explicitly borrowed call result.
	Dereference(Node),
	/// Statements; the value of the last one (`none` when empty).
	Block(Vec<Node>),
	/// `if`: the value of the branch taken (`none` without `else`).
	If(Node, Node, Option<Node>),
	/// `loop { … }`: until `break`, whose value it takes.
	Loop(Node),
	/// `while condition { … }`.
	While(Node, Node),
	/// `for item, index in iterable { … }`: arrays, sets, maps (tuples of
	/// key and value), ranges, strings (characters); `utf8`: a direct loop
	/// over `text.toUtf8()`, encoding one scalar at a time.
	For {
		utf8: bool,
		item: Option<Slot>,
		index: Option<Slot>,
		iterable: Node,
		body: Node,
	},
	/// `break`, `break value`.
	Break(Option<Node>),
	/// `continue`.
	Continue,
	/// `return`, `return value`.
	Return(Option<Node>),
	/// `throw error`.
	Throw(Node),
	/// `body catch error => handler`.
	Catch {
		body: Node,
		slot: Option<Slot>,
		handler: Node,
	},
	/// `assert condition`: a stop when false, with the condition's text.
	Assert(Node, Arc<str>),
	/// Arithmetic, folded left (`**` folded right by the lowering).
	Arith(ArithOp, Num, Node, Node),
	/// `-x`.
	Negate(Num, Node),
	/// A conversion to a number type (`Int8(x)`, `Float(n)`).
	Convert(Num, Node),
	/// `==` (`negated`: `!=`).
	Equals(Node, Node, bool),
	/// An ordering comparison.
	Compare(CompareOp, Node, Node),
	/// `and`, short-circuit.
	And(Node, Node),
	/// `or`, short-circuit.
	Or(Node, Node),
	/// `not x`.
	Not(Node),
	/// `a ?? b`: `b` when `a` is `none`.
	Fallback(Node, Node),
	/// `value is T` (`negated`: `is not`).
	Is(Node, TypeTest, bool),
	/// `value is in collection` (`negated`: `is not in`).
	IsIn(Node, Node, bool),
	/// A call of a function value.
	Call(Node, Vec<Arg>),
	/// A direct call of a function.
	CallFunction(FnKey, Vec<Arg>),
	/// A built-in function or method that doesn't change its arguments,
	/// by its prelude path (`String#length`, `Array#map`, `Integer.parse`);
	/// a method's receiver is the first argument.
	Builtin(&'static str, Vec<Node>),
	/// A built-in method changing its receiver (`Array#push`, `Set#add`).
	Mutate(&'static str, Place, Vec<Node>),
	/// A collection operation whose result is its element place.
	BorrowBuiltin(&'static str, Place, Vec<Node>),
	/// A list literal.
	Array(Vec<Item>),
	/// A stable collection, whose element indices survive unrelated deletions.
	Pool(Vec<Item>),
	/// A set literal.
	Set(Vec<Item>),
	/// A map literal: tuples of key and value.
	Map(Vec<Item>),
	/// A tuple.
	Tuple(Vec<Node>),
	/// An object, fields in declaration order.
	Object(Vec<(Arc<str>, Node)>),
	/// A member of a named union, an enumeration or an error type.
	Member {
		name: Arc<str>,
		kind: MemberKind,
		data: Option<Node>,
	},
	/// The data of a member (`as` in a `when` arm).
	MemberData(Node),
	/// `value.field` (`optional`: `value?.field`, `none` on `none`).
	Field(Node, Arc<str>, bool),
	/// `value[index]`: an item, a map value, a character, a slice.
	Index(Node, Node),
	/// `a..b`, `a..=b`, open bounds.
	Range(Option<Node>, Option<Node>, bool),
	/// A string with interpolations.
	Template(Vec<Part>),
	/// Code with an outside effect (I/O, the clock, `console`…): reaching it
	/// is `META002`.
	Impure(Arc<str>),
	/// Code the interpreter can't run yet: reaching it is an error naming it.
	Unsupported(Arc<str>),
}

impl Expr {
	/// The `none` constant.
	pub fn none() -> Expr {
		Expr::Const(Value::None)
	}
}
