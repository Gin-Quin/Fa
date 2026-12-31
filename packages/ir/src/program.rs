//! The data of a program. `design/intermediate-representation.md` specifies every type of this
//! file, section by section.

mod layouts;
mod locals;
mod references;
pub use layouts::{Layouts, Recursive};
pub use references::Reference;

use std::hash::{Hash, Hasher};
use std::mem::discriminant;
use std::sync::Arc;

use fa_operations::integers::Operator;

use crate::Integer;

/// A program: its functions, and the one that runs first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
	pub layouts: Layouts,
	/// The types of the values that every function of the program can share.
	pub modules: Vec<Type>,
	/// Shared with the program of an earlier build that already had the same function.
	pub functions: Vec<Arc<Function>>,
	/// The function that holds the top-level statements of the source.
	pub entry: FunctionId,
	/// Independent entry points of a test file, in source order.
	pub tests: Vec<Test>,
	/// What the configuration links, which the text form leaves out.
	pub libraries: Libraries,
}

/// The libraries of C that a program needs, in the order of the linker.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Libraries {
	pub names: Vec<String>,
	/// Where to look for them before the folders of the system.
	pub folders: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Test {
	pub name: String,
	pub mode: TestMode,
	pub function: FunctionId,
	pub location: Location,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestMode {
	Run,
	Skip,
	Only,
}

impl Program {
	/// The function of a valid program. Panics when the identifier is outside the program.
	pub fn function(&self, function: FunctionId) -> &Function {
		&self.functions[function.index()]
	}

	/// Whether it needs an engine that can call C.
	pub fn calls_c(&self) -> bool {
		self.functions
			.iter()
			.any(|function| function.foreign().is_some())
	}

	/// Whether all its code is in Fa: the interpreter has neither C nor a platform.
	pub fn is_whole(&self) -> bool {
		self.functions
			.iter()
			.all(|function| function.outside.is_none())
	}

	/// The function, taken out of any other program that shares it.
	pub fn function_mut(&mut self, function: FunctionId) -> &mut Function {
		Arc::make_mut(&mut self.functions[function.index()])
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

/// The position of a module value in [`Program::modules`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModuleId(pub u32);

impl ModuleId {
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
	/// The type of the errors that leave the function, `None` when it cannot fail.
	pub errors: Option<Type>,
	/// Whether a call of it can wait, and let other tasks run meanwhile.
	pub is_async: bool,
	pub locals: Vec<Local>,
	pub body: Block,
	/// The engine gives this function, and its body is empty.
	pub outside: Option<Outside>,
}

/// Where the code of a function without a body comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outside {
	/// What the program asks of an element on the display. The text of the IR leaves it out.
	Element(Platform),
	/// The text of the IR leaves it out too.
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ForeignCode {
	/// The C function with this name.
	Symbol(String),
	/// The value behind a pointer.
	Read,
	/// Puts a value behind a pointer.
	Write,
	/// The pointer to a later value of this type.
	Offset(Type),
	/// An array of the values behind a pointer, given their number.
	Copy,
	/// The string whose bytes end with a zero.
	Text,
}

/// How the next parameter of a foreign function reaches its code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passing {
	Value,
	/// The address of the value.
	Address,
	/// The address of the first item of the array.
	Items,
	/// The address of the bytes of the string, followed by a zero.
	Text,
	/// The address of this function of the program, which is no parameter.
	Code(FunctionId),
}

impl Foreign {
	/// The functions of the program that C receives.
	pub fn callbacks(&self) -> impl Iterator<Item = FunctionId> {
		self.arguments.iter().filter_map(|passing| match passing {
			Passing::Code(function) => Some(*function),
			_ => None,
		})
	}
}

/// A function of a file written in the language of the platform. In native code, the runtime has a
/// function `fa_` with the same name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Platform {
	pub file: PlatformFile,
	pub name: String,
}

/// Its functions are the exported ones. That of a renderer has a function `start`, which begins the
/// display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformFile {
	/// Two packages can have the same path.
	pub package: usize,
	pub path: Arc<str>,
	/// Without the word `export`.
	pub text: Arc<str>,
	pub exports: Arc<[String]>,
	pub is_renderer: bool,
}

impl Function {
	/// The file of the platform that gives this function.
	pub fn platform_file(&self) -> Option<&PlatformFile> {
		match &self.outside {
			Some(Outside::Element(given) | Outside::Platform(given)) => Some(&given.file),
			_ => None,
		}
	}

	pub fn element(&self) -> Option<&Platform> {
		match &self.outside {
			Some(Outside::Element(element)) => Some(element),
			_ => None,
		}
	}

	pub fn platform(&self) -> Option<&Platform> {
		match &self.outside {
			Some(Outside::Platform(platform)) => Some(platform),
			_ => None,
		}
	}

	pub fn foreign(&self) -> Option<&Foreign> {
		match &self.outside {
			Some(Outside::Foreign(foreign)) => Some(foreign),
			_ => None,
		}
	}

	/// Imports that share the entry's slot for the duration of a call.
	pub fn mutable_modules(&self) -> impl Iterator<Item = (LocalId, ModuleId)> + '_ {
		self.body.statements.iter().filter_map(|statement| {
			if let Statement::Declare {
				local,
				value: Some(Value::Module(id)),
			} = statement
				&& self.local(*local).ownership == Ownership::Mutable
			{
				Some((*local, *id))
			} else {
				None
			}
		})
	}

	/// Parameters borrow an argument for a call. A local borrow is instead
	/// a live alias within the function and writes through to its owner.
	pub fn is_reference(&self, local: LocalId) -> bool {
		local.index() >= self.parameter_count && self.local(local).ownership == Ownership::Borrowed
	}

	/// The local of a valid function. Panics when the identifier is outside the function.
	pub fn local(&self, local: LocalId) -> &Local {
		&self.locals[local.index()]
	}

	pub fn signature(&self, local: LocalId) -> &FunctionType {
		let Type::Function(signature) = &self.local(local).value_type else {
			unreachable!("validated indirect call")
		};
		signature
	}

	pub fn parameters(&self) -> &[Local] {
		&self.locals[..self.parameter_count]
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
	pub name: String,
	pub ownership: Ownership,
	pub value_type: Type,
	/// Declared with `state`: the reactivity pass gives the local a source.
	pub is_state: bool,
	/// A parameter whose place an observer can look at after the call.
	pub is_followed: bool,
	/// A followed parameter whose place other code can change each time that the function waits. The
	/// function expects it, so a task that has the place reserves nothing.
	pub is_live: bool,
	/// A parameter of a local function that can also change the place by the name of its owner:
	/// another parameter or a module value.
	pub is_shared: bool,
	/// A function without captures, whose place lasts as long as the program: an observer can look
	/// at it after the end of the function that declares it.
	pub is_static: bool,
}

impl Local {
	pub fn new(name: impl Into<String>, ownership: Ownership, value_type: Type) -> Self {
		Self {
			name: name.into(),
			ownership,
			value_type,
			is_state: false,
			is_followed: false,
			is_live: false,
			is_shared: false,
			is_static: false,
		}
	}

	/// Whether the compiler added the local: the source has no name for its value.
	pub fn is_temporary(&self) -> bool {
		self.name.starts_with('%')
	}
}

/// A borrowed parameter or place never transfers ownership of its contents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ownership {
	Borrowed,
	/// A read-only local initialized with a projected value. Its visible
	/// fields may borrow the source, which retains its cleanup obligations.
	View,
	/// A non-owning argument whose contents can be changed on any exit.
	Mutable,
	Owned,
}

/// A named field, in the order of the record type.
#[derive(Clone, Debug)]
pub struct Field {
	pub name: String,
	pub value_type: Type,
	/// Declared with `state`: the reactivity pass follows it in every place that holds the record.
	/// The records with and without it are the same type, so each one can stand for the other.
	pub is_state: bool,
}

impl PartialEq for Field {
	fn eq(&self, other: &Self) -> bool {
		self.name == other.name && self.value_type == other.value_type
	}
}
impl Eq for Field {}
/// A table of types finds a record from the names of its fields and the kinds of their types. To read
/// the whole tree at each search costs more than to compare the few records that share them.
impl Hash for Field {
	fn hash<H: Hasher>(&self, state: &mut H) {
		(&self.name, discriminant(&self.value_type)).hash(state);
	}
}

