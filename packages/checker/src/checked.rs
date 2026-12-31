//! The checked program: what the checker gives to the lowering.
//!
//! Every name is resolved, every expression has its type and every form of the syntax that means
//! the same thing has one shape. The lowering reads this tree and never the syntax tree, so the
//! meaning of the syntax is decided in this crate and nowhere else.

use std::collections::BTreeSet;
use std::hash::Hash;
use std::sync::{Arc, Mutex};

pub use ethnum::I256 as Integer;
use fa_parser::{Name, SourceSpan};
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use crate::access::IndexFacts;
use crate::configuration::Initial;
use crate::contracts::Contract;
use crate::intervals::Interval;

mod cleanup;
mod walk;
pub use cleanup::Cleanup;
pub use walk::Visit;

/// No block and no expression of a checked program nests deeper than this. A chain counts one
/// level per link, as it nests: per operator of `a + b < c`, per `if` of `else if`. Every later
/// stage walks the checked program with plain recursion and relies on this bound.
pub const MAXIMUM_DEPTH: usize = 256;

/// What the program is compiled for. It sets the bounds of `Integer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
	/// JavaScript for a server.
	Bun,
	/// JavaScript for a page.
	Web,
	Native,
}

/// Several threads can share the rounds of a loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parallel {
	/// How many threads the program asks for.
	pub threads: Option<LocalId>,
}

impl Target {
	/// Its name in a configuration, in `std.build.target`, on the command line and in the output
	/// folder.
	pub fn name(self) -> &'static str {
		match self {
			Self::Bun => "bun",
			Self::Web => "web",
			Self::Native => "native",
		}
	}

	pub fn is_javascript(self) -> bool {
		self != Self::Native
	}

	/// The smallest and the largest `Integer`. A JavaScript number is exact up to 2^53 − 1.
	pub fn integer_bounds(self) -> (i128, i128) {
		match self {
			Target::Bun | Target::Web => (-((1 << 53) - 1), (1 << 53) - 1),
			Target::Native => (i64::MIN as i128, i64::MAX as i128),
		}
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
	pub target: Target,
	/// The definitions of compound and nominal types.
	pub types: Types,
	/// Declarations and generated functions, indexed by their stable IDs.
	pub functions: Vec<Function>,
	/// The storage of the module values, indexed by their stable IDs.
	pub modules: Vec<Module>,
	/// How many functions the files declare, before those that a body needs.
	pub declared: usize,
	/// End of the concrete declarations. Checking a generic type can
	/// append methods that exist only to validate their ownership rules.
	pub executable: usize,
	/// The top-level statements, in the order of the source.
	pub entry: Body,
	/// One independent entry per test, in source order.
	pub tests: Vec<Test>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Test {
	pub name: String,
	pub mode: TestMode,
	pub span: SourceSpan,
	/// The file's initializers followed by the body of this test.
	pub body: Body,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestMode {
	Run,
	Skip,
	Only,
}

/// The position of a function in [`Program::functions`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FunctionId(pub u32);

/// The position of a local in [`Body::locals`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalId(pub u32);

/// The position of a module value in [`Program::modules`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModuleId(pub u32);

/// A value that lives as long as the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Module {
	/// Names the value in every compilation.
	pub identity: u64,
	/// Where the source declares it, which orders the values.
	pub start: usize,
	pub value_type: Type,
	/// Computes the value before the entry starts. A top-level value without
	/// one starts with the statement of the entry that declares it.
	pub initializer: Option<FunctionId>,
	/// The storage of a reference is the path from its owner to its place.
	pub selection: Option<Selection>,
	/// Whether it holds a constant of the compiler: each use of it is a value of its own.
	pub is_constant: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
	pub name: String,
	/// Names the function in every compilation.
	pub identity: u64,
	/// An earlier build checked the body: only what its callers need is here.
	pub is_reused: bool,
	pub span: SourceSpan,
	/// The parameters are the first locals of the body, in order.
	pub parameter_count: usize,
	/// `Never` when it is written, or when the body is an expression that never completes.
	pub result: Type,
	/// The result of the block is the result of the function, when the block completes.
	pub body: Body,
	/// The engine gives this function, and its body is empty.
	pub outside: Option<Outside>,
	/// The code of the program that asked for this function of the library, where the errors of
	/// its body are.
	pub asked_at: Option<SourceSpan>,
}

/// Where the code of a function without a body comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outside {
	/// What the program asks of an element on the display.
	Element(Platform),
	Platform(Platform),
	Foreign(Foreign),
}

/// A function that crosses the boundary with C: see `design/foreign-code.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Foreign {
	pub code: ForeignCode,
	/// What the code receives, in order.
	pub arguments: Vec<Passing>,
}

impl Foreign {
	/// The functions of the program that C receives, by position.
	pub(crate) fn callbacks(&self) -> impl Iterator<Item = usize> {
		self.arguments.iter().filter_map(|passing| match passing {
			Passing::Code(function) => Some(function.0 as usize),
			_ => None,
		})
	}
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ForeignCode {
	/// The C function with this name.
	Symbol(String),
	Read,
	Write,
	/// The pointer to a later value of this type.
	Offset(Type),
	Copy,
	Text,
}

/// How the next parameter of a foreign function reaches its code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Passing {
	Value,
	Address,
	Items,
	Text,
	/// The address of this function of the program, which is no parameter.
	Code(FunctionId),
}

/// A function of a file written in the language of the platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Platform {
	pub file: PlatformFile,
	pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlatformFile {
	/// Two packages can have the same path.
	pub package: usize,
	pub path: Arc<str>,
	/// Without the word `export`.
	pub text: Arc<str>,
	pub exports: Arc<[String]>,
	/// It is the file of the renderer, whose function `start` begins the display.
	pub is_renderer: bool,
}

/// The code of a function or of the top level, with every value it declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Body {
	/// The code can wait, and let other tasks run.
	pub is_async: bool,
	/// Trailing arguments, resolved from the lexical environment at the call.
	pub requirements: Vec<LocalId>,
	/// The caller owns the path returned by this function.
	pub returned: Option<Box<Returned>>,
	pub locals: Vec<Local>,
	/// Entry points initialize and expose these bindings in order. Other bodies
	/// read each value from the entry point when called.
	pub modules: Vec<(LocalId, ModuleId)>,
	pub stored_code: StoredCode,
	pub block: Block,
	/// The errors that leave the body, `Never` when it cannot fail. A function declares them.
	pub errors: Type,
	/// No other code can have cancelled a task of the result.
	pub(crate) gives_fresh: bool,
	/// The module values that it changes, or that it declares with `mutates`.
	pub(crate) changes: Vec<Name>,
	/// The fields of workers that it changes.
	pub(crate) renewed: BTreeSet<u64>,
}

impl Function {
	/// It takes the place of a function that a partial program does not run.
	pub(crate) fn unused(position: usize, body: Body) -> Self {
		Self {
			name: format!("%unused{position}"),
			identity: 0,
			is_reused: false,
			span: SourceSpan::new(0, 0),
			parameter_count: 0,
			result: Type::Void,
			body,
			outside: None,
			asked_at: None,
		}
	}

	/// What the body receives, in the order of the arguments.
	pub fn inputs(&self) -> impl Iterator<Item = &Local> {
		let inputs = self.body.inputs(self.parameter_count);
		inputs.map(|input| &self.body.locals[input.0 as usize])
	}

	/// Whether the body only calls or lends each function that it receives.
	pub(crate) fn lent(&self) -> Vec<bool> {
		self.inputs().map(|input| input.direct_function).collect()
	}
}

impl Body {
	/// What a call gives to the code: its captures, its parameters, then its requirements.
	pub fn inputs(&self, parameter_count: usize) -> impl Iterator<Item = LocalId> {
		let captures = self.captures().map(|(id, _)| id);
		captures.chain(self.parameters(parameter_count))
	}

	/// What the code around a function gives to it.
	pub fn captures(&self) -> impl Iterator<Item = (LocalId, &Local)> {
		let locals = (0..).map(LocalId).zip(&self.locals);
		locals.filter(|(_, local)| local.is_capture)
	}

	/// What each call gives to the code: its parameters, then its requirements.
	pub fn parameters(&self, parameter_count: usize) -> impl Iterator<Item = LocalId> {
		let parameters = (0..).map(LocalId).take(parameter_count);
		parameters.chain(self.requirements.iter().copied())
	}

	/// The module values that this code can change.
	pub(crate) fn written_modules(&self) -> impl Iterator<Item = ModuleId> {
		let written = |slot: LocalId| self.locals[slot.0 as usize].writes_through;
		let modules = self.modules.iter().filter(move |(slot, _)| written(*slot));
		modules.map(|&(_, id)| id)
	}
}

/// What a body does with the functions that it reads from storage, and with the `watch` blocks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StoredCode {
	/// It calls one that can use any module value.
	pub runs_unknown: bool,
	/// It calls one that a parameter gives.
	pub runs_argument: bool,
	/// It gives a call one that can use any module value.
	pub passes_unknown: bool,
	/// It is the cleanup function of a block.
	pub is_cleanup: bool,
	/// It has a value that can hold a block, which ends with this value.
	pub ends_blocks: bool,
}

/// A parameter, a declaration or a loop counter (empty name for an omitted binding).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
	/// An intermediate result with no source binding or provider lifetime.
	pub is_temporary: bool,
	/// A mutable reference that can change its field path within one owner.
	pub projection: Option<Box<Selection>>,
	pub dependent: Option<Box<Dependent>>,
	/// A borrowed argument whose writes are visible to the caller.
	pub writes_through: bool,
	/// An input that the caller gives away: the code owns it.
	pub is_taken: bool,
	pub name: String,
	/// A pattern binds a place for the duration of its branch.
	pub is_binding: bool,
	/// The local around the function whose place this one names. When it is not a capture, only the
	/// functions that the code uses need the place.
	pub names: Option<LocalId>,
	/// A read of an outer local bound before the visible parameters.
	pub is_capture: bool,
	/// A capture that keeps the value of the outer local, and does not follow its place.
	pub is_snapshot: bool,
	/// A non-stored function parameter, or a local declaration that takes its captures afresh at each use.
	pub direct_function: bool,
	/// An iteration binding or reference names a place in this root.
	pub item_of: Option<LocalId>,
	/// Observers follow this place.
	pub is_state: bool,
	/// Computed when something reads it, by the code of its [`Statement::Derive`]. Its type is that
	/// of the object that keeps it: the value, `none` before the first read, then the observer.
	pub is_derived: bool,
	/// A capture whose place the observers of the code follow.
	pub is_followed: bool,
	/// A capture of a place of a component, which other code can change at each wait.
	pub is_live: bool,
	/// The elements that name it use its place, as long as the instance that declares it.
	pub is_lasting: bool,
	/// The field of a worker that gave the value, which nothing else can replace here.
	pub(crate) from_field: Option<u64>,
	pub value_type: Type,
}

/// The field that holds the observer of a derived value. The name is a keyword, so no object that the
/// source writes has it.
pub const OBSERVER_FIELD: &str = "watch";

impl Local {
	/// Whether the code receives the place of this input: its value alone would not do.
	pub fn is_place(&self) -> bool {
		self.is_changed() || self.is_followed
	}

	/// Whether the code can change the place, or compute its derived value again.
	pub fn is_changed(&self) -> bool {
		self.writes_through || self.is_derived
	}

	/// A local without a name, which only its type describes.
	pub(crate) fn plain(value_type: Type) -> Self {
		Self {
			is_temporary: false,
			projection: None,
			dependent: None,
			writes_through: false,
			is_taken: false,
			name: String::new(),
			is_binding: false,
			names: None,
			is_capture: false,
			is_lasting: false,
			is_snapshot: false,
			direct_function: false,
			item_of: None,
			is_state: false,
			is_derived: false,
			is_followed: false,
			is_live: false,
			from_field: None,
			value_type,
		}
	}
}

/// How an owned store can obtain its value from a place.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Category {
	Ordinary,
	Structure,
	Unique,
}

/// The order fixes the positions of union alternatives, with `None` first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Type {
	/// The type whose only value is `none`.
	None,
	Integer(IntegerType),
	BigInt,
	Enumeration(EnumerationId),
	Fields(FieldsId),
	/// `Float` and `Float64`: the binary64 values.
	Float,
	/// A finite binary64 literal. Both signs of zero denote the same type.
	FloatLiteral(u64),
	/// The binary32 values, which a `Float` holds exactly.
	Float32,
	/// A fraction stored as a binary64 value.
	Percentage,
	Boolean,
	BooleanLiteral(bool),
	String,
	/// A string literal written as a type: its one value, held by [`Types`].
	Literal(LiteralId),
	/// At least two distinct alternatives, each with values and none itself a union.
	Union(UnionId),
	/// An object: its fields in order, held by [`Types`]. A tuple is an object whose fields are
	/// named by their positions, `0`, `1`, … ([`Types::is_tuple`]).
	Object(ObjectId),
	Array(ArrayId),
	Table(TableId),
	Function(FunctionTypeId),
	/// The handle of a call that runs beside the others, held by [`Types`].
	Task(TaskId),
	/// An address in the memory of C. A `CString` designates a `String`.
	Pointer(PointerId),
	/// A handle on contents that its copies share: the fields of this object.
	Cell(ObjectId),
	/// The handle of a `watch` block.
	Subscription,
	Tagged(TaggedId),
	/// The type of an expression that gives no value.
	Void,
	/// The result of a function that never returns, and the type of a call of it: it never
	/// completes, so no value ever exists.
	Never,
}

impl Type {
	pub fn is_number(self) -> bool {
		matches!(self, Type::Integer(_) | Type::BigInt | Type::Percentage) || self.is_float()
	}

	pub fn is_float(self) -> bool {
		matches!(self, Type::Float | Type::FloatLiteral(_) | Type::Float32)
	}

	pub(crate) fn float_literal(value: f64) -> Self {
		Self::FloatLiteral(if value == 0.0 { 0 } else { value.to_bits() })
	}

	pub(crate) fn scalar_base(self) -> Self {
		match self {
			Self::FloatLiteral(_) => Self::Float,
			Self::BooleanLiteral(_) => Self::Boolean,
			_ => self,
		}
	}

	/// The value of this float type nearest to a `Float` value, ties to even.
	pub fn nearest(self, value: f64) -> f64 {
		match self {
			Type::Float32 => value as f32 as f64,
			_ => value,
		}
	}

	/// Whether a value of this type can exist: every type but `Void` and `Never`.
	pub fn has_values(self) -> bool {
		!matches!(self, Type::Void | Type::Never)
	}

	/// Whether a value of this type can be `none`.
	pub fn may_be_none(self) -> bool {
		self == Type::None || self.is_optional()
	}

	/// A union that includes `None`.
	pub fn is_optional(self) -> bool {
		matches!(self, Type::Union(union) if union.has_none)
	}
}

/// The position of a union in [`Types`], with its range of positions and whether it
/// includes `None` available without the store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UnionId {
	index: u32,
	pub(crate) length: u32,
	has_none: bool,
}

/// The position of the string of a literal type in [`Types`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LiteralId(u32);

/// The position of an ordered list of flag paths in [`Types`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FieldsId(u32);

/// The declaration gives an enumeration its identity. A member type or a
/// union of members selects values without changing that identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EnumerationId {
	index: u32,
	subset: Option<u32>,
	pub(crate) minimum: i64,
	pub(crate) maximum: i64,
}

impl EnumerationId {
	pub(crate) fn same_declaration(self, other: Self) -> bool {
		self.index == other.index
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Enumeration {
	/// The identity of its declaration.
	pub(crate) declaration: u64,
	pub name: String,
	pub members: Vec<Member>,
}

impl Enumeration {
	pub(crate) fn values(&self) -> impl Iterator<Item = Integer> {
		self.members.iter().map(|member| member.value)
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
	pub name: String,
	pub value: Integer,
}

/// One nominal alternative of a named union.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TaggedId(u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Payload {
	/// Fields written directly in the member declaration require braces.
	Record(ObjectId),
	Typed(Type),
	Literal(Box<Expression>),
}

impl Payload {
	pub(crate) fn data(&self) -> Type {
		match self {
			Self::Record(id) => Type::Object(*id),
			Self::Typed(data) => *data,
			Self::Literal(literal) => literal.value_type,
		}
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tagged {
	pub union: Type,
	pub union_name: String,
	/// The identity of the declaration of the union or of its generic instance, 0 in the prelude.
	/// Several can share one source label.
	pub(crate) declaration: u64,
	pub name: String,
	pub(crate) payload: Option<Payload>,
	/// Whether the member is an error: its union is declared with `Errors`.
	pub is_error: bool,
}

impl Tagged {
	pub fn data(&self) -> Option<Type> {
		self.payload.as_ref().map(Payload::data)
	}

	pub fn literal(&self) -> Option<&Expression> {
		match &self.payload {
			Some(Payload::Literal(value)) => Some(value),
			_ => None,
		}
	}

	pub fn tag(&self) -> String {
		match self.owner_name() {
			"" => self.name.clone(),
			owner => format!("{owner}.{}", self.name),
		}
	}

	/// The name of the union, unless the member has the same one, as in most errors with one member.
	fn owner_name(&self) -> &str {
		match self.union_name == self.name {
			true => "",
			false => &self.union_name,
		}
	}

	/// A leading dot identifies a member of the root namespace.
	pub fn ir_tag(&self) -> String {
		match self.declaration {
			0 => format!("{}.{}", self.owner_name(), self.name),
			declaration => format!("{}.{}%{declaration}", self.owner_name(), self.name),
		}
	}

	/// Whether this is its tag in the IR.
	pub(crate) fn has_tag(&self, tag: &str) -> bool {
		let (path, declaration) = tag.split_once('%').unwrap_or((tag, "0"));
		let name = path.strip_prefix(self.union_name.as_str());
		let name = name.and_then(|name| name.strip_prefix('.'));
		name == Some(self.name.as_str()) && declaration.parse() == Ok(self.declaration)
	}
}

/// A collection's storage determines which operations may change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ArrayStorage {
	Dynamic,
	Growing,
	Inline(u32),
	Bytes,
	Pool,
	GrowingPool,
	Columnar,
	GrowingColumnar,
}

impl ArrayStorage {
	/// The storage of a type that is written with its item type only.
	pub fn named(name: &str) -> Option<Self> {
		let mut storages = [
			Self::Dynamic,
			Self::Growing,
			Self::Pool,
			Self::GrowingPool,
			Self::Columnar,
			Self::GrowingColumnar,
		]
		.into_iter();
		storages.find(|storage| storage.name() == name)
	}

	pub(crate) fn name(self) -> &'static str {
		match self {
			Self::Dynamic => "Array",
			Self::Growing => "GrowingArray",
			Self::Inline(_) => "InlineArray",
			Self::Bytes => "Bytes",
			Self::Pool => "Pool",
			Self::GrowingPool => "GrowingPool",
			Self::Columnar => "Columnar",
			Self::GrowingColumnar => "GrowingColumnar",
		}
	}

	pub(crate) fn is_pool(self) -> bool {
		use ArrayStorage::*;
		matches!(self, Pool | GrowingPool | Columnar | GrowingColumnar)
	}

	/// Whether nothing removes an item before the end of the whole collection.
	fn only_grows(self) -> bool {
		matches!(
			self,
			Self::Growing | Self::GrowingPool | Self::GrowingColumnar
		)
	}
}

/// An interned item type and the storage chosen by the declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ArrayId {
	item: u32,
	pub storage: ArrayStorage,
}

impl ArrayId {
	pub fn capacity(self) -> Option<u32> {
		match self.storage {
			ArrayStorage::Inline(limit) => Some(limit),
			_ => None,
		}
	}

	pub fn is_bytes(self) -> bool {
		self.storage == ArrayStorage::Bytes
	}

	/// Whether its items have no positions, only places that they keep.
	pub fn is_pool(self) -> bool {
		self.storage.is_pool()
	}

	pub(crate) fn only_grows(self) -> bool {
		self.storage.only_grows()
	}

	/// The ordinary array of the same items.
	pub(crate) fn dynamic(self) -> Self {
		let storage = ArrayStorage::Dynamic;
		Self { storage, ..self }
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TableId {
	item: u32,
	pub kind: TableKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TableKind {
	Map,
	Set,
	GrowingMap,
	GrowingSet,
}

impl TableId {
	pub fn is_map(self) -> bool {
		matches!(self.kind, TableKind::Map | TableKind::GrowingMap)
	}
}

/// The position of an object type in [`Types`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum FieldDefault {
	Expression {
		node: usize,
		owner: Option<usize>,
	},
	/// The value of this type, which has no other.
	Literal(Type),
	/// An object made of the defaults of its own fields.
	Empty,
	Configuration(Initial),
}

/// What a declaration says of a field before its name. The modes exclude each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FieldMode {
	Plain,
	Readonly,
	/// Observers follow the field.
	State,
}

/// A field of an object type: a name and a type that has values.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Field {
	pub name: String,
	pub value_type: Type,
	pub mode: FieldMode,
	/// A function signature starting with `self` is a constraint on a method.
	pub(crate) required_method: bool,
	/// Applied only while checking literals.
	pub(crate) default: Option<FieldDefault>,
}

impl Field {
	/// The position and declaration of a field by name.
	pub(crate) fn find<'a>(fields: &'a [Field], name: &str) -> Option<(usize, &'a Field)> {
		fields
			.iter()
			.enumerate()
			.find(|(_, field)| field.name == name)
	}

	/// A field that may change and has no default: one that a literal gives, an item of a tuple.
	pub fn new(name: String, value_type: Type) -> Field {
		Field {
			name,
			value_type,
			mode: FieldMode::Plain,
			required_method: false,
			default: None,
		}
	}
}

/// The position of what a pointer designates in [`Types`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PointerId(u32);

/// The position of a task type in [`Types`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TaskId(u32);

/// What an `await` of the task gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TaskType {
	pub result: Type,
	/// `Never` when the call cannot fail. A cancelled task adds an error to its `await` alone.
	pub errors: Type,
}

/// Index of a function signature, including the obligations visible at a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FunctionTypeId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionType {
	/// A call can wait, and let other tasks run.
	pub is_async: bool,
	/// The caller formats any printable arguments as one line for a console function.
	pub(crate) prints_arguments: bool,
	/// A component receives it, and it can hold the places of the component that gives it: see
	/// [`Types::holds_lent`].
	pub is_lent: bool,
	/// The final formal is an array assembled by the caller.
	pub variadic: bool,
	/// Names for binding by name. They do not affect assignability.
	pub(crate) names: Vec<fa_parser::Name>,
	pub parameters: Vec<Type>,
	pub result: Type,
	pub errors: Type,
	pub(crate) contract: Contract,
}

impl FunctionType {
	/// The function without parameters that a block stands for.
	pub(crate) fn of_block(result: Type) -> Self {
		Self {
			is_async: false,
			prints_arguments: false,
			is_lent: false,
			variadic: false,
			names: Vec::new(),
			parameters: Vec::new(),
			result,
			errors: Type::Never,
			contract: Contract::default(),
		}
	}

	pub fn requirements(&self) -> &[Type] {
		&self.contract.access.requirements
	}

	pub fn parameter(&self, position: usize) -> Type {
		self.parameters
			.get(position)
			.copied()
			.unwrap_or_else(|| self.requirements()[position - self.parameters.len()])
	}

	pub fn dependent(&self, position: usize) -> Option<&Dependent> {
		self.contract.access.dependent(position)
	}

	pub fn returned(&self) -> Option<Selection> {
		self.contract.access.returned()
	}

	/// Whether a call can change more than its arguments: a value of a module, or a component.
	pub fn changes_outside(&self) -> bool {
		self.contract.access.changes_outside()
	}

	/// Whether the function owns the argument of this parameter.
	pub fn takes(&self, position: usize) -> bool {
		self.contract.access.takes(position)
	}