impl Field {
	pub fn new(name: impl Into<String>, value_type: Type) -> Self {
		Self {
			name: name.into(),
			value_type,
			is_state: false,
		}
	}

	/// A private slot is stored and copied, but omitted from equality and display.
	pub fn is_private(&self) -> bool {
		self.name.starts_with('#')
	}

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
/// an object, `[0]` into a tuple. JavaScript quotes a private key separately.
pub fn step(fields: &[Field], index: usize) -> String {
	if is_tuple(field_names(fields)) {
		format!("[{index}]")
	} else {
		format!(".{}", fields[index].name)
	}
}

/// A named integer, in declaration order within its enumeration.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Member {
	pub name: String,
	pub value: Integer,
}

/// The IR text and JavaScript lookup both omit the values when they are the positions.
pub fn values_are_positions(members: &[Member]) -> bool {
	members
		.iter()
		.enumerate()
		.all(|(index, member)| member.value == index as i128)
}

/// A named union member. Its data occupies one field, when present.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Tagged {
	pub tag: String,
	data: Option<Box<Field>>,
	transparent: bool,
}

impl Tagged {
	pub fn new(tag: String, data: Option<Type>) -> Self {
		Self {
			tag,
			transparent: false,
			data: data.map(|value_type| Box::new(Field::new("value", value_type))),
		}
	}

	/// The tag still distinguishes this value in tests and equality. Printing
	/// the value shows only its data, in the surrounding text context.
	pub fn transparent(tag: String, data: Type) -> Self {
		Self {
			transparent: true,
			..Self::new(tag, Some(data))
		}
	}

	pub fn is_transparent(&self) -> bool {
		self.transparent
	}

	pub fn data(&self) -> Option<&Type> {
		self.data.as_ref().map(|field| &field.value_type)
	}
}

/// The contract of one argument, independent of the callee's local table.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Parameter {
	pub ownership: Ownership,
	pub value_type: Type,
	/// The same as [`Local::is_followed`].
	pub is_followed: bool,
}

impl From<&Local> for Parameter {
	fn from(local: &Local) -> Self {
		Self {
			ownership: local.ownership,
			value_type: local.value_type.clone(),
			is_followed: local.is_followed,
		}
	}
}

/// The signature after the captured parameters have been bound.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FunctionType {
	pub parameters: Vec<Parameter>,
	pub result: Type,
	pub errors: Option<Type>,
	pub is_async: bool,
}

/// What the function run by a task gives.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TaskType {
	pub result: Type,
	pub errors: Option<Type>,
}

/// How an engine keeps the items of an array, and so which changes leave them in their places.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArrayStorage {
	Dynamic,
	/// No item ever moves, and none leaves before the whole array.
	Growing,
	/// Room for this many items at most. A new last item moves no other one.
	Inline(u32),
	/// No item ever moves. One that leaves makes its slot free, for the next one that is added.
	Pool,
	/// A pool that can keep the values of each field together. No instruction depends on it.
	Columnar,
}

impl ArrayStorage {
	pub fn is_pool(self) -> bool {
		matches!(self, Self::Pool | Self::Columnar)
	}

	/// The items of a pool have no order, and its free slots hold nothing. An array can give its
	/// items to a pool, but no value of a pool is one of an array or of the other kind of pool.
	fn takes_items_of(self, source: Self, agreement: Agreement) -> bool {
		match agreement {
			Agreement::Loan => self == source,
			Agreement::Key => !self.is_pool() && !source.is_pool(),
			_ if source.is_pool() => self == source,
			Agreement::Store => true,
			Agreement::Equality => !self.is_pool(),
		}
	}
}

/// What two types have to agree on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Agreement {
	Store,
	/// The value is read or changed where it stands, so its arrays keep their storage.
	Loan,
	Equality,
	/// The equality of two keys of a set or a map, which hold no pool.
	Key,
}

/// A finite type tree, whose copies share their parts. Recursive edges name entries in the
/// program's layout table.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Type {
	Recursive(Recursive),
	Integer(Range),
	BigInt,
	Enumeration(Vec<Member>),
	/// Dotted leaf paths in bit order, bit zero first.
	Fields(Vec<String>),
	/// The binary32 values, each held by engines as the binary64 value it is.
	Float32,
	Float64,
	/// A fraction held as a binary64 value, printed out of 100.
	Percentage,
	Boolean,
	String,
	Bytes,
	/// An object, or a tuple when the fields are named by their positions: see [`is_tuple`].
	Record(Arc<[Field]>),
	/// A handle on contents that all its copies share.
	Cell(Arc<Cell>),
	Array(Box<Type>, ArrayStorage),
	Set(Box<Type>),
	/// A map item is a pair of its key and its value.
	Map(Box<Type>),
	Function(Box<FunctionType>),
	/// The only handle of a started call.
	Task(Box<TaskType>),
	/// The only handle of a derived value or of a `watch` block.
	Observer,
	/// Who depends on a place, or on a place below it.
	Source,
	/// An address of the memory of C, which is never null.
	Pointer,
	/// A relative projection, never the contents of the selected slot.
	Selection(Box<Selection>),
	Tagged(Tagged),
	/// The type whose only value is `none`.
	None,
	/// Alternatives in kind order, with at most one of each kind (including its tag).
	Union(Arc<[Type]>),
	/// Only the result of a function that returns nothing.
	Void,
	/// Only the result of a function that never returns: a call of it ends its path.
	Never,
}

/// What the handles of a cell share.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
	/// The field `contents`, which has their type.
	pub contents: Field,
	/// The name of the type, when the contents belong to a worker: only its actions open them.
	pub worker: Option<String>,
}

impl Cell {
	/// The fields that a worker shows to the others, with their positions in its contents.
	pub fn shown(&self) -> impl Iterator<Item = (usize, &Field)> {
		let contents = match self.contents.value_type.unfold() {
			Type::Record(fields) if self.worker.is_some() => &fields[..],
			_ => &[],
		};
		let is_shown = |field: &Field| field.is_state && !field.is_private();
		(contents.iter().enumerate())
			.filter(move |(_, field)| is_shown(field) && field.value_type.is_compared())
	}
}

/// The order of alternatives in a union. Explicit 64- and 128-bit integers
/// retain their storage kind alongside ordinary integers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind<'a> {
	Number,
	Wide,
	Boolean,
	String,
	Bytes,
	Tuple,
	Set,
	Map,
	Function,
	Task,
	Observer,
	Source,
	Pointer,
	Selection,
	Cell,
	Object,
	Tagged(&'a str),
	None,
}

/// A record alternative and the start of its fields in a path.
#[derive(Clone, Copy)]
pub struct Record<'a> {
	pub value_type: &'a Type,
	pub fields: &'a [Field],
	pub offset: usize,
}

impl<'a> Record<'a> {
	/// A Range uses the ordinary record layout. Its exact shape determines
	/// the printed form, as with a tuple.
	pub fn is_range(self) -> bool {
		let [start, end, inclusive] = self.fields else {
			return false;
		};
		start.name == "start"
			&& end.name == "end"
			&& inclusive.name == "includesEnd"
			&& inclusive.value_type == Type::Boolean
			&& start.value_type == end.value_type
			&& matches!(
				start.value_type.alternatives(),
				[
					Type::Integer(Range::INT53 | Range::NATIVE_INTEGER),
					Type::None
				]
			)
	}

	/// The destinations of a constructor, one per fixed field or array item.
	pub fn slots(self, count: usize) -> impl ExactSizeIterator<Item = (&'a str, &'a Type)> {
		let length = if self.value_type.sequence_item().is_some() {
			count
		} else {
			self.fields.len()
		};
		(0..length).map(move |index| match self.value_type {
			Type::Array(item, _) | Type::Set(item) | Type::Map(item) => ("item", item.as_ref()),
			_ => {
				let field = &self.fields[index];
				(field.name.as_str(), &field.value_type)
			}
		})
	}

	pub fn step(self, index: usize) -> String {
		match self.kind() {
			Kind::Tagged(tag) => format!("[{tag}]"),
			_ => step(self.fields, index),
		}
	}

	pub fn kind(self) -> Kind<'a> {
		self.value_type.kind().expect("record kind")
	}
}

impl Type {
	pub fn dynamic_array(item: Type) -> Self {
		Self::Array(Box::new(item), ArrayStorage::Dynamic)
	}

	pub fn cell(contents: Type, worker: Option<String>) -> Self {
		let contents = Field::new("contents", contents);
		Self::Cell(Cell { contents, worker }.into())
	}

	/// Whether two values of the type are cheap to compare: scalars, or members of a named union
	/// whose data is one. Two cells have no equality.
	pub fn is_compared(&self) -> bool {
		self.alternatives().iter().all(|ty| match ty {
			Self::Tagged(member) => member.data().is_none_or(Self::is_compared),
			ty => ty.is_scalar() && !matches!(ty, Self::Cell(_)),
		})
	}

	/// The name of the worker that the value designates.
	pub fn worker(&self) -> Option<&str> {
		match self.unfold() {
			Self::Cell(cell) => cell.worker.as_deref(),
			_ => None,
		}
	}

	pub fn is_pool(&self) -> bool {
		matches!(self.unfold(), Self::Array(_, storage) if storage.is_pool())
	}

	pub fn kind(&self) -> Option<Kind<'_>> {
		Some(match self {
			Type::Recursive(r) => return r.kind(),
			Type::Integer(range) if range.wide => Kind::Wide,
			Type::BigInt => Kind::Wide,
			Type::Fields(paths) if paths.len() > 32 => Kind::Wide,
			Type::Integer(_)
			| Type::Enumeration(_)
			| Type::Fields(_)
			| Type::Float32
			| Type::Float64
			| Type::Percentage => Kind::Number,
			Type::Boolean => Kind::Boolean,
			Type::String => Kind::String,
			Type::Bytes => Kind::Bytes,
			Type::Array(..) => Kind::Tuple,
			Type::Set(_) => Kind::Set,
			Type::Map(_) => Kind::Map,
			Type::Function(_) => Kind::Function,
			Type::Task(_) => Kind::Task,
			Type::Observer => Kind::Observer,
			Type::Source => Kind::Source,
			Type::Pointer => Kind::Pointer,
			Type::Selection(_) => Kind::Selection,
			Type::Cell(_) => Kind::Cell,
			Type::Record(fields) if is_tuple(field_names(fields)) => Kind::Tuple,
			Type::Record(_) => Kind::Object,
			Type::Tagged(member) => Kind::Tagged(&member.tag),
			Type::None => Kind::None,
			Type::Union(_) | Type::Void | Type::Never => return None,
		})
	}

	/// The member named by an integer, if it belongs to this enumeration.
	pub fn member(&self, value: Integer) -> Option<&Member> {
		let Type::Enumeration(members) = self else {
			return None;
		};
		members.iter().find(|member| member.value == value)
	}

	/// Flatten and order the alternatives. Leave repeated kinds for ValidUnion.
	pub fn union(types: impl IntoIterator<Item = Type>) -> Type {
		fn collect(value_type: Type, alternatives: &mut Vec<Type>) {
			match value_type {
				Type::Union(types) => {
					for member in types.iter() {
						collect(member.clone(), alternatives);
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
		alternatives.sort_by(|left, right| left.kind().cmp(&right.kind()));
		Type::Union(alternatives.into())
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

	/// The two layouts differ only by a possible `none`.
	pub fn is_optional_of(&self, payload: &Type) -> bool {
		self.has_none()
			&& !payload.has_none()
			&& self
				.alternatives()
				.iter()
				.filter(|ty| **ty != Type::None)
				.eq(payload.alternatives())
	}

	/// The type without `none`, for an optional one.
	pub fn present(&self) -> Option<Type> {
		let alternatives = self.alternatives().iter();
		let present: Vec<_> = alternatives.filter(|ty| **ty != Type::None).collect();
		match present[..] {
			_ if !self.has_none() => None,
			[] => None,
			[only] => Some(only.clone()),
			_ => Some(Type::Union(present.into_iter().cloned().collect())),
		}
	}

	pub fn alternative(&self, kind: Kind<'_>) -> Option<&Type> {
		self.alternatives()
			.iter()
			.find(|member| member.kind() == Some(kind))
			.map(Type::unfold)
	}

	/// An integer can change representation on a store or an equality.
	/// A mixed union prefers the member of the value's own storage kind.
	pub fn numeric(&self) -> Option<&Type> {
		self.alternative(Kind::Number)
			.or_else(|| self.alternative(Kind::Wide))
	}

	/// A mixed numeric union can distinguish e.g. Float64 and BigInt
	/// without a tag. Their representations have different meanings.
	pub fn both_numeric_kinds(&self) -> bool {
		self.alternative(Kind::Number).is_some() && self.alternative(Kind::Wide).is_some()
	}

	pub fn both_integer_kinds(&self) -> bool {
		matches!(self.alternative(Kind::Number), Some(Type::Integer(_)))
			&& matches!(self.alternative(Kind::Wide), Some(Type::Integer(_)))
	}

	/// The bounds for an arithmetic destination. With `or none` its type
	/// is optional, but the same bounds decide whether a result fits.
	pub fn integer_range(&self) -> Option<Range> {
		match self.numeric()? {
			Type::Integer(range) => Some(*range),
			_ => None,
		}
	}

	/// A path numbers tuple items, object fields and member data in alternative order.
	pub fn records(&self) -> impl Iterator<Item = Record<'_>> {
		let mut offset = 0;
		self.alternatives().iter().filter_map(move |member| {
			let member = member.unfold();
			let fields = member.fields()?;
			let start = offset;
			offset += fields.len();
			Some(Record {
				value_type: member,
				fields,
				offset: start,
			})
		})
	}

	/// The fixed fields of an aggregate. An array has only indexed items.
	pub fn fields(&self) -> Option<&[Field]> {
		match self.unfold() {
			Type::Record(fields) => Some(fields),
			Type::Array(..) | Type::Set(_) | Type::Map(_) | Type::Bytes => Some(&[]),
			Type::Tagged(member) => Some(member.data.as_deref().map_or(&[], std::slice::from_ref)),
			_ => None,
		}
	}

	pub fn bytes(&self) -> Option<(Record<'_>, &Type)> {
		static BYTE: Type = Type::Integer(Range::UINT8);
		self.records()
			.find(|r| *r.value_type == Type::Bytes)
			.map(|r| (r, &BYTE))
	}

	pub fn sequence_item(&self) -> Option<&Type> {
		match self.unfold() {
			Type::Array(item, _) | Type::Set(item) | Type::Map(item) => Some(item),
			_ => None,
		}
	}

	pub fn sequence(&self) -> Option<(Record<'_>, &Type)> {
		let mut sequences = self
			.records()
			.filter_map(|record| Some((record, record.value_type.sequence_item()?)));
		let first = sequences.next()?;
		sequences.next().is_none().then_some(first)
	}

	pub fn key(&self) -> Option<&Type> {
		match self {
			Type::Set(item) => Some(item),
			Type::Map(item) => Some(&item.fields()?.first()?.value_type),
			_ => None,
		}
	}

	pub fn array(&self) -> Option<(Record<'_>, &Type)> {
		self.records().find_map(|record| match record.value_type {
			Type::Array(item, _) => Some((record, item.as_ref())),
			_ => None,
		})
	}

	/// A record literal takes its shape from an unambiguous destination.
	pub fn record(&self) -> Option<Record<'_>> {
		let mut records = self
			.records()
			.filter(|record| matches!(record.value_type, Type::Record(_)));
		let first = records.next()?;
		records.next().is_none().then_some(first)
	}

	/// The shape of a cell: one field for its contents.
	pub fn contents(&self) -> Option<Record<'_>> {
		let value_type = self.alternative(Kind::Cell)?;
		let Type::Cell(cell) = value_type else {
			return None;
		};
		Some(Record {
			value_type,
			fields: std::slice::from_ref(&cell.contents),
			offset: 0,
		})
	}

	pub fn tagged(&self, tag: &str) -> Option<Record<'_>> {
		self.records()
			.find(|record| record.kind() == Kind::Tagged(tag))
	}

	/// The position of a named field in an object carried by a tag.
	pub fn tagged_field(&self, tag: &str, name: &str) -> Option<(Record<'_>, usize)> {
		let Type::Tagged(member) = self.alternative(Kind::Tagged(tag))? else {
			return None;
		};
		let data = member.data()?;
		if data.kind() != Some(Kind::Object) {
			return None;
		}
		let record = data.record()?;
		let index = record.fields.iter().position(|field| field.name == name)?;
		Some((record, index))
	}

	pub fn field_step(&self, position: usize) -> Option<(Record<'_>, usize)> {
		self.records().find_map(|record| {
			let index = position.checked_sub(record.offset)?;
			(index < record.fields.len()).then_some((record, index))
		})
	}

	/// The alternatives of this type with their counterparts in another one.
	pub fn shared<'a>(&'a self, other: &'a Type) -> impl Iterator<Item = (&'a Type, &'a Type)> {
		(self.alternatives().iter())
			.filter_map(move |member| Some((member, self.counterpart(member, other)?)))
	}

	/// The alternative of another type with the kind of this one, or its number for a number, even
	/// in another representation. Agreement of their underlying types is checked separately for
	/// stores and equality.
	pub fn counterpart<'a>(&self, member: &Type, other: &'a Type) -> Option<&'a Type> {
		let is_integer = |ty: &&Type| matches!(ty, Type::Integer(_));
		let kind = member.kind()?;
		let mut alternatives = other.alternatives().iter();
		let same = alternatives.clone().find(|ty| ty.kind() == Some(kind));
		if !matches!(kind, Kind::Number | Kind::Wide) {
			return same;
		}
		if !self.both_numeric_kinds() && !other.both_numeric_kinds() {
			return same.or_else(|| other.numeric());
		}
		// Numeric kinds can mean different things in the same union.
		// Pair a fixed integer with the other fixed integer first.
		if is_integer(&member) {
			same.filter(is_integer)
				.or_else(|| alternatives.find(is_integer))
		} else {
			same.filter(|ty| !is_integer(ty))
		}
	}

	pub fn shared_records<'a>(
		&'a self,
		other: &'a Type,
	) -> impl Iterator<Item = (Record<'a>, Record<'a>)> {
		self.records().filter_map(move |record| {
			let other = other
				.records()
				.find(|candidate| candidate.kind() == record.kind())?;
			Some((record, other))
		})
	}

	/// A number, a text, a Boolean, a member of an enumeration, a cell, `none` or a choice between
	/// these: a copy of such a value stands for it everywhere.
	pub fn is_scalar(&self) -> bool {
		self.alternatives().iter().all(|ty| {
			ty.is_immediate()
				|| matches!(ty, Type::BigInt | Type::String | Type::None | Type::Cell(_))
		})
	}

	/// Whether a call receives the value itself: a number of fixed size, a Boolean or an
	/// enumeration. It is read before the call takes anything.
	pub fn is_immediate(&self) -> bool {
		self.is_float()
			|| matches!(
				self,
				Type::Integer(_)
					| Type::Percentage
					| Type::Boolean
					| Type::Enumeration(_)
					| Type::Fields(_)
					| Type::Pointer
			)
	}

	pub fn is_float(&self) -> bool {
		matches!(self, Type::Float32 | Type::Float64)
	}

	/// The float type of the number alternative: the type a float operation computes in when this
	/// type receives its result.
	pub fn float(&self) -> Option<&Type> {
		self.alternative(Kind::Number)
			.filter(|number| number.is_float())
	}

	/// A store can narrow to any compatible alternative on the checker's proof. A `Float32` goes
	/// into a `Float64` as it is, as an integer goes into a wider range; equality never mixes them.
	pub fn accepts(&self, source: &Type) -> bool {
		self.accepts_pair(source, Agreement::Store, &mut Vec::new())
	}

	/// Whether a call can borrow a value of the given type as one of this type.
	pub(crate) fn accepts_loan(&self, source: &Type) -> bool {
		self.accepts_pair(source, Agreement::Loan, &mut Vec::new())
	}

	fn accepts_pair(
		&self,
		source: &Type,
		agreement: Agreement,
		active: &mut Vec<(u64, u64)>,
	) -> bool {
		let equality = matches!(agreement, Agreement::Equality | Agreement::Key);
		if !equality && self == source {
			return true;
		}
		if equality && (*self == Type::None || *source == Type::None) {
			return true;
		}
		let mut pairs = self.shared(source).peekable();
		let mut compare = |(target, actual): (&Type, &Type)| {
			let start = active.len();
			if let (Type::Recursive(a), Type::Recursive(b)) = (target, actual) {
				let pair = (a.key(), b.key());
				if active.contains(&pair) {
					return true;
				}
				active.push(pair);
			}
			let (target, actual) = (target.unfold(), actual.unfold());
			let fits = match (target, actual) {
				(
					Type::Function(_)
					| Type::Task(_)
					| Type::Observer
					| Type::Source
					| Type::Cell(_)
					| Type::Selection(_),
					_,
				) if equality => false,
				(Type::Map(item) | Type::Set(item), _) if equality => {
					target == actual && item.accepts_pair(item, agreement, active)
				}
				(Type::Float64, Type::Float32) if !equality => true,
				(Type::Array(_, target), Type::Array(_, actual))
					if !target.takes_items_of(*actual, agreement) =>
				{
					false
				}
				_ => target.compatible(
					actual,
					|field| !equality || !field.is_private(),
					|a, b| a.accepts_pair(b, agreement, active),
				),
			};
			// What a refused pair supposed says nothing about the others.
			if !fits {
				active.truncate(start);
			}
			fits
		};
		if equality {
			pairs.peek().is_some() && pairs.all(&mut compare)
		} else {
			pairs.any(&mut compare)
		}
	}

	/// Each shared kind can choose its own accepting record.
	pub(crate) fn comparable(&self, other: &Type) -> bool {
		self.compare_alternatives(other, |left, right| {
			left.accepts_for_equality(right) || right.accepts_for_equality(left)
		})
	}

	/// A record comparison follows one direction through all of its fields.
	pub fn accepts_for_equality(&self, other: &Type) -> bool {
		self.accepts_pair(other, Agreement::Equality, &mut Vec::new())
	}

	/// Whether a set or a map can have keys of this type.
	pub fn can_be_key(&self) -> bool {
		self.accepts_pair(self, Agreement::Key, &mut Vec::new())
	}

	fn compare_alternatives(&self, other: &Type, compare: fn(&Type, &Type) -> bool) -> bool {
		if *self == Type::None || *other == Type::None {
			return true;
		}
		let mut shared = self.shared(other).peekable();
		shared.peek().is_some() && shared.all(|(left, right)| compare(left, right))
	}

	/// Compare two alternatives of the same kind, by the fields that count.
	fn compatible(
		&self,
		other: &Type,
		counts: impl Fn(&Field) -> bool,
		mut accepts: impl FnMut(&Type, &Type) -> bool,
	) -> bool {
		match (self, other) {
			(Type::Tagged(left), Type::Tagged(right))
				if left.is_transparent() != right.is_transparent() =>
			{
				false
			}
			(Type::Array(left, _), Type::Array(right, _)) => accepts(left, right),
			(Type::Array(..), _) | (_, Type::Array(..)) => false,
			(Type::Map(_) | Type::Set(_) | Type::Cell(_), _)
			| (_, Type::Map(_) | Type::Set(_) | Type::Cell(_)) => self == other,
			(Type::Integer(_), Type::Integer(_) | Type::Enumeration(_))
			| (Type::Enumeration(_), Type::Integer(_)) => true,
			(left, right)
				if let (Some(expected), Some(given)) = (left.fields(), right.fields()) =>
			{
				(left.kind() == Some(Kind::Object) || expected.len() == given.len())
					&& (expected.iter().enumerate())
						.filter(|(_, field)| counts(field))
						.all(|(index, field)| {
							field.position_in(given, index).is_some_and(|position| {
								accepts(&field.value_type, &given[position].value_type)
							})
						})
			}
			_ => self == other,
		}
	}
}