	pub fn mutates(&self, position: usize) -> bool {
		if position >= self.parameters.len() {
			return self
				.contract
				.access
				.writes_requirement(self.parameter(position));
		}
		self.contract.access.mutates(position)
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ObjectOrigin {
	/// Any record with these fields.
	Structure,
	/// The declaration of the type that has the methods and the private fields.
	Declaration(usize),
	/// An element of this declared component, which no other record stands for.
	Component(usize),
	/// A member of this declared union, with private fields.
	Payload(usize),
	/// The closures given to one generic parameter, with the identity of the call.
	Callback(u64),
	/// An object that holds itself, built from a schema with this identity.
	Rebuilt(u64),
}

/// One entry per enumeration, literal, named union member, union, array or object type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Types {
	/// The identities of the declared types, in the order of the checker.
	pub(crate) declarations: Vec<u64>,
	destructors: Vec<(usize, FunctionId)>,
	/// The program declares a `watch` block or names `Subscription`.
	pub(crate) has_subscriptions: bool,
	/// A file declares a component.
	pub(crate) has_components: bool,
	/// The type of the functions that compute the `derived` values.
	pub(crate) computation: Option<Type>,
	open_error: Option<Type>,
	/// The names of the declarations `Worker { … }`.
	workers: HashMap<usize, String>,
	recursive: HashMap<Type, String>,
	/// The arrays that hold themselves, by the identity of their declaration.
	recursive_arrays: Vec<(ArrayId, u64)>,
	enumerations: Vec<Enumeration>,
	enumeration_subsets: Interner<Vec<Integer>>,
	flags: Interner<Vec<String>>,
	tagged: Vec<Tagged>,
	literals: Interner<String>,
	unions: Interner<Vec<Type>>,
	objects: Interner<(ObjectOrigin, Vec<Field>)>,
	arrays: Interner<Type>,
	tasks: Interner<TaskType>,
	pointers: Interner<Type>,
	/// Each signature with its identity.
	functions: Vec<(u64, FunctionType)>,
	signatures: HashMap<(u64, Option<fa_parser::Name>), Vec<u32>>,
	known: Known,
}

/// What walks through the data of the types have found. Each call asks it of the type of each
/// argument, which can reach all the others. A type that receives its data later makes it forget.
#[derive(Debug, Default)]
struct Known {
	held: Answers<(Held, Type), bool>,
	categories: Answers<Type, Category>,
}

#[derive(Debug)]
struct Answers<Question, Answer>(Mutex<HashMap<Question, Answer>>);

/// What a type can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Held {
	Function,
	State,
	Subscription,
	Lent,
	Recursion,
}

impl<Question, Answer> Default for Answers<Question, Answer> {
	fn default() -> Self {
		Self(Mutex::default())
	}
}

impl<Question: Eq + Hash, Answer: Copy> Answers<Question, Answer> {
	fn answer(&self, question: Question, find: impl FnOnce() -> Answer) -> Answer {
		let answers = || self.0.lock().expect("no walk panics");
		let known = answers().get(&question).copied();
		known.unwrap_or_else(|| {
			let found = find();
			answers().insert(question, found);
			found
		})
	}
}

impl Known {
	fn answer(&self, held: Held, ty: Type, find: impl FnOnce() -> bool) -> bool {
		self.held.answer((held, ty), find)
	}

	fn forget(&mut self) {
		*self = Self::default();
	}
}

/// A copy of the types finds the answers again, which say nothing more than the types.
impl Clone for Known {
	fn clone(&self) -> Self {
		Self::default()
	}
}

impl PartialEq for Known {
	fn eq(&self, _: &Self) -> bool {
		true
	}
}

impl Eq for Known {}

/// A list that finds the position of an item it already holds.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Interner<Item: Eq + Hash> {
	items: Vec<Item>,
	positions: HashMap<Item, u32>,
}

impl<Item: Eq + Hash> Default for Interner<Item> {
	fn default() -> Self {
		Self {
			items: Vec::new(),
			positions: HashMap::default(),
		}
	}
}

impl<Item: Eq + Hash + Clone> Interner<Item> {
	/// The position of the item, added if needed.
	fn position(&mut self, item: Item) -> u32 {
		if let Some(&position) = self.positions.get(&item) {
			return position;
		}
		let position = self.add(item.clone());
		self.positions.insert(item, position);
		position
	}

	/// Adds an item that no lookup finds.
	fn add(&mut self, item: Item) -> u32 {
		self.items.push(item);
		self.items.len() as u32 - 1
	}

	/// Gives a reserved position its item, which later lookups find there.
	fn complete(&mut self, position: u32, item: Item) {
		self.items[position as usize] = item.clone();
		self.positions.insert(item, position);
	}
}

/// Only a join can use structural acceptance to combine distinct records.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnionSource {
	Written,
	Join,
}

/// Kinds that can be told apart at run time.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
	Number,
	Boolean,
	String,
	Bytes,
	Tuple,
	Set,
	Map,
	Function,
	Task,
	Subscription,
	Pointer,
	Cell,
	Object,
	Tagged(TaggedId),
	None,
}

/// The types that a walk met. The first ones stay in place, as most walks meet a few types.
struct Seen {
	first: [Type; 8],
	count: usize,
	others: HashSet<Type>,
}

impl Seen {
	fn new() -> Self {
		Self {
			first: [Type::Never; 8],
			count: 0,
			others: HashSet::default(),
		}
	}

	/// Adds a type, and tells whether it is new.
	fn insert(&mut self, ty: Type) -> bool {
		if self.first[..self.count].contains(&ty) {
			return false;
		}
		let Some(place) = self.first.get_mut(self.count) else {
			return self.others.insert(ty);
		};
		*place = ty;
		self.count += 1;
		true
	}
}

impl Type {
	/// Whether a member reads how many items the collection has, under the name that it gives.
	pub(crate) fn has_count(self, name: &str) -> bool {
		self.count_name() == Some(name)
	}

	pub(crate) fn count_name(self) -> Option<&'static str> {
		match self {
			Self::Array(id) if id.is_pool() => Some("size"),
			Self::Table(_) => Some("size"),
			Self::Array(_) | Self::String => Some("length"),
			_ => None,
		}
	}

	pub fn is_pool(self) -> bool {
		matches!(self, Self::Array(id) if id.is_pool())
	}
}

impl Types {
	pub fn function(&self, id: FunctionTypeId) -> &FunctionType {
		&self.functions[id.0 as usize].1
	}

	/// Two signatures with one identity can still name different places in their diagnostics. The
	/// place of the first parameter tells most of them apart.
	pub(crate) fn function_type(&mut self, signature: FunctionType, identity: u64) -> Type {
		let key = (identity, signature.names.first().copied());
		let known = self.signatures.entry(key).or_default();
		let position = known
			.iter()
			.copied()
			.find(|&position| self.functions[position as usize].1 == signature)
			.unwrap_or_else(|| {
				let position = self.functions.len() as u32;
				self.functions.push((identity, signature));
				known.push(position);
				position
			});
		Type::Function(FunctionTypeId(position))
	}

	pub fn task(&self, id: TaskId) -> TaskType {
		self.tasks.items[id.0 as usize]
	}

	/// Whether a task of another type can give the outcomes of the second one.
	pub(crate) fn widens_task(&self, wider: TaskId, given: TaskId) -> bool {
		let (wide, task) = (self.task(wider), self.task(given));
		wider != given
			&& (wide.result == Type::Void && task.result == Type::Void
				|| self.accepts_stored(wide.result, task.result, &mut Vec::new()))
			&& self.accepts_pair(wide.errors, task.errors, number_fits, &mut Vec::new())
	}

	pub fn task_type(&mut self, result: Type, errors: Type) -> Type {
		Type::Task(TaskId(self.tasks.position(TaskType { result, errors })))
	}

	pub(crate) fn pointer(&mut self, target: Type) -> Type {
		Type::Pointer(PointerId(self.pointers.position(target)))
	}

	/// What a pointer designates.
	pub(crate) fn pointer_target(&self, id: PointerId) -> Type {
		self.pointers.items[id.0 as usize]
	}

	/// Whether the program names a pointer.
	pub(crate) fn has_pointers(&self) -> bool {
		!self.pointers.items.is_empty()
	}

	pub(crate) fn function_identity(&self, id: FunctionTypeId) -> u64 {
		self.functions[id.0 as usize].0
	}

	pub(crate) fn kind(&self, value_type: Type) -> Option<Kind> {
		Some(match value_type {
			Type::Integer(_)
			| Type::BigInt
			| Type::Float
			| Type::FloatLiteral(_)
			| Type::Float32
			| Type::Percentage
			| Type::Enumeration(_)
			| Type::Fields(_) => Kind::Number,
			Type::Boolean | Type::BooleanLiteral(_) => Kind::Boolean,
			Type::String | Type::Literal(_) => Kind::String,
			Type::Array(id) if id.is_bytes() => Kind::Bytes,
			Type::Array(_) => Kind::Tuple,
			Type::Table(id) if id.is_map() => Kind::Map,
			Type::Table(_) => Kind::Set,
			Type::Function(_) => Kind::Function,
			Type::Task(_) => Kind::Task,
			Type::Subscription => Kind::Subscription,
			Type::Pointer(_) => Kind::Pointer,
			Type::Cell(_) => Kind::Cell,
			Type::Object(id) if self.is_tuple(id) => Kind::Tuple,
			Type::Object(_) => Kind::Object,
			Type::Tagged(id) => Kind::Tagged(id),
			Type::None => Kind::None,
			_ => return None,
		})
	}

	pub fn members<'a>(&'a self, value_type: &'a Type) -> &'a [Type] {
		match value_type {
			Type::Union(union) => self.alternatives(*union),
			_ => std::slice::from_ref(value_type),
		}
	}

	pub(crate) fn alternative(&self, value_type: Type, kind: Kind) -> Option<Type> {
		if kind == Kind::Number
			&& let Some(number) = self.integer_storage(
				value_type,
				self.both_integer_kinds(value_type).then_some(false),
			) {
			return Some(Type::Integer(number));
		}
		self.members(&value_type)
			.iter()
			.copied()
			.find(|&item| self.kind(item) == Some(kind))
	}

	/// Which numeric representation identifies this alternative at a union
	/// boundary. An explicit wide integer keeps its representation on every target.
	fn wide_number(&self, ty: Type) -> bool {
		match ty {
			Type::BigInt => true,
			Type::Integer(integer) => integer.base.is_wide(),
			Type::Fields(id) => self.flags(id).len() > 32,
			_ => false,
		}
	}

	pub fn both_numeric_kinds(&self, ty: Type) -> bool {
		let mut numbers = self
			.members(&ty)
			.iter()
			.copied()
			.filter(|&member| self.kind(member) == Some(Kind::Number));
		numbers.next().is_some_and(|first| {
			numbers.any(|next| self.wide_number(first) != self.wide_number(next))
		})
	}

	/// Equality with this alternative tests its position alone.
	pub fn has_one_value(&self, value_type: Type) -> bool {
		match value_type {
			Type::None | Type::Literal(_) | Type::FloatLiteral(_) | Type::BooleanLiteral(_) => true,
			Type::Tagged(id) => matches!(self.tagged(id).payload, None | Some(Payload::Literal(_))),
			_ => false,
		}
	}

	/// The alternative for a checked value. Its kind alone can name several literals.
	pub fn alternative_for(&self, expected: Type, given: Type) -> Option<Type> {
		if matches!(given, Type::Object(_)) && self.members(&expected).contains(&given) {
			return Some(given);
		}
		self.members(&expected)
			.iter()
			.copied()
			.find(|&item| self.holds(item, given))
	}

	/// Whether the alternative of a union holds the values of `given`: it is `given`, or it has
	/// the same kind and more than one value.
	pub(crate) fn holds(&self, alternative: Type, given: Type) -> bool {
		if let (Type::Object(id), Type::Object(_)) = (alternative, given)
			&& !self.is_tuple(id)
		{
			return self.accepts(alternative, given);
		}
		if let (Type::Integer(_), Type::Integer(_)) = (alternative, given) {
			return true;
		}
		if let Type::Tagged(_) = given {
			return alternative == given;
		}
		alternative == given
			|| (!self.has_one_value(alternative)
				&& self.kind(alternative) == self.kind(given)
				&& self.wide_number(alternative) == self.wide_number(given))
	}