/// The integers from `minimum` to `maximum`, bounds included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Range {
	pub minimum: Integer,
	pub maximum: Integer,
	/// An explicit 64- or 128-bit type keeps its representation through refinement.
	pub wide: bool,
}

impl Range {
	pub const INT8: Range = Range::signed(i8::MIN as i128, i8::MAX as i128, false);
	pub const INT16: Range = Range::signed(i16::MIN as i128, i16::MAX as i128, false);
	pub const INT32: Range = Range::signed(i32::MIN as i128, i32::MAX as i128, false);
	/// The integers a JavaScript number holds exactly: the `Integer` of the JavaScript targets.
	pub const INT53: Range = Range::signed(-((1 << 53) - 1), (1 << 53) - 1, false);
	pub const NATIVE_INTEGER: Range = Range::signed(i64::MIN as i128, i64::MAX as i128, false);
	pub const INT64: Range = Range::signed(i64::MIN as i128, i64::MAX as i128, true);
	pub const INT128: Range = Range::signed(i128::MIN, i128::MAX, true);
	pub const UINT8: Range = Range::signed(0, u8::MAX as i128, false);
	pub const UINT16: Range = Range::signed(0, u16::MAX as i128, false);
	pub const UINT32: Range = Range::signed(0, u32::MAX as i128, false);
	pub const UINT64: Range = Range::signed(0, u64::MAX as i128, true);
	pub const UINT128: Range = Range {
		minimum: Integer::ZERO,
		maximum: Integer::from_words(0, -1),
		wide: true,
	};

	/// The ranges that have a name in the text form.
	pub const NAMED: [(&'static str, Range); 12] = [
		("Int8", Range::INT8),
		("Int16", Range::INT16),
		("Int32", Range::INT32),
		("Int53", Range::INT53),
		("NativeInteger", Range::NATIVE_INTEGER),
		("Int64", Range::INT64),
		("Int128", Range::INT128),
		("UInt8", Range::UINT8),
		("UInt16", Range::UINT16),
		("UInt32", Range::UINT32),
		("UInt64", Range::UINT64),
		("UInt128", Range::UINT128),
	];

	const fn signed(minimum: i128, maximum: i128, wide: bool) -> Range {
		Range {
			minimum: Integer::new(minimum),
			maximum: Integer::new(maximum),
			wide,
		}
	}

	pub fn new(minimum: impl Into<Integer>, maximum: impl Into<Integer>) -> Range {
		Range {
			minimum: minimum.into(),
			maximum: maximum.into(),
			wide: false,
		}
	}

	pub fn wide(minimum: Integer, maximum: Integer) -> Range {
		Range {
			minimum,
			maximum,
			wide: true,
		}
	}

	/// Bit operations use the full machine word of the destination. The JavaScript
	/// bound on Integer applies after the signed 64-bit operation.
	pub fn bit_width(self) -> Option<u32> {
		match self {
			Self::INT8 | Self::UINT8 => Some(8),
			Self::INT16 | Self::UINT16 => Some(16),
			Self::INT32 | Self::UINT32 => Some(32),
			Self::INT53 | Self::NATIVE_INTEGER | Self::INT64 | Self::UINT64 => Some(64),
			Self::INT128 | Self::UINT128 => Some(128),
			_ => None,
		}
	}

	pub fn contains(self, value: Integer) -> bool {
		self.minimum <= value && value <= self.maximum
	}

	/// Whether every integer of `other` is in this range.
	pub fn includes(self, other: Range) -> bool {
		self.minimum <= other.minimum && other.maximum <= self.maximum
	}
}

/// A fixed position in a record or a proven index into an array.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PathStep {
	Position(usize),
	/// A field with the same type on every listed object payload. Narrowing
	/// can exclude other alternatives of the enclosing union.
	Shared {
		tags: Vec<String>,
		name: String,
	},
	/// Select the storage of a narrowed collection without copying its items.
	AsArray,
	AsSet,
	AsMap,
	/// From the handle of a cell to what it holds.
	Contents,
	Index(Operand),
	/// A borrowed half-open range. Both bounds are saved at the borrow.
	View(Box<[Operand; 2]>),
	/// A union can have both a Bytes alternative and an array or tuple.
	Byte(Operand),
}

impl PathStep {
	pub fn for_sequence(ty: &Type) -> Option<Self> {
		Some(match ty.unfold() {
			Type::Array(..) => Self::AsArray,
			Type::Set(_) => Self::AsSet,
			Type::Map(_) => Self::AsMap,
			_ => return None,
		})
	}

	/// Whether the step gives the same value as one alternative of its type.
	pub fn is_narrowing(&self) -> bool {
		matches!(self, Self::AsArray | Self::AsSet | Self::AsMap)
	}

	pub fn resolve<'a>(&self, current: &'a Type) -> Option<(Record<'a>, &'a Type)> {
		match self {
			Self::Position(position) => {
				let (record, index) = current.field_step(*position)?;
				Some((record, &record.fields[index].value_type))
			}
			Self::Shared { tags, name } => {
				let [first, _, ..] = tags.as_slice() else {
					return None;
				};
				let (record, index) = current.tagged_field(first, name)?;
				let selected = &record.fields[index].value_type;
				for (position, tag) in tags.iter().enumerate().skip(1) {
					let (other, field) = current.tagged_field(tag, name)?;
					if tags[..position].contains(tag) || &other.fields[field].value_type != selected
					{
						return None;
					}
				}
				Some((record, selected))
			}
			Self::AsArray | Self::AsSet | Self::AsMap | Self::View(_) => {
				let sequence = current.alternatives().iter().find(|ty| match self {
					Self::View(_) => {
						matches!(ty.unfold(), Type::Array(..) | Type::Bytes | Type::String)
							&& !ty.is_pool()
					}
					_ => Self::for_sequence(ty).as_ref() == Some(self),
				})?;
				Some((
					Record {
						value_type: sequence.unfold(),
						fields: &[],
						offset: 0,
					},
					sequence,
				))
			}
			Self::Contents => {
				let cell = current.contents()?;
				Some((cell, &cell.fields[0].value_type))
			}
			Self::Index(_) => current.sequence().or_else(|| current.bytes()),
			Self::Byte(_) => current.bytes(),
		}
	}
}

/// A local followed by field positions and array indices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
	pub local: LocalId,
	pub path: Vec<PathStep>,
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
	pub fn indices(&self) -> impl Iterator<Item = &Operand> {
		self.path.iter().flat_map(|step| match step {
			PathStep::Index(index) | PathStep::Byte(index) => std::slice::from_ref(index),
			PathStep::View(bounds) => &bounds[..],
			PathStep::Position(_)
			| PathStep::Shared { .. }
			| PathStep::AsArray
			| PathStep::AsSet
			| PathStep::AsMap
			| PathStep::Contents => &[],
		})
	}

	pub fn push_field(&mut self, position: usize) {
		self.path.push(PathStep::Position(position));
	}

	pub fn value_type<'a>(&self, function: &'a Function) -> Option<&'a Type> {
		self.resolve(function, |_, _| {})
	}

	/// The selected data type only when the last step enters a tagged member.
	pub fn data_type<'a>(&self, function: &'a Function) -> Option<&'a Type> {
		let mut data = false;
		let selected = self.resolve(function, |record, _| {
			data = matches!(record.kind(), Kind::Tagged(_));
		})?;
		data.then_some(selected)
	}

	/// Visit each step in order and give the final type.
	pub fn resolve<'a>(
		&self,
		function: &'a Function,
		visit: impl FnMut(Record<'a>, &PathStep),
	) -> Option<&'a Type> {
		self.resolve_from(&function.locals.get(self.local.index())?.value_type, visit)
	}

	/// Walk the path given its root type, including in an engine's own scope.
	pub fn resolve_from<'a>(
		&self,
		mut current: &'a Type,
		mut visit: impl FnMut(Record<'a>, &PathStep),
	) -> Option<&'a Type> {
		for step in &self.path {
			let (record, selected) = step.resolve(current)?;
			visit(record, step);
			current = selected;
		}
		Some(current)
	}
}