	/// Whether every value of the given type goes where the expected type is wanted.
	/// A field has no fact beyond its type. Defaults and readonly belong to the written type.
	/// Only a `state` field gives one: its owner holds who depends on it.
	pub(crate) fn accepts(&self, expected: Type, given: Type) -> bool {
		self.accepts_with(expected, given, number_fits)
	}

	/// How two different number types relate is the caller's: comparisons accept any two integer
	/// ranges, and never two float types. Fields still compare by their types.
	pub(crate) fn accepts_with(
		&self,
		expected: Type,
		given: Type,
		numbers: fn(Type, Type) -> bool,
	) -> bool {
		self.accepts_pair(expected, given, numbers, &mut Vec::new())
	}

	fn accepts_pair(
		&self,
		expected: Type,
		given: Type,
		numbers: fn(Type, Type) -> bool,
		active: &mut Vec<(Type, Type)>,
	) -> bool {
		let pair = (expected, given);
		// Compare two recursive layouts coinductively. The first visit is
		// still responsible for checking every sibling of this edge.
		if !self.is_recursive(expected) {
			return self.accepts_shape(expected, given, numbers, active);
		}
		if active.contains(&pair) {
			return true;
		}
		let start = active.len();
		active.push(pair);
		let fits = self.accepts_shape(expected, given, numbers, active);
		// What a refused pair supposed says nothing about the others.
		if !fits {
			active.truncate(start);
		}
		fits
	}

	fn accepts_shape(
		&self,
		expected: Type,
		given: Type,
		numbers: fn(Type, Type) -> bool,
		active: &mut Vec<(Type, Type)>,
	) -> bool {
		match (expected, given) {
			_ if expected == given || given == Type::Never => true,
			(Type::Function(a), Type::Function(b)) => {
				let (a, b) = (self.function(a), self.function(b));
				a.variadic == b.variadic
					&& a.parameters == b.parameters
					&& a.result == b.result
					&& a.errors == b.errors
					&& a.contract == b.contract
					&& a.is_async == b.is_async
					&& a.is_lent == b.is_lent
			}
			(_, Type::Union(union)) => self
				.alternatives(union)
				.iter()
				.all(|&item| self.accepts_pair(expected, item, numbers, active)),
			(Type::Union(_), Type::Integer(integer)) if self.both_integer_kinds(expected) => {
				self.integers(expected).any(|item| {
					item.base.is_wide() == integer.base.is_wide()
						&& self.accepts_pair(Type::Integer(item), given, numbers, active)
				})
			}
			(Type::Union(union), _) => self
				.alternatives(union)
				.iter()
				.any(|&item| self.accepts_pair(item, given, numbers, active)),
			(Type::Enumeration(wanted), Type::Enumeration(actual)) => {
				wanted.same_declaration(actual)
					&& (wanted.subset.is_none()
						|| numbers(expected, given)
						|| self
							.enumeration_members(actual)
							.all(|member| self.includes_member(wanted, member.value)))
			}
			_ if expected == given.scalar_base() => true,
			_ if expected.is_number() && given.is_number() => numbers(expected, given),
			(Type::String, Type::Literal(_)) => true,
			(Type::Array(expected), Type::Array(given)) => {
				// An untyped empty list receives its storage from the other
				// arm of a join, just as it receives its item type.
				if !expected.is_bytes()
					&& given.storage == ArrayStorage::Dynamic
					&& self.item_type(given) == Type::Never
				{
					return true;
				}
				if expected.storage != given.storage {
					return false;
				}
				self.accepts_stored(self.item_type(expected), self.item_type(given), active)
			}
			(Type::Table(expected), Type::Table(given)) if expected.kind == given.kind => {
				// Changing a key would change lookup and could collapse distinct entries.
				match (self.map_pair(expected), self.map_pair(given)) {
					(Some((key, value)), Some((other_key, other_value))) => {
						key == other_key && self.accepts_stored(value, other_value, active)
					}
					_ => false,
				}
			}
			(Type::Object(_), Type::Object(_))
				if self.is_element(expected) || self.is_element(given) =>
			{
				false
			}
			// Only the literal of a worker creates its contents.
			(Type::Object(expected), _) if self.is_worker(Type::Cell(expected)) => false,
			(Type::Object(expected), Type::Object(given)) => {
				let tuple = self.is_tuple(expected);
				if tuple != self.is_tuple(given) {
					return false;
				}
				let expected = self.fields(expected);
				if expected.iter().any(|field| field.name.starts_with('#')) {
					return false;
				}
				let given = self.fields(given);
				(!tuple || expected.len() == given.len())
					&& expected.iter().all(|field| {
						Field::find(given, &field.name).is_some_and(|(_, other)| {
							(field.mode != FieldMode::State || other.mode == FieldMode::State)
								&& self.accepts_pair(
									field.value_type,
									other.value_type,
									number_fits,
									active,
								)
						})
					})
			}
			_ => false,
		}
	}

	/// A scalar assignment can convert an integer between storage kinds.
	/// A collection element or a union alternative keeps its own kind.
	fn accepts_stored(&self, expected: Type, given: Type, active: &mut Vec<(Type, Type)>) -> bool {
		if let (Type::Integer(left), Type::Integer(right)) = (expected, given)
			&& left.base.is_wide() != right.base.is_wide()
		{
			return false;
		}
		self.accepts_pair(expected, given, number_fits, active)
	}

	/// An array that holds itself through a declaration.
	pub(crate) fn reserve_array(&mut self, declaration: u64) -> Type {
		let id = ArrayId {
			item: self.arrays.add(Type::Never),
			storage: ArrayStorage::Dynamic,
		};
		self.recursive_arrays.push((id, declaration));
		Type::Array(id)
	}

	pub(crate) fn recursive_array(&self, id: ArrayId) -> Option<u64> {
		let mut arrays = self.recursive_arrays.iter();
		(arrays.find(|(array, _)| *array == id)).map(|&(_, declaration)| declaration)
	}

	/// All uses of a recursive edge already name the reserved id.
	pub(crate) fn complete(&mut self, reserved: Type, actual: Type) {
		self.known.forget();
		match (reserved, actual) {
			(Type::Object(id), Type::Object(other)) | (Type::Cell(id), Type::Cell(other)) => {
				let object = (self.object_origin(id), self.fields(other).to_vec());
				self.objects.complete(id.0, object);
			}
			(Type::Array(id), Type::Array(other)) => {
				self.arrays.complete(id.item, self.item_type(other))
			}
			_ => {
				for (a, b) in self
					.members(&reserved)
					.to_vec()
					.into_iter()
					.zip(self.members(&actual).to_vec())
				{
					if let (Type::Tagged(a), Type::Tagged(b)) = (a, b) {
						self.tagged[a.0 as usize].payload = self.tagged(b).payload.clone();
					}
				}
			}
		}
	}

	pub(crate) fn mark_recursive(&mut self, ty: Type, name: String) {
		self.known.forget();
		for member in self.members(&ty).to_vec() {
			// A handle is never a structure: its contents are the recursive type.
			let member = match member {
				Type::Cell(contents) => Type::Object(contents),
				_ => member,
			};
			// A pointer to its own type does not hold it.
			let holds_itself = match member {
				Type::Tagged(id) => self.contains_type(self.tagged(id).data(), |v| v == member),
				Type::Object(id) => {
					let fields = self.fields(id).iter().map(|field| field.value_type);
					self.contains_type(fields, |v| v == member)
				}
				_ => true,
			};
			if !holds_itself {
				continue;
			}
			(self.recursive.entry(member)).or_insert_with(|| name.clone());
		}
	}

	pub fn contains_recursion(&self, ty: Type) -> bool {
		!self.recursive.is_empty()
			&& (self.known).answer(Held::Recursion, ty, || {
				self.contains_type([ty], |held| self.is_recursive(held))
			})
	}