/// What an operation reads: a constant or a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operand {
	Constant(Constant),
	/// Reads a copy unless the callee changes this argument in place.
	Place(Place),
	/// Request an independent value even when the source has later uses.
	Copy(Place),
	/// Transfer a whole owned local, leaving its slot uninitialized.
	Move(Place),
	/// Lend a place for the duration of a call.
	Borrow(Place),
	/// A borrowed callback. Its extra failures go to this call's handler,
	/// passing through the intervening functions and their handlers.
	Forward(Place),
	/// A variadic argument lends each item separately. A spread lends
	/// every element of its collection, in iteration order.
	Gather(Vec<VariadicItem>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariadicItem {
	pub place: Place,
	pub spread: bool,
}

impl Operand {
	pub fn place(&self) -> Option<&Place> {
		match self {
			Self::Place(place)
			| Self::Copy(place)
			| Self::Move(place)
			| Self::Borrow(place)
			| Self::Forward(place) => Some(place),
			Self::Constant(_) | Self::Gather(_) => None,
		}
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Constant {
	Integer(Integer),
	BigInt(crate::BigInt),
	Float64(Float64),
	Boolean(bool),
	String(String),
	None,
}

impl Constant {
	pub fn value_type(&self) -> Type {
		match self {
			Self::Integer(value) => Type::Integer(Range {
				minimum: *value,
				maximum: *value,
				wide: !Range::INT53.contains(*value),
			}),
			Self::BigInt(_) => Type::BigInt,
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

	/// Whether the value is a value of `Float32`: rounding it to the nearest binary32 changes
	/// nothing.
	pub fn is_binary32(self) -> bool {
		Self::new(self.value() as f32 as f64) == self
	}
}

/// Configuration evaluation distinguishes an explicit setting from the
/// same value supplied by its type. A spread copies that distinction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldOrigin {
	#[default]
	Written,
	Default,
	Spread,
}

/// The operands stay contiguous for validation and code generation. Ordinary
/// records need no additional allocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordFields {
	pub(crate) values: Vec<Operand>,
	origins: Vec<FieldOrigin>,
}

impl RecordFields {
	pub fn origin(&self, index: usize) -> FieldOrigin {
		self.origins.get(index).copied().unwrap_or_default()
	}
}

impl FromIterator<(Operand, FieldOrigin)> for RecordFields {
	fn from_iter<T: IntoIterator<Item = (Operand, FieldOrigin)>>(fields: T) -> Self {
		let fields = fields.into_iter();
		let mut values = Vec::with_capacity(fields.size_hint().0);
		let mut origins = Vec::new();
		for (value, origin) in fields {
			if origin != FieldOrigin::Written {
				origins.resize(values.len(), FieldOrigin::Written);
				origins.push(origin);
			}
			values.push(value);
		}
		Self { values, origins }
	}
}

/// A selection can only be resolved against an owner of the promised type.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Selection {
	pub owner: Type,
	pub item: Type,
	pub optional: bool,
}

impl Selection {
	pub fn read_type(&self) -> Type {
		if self.optional && !self.item.has_none() {
			Type::union([self.item.clone(), Type::None])
		} else {
			self.item.clone()
		}
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selected {
	pub owner: Place,
	pub place: Place,
	pub guard: Option<Operand>,
}

/// One operation: the right side of a declaration or of an assignment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
	/// The path below an owner, or absence. An absent slot differs from a slot holding none.
	Select(Option<Box<Selected>>),
	/// A new array of the strings supplied by the host.
	Arguments,
	Use(Operand),
	/// Read the live module value that the entry exposed.
	Module(ModuleId),
	/// Bind a prefix of the function parameters once, in order.
	Closure(FunctionId, Vec<Operand>),
	Is(Operand, Type),
	Record(RecordFields),
	Array(Vec<Operand>),
	/// Array or string, inclusive start and exclusive end. Strings count UTF-16 units.
	Slice(Box<[Operand; 3]>),
	/// A pure string operation. The receiver is always the first operand.
	Transform(StringOperation, Vec<Operand>),
	Tag(String, Option<Operand>),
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
	/// A task that runs the call from its first turn. The arguments are read or lent now.
	Start(Start),
	/// An observer that observes nothing yet.
	Observer,
	/// A new source, or another handle on an existing one. The second gives none when the place
	/// holds none.
	Source(Option<SourcePath>),
	/// What stands for a part of one of the places of these sources, when nothing says which part of
	/// which one. The places that hold none do not count.
	SourceAmong(Vec<Place>),
}

/// The place of a source, then the way from it to the source of a place below.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourcePath {
	/// It holds a source, or none for a place that nothing can observe.
	pub source: Place,
	pub steps: Vec<SourceStep>,
}

/// The items of a collection have a source of their own beside that of its length, so what
/// changes one of them leaves alone who only reads the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceStep {
	Field(String),
	Length,
	Items,
	/// One of the items: its position in an array, its key in a table.
	Item(Operand),
	/// Whether an item is there, whatever it holds.
	Present,
}

impl SourcePath {
	pub fn operands(&self) -> impl Iterator<Item = &Operand> {
		self.steps.iter().filter_map(|step| match step {
			SourceStep::Item(item) => Some(item),
			_ => None,
		})
	}
}

impl Value {
	/// The operands that can transfer ownership into this value.
	pub fn inputs(&self) -> &[Operand] {
		match self {
			Self::Use(operand) => std::slice::from_ref(operand),
			Self::Call(call) => &call.arguments,
			Self::Start(start) => &start.arguments,
			Self::Array(items) | Self::Closure(_, items) => items,
			Self::Record(fields) => &fields.values,
			Self::Tag(_, data) => data.as_slice(),
			_ => &[],
		}
	}

	/// The destination supplies the layout of an aggregate.
	pub fn constructor<'a>(&self, target: &'a Type) -> Option<(Record<'a>, &[Operand])> {
		match self {
			Value::Array(items) => Some((target.sequence()?.0, items)),
			Value::Record(fields) => Some((
				target.record().or_else(|| target.contents())?,
				&fields.values,
			)),
			Value::Tag(tag, data) => Some((target.tagged(tag)?, data.as_slice())),
			_ => None,
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

impl StringOperation {
	pub fn result(self) -> Type {
		match self {
			Self::Utf8Length => Type::Integer(Range::new(0, 3_i64 << 48)),
			Self::WellFormed => Type::Boolean,
			Self::Split | Self::Characters => Type::dynamic_array(Type::String),
			Self::CodePoints => Type::dynamic_array(Type::Integer(Range::UINT32)),
			_ => Type::String,
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnaryOperator {
	EncodeUtf8,
	/// Strict decoding returns either text or the byte offset of the first invalid subpart.
	DecodeUtf8,
	DecodeUtf8Lossy,
	ToBytes,
	BytesToArray,
	Length(LengthUse),
	Negate,
	BitNot,
	Not,
	ToFloat,
	ToPercentage,
	/// Convert a fixed integer to an arbitrary precision integer.
	ToBigInt,
	/// Its operand is a finite whole float or a big integer in the destination range.
	ToInteger,
	ToText,
	/// Strict decimal text. Malformed input produces none.
	ParseInteger,
	ParseFloat,
	FlagBits,
	FlagNames,
	FloatFunction(FloatFunction),
}

/// Why the program reads a length. It is the same number for the engines, but what the code then
/// depends on differs. For a pool, a walk counts the slots and the others count the items.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LengthUse {
	Value,
	/// To test a position: the code depends on the item that it looks for.
	Bound,
	/// To go over the items: the code depends on all of them.
	Walk,
}

/// A function of one float. Each result is exact or correctly rounded, so every engine gives the
/// same bits.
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

impl FloatFunction {
	/// Whether the function tests its operand and gives a Boolean, rather than a float of the
	/// operand's type.
	pub fn is_test(self) -> bool {
		matches!(self, Self::IsNan | Self::IsFinite)
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinaryOperator {
	/// The position of a key under structural SameValueZero, or -1 on a miss.
	KeyIndex,
	/// Whether a slot of a pool holds an item.
	IsLive,
	/// The slot of the item of a pool that a place designates.
	SlotOf,
	/// How many items have left a slot of a pool.
	Departures,
	FilledBytes,
	Add,
	Subtract,
	Multiply,
	Divide,
	FloorDivide,
	FloorRemainder,
	Power,
	/// Floating-point extrema propagate NaN and distinguish both zero signs.
	Minimum,
	Maximum,
	Equal,
	NotEqual,
	Less,
	LessOrEqual,
	Greater,
	GreaterOrEqual,
	Concatenate,
	BitAnd,
	BitOr,
	BitXor,
	ShiftLeft,
	ShiftRight,
	FlagUnion,
	FlagDifference,
	FlagSubset,
	/// The code unit of a string at a proven index, as a string of one unit.
	UnitAt,
	/// The code unit of a string at a proven index, as a number.
	CodeUnitAt,
	/// The code point that starts at a proven index of a string: two units for a surrogate pair,
	/// else one.
	CodePointAt,
	/// Search for a contiguous sequence of UTF-16 code units.
	Includes,
	StartsWith,
	EndsWith,
	/// The first or last matching position, or none.
	IndexOf,
	LastIndexOf,
}

impl BinaryOperator {
	/// The operation on integers that has an exact result, when the operator is one.
	pub fn arithmetic(self) -> Option<Operator> {
		Some(match self {
			Self::Add => Operator::Add,
			Self::Subtract => Operator::Subtract,
			Self::Multiply => Operator::Multiply,
			Self::FloorDivide => Operator::FloorDivide,
			Self::FloorRemainder => Operator::FloorRemainder,
			Self::Power => Operator::Power,
			_ => return None,
		})
	}

	/// The validator checks a constant and the interpreter checks the value read.
	pub fn invalid_big_operand(self, value: &crate::BigInt) -> Option<&'static str> {
		let sign = value.cmp(&crate::BigInt::ZERO);
		self.invalid_right_operand(Integer::new(sign as i128))
	}

	pub fn invalid_right_operand(self, value: Integer) -> Option<&'static str> {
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
	/// Reduce the result modulo the size of the destination interval.
	Wrap,
	/// Clamp to the nearer endpoint of the destination interval.
	Saturate,
	/// Give `none` on overflow, for a checked method to turn into a failure.
	None,
	/// Emit JavaScript number arithmetic, including its rounding outside Int53.
	Round,
	/// The program stops. The message names the type as the source writes it.
	Stop {
		type_name: String,
		location: Location,
	},
}

/// A source position, with both coordinates counted from 1.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Location {
	/// Set for code expanded from another file, such as a field default.
	pub file: Option<Box<str>>,
	pub line: u32,
	pub column: u32,
}

impl Location {
	pub fn in_file<'a>(&'a self, function_file: &'a str) -> impl std::fmt::Display + 'a {
		let file = self.file.as_deref().unwrap_or(function_file);
		std::fmt::from_fn(move |f| write!(f, "{file}:{}:{}", self.line, self.column))
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
	pub callee: Callee,
	pub arguments: Vec<Operand>,
	/// Keep the thread until the call ends, although its callee can wait. Every other call of
	/// such a callee makes its caller wait too.
	pub blocks: bool,
}

impl Call {
	pub fn new(callee: Callee, arguments: Vec<Operand>) -> Self {
		Self {
			callee,
			arguments,
			blocks: false,
		}
	}
}

/// The call that a task runs. A lent argument stays lent until the task ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
	pub function: FunctionId,
	pub arguments: Vec<Operand>,
	/// Whether the call is an action: it waits for its turn on the worker that its first argument
	/// designates, and owns all its arguments.
	pub is_action: bool,
	/// Destroys a result that nobody takes.
	pub destructor: Option<FunctionId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Callee {
	Function(FunctionId),
	Indirect(LocalId),
	Builtin(Builtin),
}

impl Callee {
	/// The result of a direct or indirect user call in a validated program.
	pub fn result<'a>(self, program: &'a Program, caller: &'a Function) -> &'a Type {
		match self {
			Callee::Function(id) => &program.function(id).result,
			Callee::Indirect(local) => &caller.signature(local).result,
			Callee::Builtin(_) => unreachable!("user call"),
		}
	}

	/// What receives an argument. The parameters of a built-in are not in the program.
	pub fn parameter<'a>(
		self,
		program: &'a Program,
		caller: &'a Function,
		position: usize,
	) -> Option<(Ownership, &'a Type)> {
		match self {
			Callee::Function(id) => {
				let parameter = &program.function(id).parameters()[position];
				Some((parameter.ownership, &parameter.value_type))
			}
			Callee::Indirect(local) => {
				let parameter = &caller.signature(local).parameters[position];
				Some((parameter.ownership, &parameter.value_type))
			}
			Callee::Builtin(_) => None,
		}
	}
}

/// The functions every engine provides. The list is closed: an engine matches on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Builtin {
	ConsoleLog,
	ConsoleError,
	ArrayPush,
	ArrayInsert,
	/// In a pool, the item leaves its slot free and moves no other one. So does a take.
	ArrayDelete,
	ArrayTake,
	ArrayPop,
	ArraySort,
	ArraySwap,
	ArrayReverse,
	/// Add an item to a pool, in the slot freed last or in a new one, and give the slot.
	PoolAdd,
	TablePut,
	TableTake,
	/// Wait until the task has ended, for any reason.
	TaskWait,
	/// Whether a cancellation ended the task.
	TaskIsCancelled,
	/// Take the result of a task that has ended, or fail with its error.
	TaskResult,
	/// End the task at the place where it waits. A task that runs goes on to its next wait.
	TaskCancel,
	/// Wait for the first of these tasks to end, and give its position.
	TaskFirst,
	/// Wait for a task that fails or is cancelled, and give its position. It is -1 when every
	/// task succeeds.
	TaskFirstFailed,
	/// Give its turn now to a task that stands in a queue, inside the current turn.
	TaskBegin,
	/// Let the other tasks that are ready run.
	TaskYield,
	/// A new ticket, for one wait of the current task.
	TaskTicket,
	/// Wait for `TaskWake` with this ticket, or for a cancellation.
	TaskPark,
	/// Make ready the task that waits with this ticket, if there is one.
	TaskWake,
	/// Do it only when this turn has lasted too long.
	TaskTurn,
	/// Whether the values of the modules are being destroyed.
	TaskIsClosing,
	/// Wait for a number of milliseconds.
	Sleep,
	/// Give an observer the code of a `watch` block, and run it.
	ObserverWatch,
	/// Give an observer the code that computes a derived value. It runs before the first read.
	ObserverDerive,
	/// Bring a derived value up to date, for a read of it.
	ObserverRefresh,
	/// End an observer: the cleanup of a `watch` block runs, and its tasks are cancelled.
	ObserverEnd,
	/// What the last action known here left in a field that the worker shows. The observer that runs
	/// depends on it.
	WorkerRead,
}

impl Builtin {
	/// An operation on an observer, which is its first argument.
	pub fn observes(self) -> bool {
		matches!(
			self,
			Self::ObserverWatch | Self::ObserverDerive | Self::ObserverRefresh | Self::ObserverEnd
		)
	}

	/// Whether other tasks can run before the call ends.
	pub fn is_async(self) -> bool {
		matches!(
			self,
			Self::TaskWait
				| Self::TaskFirst
				| Self::TaskFirstFailed
				| Self::TaskYield
				| Self::TaskPark
				| Self::TaskTurn
				| Self::Sleep
		)
	}

	/// A write through the first argument, including when it names a whole local.
	pub fn changes_first_argument(self) -> bool {
		matches!(
			self,
			Self::ArrayPush
				| Self::ArrayInsert
				| Self::ArrayDelete
				| Self::ArrayTake
				| Self::ArrayPop
				| Self::ArraySort
				| Self::ArraySwap
				| Self::ArrayReverse
				| Self::PoolAdd
				| Self::TablePut
				| Self::TableTake
		)
	}
}

/// The arguments of a change, in their roles after checking the arity.
pub struct ArrayChange<'a> {
	pub method: Builtin,
	pub place: &'a Place,
	pub indices: &'a [Operand],
	pub value: Option<&'a Operand>,
}

impl ArrayChange<'_> {
	/// Whether the items keep their places.
	pub fn is_pool(&self, function: &Function) -> bool {
		(self.place.value_type(function)).is_some_and(Type::is_pool)
	}
}

impl Call {
	pub fn array_change(&self) -> Option<ArrayChange<'_>> {
		use Builtin::*;
		let Callee::Builtin(method) = self.callee else {
			return None;
		};
		if !method.changes_first_argument() {
			return None;
		}
		let [Operand::Place(place), arguments @ ..] = self.arguments.as_slice() else {
			return None;
		};
		let (indices, value): (&[_], _) = match (method, arguments) {
			(ArrayPush | PoolAdd | TablePut, [value]) => (&[], Some(value)),
			(ArrayInsert, [_, value]) => (&arguments[..1], Some(value)),
			(ArrayDelete | ArrayTake | TableTake, [_])
			| (ArraySwap, [_, _])
			| (ArrayPop | ArraySort | ArrayReverse, []) => (arguments, None),
			_ => return None,
		};
		Some(ArrayChange {
			method,
			place,
			indices,
			value,
		})
	}
}

/// The code that a statement gives to an observer.
pub struct Observation<'a> {
	pub observer: &'a Place,
	/// The local that holds the code.
	pub code: LocalId,
	/// Whether the code computes a `derived` value.
	pub is_derived: bool,
}

/// A scope: the locals declared in a block live until it ends.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
	pub statements: Vec<Statement>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Statement {
	/// The entry gives every called function access to the current value of this local.
	Expose {
		local: LocalId,
		module: ModuleId,
	},
	/// The local starts to exist in the current block, with a value or without one.
	Declare {
		local: LocalId,
		value: Option<Value>,
	},
	/// Apply a returned path to the caller's place.
	Resolve {
		local: LocalId,
		owner: Place,
		selection: Operand,
		rebind: bool,
	},
	/// Bind an alias. The path names its owner and captures each index now.
	Borrow {
		local: LocalId,
		place: Place,
		/// A false guard binds no place. The alias then reads as `none`.
		guard: Option<Operand>,
	},
	/// Select new indices on the same path. Earlier aliases keep their location.
	Reborrow {
		local: LocalId,
		place: Place,
		guard: Option<Operand>,
	},
	/// An optional reference can be detached without touching its owner.
	ClearReference(LocalId),
	/// Run a conditional drop at each exit of this block. A conditional
	/// drop earlier in the block can end this lifetime sooner.
	Defer {
		local: LocalId,
		destructor: FunctionId,
	},
	/// At each exit of this block, run the pending observers and wait for the tasks that no handle
	/// holds, before the drops registered earlier. From then on, the values of the modules are
	/// being destroyed.
	DeferDrain,
	/// Schedule a present child of this destructor's parameter for
	/// destruction after the function, last scheduled first. Engines
	/// drain children iteratively, even for arbitrarily deep values.
	DeferChild {
		place: Place,
		destructor: FunctionId,
	},
	/// Destroy a field or item still present in its enclosing value.
	/// On an owned local, finalize the previous contents if live just
	/// before installing an already evaluated replacement.
	Finalize {
		place: Place,
		destructor: FunctionId,
	},
	/// Consume a local, optionally calling a non-throwing destructor first.
	Drop {
		local: LocalId,
		destructor: Option<FunctionId>,
		conditional: bool,
	},
	Assign {
		place: Place,
		value: Value,
	},
	/// A call of a function that returns nothing.
	Call(Call),
	/// A task without a handle, which runs to its end.
	Start(Start),
	/// The observer that runs now depends on this source.
	Read(SourcePath),
	/// The observers of this source, of those above it and of those below it are out of date.
	Change(SourcePath),
	If {
		condition: Operand,
		then_block: Block,
		else_block: Block,
	},
	Loop {
		label: Label,
		/// Whether several threads can share the rounds.
		parallel: Option<Parallel>,
		body: Block,
	},
	Break(Label),
	Continue(Label),
	Return(Option<Operand>),
	Stop {
		reason: String,
		location: Location,
	},
	/// An assertion that was false, distinct from an unrecoverable runtime stop.
	AssertionFailed(Assertion),
	/// Fail with the error: it goes to the innermost handler whose first block holds the
	/// statement, else it leaves the function.
	Throw(Operand),
	/// Run `body`; when it fails, `error` receives the error and `handler` runs.
	Catch {
		body: Block,
		error: LocalId,
		handler: Block,
	},
}