	pub fn recursive(&self) -> impl Iterator<Item = Type> + '_ {
		self.recursive.keys().copied()
	}

	pub fn is_recursive(&self, ty: Type) -> bool {
		self.recursive.contains_key(&ty)
	}

	pub fn recursive_name(&self, ty: Type) -> Option<&str> {
		self.recursive.get(&ty).map(String::as_str)
	}

	pub(crate) fn add_named_union(
		&mut self,
		name: &str,
		declaration: u64,
		members: Vec<(String, Option<Payload>)>,
		is_error: bool,
	) -> Type {
		let first = self.tagged.len();
		self.tagged
			.extend(members.into_iter().map(|(member, payload)| Tagged {
				union: Type::Never,
				union_name: name.to_owned(),
				declaration,
				name: member,
				payload,
				is_error,
			}));
		let members = first..self.tagged.len();
		let union = self.union((members).map(|index| Type::Tagged(TaggedId(index as u32))));
		for member in &mut self.tagged[first..] {
			member.union = union;
		}
		union
	}

	/// Fill the reserved tags in declaration order. Their positions in
	/// existing unions and facts are already fixed.
	pub(crate) fn define_members(
		&mut self,
		union: Type,
		members: Vec<(String, Option<Payload>)>,
	) -> bool {
		self.known.forget();
		let tags = self.members(&union).to_vec();
		for (tag, (name, payload)) in tags.into_iter().zip(members) {
			let Type::Tagged(id) = tag else {
				unreachable!("reserved member")
			};
			let item = &mut self.tagged[id.0 as usize];
			debug_assert_eq!(item.name, name);
			item.payload = payload;
		}
		self.finite(union)
	}

	/// Follow the data a type can hold. A named member contributes its data,
	/// never the other members of its declaration.
	pub(crate) fn contains_type(
		&self,
		roots: impl IntoIterator<Item = Type>,
		matches: impl FnMut(Type) -> bool,
	) -> bool {
		self.visits_type(roots, |_| true, matches)
	}

	/// The same, without the types that a function receives and gives.
	pub(crate) fn holds_data(
		&self,
		roots: impl IntoIterator<Item = Type>,
		matches: impl FnMut(Type) -> bool,
	) -> bool {
		self.visits_type(roots, |ty| !matches!(ty, Type::Function(_)), matches)
	}

	pub(crate) fn visits_type(
		&self,
		roots: impl IntoIterator<Item = Type>,
		enters: impl Fn(Type) -> bool,
		mut matches: impl FnMut(Type) -> bool,
	) -> bool {
		let mut roots = roots.into_iter();
		let mut pending = Vec::new();
		let mut seen = Seen::new();
		while let Some(ty) = pending.pop().or_else(|| roots.next()) {
			if !seen.insert(ty) {
				continue;
			}
			if matches(ty) {
				return true;
			}
			match ty {
				Type::Object(id) => {
					pending.extend(self.fields(id).iter().map(|field| field.value_type))
				}
				Type::Cell(_) | Type::Function(_) if !enters(ty) => {}
				Type::Cell(id) => pending.push(Type::Object(id)),
				Type::Array(_) | Type::Table(_) => pending.extend(self.collection_item(ty)),
				Type::Function(id) => {
					let signature = self.function(id);
					pending.extend(&signature.parameters);
					pending.extend([signature.result, signature.errors]);
				}
				Type::Task(id) => {
					let task = self.task(id);
					pending.extend([task.result, task.errors]);
				}
				Type::Union(id) => pending.extend(self.alternatives(id)),
				Type::Tagged(id) => pending.extend(self.tagged(id).data()),
				_ => {}
			}
		}
		false
	}

	/// Whether a value of the type can hold another one of the same type.
	pub(crate) fn nests(&self, ty: Type) -> bool {
		let parts = match ty {
			Type::Object(id) => self
				.fields(id)
				.iter()
				.map(|field| field.value_type)
				.collect(),
			_ => self.public_parts(ty),
		};
		self.holds_data(parts, |held| held == ty)
	}

	/// The types of the parts of a value that another file can read.
	pub(crate) fn public_parts(&self, ty: Type) -> Vec<Type> {
		match ty {
			Type::Object(id) | Type::Cell(id) => {
				let fields = self.fields(id).iter();
				let fields = fields.filter(|field| !field.name.starts_with('#'));
				fields.map(|field| field.value_type).collect()
			}
			Type::Array(_) | Type::Table(_) => self.collection_item(ty).into_iter().collect(),
			Type::Function(id) => {
				let signature = self.function(id);
				let results = [signature.result, signature.errors];
				results
					.into_iter()
					.chain(signature.parameters.iter().copied())
					.collect()
			}
			Type::Task(id) => {
				let task = self.task(id);
				vec![task.result, task.errors]
			}
			Type::Union(id) => self.alternatives(id).to_vec(),
			Type::Tagged(id) => self.tagged(id).data().into_iter().collect(),
			_ => Vec::new(),
		}
	}

	/// Whether observers follow a part of this value, wherever it is.
	pub(crate) fn holds_state(&self, ty: Type) -> bool {
		(self.known).answer(Held::State, ty, || {
			self.contains_type([ty], |held| {
				let Type::Object(id) = held else {
					return false;
				};
				let mut fields = self.fields(id).iter();
				fields.any(|field| field.mode == FieldMode::State)
			})
		})
	}

	/// Whether the value is an object with a `state` field, or with a field that is one.
	pub(crate) fn follows_part(&self, ty: Type) -> bool {
		let Type::Object(id) = ty else { return false };
		(0..self.fields(id).len()).any(|field| self.follows_field(ty, field))
	}

	/// Whether observers follow this field of an object, or a part of it.
	pub(crate) fn follows_field(&self, object: Type, field: usize) -> bool {
		let Type::Object(id) = object else {
			return false;
		};
		let field = &self.fields(id)[field];
		field.mode == FieldMode::State || self.follows_part(field.value_type)
	}

	/// Whether the value can hold the subscription of a `watch` block.
	pub(crate) fn holds_subscription(&self, ty: Type) -> bool {
		self.has_subscriptions
			&& (self.known).answer(Held::Subscription, ty, || {
				self.contains_type([ty], |held| held == Type::Subscription)
			})
	}

	/// Whether a function can be read from this value.
	pub fn holds_function(&self, ty: Type) -> bool {
		(self.known).answer(Held::Function, ty, || {
			self.contains_type([ty], |held| matches!(held, Type::Function(_)))
		})
	}

	/// What the end of a value can run: the destructors of what it holds, and whether it can hold a
	/// `watch` block. A task has those of its code.
	pub(crate) fn ending(&self, ty: Type) -> (Vec<FunctionId>, bool) {
		let mut destructors = Vec::new();
		let mut holds_block = false;
		self.contains_type([ty], |held| {
			destructors.extend(self.destructor(held));
			holds_block |= matches!(held, Type::Subscription | Type::Task(_));
			false
		});
		(destructors, holds_block)
	}

	pub(crate) fn declare_destructor(&mut self, owner: usize, id: FunctionId) {
		self.known.forget();
		self.destructors.push((owner, id));
	}

	/// The type of a function that computes a `derived` value of the program.
	pub fn computation(&self) -> Type {
		self.computation.expect("a derived value")
	}

	pub fn has_destructors(&self) -> bool {
		!self.destructors.is_empty() || !self.tasks.items.is_empty() || self.has_subscriptions
	}

	pub(crate) fn set_open_error(&mut self, error: Option<Type>) {
		self.known.forget();
		self.open_error = error;
	}

	pub fn destructor(&self, ty: Type) -> Option<FunctionId> {
		let Type::Object(id) = ty else { return None };
		let owner = self.object_owner(id)?;
		self.destructors
			.iter()
			.find(|(index, _)| *index == owner)
			.map(|(_, id)| *id)
	}

	/// Follow owned children only. A function's arguments and results are
	/// not part of its environment, and inline storage is bounded.
	pub fn ownership(&self, ty: Type) -> Category {
		(self.known.categories).answer(ty, || self.walk_ownership(ty))
	}

	fn walk_ownership(&self, root: Type) -> Category {
		let mut root = Some(root);
		let mut pending = Vec::new();
		let mut seen = Seen::new();
		let mut category = Category::Ordinary;
		while let Some(ty) = pending.pop().or_else(|| root.take()) {
			if !seen.insert(ty) {
				continue;
			}
			if self.destructor(ty).is_some() || matches!(ty, Type::Task(_) | Type::Subscription) {
				return Category::Unique;
			}
			if self.is_recursive(ty) || self.open_error == Some(ty) {
				category = Category::Structure;
			}
			match ty {
				Type::Object(id) => pending.extend(self.fields(id).iter().map(|f| f.value_type)),
				Type::Array(_) | Type::Table(_) => {
					if !matches!(ty, Type::Array(id) if id.capacity().is_some()) {
						category = Category::Structure;
					}
					pending.extend(self.collection_item(ty));
				}
				Type::Union(id) => pending.extend(self.alternatives(id)),
				Type::Tagged(id) => pending.extend(self.tagged(id).data()),
				_ => {}
			}
			if category == Category::Structure && !self.has_destructors() {
				break;
			}
		}
		category
	}

	pub(crate) fn add_worker(&mut self, declaration: usize, name: String) {
		self.workers.insert(declaration, name);
	}

	pub(crate) fn has_workers(&self) -> bool {
		!self.workers.is_empty()
	}

	pub(crate) fn declares_worker(&self, declaration: usize) -> bool {
		self.workers.contains_key(&declaration)
	}

	/// The name of a shared type that runs the calls of its methods one at a time.
	pub fn worker(&self, ty: Type) -> Option<&str> {
		let Type::Cell(object) = ty else { return None };
		let name = self.workers.get(&self.object_owner(object)?)?;
		Some(name)
	}

	pub fn is_worker(&self, ty: Type) -> bool {
		self.worker(ty).is_some()
	}

	/// Whether a value of the type can hold a task.
	pub fn holds_task(&self, ty: Type) -> bool {
		self.reaches_task(ty, true)
	}

	/// Whether a parameter of the type owns its argument: a task, or what holds one outside any
	/// resource.
	pub fn takes(&self, ty: Type) -> bool {
		self.reaches_task(ty, false)
	}

	fn reaches_task(&self, ty: Type, through_resources: bool) -> bool {
		let mut pending = vec![ty];
		let mut seen = Seen::new();
		while let Some(ty) = pending.pop().filter(|_| !self.tasks.items.is_empty()) {
			if !seen.insert(ty) || !through_resources && self.destructor(ty).is_some() {
				continue;
			}
			match ty {
				Type::Task(_) => return true,
				Type::Object(id) => pending.extend(self.fields(id).iter().map(|f| f.value_type)),
				Type::Array(_) | Type::Table(_) => pending.extend(self.collection_item(ty)),
				Type::Union(id) => pending.extend(self.alternatives(id)),
				Type::Tagged(id) => pending.extend(self.tagged(id).data()),
				_ => {}
			}
		}
		false
	}

	pub fn tagged(&self, id: TaggedId) -> &Tagged {
		&self.tagged[id.0 as usize]
	}

	pub(crate) fn object_payload(&self, id: TaggedId) -> Option<ObjectId> {
		match self.tagged(id).data() {
			Some(Type::Object(object)) if !self.is_tuple(object) => Some(object),
			_ => None,
		}
	}

	/// A value that code can change from the inside: its fields or elements.
	pub fn has_places(&self, ty: Type) -> bool {
		match ty {
			Type::Object(_) | Type::Array(_) | Type::Table(_) | Type::Union(_) => true,
			Type::Tagged(id) => (self.tagged(id).data()).is_some_and(|data| self.has_places(data)),
			_ => false,
		}
	}

	/// A block copies an ordinary value, but gives the place of any other one.
	pub(crate) fn given<'a>(&self, mut value: &'a Expression) -> &'a Expression {
		while let ExpressionKind::Do(block) | ExpressionKind::Sequence(block) = &value.kind
			&& self.ownership(value.value_type) != Category::Ordinary
			&& let Some(result) = &block.result
		{
			value = result;
		}
		value
	}

	/// Whether a value of the type may have places. Any other value is loaded or never changes.
	pub fn may_have_places(&self, ty: Type) -> bool {
		self.members(&ty)
			.iter()
			.any(|&member| self.has_places(member))
	}

	/// Whether no value of the type has a part: a scalar, or a member of a named union whose data
	/// is one. `is_compared` of the lowering has the same rule for the types of the IR.
	pub(crate) fn is_flat(&self, ty: Type) -> bool {
		(self.members(&ty).iter()).all(|&member| match member {
			_ if self.is_recursive(member) => false,
			Type::Cell(_) => false,
			Type::Tagged(id) => (self.tagged(id).data()).is_none_or(|data| self.is_flat(data)),
			_ => !self.has_places(member),
		})
	}

	/// Whether every value of the type is an error: a member of an `Errors` type, or a union of
	/// such members.
	pub fn is_error(&self, value_type: Type) -> bool {
		self.members(&value_type)
			.iter()
			.all(|&item| matches!(item, Type::Tagged(id) if self.tagged(id).is_error))
	}

	/// A difference or a narrowed subset can still refer to the original members and methods.
	pub(crate) fn union_owner(&self, ty: Type) -> Option<Type> {
		let members = self.members(&ty);
		let Type::Tagged(first) = *members.first()? else {
			return None;
		};
		let owner = self.tagged(first).union;
		members
			.iter()
			.all(|member| matches!(member, Type::Tagged(id) if self.tagged(*id).union == owner))
			.then_some(owner)
	}

	/// A complete named union, including one with a single member.
	pub(crate) fn union_name(&self, members: &[Type]) -> Option<&str> {
		let Type::Tagged(first) = *members.first()? else {
			return None;
		};
		let member = self.tagged(first);
		(!member.union_name.is_empty() && self.members(&member.union) == members)
			.then_some(&member.union_name)
	}

	pub(crate) fn add_flags(&mut self, paths: Vec<String>) -> Type {
		Type::Fields(FieldsId(self.flags.position(paths)))
	}

	pub fn flags(&self, id: FieldsId) -> &[String] {
		&self.flags.items[id.0 as usize]
	}

	pub(crate) fn add_enumeration(&mut self, enumeration: Enumeration) -> Type {
		let id = EnumerationId {
			index: self.enumerations.len() as u32,
			subset: None,
			minimum: enumeration.values().min().unwrap().as_i64(),
			maximum: enumeration.values().max().unwrap().as_i64(),
		};
		self.enumerations.push(enumeration);
		Type::Enumeration(id)
	}

	pub(crate) fn only_float_literals(&self, ty: Type) -> bool {
		self.members(&ty)
			.iter()
			.all(|member| matches!(member, Type::FloatLiteral(_)))
	}

	pub(crate) fn float_type(&self, ty: Type) -> Option<Type> {
		self.members(&ty)
			.iter()
			.copied()
			.find(|ty| ty.is_float())
			.map(Type::scalar_base)
	}

	pub fn enumeration_id(&self, ty: Type) -> Option<EnumerationId> {
		self.members(&ty).iter().find_map(|member| match member {
			Type::Enumeration(id) => Some(*id),
			_ => None,
		})
	}

	/// The complete declaration, also the runtime representation of any subset.
	pub fn enumeration(&self, id: EnumerationId) -> &Enumeration {
		&self.enumerations[id.index as usize]
	}

	/// The members of the type, in declaration order even for pinned values.
	pub(crate) fn enumeration_members(&self, id: EnumerationId) -> impl Iterator<Item = &Member> {
		self.enumeration(id)
			.members
			.iter()
			.filter(move |member| self.includes_member(id, member.value))
	}

	pub(crate) fn includes_member(&self, id: EnumerationId, number: Integer) -> bool {
		id.subset.is_none_or(|subset| {
			self.enumeration_subsets.items[subset as usize]
				.binary_search(&number)
				.is_ok()
		})
	}

	pub(crate) fn enumeration_name(&self, id: EnumerationId) -> String {
		let name = &self.enumeration(id).name;
		if id.subset.is_none() {
			return name.clone();
		}
		self.enumeration_members(id)
			.map(|member| format!("{name}.{}", member.name))
			.collect::<Vec<_>>()
			.join(" | ")
	}

	pub(crate) fn whole_enumeration(&self, id: EnumerationId) -> EnumerationId {
		if id.subset.is_none() {
			return id;
		}
		let declaration = self.enumeration(id);
		EnumerationId {
			index: id.index,
			subset: None,
			minimum: declaration.values().min().unwrap().as_i64(),
			maximum: declaration.values().max().unwrap().as_i64(),
		}
	}

	/// Intern a nonempty selection by value so order and repeated members
	/// do not affect the type. All members together give the parent type.
	pub(crate) fn enumeration_subset(
		&mut self,
		id: EnumerationId,
		mut values: Vec<Integer>,
	) -> EnumerationId {
		values.sort_unstable();
		values.dedup();
		if values.len() == self.enumeration(id).members.len() {
			return self.whole_enumeration(id);
		}
		EnumerationId {
			index: id.index,
			minimum: values.first().unwrap().as_i64(),
			maximum: values.last().unwrap().as_i64(),
			subset: Some(self.enumeration_subsets.position(values)),
		}
	}

	/// Several members of a declaration occupy one alternative, including
	/// when the surrounding union also contains `none`.
	fn combine_enumerations(&mut self, alternatives: &mut Vec<Type>) {
		for index in (0..alternatives.len()).rev() {
			let Type::Enumeration(id) = alternatives[index] else {
				continue;
			};
			let Some(Type::Enumeration(other)) = alternatives[..index]
				.iter_mut()
				.find(|ty| matches!(ty, Type::Enumeration(other) if other.same_declaration(id)))
			else {
				continue;
			};
			let values = self
				.enumeration_members(*other)
				.chain(self.enumeration_members(id))
				.map(|member| member.value)
				.collect();
			*other = self.enumeration_subset(id, values);
			alternatives.remove(index);
		}
	}

	/// The literal type of this string, held once.
	pub fn add_literal(&mut self, text: &str) -> Type {
		Type::Literal(LiteralId(self.literals.position(text.to_string())))
	}

	pub fn literal(&self, id: LiteralId) -> &str {
		&self.literals.items[id.0 as usize]
	}

	/// A field that the other object lacks. Tuples differ by length, never by name.
	pub(crate) fn missing_field(&self, expected: ObjectId, given: ObjectId) -> Option<&str> {
		if expected == given || self.is_tuple(expected) || self.is_tuple(given) {
			return None;
		}
		self.fields(expected)
			.iter()
			.find(|field| Field::find(self.fields(given), &field.name).is_none())
			.map(|field| field.name.as_str())
	}

	/// Flatten and order the alternatives. No values give `Never`, one alternative gives itself.
	pub fn union(&mut self, types: impl IntoIterator<Item = Type>) -> Type {
		self.normalized_union(types, UnionSource::Written)
	}

	pub(crate) fn normalized_union(
		&mut self,
		types: impl IntoIterator<Item = Type>,
		source: UnionSource,
	) -> Type {
		let absorbs = |first, second| match (source, first, second) {
			(UnionSource::Written, Type::Object(_) | Type::Array(_), _) => first == second,
			(_, Type::Object(a), Type::Object(b)) if self.distinct_origins(a, b) => false,
			_ => self.accepts_stored(first, second, &mut Vec::new()),
		};
		let mut alternatives = Vec::new();
		for value_type in types {
			for &item in self.members(&value_type) {
				if item.has_values() && !alternatives.iter().any(|&other| absorbs(other, item)) {
					alternatives.retain(|&other| !absorbs(item, other));
					alternatives.push(item);
				}
			}
		}
		if alternatives.contains(&Type::BooleanLiteral(false))
			&& alternatives.contains(&Type::BooleanLiteral(true))
		{
			alternatives.retain(|ty| !matches!(ty, Type::BooleanLiteral(_)));
			alternatives.push(Type::Boolean);
		}
		self.combine_enumerations(&mut alternatives);
		alternatives.sort_by(|&first, &second| self.order(first, second));
		match alternatives.as_slice() {
			[] => Type::Never,
			[only] => *only,
			[first, ..] => Type::Union(UnionId {
				has_none: *first == Type::None,
				length: alternatives.len() as u32,
				index: self.unions.position(alternatives),
			}),
		}
	}

	pub fn alternatives(&self, union: UnionId) -> &[Type] {
		&self.unions.items[union.index as usize]
	}

	pub fn table(&mut self, item: Type, kind: TableKind) -> Type {
		Type::Table(TableId {
			item: self.arrays.position(item),
			kind,
		})
	}

	pub fn collection_item(&self, collection: Type) -> Option<Type> {
		match collection {
			Type::Table(id) => Some(self.table_item(id)),
			Type::Array(id) => Some(self.item_type(id)),
			_ => None,
		}
	}

	/// The steps from an entry of the owner to the item that a type
	/// `T in owner` designates, when only this type is known.
	pub(crate) fn entry_steps(&self, selection: Selection) -> Vec<PathStep> {
		let Some(entry) = self.collection_item(selection.owner) else {
			return Vec::new();
		};
		let mut steps = Vec::new();
		let mut whole = entry;
		if let Type::Table(id) = selection.owner
			&& let Some((_, value)) = self.map_pair(id)
			&& value == selection.item
		{
			steps.push(PathStep::Field(entry, 1));
			whole = value;
		}
		// The item can also be a part of another one of its type.
		if whole != selection.item || self.nests(whole) {
			steps.push(PathStep::Within);
		}
		steps
	}

	pub fn table_item(&self, id: TableId) -> Type {
		self.arrays.items[id.item as usize]
	}

	pub fn map_pair(&self, id: TableId) -> Option<(Type, Type)> {
		if !id.is_map() {
			return None;
		}
		let Type::Object(pair) = self.table_item(id) else {
			unreachable!("map item")
		};
		let [key, value] = self.fields(pair) else {
			unreachable!("map pair")
		};
		Some((key.value_type, value.value_type))
	}

	pub fn table_key(&self, id: TableId) -> Type {
		self.map_pair(id)
			.map_or_else(|| self.table_item(id), |(key, _)| key)
	}

	pub fn array(&mut self, item: Type) -> Type {
		self.array_with_storage(item, ArrayStorage::Dynamic)
	}

	/// The array that `sort` and `reverse` give. A growing array never moves its items, so a new
	/// order of them is an ordinary array.
	pub(crate) fn ordered_array(&mut self, array: Type) -> Type {
		match array {
			Type::Array(id) if id.storage == ArrayStorage::Growing => {
				self.array(self.item_type(id))
			}
			_ => array,
		}
	}

	pub fn array_with_storage(&mut self, item: Type, storage: ArrayStorage) -> Type {
		Type::Array(ArrayId {
			item: self.arrays.position(item),
			storage,
		})
	}

	pub fn item_type(&self, array: ArrayId) -> Type {
		self.arrays.items[array.item as usize]
	}

	pub fn array_item(&self, value_type: Type) -> Option<Type> {
		Some(self.item_type(self.array_id(value_type)?))
	}

	pub fn array_id(&self, value_type: Type) -> Option<ArrayId> {
		let Type::Array(id) = self.alternative(value_type, Kind::Tuple)? else {
			return None;
		};
		Some(id)
	}

	/// The type of the items of an array, for the walks from an array to those that it holds. The
	/// items of one that holds itself lead back to it, so it has none here.
	pub fn nested_item(&self, value_type: Type) -> Option<Type> {
		let id = self.array_id(value_type)?;
		(!self.is_recursive(Type::Array(id))).then(|| self.item_type(id))
	}

	pub fn needs_item_type(&self, mut value_type: Type) -> bool {
		while let Some(item) = self.nested_item(value_type) {
			if item == Type::Never {
				return true;
			}
			value_type = item;
		}
		false
	}

	/// A generic callback has one slot per required specialization. Reserve
	/// a distinct layout before checking its receiver and append slots as
	/// the receiver requests them. Ordinary empty objects keep their own id.
	pub(crate) fn callback_table(&mut self, identity: u64) -> ObjectId {
		ObjectId(
			self.objects
				.add((ObjectOrigin::Callback(identity), Vec::new())),
		)
	}

	/// The value of a callback parameter: a function, or the closures of a generic one.
	pub fn is_callback(&self, ty: Type) -> bool {
		match ty {
			Type::Function(_) => true,
			Type::Object(id) => matches!(self.object_origin(id), ObjectOrigin::Callback(_)),
			_ => false,
		}
	}

	pub(crate) fn callback_slot(&mut self, id: ObjectId, ty: Type) -> usize {
		self.known.forget();
		let fields = &mut self.objects.items[id.0 as usize].1;
		let slot = fields.len();
		fields.push(Field::new(format!("instance{slot}"), ty));
		slot
	}

	/// The identifier of the object type with these fields, in this order.
	pub fn add_object(&mut self, fields: Vec<Field>) -> ObjectId {
		self.object_with_origin(ObjectOrigin::Structure, fields)
	}

	/// A declaration with methods retains its identity for member resolution.
	/// Structural compatibility still compares only stored fields.
	pub(crate) fn object_with_origin(
		&mut self,
		origin: ObjectOrigin,
		fields: Vec<Field>,
	) -> ObjectId {
		ObjectId(self.objects.position((origin, fields)))
	}

	pub(crate) fn object_owner(&self, id: ObjectId) -> Option<usize> {
		match self.object_origin(id) {
			ObjectOrigin::Declaration(owner) | ObjectOrigin::Payload(owner) => Some(owner),
			ObjectOrigin::Structure
			| ObjectOrigin::Callback(_)
			| ObjectOrigin::Component(_)
			| ObjectOrigin::Rebuilt(_) => None,
		}
	}

	/// The declaration of the component that the elements of this type describe.
	pub(crate) fn component(&self, ty: Type) -> Option<usize> {
		let Type::Object(id) = ty else { return None };
		match self.object_origin(id) {
			ObjectOrigin::Component(declaration) => Some(declaration),
			_ => None,
		}
	}

	/// Whether the values of this type are elements.
	pub(crate) fn is_element(&self, ty: Type) -> bool {
		self.component(ty).is_some()
	}

	/// Whether a component receives this function to call it when something happens, or to create
	/// an instance. The other functions that it receives only compute a value.
	pub(crate) fn is_handler(&self, ty: Type) -> bool {
		matches!(ty, Type::Function(id) if self.function(id).contract.access.handles_events())
	}

	/// Whether a component receives this function: it names the places of its code.
	pub fn is_lent(&self, ty: Type) -> bool {
		matches!(ty, Type::Function(id) if self.function(id).is_lent)
	}

	/// Whether the value holds an element, or a function that a component received. It can hold
	/// the places of a component, so it stays in the trees and in the code that this one runs.
	/// What a function gives is not a part of it.
	pub(crate) fn holds_lent(&self, ty: Type) -> bool {
		let holds = || {
			self.holds_data([ty], |held| match held {
				Type::Function(id) => self.function(id).is_lent,
				_ => self.is_element(held),
			})
		};
		self.has_components && self.known.answer(Held::Lent, ty, holds)
	}

	pub(crate) fn object_origin(&self, id: ObjectId) -> ObjectOrigin {
		self.objects.items[id.0 as usize].0
	}

	/// The tag of an object beside others in a union, in the compiler's namespace.
	pub fn object_tag(&self, id: ObjectId) -> String {
		format!("Fa.Object%{}", self.storage_identity(Type::Object(id)))
	}

	pub fn fields(&self, id: ObjectId) -> &[Field] {
		&self.objects.items[id.0 as usize].1
	}

	/// Whether the object type is a tuple: its fields are named by their positions. A name of the
	/// source never starts with a digit.
	pub fn is_tuple(&self, id: ObjectId) -> bool {
		self.fields(id)
			.first()
			.is_some_and(|field| field.name == "0")
	}
}

#[cfg(test)]
mod tests {
	use super::{Type, Types};

	#[test]
	fn a_union_has_one_order_and_one_identifier() {
		let mut types = Types::default();
		let first = types.union([Type::String, Type::Boolean, Type::None]);
		assert_eq!(
			first,
			types.union([Type::None, Type::String, Type::Boolean])
		);
		let Type::Union(union) = first else { panic!() };
		assert_eq!(types.alternatives(union)[0], Type::None);
	}

	#[test]
	fn a_union_flattens_and_keeps_each_alternative_once() {
		let mut types = Types::default();
		let left = types.union([Type::String, Type::None]);
		let right = types.union([Type::None, Type::Boolean]);
		assert_eq!(
			types.union([left, right, Type::String, Type::Never]),
			types.union([Type::Boolean, Type::None, Type::String])
		);
	}

	#[test]
	fn a_union_can_leave_one_type_or_no_values() {
		let mut types = Types::default();
		assert_eq!(
			types.union([Type::Never, Type::String, Type::String]),
			Type::String
		);
		assert_eq!(types.union([Type::Never]), Type::Never);
	}
}

/// An integer type: a range, and the type it refines. Two integer types are the same type when
/// they have the same base and the same range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IntegerType {
	pub base: IntegerBase,
	pub minimum: Integer,
	pub maximum: Integer,
}