impl Statement {
	/// The ownership pass annotates these inputs without changing their order.
	pub fn inputs_mut(&mut self) -> &mut [Operand] {
		match self {
			Self::Declare {
				value: Some(value), ..
			}
			| Self::Assign { value, .. } => match value {
				Value::Use(operand) => std::slice::from_mut(operand),
				Value::Call(call) => &mut call.arguments,
				Value::Start(start) => &mut start.arguments,
				Value::Array(items) | Value::Closure(_, items) => items,
				Value::Record(fields) => &mut fields.values,
				Value::Tag(_, data) => data.as_mut_slice(),
				_ => &mut [],
			},
			Self::Call(call) => &mut call.arguments,
			Self::Start(start) => &mut start.arguments,
			Self::Throw(operand) | Self::Return(Some(operand)) => std::slice::from_mut(operand),
			_ => &mut [],
		}
	}

	/// A consuming call takes its arguments even on a failure edge.
	pub fn inputs(&self) -> &[Operand] {
		match self {
			Self::Declare {
				value: Some(value), ..
			}
			| Self::Assign { value, .. } => value.inputs(),
			Self::Call(call) => &call.arguments,
			Self::Start(start) => &start.arguments,
			Self::Throw(operand) | Self::Return(Some(operand)) => std::slice::from_ref(operand),
			_ => &[],
		}
	}

	pub fn observation(&self) -> Option<Observation<'_>> {
		let call = self.call()?;
		let is_derived = match call.callee {
			Callee::Builtin(Builtin::ObserverWatch) => false,
			Callee::Builtin(Builtin::ObserverDerive) => true,
			_ => return None,
		};
		let [observer, code] = call.arguments.as_slice() else {
			return None;
		};
		Some(Observation {
			observer: observer.place()?,
			code: code.place()?.local,
			is_derived,
		})
	}

	/// Like a call, a start is a statement or the whole right side of one.
	pub fn start(&self) -> Option<&Start> {
		match self {
			Self::Start(start)
			| Self::Declare {
				value: Some(Value::Start(start)),
				..
			}
			| Self::Assign {
				value: Value::Start(start),
				..
			} => Some(start),
			_ => None,
		}
	}

	pub fn start_mut(&mut self) -> Option<&mut Start> {
		match self {
			Self::Start(start)
			| Self::Declare {
				value: Some(Value::Start(start)),
				..
			}
			| Self::Assign {
				value: Value::Start(start),
				..
			} => Some(start),
			_ => None,
		}
	}

	/// A call is a statement or the whole right side of one.
	pub fn call(&self) -> Option<&Call> {
		match self {
			Self::Call(call)
			| Self::Declare {
				value: Some(Value::Call(call)),
				..
			}
			| Self::Assign {
				value: Value::Call(call),
				..
			} => Some(call),
			_ => None,
		}
	}

	/// What the statement or its task runs.
	pub fn callee(&self) -> Option<Callee> {
		let started = self.start().map(|start| Callee::Function(start.function));
		started.or_else(|| Some(self.call()?.callee))
	}

	/// The function that the statement or its task runs, with the arguments.
	pub fn known_call(&self) -> Option<(FunctionId, &[Operand])> {
		if let Some(start) = self.start() {
			return Some((start.function, &start.arguments));
		}
		let call = self.call()?;
		match call.callee {
			Callee::Function(function) => Some((function, &call.arguments)),
			Callee::Indirect(_) | Callee::Builtin(_) => None,
		}
	}
}

/// A loop that counts, whose rounds don't depend on each other. An engine can run it as any other
/// loop. It can also run it several times at once, each time with other values of these two locals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parallel {
	/// The number of the round, which starts with that of the first one.
	pub counter: LocalId,
	/// The number of the last round, or the one after it.
	pub end: LocalId,
	pub is_inclusive: bool,
	/// The number of threads that the program asks for.
	pub threads: Option<LocalId>,
}

impl Parallel {
	/// The locals that the loop reads before its first round.
	pub fn inputs(&self) -> impl Iterator<Item = LocalId> {
		[self.counter, self.end].into_iter().chain(self.threads)
	}
}

/// The condition as written, and its already evaluated value or pair of operands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assertion {
	pub text: String,
	pub operands: Vec<Operand>,
	pub location: Location,
}

impl Assertion {
	pub fn values(&self) -> impl Iterator<Item = (&'static str, &Operand)> {
		let labels = if self.operands.len() == 2 {
			&["left", "right"][..]
		} else {
			&["value"][..]
		};
		labels.iter().copied().zip(&self.operands)
	}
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
		let union = Type::union([inner, Type::Record([].into()), Type::Float64]);
		assert_eq!(union.to_string(), "Float64 | Boolean | String | { } | None");
	}

	#[test]
	fn two_numbers_stay_visible_to_the_validator() {
		let union = Type::union([Type::Float64, Type::Integer(Range::INT53)]);
		assert_eq!(union.alternatives().len(), 2);
	}
}