/// The integer types that a range refines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IntegerBase {
	Integer,
	Int8,
	Int16,
	Int32,
	Int64,
	Int128,
	UInt8,
	UInt16,
	UInt32,
	UInt64,
	UInt128,
}

impl IntegerBase {
	pub const ALL: [IntegerBase; 11] = [
		IntegerBase::Integer,
		IntegerBase::Int8,
		IntegerBase::Int16,
		IntegerBase::Int32,
		IntegerBase::Int64,
		IntegerBase::Int128,
		IntegerBase::UInt8,
		IntegerBase::UInt16,
		IntegerBase::UInt32,
		IntegerBase::UInt64,
		IntegerBase::UInt128,
	];

	pub fn name(self) -> &'static str {
		match self {
			IntegerBase::Integer => "Integer",
			IntegerBase::Int8 => "Int8",
			IntegerBase::Int16 => "Int16",
			IntegerBase::Int32 => "Int32",
			IntegerBase::Int64 => "Int64",
			IntegerBase::Int128 => "Int128",
			IntegerBase::UInt8 => "UInt8",
			IntegerBase::UInt16 => "UInt16",
			IntegerBase::UInt32 => "UInt32",
			IntegerBase::UInt64 => "UInt64",
			IntegerBase::UInt128 => "UInt128",
		}
	}

	pub fn is_wide(self) -> bool {
		matches!(
			self,
			Self::Int64 | Self::UInt64 | Self::Int128 | Self::UInt128
		)
	}

	/// The whole type, without refinement. Only the range of `Integer` depends on the target.
	pub fn whole(self, target: Target) -> IntegerType {
		let (minimum, maximum) = match self {
			IntegerBase::Integer => {
				let (minimum, maximum) = target.integer_bounds();
				(minimum.into(), maximum.into())
			}
			IntegerBase::Int8 => (i8::MIN.into(), i8::MAX.into()),
			IntegerBase::Int16 => (i16::MIN.into(), i16::MAX.into()),
			IntegerBase::Int32 => (i32::MIN.into(), i32::MAX.into()),
			IntegerBase::Int64 => (i64::MIN.into(), i64::MAX.into()),
			IntegerBase::Int128 => (i128::MIN.into(), i128::MAX.into()),
			IntegerBase::UInt64 => (Integer::ZERO, u64::MAX.into()),
			IntegerBase::UInt128 => (Integer::ZERO, u128::MAX.into()),
			IntegerBase::UInt8 => (Integer::ZERO, u8::MAX.into()),
			IntegerBase::UInt16 => (Integer::ZERO, u16::MAX.into()),
			IntegerBase::UInt32 => (Integer::ZERO, u32::MAX.into()),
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
	pub fn range(self) -> (Integer, Integer) {
		(self.minimum, self.maximum)
	}

	/// The name a stop prints, as the documentation writes the type: `Int8`,
	/// `Integer where self is in 0..=200`. A bound of the base is not written.
	pub fn name(self, target: Target) -> String {
		if self.minimum == self.maximum {
			return self.minimum.to_string();
		}
		let whole = self.base.whole(target);
		let name = self.base.name();
		let IntegerType {
			minimum, maximum, ..
		} = self;
		match (minimum == whole.minimum, maximum == whole.maximum) {
			(true, true) => name.to_string(),
			(false, true) => format!("{name} where self >= {minimum}"),
			(true, false) => format!("{name} where self <= {maximum}"),
			(false, false) => format!("{name} where self is in {minimum}..={maximum}"),
		}
	}
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
	pub statements: Vec<Statement>,
	/// The value of the block: its last expression, when the block is used as a value.
	pub result: Option<Box<Expression>>,
}

/// An assignment or spread selects fields, member data and proven items in order.
pub type FieldPath = Vec<PathStep>;

/// A field available on every remaining alternative of an object union.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedField {
	pub name: String,
	pub choices: Vec<FieldChoice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldChoice {
	pub member: Type,
	pub object: ObjectId,
	pub field: usize,
}

/// An executable index and its identity at selection time. Lowering
/// evaluates only the operand. The checker uses the saved identity even
/// when subsequent arguments have reassigned the original index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Index {
	pub operand: Expression,
	pub(crate) facts: IndexFacts,
}

impl Index {
	pub(crate) fn plain(operand: Expression) -> Box<Self> {
		Box::new(Self {
			operand,
			facts: Default::default(),
		})
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PathStep {
	View(Type, Box<Expression>),
	Field(Type, usize),
	Shared(SharedField),
	Index(Type, Box<Index>),
	/// An unnamed place inside the element before it, which has another type
	/// than the parameter that designates this place.
	Within,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Statement {
	/// `let` or `mutable`: the local starts to exist with this value.
	Declare {
		local: LocalId,
		value: Expression,
	},
	/// `derived`: the function computes the value and stores it in the object of the local, its last
	/// capture, which the expression does not give. It returns whether the value is another one.
	Derive {
		local: LocalId,
		compute: Expression,
	},
	/// Bind an alias of an existing local, field or indexed place.
	Borrow {
		local: LocalId,
		value: Expression,
	},
	/// Select another place for a `mutable use` binding.
	Reuse {
		local: LocalId,
		value: Expression,
	},
	/// Replaces the place, the local itself for an empty path.
	Assign {
		local: LocalId,
		path: FieldPath,
		value: Expression,
	},
	/// An expression whose value is not used.
	Expression(Expression),
	/// A count through a range. The counter advances at each `continue` and, when the body
	/// completes, at its end.
	For {
		local: LocalId,
		/// When present, advance by the UTF-16 length of this round's code point.
		code_point: Option<LocalId>,
		range: Box<Range>,
		body: Block,
		body_completes: bool,
		parallel: Option<Parallel>,
	},
	While {
		/// With a binding the condition gives an optional, and the binding holds
		/// its present value. Without one the condition gives a Boolean.
		binding: Option<LocalId>,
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
		/// The original spelling of the condition, for the failure report.
		text: String,
		span: SourceSpan,
	},
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Range {
	Direct {
		start: Expression,
		end: Option<Box<Expression>>,
		inclusive: bool,
		span: SourceSpan,
	},
	Stored(Expression),
}

impl Range {
	pub fn inclusive(&self) -> bool {
		matches!(
			self,
			Self::Direct {
				inclusive: true,
				..
			}
		)
	}

	pub fn span(&self) -> SourceSpan {
		match self {
			Self::Direct { span, .. } => *span,
			Self::Stored(value) => value.span,
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
	pub owner: Type,
	pub item: Type,
	pub optional: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependent {
	pub owner: Owner,
	pub fields: Vec<(Type, usize)>,
	pub selection: Selection,
}

impl Dependent {
	/// A read-only slot of optional type also accepts a lookup that
	/// found nothing. A write still needs a proof of designation.
	pub fn input(&self) -> Selection {
		Selection {
			optional: self.selection.optional || self.selection.item.may_be_none(),
			..self.selection
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
	Parameter(usize),
	Module(ModuleId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Returned {
	pub owner: Expression,
	pub selection: Selection,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IndexInput {
	/// Slice or UTF-16 unit. The original owner replaces the saved value.
	View(Option<LocalId>),
	/// A call selects a place below a particular owner, possibly through fields.
	Returned {
		selection: Box<Selection>,
		temporary: bool,
		path: Box<[PathStep]>,
	},
	Length(LocalId),
	/// The index reads the collection through this binding, in which it can
	/// change the length first.
	Within(LocalId),
	/// As for `Within`, but the position is -1 when no item matches.
	Find(LocalId),
	MapSlot {
		table: LocalId,
		key: Box<Index>,
		optional: bool,
	},
}

/// Why the code reads a length: what it then depends on differs, and not the number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LengthUse {
	Value,
	/// To look for the item at an index.
	Bound,
	/// To go over the items.
	Walk,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expression {
	pub kind: ExpressionKind,
	pub value_type: Type,
	pub span: SourceSpan,
}

impl Expression {
	/// Whether the code gives the value itself, which is the same whenever it runs.
	pub(crate) fn is_constant(&self) -> bool {
		use ExpressionKind::*;
		matches!(
			self.kind,
			Integer(_) | BigInt(_) | Float(_) | Boolean(_) | String(_) | None
		)
	}

	/// The call that supplies this place can return no reference.
	pub(crate) fn selects_optionally(&self) -> bool {
		matches!(
			&self.kind,
			ExpressionKind::Index {
				input: Some(IndexInput::Returned { selection, .. }),
				..
			} if selection.optional
		)
	}

	/// Whether a call supplies this place: a returned reference, or the value
	/// of a map entry that the call may have inserted.
	pub(crate) fn selected_by_call(&self) -> bool {
		let entry = match &self.kind {
			ExpressionKind::Field { object, .. } => object,
			_ => self,
		};
		match &entry.kind {
			ExpressionKind::Index {
				input: Some(input), ..
			} => match input {
				IndexInput::Returned { .. } => std::ptr::eq(entry, self),
				IndexInput::MapSlot { .. } => !std::ptr::eq(entry, self),
				_ => false,
			},
			_ => false,
		}
	}

	/// A constant, or a variable.
	pub(crate) fn is_settled(&self) -> bool {
		use ExpressionKind::*;
		match &self.kind {
			BigInt(_) | Integer(_) | Float(_) | Boolean(_) | String(_) | None | Local(_) => true,
			Tag(_, data) => data.is_none(),
			_ => false,
		}
	}

	/// A lambda that only names locals can be built where it is invoked.
	pub(crate) fn is_direct_closure(&self) -> bool {
		let ExpressionKind::Closure(_, captures) = &self.kind else {
			return false;
		};
		let mut captures = captures.iter();
		captures.all(|capture| matches!(capture.kind, ExpressionKind::Local(_)))
	}

	/// A lent callback, or the closures of a generic one, can be built where the call runs.
	pub fn is_lent_closure(&self) -> bool {
		let builds_late =
			|part: &Self| matches!(part.kind, ExpressionKind::Local(_)) || part.is_lent_closure();
		match &self.kind {
			ExpressionKind::Closure(_, captures) => captures.iter().all(builds_late),
			ExpressionKind::Object(parts) => {
				(parts.iter()).all(|part| builds_late(part.evaluated()))
			}
			_ => false,
		}
	}

	/// The receiver of a borrow whose position decides presence.
	pub fn guarded_receiver(&self) -> Option<&Expression> {
		match &self.kind {
			ExpressionKind::Field { object, field: 1 }
				if matches!(
					object.kind,
					ExpressionKind::Index {
						input: Some(IndexInput::MapSlot { optional: true, .. }),
						..
					}
				) =>
			{
				object.guarded_receiver()
			}
			ExpressionKind::Index {
				array,
				input: Some(IndexInput::MapSlot { optional: true, .. }),
				..
			} => Some(array),
			ExpressionKind::Index {
				array,
				input: Some(IndexInput::Find(_)),
				..
			} => Some(array),
			_ => None,
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringRead {
	Unit,
	CodeUnit,
	CodePoint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringOperation {
	UpperCase,
	LowerCase,
	Trim,
	TrimStart,
	TrimEnd,
	Utf8Length,
	WellFormed,
	CodePoints,
	Characters,
	Split,
	Join,
	Replace,
	ReplaceAll,
	Repeat,
	PadStart,
	PadEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringSearch {
	Includes,
	StartsWith,
	EndsWith,
	IndexOf,
	LastIndexOf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagOperator {
	Union,
	Difference,
	Subset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitOperator {
	And,
	Or,
	Xor,
	Not,
	ShiftLeft,
	ShiftRight,
}

/// A half-open segment of the collected arguments. Its offsets are
/// fixed when the input is evaluated, even for multiple spreads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariadicItem {
	pub value: Expression,
	pub spread: bool,
	pub(crate) start: Interval,
	pub(crate) end: Interval,
}

/// The operands of every kind are evaluated in the order of their fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpressionKind {
	/// The program arguments, excluding the executable and source file.
	Arguments,
	Flags(u128),
	FlagNames(Box<Expression>),
	Bits {
		operator: BitOperator,
		receiver: Box<Expression>,
		/// Absent for the unary complement. A shift amount is proven in range.
		argument: Option<Box<Expression>>,
	},
	FlagsOperation {
		operator: FlagOperator,
		left: Box<Expression>,
		right: Box<Expression>,
	},
	Integer(Integer),
	BigInt(num_bigint::BigInt),
	/// An explicit, independent snapshot at this point in evaluation order.
	Copy(Box<Expression>),
	/// A collection whose items are used to construct independent storage.
	/// The ownership pass must check the transfer of the source as a whole.
	StoreItems(Box<Expression>),
	ToBigInt(Box<Expression>),
	ParseInteger(Box<Expression>),
	ParseFloat(Box<Expression>),
	/// The bits of a binary64 constant, preserving the sign of zero.
	Float(u64),
	ToFloat(Box<Expression>),
	ToPercentage(Box<Expression>),
	/// Store the underlying integer or convert a proven finite whole float.
	ToInteger(Box<Expression>),
	Boolean(bool),
	String(String),
	None,
	/// A string with expressions: each part becomes text in the written order, then they are
	/// joined.
	Template(Vec<TemplatePart>),
	/// A read of a local, narrowed to the alternatives the facts leave possible.
	Local(LocalId),
	/// An alias whose read requires a record alternative tag. Place operations
	/// keep using the original storage, including writes through the view.
	ReadView {
		local: LocalId,
		value: Box<Expression>,
	},
	/// Whether the local holds this alternative of its declared union.
	Is {
		local: LocalId,
		alternative: Type,
	},
	/// Search a table by key. The infix form evaluates its key first.
	KeyIndex {
		table: Box<Expression>,
		key: Box<Expression>,
		key_first: bool,
	},
	/// The slot of the element of a pool that a place designates.
	Slot {
		pool: Box<Expression>,
		element: Box<Expression>,
	},
	/// How many elements have left the slot of a pool that an index selects.
	Departures {
		pool: Box<Expression>,
		slot: Box<Expression>,
	},
	/// Membership compares the left operand against each array element with `==`.
	InArray {
		item: Box<Expression>,
		array: Box<Expression>,
	},
	/// Array methods evaluate the receiver first. The result is a Boolean
	/// for includes, or an optional integer for indexOf.
	FindInArray {
		array: Box<Expression>,
		item: Box<Expression>,
	},
	/// An integer tested against the bounds of a stored range.
	InRange {
		item: Box<Expression>,
		range: Box<Expression>,
	},
	/// A named union member and its data, if any.
	Tag(TaggedId, Option<Box<Expression>>),
	/// The record chosen for a store into a union of several objects.
	ObjectAlternative(ObjectId, Box<Expression>),
	/// An object literal: its parts, in the written order.
	Object(Vec<ObjectPart>),
	Array(Vec<Expression>),
	/// An item of the list literal being checked, which replaces it once it knows the type of
	/// its items. None is left in a checked program.
	Item(Box<ListItem>),
	/// The empty collection that `clear` leaves in the place of another one.
	Cleared,
	/// A variadic argument of borrowed items, each either one argument
	/// or all the elements of a spread collection.
	Gather(Vec<VariadicItem>),
	EncodeUtf8(Box<Expression>),
	DecodeUtf8(Box<Expression>),
	DecodeUtf8Lossy(Box<Expression>),
	ToBytes(Box<Expression>),
	BytesToArray(Box<Expression>),
	FilledBytes(Box<[Expression; 2]>),
	Length(Box<Expression>, LengthUse),
	/// A compile-time bound. Evaluating the receiver may still have effects.
	Capacity(Box<Expression>, u32),
	/// A field that a worker shows to the others, by its position in the contents.
	Shown(Box<Expression>, usize),
	/// The sequence and two ordered, half-open bounds in 0..=length.
	Slice(Box<[Expression; 3]>),
	Transform(StringOperation, Vec<Expression>),
	/// A UTF-16 read at an index proven in bounds.
	ReadString {
		text: Box<Expression>,
		index: Box<Expression>,
		operation: StringRead,
	},
	SearchString {
		text: Box<Expression>,
		search: Box<Expression>,
		operation: StringSearch,
	},
	/// A method of a float, which takes no argument: `ratio.round()`.
	FloatExtremum {
		maximum: bool,
		left: Box<Expression>,
		right: Box<Expression>,
	},
	FloatFunction {
		function: FloatFunction,
		operand: Box<Expression>,
	},
	/// An item whose index is proven in bounds.
	Index {
		array: Box<Expression>,
		/// Bind the length for array bounds, or the evaluated map for a key lookup.
		input: Option<IndexInput>,
		index: Box<Index>,
	},
	/// A new handle on these contents.
	Share(Box<Expression>),
	/// The contents that a handle shares. Only a [`Statement::Borrow`] names them, to read them or
	/// to change them.
	Contents {
		cell: Box<Expression>,
		changes: bool,
	},
	/// A field, tuple item or member data (position zero).
	Field {
		object: Box<Expression>,
		field: usize,
	},
	SharedField {
		object: Box<Expression>,
		field: SharedField,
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
	Closure(FunctionId, Vec<Expression>),
	IndirectCall {
		callee: Box<Expression>,
		arguments: Vec<Expression>,
	},
	Call {
		callee: Callee,
		arguments: Vec<Expression>,
	},
	/// `await` of this call. The other calls of an async function keep the thread.
	Await(Box<Expression>),
	/// `start` of this call, of a function or of a closure whose captures are locals. Its type is
	/// the type of the handle, or `Void` for a detached task. The first argument of an action is its
	/// worker, which runs it at its turn.
	Start {
		call: Box<Expression>,
		is_action: bool,
	},
	/// `watch`: this function runs now, then after each change of what it read. It gives its
	/// cleanup function or `none`.
	Watch(Box<Expression>),
	/// `await` of the task in this place, which it consumes.
	Join {
		task: Box<Expression>,
		/// The error thrown when the task was cancelled, unless none can have cancelled it.
		cancelled: Option<Box<Expression>>,
		/// Whether the wait keeps the thread, as a call without `await` does.
		blocks: bool,
	},
	/// A field projection through `?.`. The receiver is evaluated once.
	/// A read may borrow the field while a store may transfer it.
	OptionalField {
		receiver: Box<Expression>,
		local: LocalId,
		absent: Box<Expression>,
		field: Box<Expression>,
	},
	/// When the expression has a value, each block gives it with its result, or never completes.
	If {
		condition: Box<Expression>,
		then_block: Block,
		else_block: Option<Block>,
	},
	/// A failure in the first block gives the handler its error.
	Catch {
		body: Block,
		error: LocalId,
		handler: Block,
	},
	/// A written `do` block ends the lifetime of its declarations.
	Do(Block),
	/// Generated steps within one statement. Their temporaries survive
	/// the call, including any operands that follow the sequence.
	Sequence(Block),
	/// Repeats its body until a `break`, whose value is the value of the loop. A `loop` used as
	/// a statement has the type `Void`.
	Loop {
		body: Block,
	},
	/// `throw error`: fails with the error. It never completes, so it stands where a statement
	/// stands, as a call of type `Never` does.
	Throw(Box<Expression>),
}

/// What a place of a list literal adds to the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListItem {
	pub value: Expression,
	/// `...value`: every item of the collection.
	pub(crate) is_spread: bool,
	pub(crate) length: Interval,
}

/// A part of an object literal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObjectPart {
	/// A value, with the position of its field in the type.
	Value(usize, Expression),
	/// A configuration setting filled in by its type.
	ConfigurationDefault(usize, Expression),
	/// `...source`: the source, evaluated once, and the fields read from it, each with its path
	/// in the source and the position of its field in the literal.
	Spread {
		source: Expression,
		fields: Vec<(FieldPath, usize)>,
		preserve_defaults: bool,
	},
}

impl ObjectPart {
	/// The expression that the part evaluates: the value, or the source.
	pub fn evaluated(&self) -> &Expression {
		match self {
			ObjectPart::Value(_, value)
			| ObjectPart::ConfigurationDefault(_, value)
			| ObjectPart::Spread { source: value, .. } => value,
		}
	}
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

/// How to handle an arithmetic result outside the range of its type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Overflow {
	/// The checker proved that the result fits: no check at run time.
	Impossible,
	/// Apply the build policy when the result can overflow.
	Possible,
	/// An explicit method always follows its own policy.
	Wrap,
	Saturate,
	/// A checked method tests for a missing result and throws ArithmeticError.
	None,
	/// The final safe-integer check of an explicit method on JavaScript.
	Stop,
}

/// The functions of one float, which the methods of a float call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FloatFunction {
	Floor,
	Ceiling,
	Truncate,
	/// To the nearest integer, a half away from zero.
	Round,
	SquareRoot,
	Absolute,
	IsNan,
	IsFinite,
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
	ArrayPush,
	/// Gives the slot of the new item.
	PoolAdd,
	ArrayInsert,
	ArrayDelete,
	ArrayTake,
	ArrayPop,
	ArraySort,
	ArraySwap,
	ArrayReverse,
	TablePut,
	TableTake,
	TaskCancel,
	/// The position of the first of these tasks to end.
	TaskFirst,
	/// The position of the first of these tasks to fail or to be cancelled, or -1.
	TaskFirstFailed,
	TaskYield,
	/// A round of a loop: the task yields once its turn has lasted long enough.
	TaskTurn,
	/// Gives its turn now to a task that has not begun.
	TaskBegin,
	/// A new ticket, for one wait of the current task.
	TaskTicket,
	/// Waits for `TaskWake` with this ticket, or for a cancellation.
	TaskPark,
	/// Makes ready the task that waits with this ticket, if there is one.
	TaskWake,
	/// Stops the program once the values of the modules are being destroyed: no task can start
	/// without a handle any more.
	TaskDetach,
	Sleep,
}

impl Builtin {
	/// Other tasks can run before the call ends.
	pub fn can_wait(self) -> bool {
		matches!(
			self,
			Self::TaskFirst
				| Self::TaskFirstFailed
				| Self::TaskYield
				| Self::TaskTurn
				| Self::TaskPark
				| Self::Sleep
		)
	}

	pub fn changes_array(self) -> bool {
		matches!(
			self,
			Self::ArrayPush
				| Self::PoolAdd
				| Self::ArrayInsert
				| Self::ArrayDelete
				| Self::ArrayTake
				| Self::ArrayPop
				| Self::ArraySort
				| Self::ArraySwap
				| Self::ArrayReverse
				| Self::TablePut
				| Self::TableTake
		)
	}
}

fn number_fits(expected: Type, given: Type) -> bool {
	match (expected, given) {
		(Type::Integer(expected), Type::Integer(given)) => {
			Interval::of(expected).contains(Interval::of(given))
		}
		// every binary32 value is a binary64 value
		_ => (expected, given) == (Type::Float, Type::Float32),
	}
}
