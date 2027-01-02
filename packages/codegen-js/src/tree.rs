//! The JavaScript the generator writes, as a tree: only what the output uses.

use fa_ir::{
	Builtin, Float64, FloatFunction, FunctionId, Kind, Label, LocalId, Member, ModuleId, Place,
	Record, Type,
};

use crate::{observers, tasks};

/// A function of the program, or the statements of the entry written at the top level.
pub struct Function {
	pub id: FunctionId,
	pub body: Vec<Statement>,
}

pub struct Module {
	pub rounds_integers: bool,
	/// The module holds the runtime of the tasks.
	pub uses_tasks: bool,
	/// A function asks whether the program closes, which the last wait of the entry decides.
	pub reads_closing: bool,
	/// The module holds the runtime of the observers.
	pub uses_observers: bool,
	/// Catch the limits of the host around the top-level statements.
	pub catch_limits: bool,
	/// The functions written as JavaScript functions, in the order of the program.
	pub functions: Vec<Function>,
	/// The statements at the top level: the body of the entry, or a call of it.
	pub top_level: Function,
	/// One invocation per test entry. The runner selects one by its position.
	pub tests: Vec<Function>,
}

pub enum Statement {
	Borrow {
		rebind: bool,
		local: LocalId,
		place: Place,
		guard: Option<Expression>,
	},
	Resolve {
		local: LocalId,
		owner: Place,
		selection: Expression,
		rebind: bool,
	},
	ClearReference(LocalId),
	Defer {
		local: LocalId,
		destructor: FunctionId,
	},
	/// Wait for the detached tasks at each exit of the block, as one more registration.
	DeferDrain,
	DeferChild {
		place: Place,
		destructor: FunctionId,
	},
	Finalize {
		place: Place,
		destructor: FunctionId,
	},
	Drop {
		local: LocalId,
		destructor: Option<FunctionId>,
		conditional: bool,
	},
	Live {
		local: LocalId,
		declare: bool,
		value: bool,
	},
	Declare {
		local: LocalId,
		value: Option<Expression>,
	},
	Assign {
		place: Place,
		value: Expression,
	},
	Expression(Expression),
	If {
		condition: Expression,
		then_block: Vec<Statement>,
		else_block: Vec<Statement>,
	},
	While {
		label: Label,
		condition: Expression,
		body: Vec<Statement>,
	},
	Break(Label),
	Continue(Label),
	Return(Option<Expression>),
	/// `throw new $Failure(value);`
	Throw(Expression),
	/// `try { … } catch ($caught) { … }`: the handler throws again what is not a failure, then
	/// declares `error` with the value of the failure.
	Try {
		body: Vec<Statement>,
		handler: Vec<Statement>,
	},
}

/// A callback sees only its items, in its own local scope.
pub const ITEM: LocalId = LocalId(0);
pub const PEER: LocalId = LocalId(1);

pub enum Iteration {
	Map,
	Join,
	Every(Place),
	Some(Place),
	/// Whether each item of a pool has an equal one of its own in the other pool.
	Pair(Place),
	/// The value that each item gives to the collection that receives them. A part that leaves its
	/// owner is taken out of it.
	Append {
		takes: bool,
	},
}

/// Reading a position or searching a string.
#[derive(Clone, Copy)]
pub enum Read {
	/// `text[index]`: the code unit, as a string.
	Unit,
	/// `text.charCodeAt(index)`: the code unit, as a number.
	CodeUnit,
	/// `text.codePointAt(index)`: the code point, as a number.
	CodePoint,
	Includes,
	StartsWith,
	EndsWith,
	IndexOf,
	LastIndexOf,
}

/// How long a callee uses a place that it is lent.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Duration {
	Call,
	/// A task or an observer uses it after the call. Its indices are those of the call.
	Later,
	/// The same for a callee that only reads.
	ReadLater,
}

pub enum Expression {
	/// The payload of the failure in the current handler.
	Caught,
	/// A slice owns its outer array. A later copy can still need to copy its items.
	Slice {
		place: Place,
		bounds: Box<[Expression; 2]>,
		target: Option<Type>,
	},
	/// A string can also be sliced directly from a literal.
	StringSlice(Box<[Expression; 3]>),
	/// `value.length`, of an array or a string.
	Length(Box<Expression>),
	/// A UTF-16 read or search with one argument.
	ReadString {
		read: Read,
		text: Box<Expression>,
		argument: Box<Expression>,
	},
	Iterate {
		place: Place,
		method: Iteration,
		body: Box<Expression>,
	},
	Place(Place),
	/// Read the suffix of a place starting at the first guarded step. Its base can fold.
	Optional {
		base: Box<Expression>,
		place: Place,
		start: usize,
	},
	Tag {
		place: Place,
		optional: bool,
	},
	TableKind(Place),
	Select(Box<fa_ir::Selected>),
	/// The slot of the item of this pool that a place designates.
	SlotOf(Box<Expression>, Place),
	TagIdentifier(String),
	/// The place of a recursive layout, by its key.
	Layout(u64),
	/// A writable argument, possibly seen through fewer fields.
	Forward(Place),
	/// The array of a variadic parameter. Each place lends its value to an item.
	Gather {
		parts: Vec<fa_ir::VariadicItem>,
		item: Type,
		mutable: bool,
	},
	Take(Box<Expression>, Vec<Place>),
	/// The value itself, or an object that reads and writes each of its fields when the receiver
	/// sees them in another representation.
	View {
		place: Place,
		target: Type,
	},
	/// The argument of a closure that borrows it, which each of its calls reads.
	Lent(Box<Expression>),
	/// The place itself, which the callee reads and writes through `value`.
	Loan {
		place: Place,
		target: Type,
		duration: Duration,
	},
	/// An object with one `value`, for a callee that expects a place.
	Boxed(Box<Expression>),
	/// Copy the record alternatives that can reach the receiver of type `target`. An exact copy
	/// leaves out the fields that a shared object hides, for a helper that reads every field.
	Copy {
		place: Place,
		target: Type,
		exact: bool,
	},
	/// Convert fields in a returned aggregate after evaluating the call once.
	ProjectCall {
		source: Source,
		target: Type,
		value: Box<Expression>,
	},
	/// Keep the layout through folding so a copy can select fields by name.
	Object(Type, Vec<Expression>),
	Integer(i128),
	BigInt(String),
	Float64(Float64),
	Boolean(bool),
	String(String),
	Undefined,
	Not(Box<Expression>),
	Negate(Box<Expression>),
	BitNot(Box<Expression>),
	TypeOf(Box<Expression>),
	MemberName(Vec<Member>, Box<Expression>),
	Binary {
		operator: Operator,
		left: Box<Expression>,
		right: Box<Expression>,
	},
	Conditional {
		condition: Box<Expression>,
		then_value: Box<Expression>,
		else_value: Box<Expression>,
	},
	Call {
		callee: Callee,
		arguments: Vec<Expression>,
	},
	Template(Vec<TemplatePart>),
	/// `yield* load(id)`: a call that lets other tasks run before it ends.
	Wait(Box<Expression>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Operator {
	Add,
	Subtract,
	Multiply,
	Divide,
	BitAnd,
	BitOr,
	BitXor,
	ShiftLeft,
	ShiftRight,
	UnsignedShiftRight,
	/// `+` on two strings, kept apart from `Add` so that templates never take in a number sum.
	Concatenate,
	Equal,
	NotEqual,
	Less,
	LessOrEqual,
	Greater,
	GreaterOrEqual,
	And,
	Or,
	/// `??`, which gives its right side when its left side is `undefined`.
	Coalesce,
}

/// What gives the type of a returned aggregate.
pub enum Source {
	Call(fa_ir::Callee),
	Module(ModuleId),
	/// The result of the task in this place.
	Task(Place),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Callee {
	Arguments,
	Function(FunctionId),
	Indirect(LocalId),
	Bind(FunctionId),
	Capture(FunctionId),
	Expose(ModuleId, LocalId),
	Module(ModuleId),
	Builtin(Builtin),
	/// `$start(load, [id])`, or `$detach(load, [id])` for a task without a handle.
	Start {
		function: FunctionId,
		destructor: Option<FunctionId>,
		/// `Start`, `Detach` or `Send`.
		helper: tasks::Helper,
	},
	Task(tasks::Helper),
	/// A read and a change have the source, then the steps from it to the part.
	Observers(observers::Helper),
	/// `$result(task)`, at the end of the task that runs the entry.
	Outcome,
	Transform(fa_ir::StringOperation),
	Helper {
		helper: Helper,
		explicit_bounds: bool,
	},
	Stop,
	/// `process.exit`, after an error that leaves the entry.
	Exit,
	/// The global `String`, which converts without any effect.
	String,
	Number,
	BigInt,
	AsIntN,
	AsUintN,
	IsArray,
	IsBytes,
	ToBytes,
	BytesToArray,
	/// `Math.floor`, `Number.isNaN`, … or the helper `$round`.
	FloatFunction(FloatFunction),
	Minimum,
	Maximum,
	/// `Math.pow`, the power of two floats.
	Power,
	/// `String.fromCodePoint`, the string of a code point.
	FromCodePoint,
	/// `Math.fround`, the nearest binary32 value.
	RoundToFloat32,
}

/// A single operation can exceed the JavaScript string length limit.
pub fn grows_string(operation: fa_ir::StringOperation) -> bool {
	use fa_ir::StringOperation::*;
	matches!(
		operation,
		Repeat | PadStart | PadEnd | Replace | ReplaceAll | Join
	)
}

/// The helper functions written at the end of the module.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Helper {
	Add,
	Subtract,
	Multiply,
	Negate,
	FloorDivide,
	FloorRemainder,
	Power,
	Check,
	CheckedPower,
	Quote,
	Float32Text,
	PercentageText,
	FlagUnion,
	FlagDifference,
	FlagSubset,
	FlagNames,
	FlagText,
	Round,
	BigDivide,
	BigRemainder,
	BigPower,
	CheckedBigPower,
	ToNumber,
	ToBigInt,
	Wrap,
	WrapAdd,
	WrapSubtract,
	WrapMultiply,
	WrapPower,
	Integer,
	RoundedBigPower,
	Saturate,
	BoundedPower,
	TryInteger,
	ParseInteger,
	ParseFloat,
	Position,
	Utf8Length,
	Replacement,
	FilledBytes,
	EqualBytes,
	SameFloat,
	Table,
	TablePut,
	ArraySwap,
	TableEqual,
	Drain,
	TreeCopy,
	TreeEqual,
	TreeText,
	Parent,
	Forward,
	KeyIndex,
	View,
	BytesText,
	EncodeUtf8,
	DecodeUtf8,
	DecodeUtf8Lossy,
	PoolAdd,
	PoolTake,
	PoolSize,
	PoolIsLive,
	PoolDepartures,
	PoolSlot,
	PoolCopy,
	PoolEqual,
}

impl Helper {
	/// Whether the helper can stop the program because a result has no place in its type.
	pub fn checks_result(self) -> bool {
		matches!(
			self,
			Self::Add
				| Self::Subtract
				| Self::Multiply
				| Self::Negate
				| Self::Check
				| Self::CheckedPower
				| Self::CheckedBigPower
		)
	}
}

pub enum TemplatePart {
	Text(String),
	Value(Expression),
}

/// Adds a value to the parts of a template. JavaScript prints floats at run time.
/// Other constants already have their final text. A nested template contributes its parts in order.
pub fn push_value(parts: &mut Vec<TemplatePart>, value: Expression) {
	match value {
		Expression::String(text) => push_text(parts, &text),
		Expression::BigInt(integer) => push_text(parts, &integer),
		Expression::Integer(integer) => push_text(parts, &integer.to_string()),
		Expression::Boolean(boolean) => push_text(parts, &boolean.to_string()),
		Expression::Template(nested) => {
			for part in nested {
				match part {
					TemplatePart::Text(text) => push_text(parts, &text),
					value => parts.push(value),
				}
			}
		}
		other => parts.push(TemplatePart::Value(other)),
	}
}

/// Only compatible record alternatives can reach the receiver. A folded
/// conditional may still contain literals from branches the checker ruled out.
pub fn copied_records<'a>(
	source: &'a Type,
	target: &'a Type,
) -> impl Iterator<Item = (Record<'a>, Record<'a>)> {
	source
		.shared_records(target)
		.filter(|(given, expected)| expected.value_type.accepts(given.value_type))
}

/// The most parts that a copy or an equality names in the place that uses it.
const INLINE_PARTS: usize = 12;

/// Whether the text of a copy or of an equality is long enough for a function of its own. It
/// names each alternative and each field. A copy that `spreads` names only the fields that it
/// copies or selects.
pub fn is_large(source: &Type, target: &Type, spreads: bool) -> bool {
	parts_left(INLINE_PARTS, source, target, spreads).is_none()
}

fn parts_left(left: usize, source: &Type, target: &Type, spreads: bool) -> Option<usize> {
	if source.recursive_member() && target.recursive_member() {
		return Some(left);
	}
	let mut pairs = source.shared_records(target);
	pairs.try_fold(left, |left, (given, expected)| {
		let left = left.checked_sub(usize::from(!spreads))?;
		let is_same = spreads && given.fields == expected.fields;
		expected.slots(1).try_fold(left, |left, (name, part)| {
			if is_same && part.records().next().is_none() {
				return Some(left);
			}
			let Some((_, held)) = given.slots(1).find(|(other, _)| *other == name) else {
				return Some(left);
			};
			parts_left(left.checked_sub(1)?, held, part, spreads)
		})
	})
}

/// Whether a value holds a recursive one.
pub fn holds_recursion(value_type: &Type) -> bool {
	value_type.recursive_member()
		|| (value_type.records())
			.flat_map(|record| record.slots(1))
			.any(|(_, part)| holds_recursion(part))
}

/// Object data shares its enclosing object's fields. All other data uses the field `value`.
pub fn inline_data(shape: &Type) -> bool {
	matches!(shape, Type::Tagged(member) if member.data().and_then(Type::kind) == Some(Kind::Object))
}

/// Whether the object of a place also has the tag of a member, because the place is the data of
/// this member. `reference` tells it for a whole local.
pub fn has_hidden_tag(place: &Place, root: &Type, reference: bool) -> bool {
	let mut hidden = reference && place.path.is_empty();
	place.resolve_from(root, |record, _| hidden = inline_data(record.value_type));
	hidden
}

/// The value, copied for a receiver of the type `target` around each place it may give. An
/// object is new, but a record that it holds may be a place: each is copied for its field. The
/// left side of `??` keeps `none`, which tells `??` to give its right side.
pub fn copied(value: Expression, target: &Type, exact: bool) -> Expression {
	match value {
		Expression::Place(place) | Expression::View { place, .. } => Expression::Copy {
			place,
			target: target.clone(),
			exact,
		},
		Expression::Copy { place, .. } => Expression::Copy {
			place,
			target: target.clone(),
			exact,
		},
		Expression::Slice { place, bounds, .. } => Expression::Slice {
			place,
			bounds,
			target: Some(target.clone()),
		},
		Expression::Object(shape, mut values) => {
			let Some((given, expected)) = copied_records(&shape, target).next() else {
				return Expression::Object(shape, values);
			};
			let fields = expected
				.slots(values.len())
				.enumerate()
				.map(|(index, (_, target))| {
					let position = expected.fields.get(index).map_or(index, |field| {
						field
							.position_in(given.fields, index)
							.expect("accepted field")
					});
					let value = values[position].take();
					if target.records().next().is_some() {
						copied(value, target, exact)
					} else {
						value
					}
				})
				.collect();
			Expression::Object(expected.value_type.clone(), fields)
		}
		Expression::Conditional {
			condition,
			then_value,
			else_value,
		} => Expression::Conditional {
			condition,
			then_value: Box::new(copied(*then_value, target, exact)),
			else_value: Box::new(copied(*else_value, target, exact)),
		},
		Expression::Binary {
			operator: Operator::Coalesce,
			left,
			right,
		} => {
			let left_target = if target.has_none() {
				target.clone()
			} else {
				Type::union([target.clone(), Type::None])
			};
			Expression::binary(
				Operator::Coalesce,
				copied(*left, &left_target, exact),
				copied(*right, target, exact),
			)
		}
		new => new,
	}
}

/// Adds a text to the parts of a template, after the text that ends them if there is one.
pub fn push_text(parts: &mut Vec<TemplatePart>, text: &str) {
	match parts.last_mut() {
		Some(TemplatePart::Text(previous)) => previous.push_str(text),
		_ => parts.push(TemplatePart::Text(text.to_string())),
	}
}

impl Expression {
	/// Move a value out of a node that is about to be discarded.
	pub fn take(&mut self) -> Self {
		std::mem::replace(self, Self::Undefined)
	}

	pub fn conditional(
		condition: Expression,
		then_value: Expression,
		else_value: Expression,
	) -> Expression {
		Expression::Conditional {
			condition: Box::new(condition),
			then_value: Box::new(then_value),
			else_value: Box::new(else_value),
		}
	}

	pub fn binary(operator: Operator, left: Expression, right: Expression) -> Expression {
		Expression::Binary {
			operator,
			left: Box::new(left),
			right: Box::new(right),
		}
	}

	pub fn is_constant(&self) -> bool {
		matches!(
			self,
			Self::Integer(_)
				| Self::BigInt(_)
				| Self::Float64(_)
				| Self::Boolean(_)
				| Self::String(_)
				| Self::Undefined
		)
	}

	/// Only a whole local can disappear into a use.
	pub fn reads_local(&self, local: LocalId) -> bool {
		matches!(self, Self::Place(place) | Self::Copy { place, .. } if place.local == local && place.path.is_empty())
	}

	/// The expression that takes the place of this read of a temporary, given the value of the
	/// temporary. A read under a `!` gives the negated value. A copy stays around every place
	/// the value may give, inside an object too, and disappears around a value that is already
	/// new: a call.
	pub fn replaced_by(&self, value: Expression) -> Expression {
		match self {
			Expression::Not(read) => read.replaced_by(value).negated(),
			Expression::Copy { target, exact, .. } => copied(value, target, *exact),
			_ => value,
		}
	}

	/// The expression that is true when `self` is false. It removes a `!` rather than adds one,
	/// and turns an equality into the other one, which holds for every value, `NaN` included.
	/// An ordering keeps its `!`: `!(a < b)` is true where `a >= b` is false, with `NaN`.
	pub fn negated(self) -> Expression {
		match self {
			Expression::Not(operand) => *operand,
			Expression::Binary {
				operator: operator @ (Operator::Equal | Operator::NotEqual),
				left,
				right,
			} => Expression::Binary {
				operator: if operator == Operator::Equal {
					Operator::NotEqual
				} else {
					Operator::Equal
				},
				left,
				right,
			},
			other => Expression::Not(Box::new(other)),
		}
	}

	/// The operands, in the order JavaScript evaluates them.
	pub fn operands(&self) -> Vec<&Expression> {
		match self {
			Expression::Caught
			| Expression::Place(_)
			| Expression::Iterate { .. }
			| Expression::TableKind(_)
			| Expression::Tag { .. }
			| Expression::TagIdentifier(_)
			| Expression::Layout(_)
			| Expression::Copy { .. }
			| Expression::Gather { .. }
			| Expression::Forward(_)
			| Expression::Loan { .. }
			| Expression::View { .. }
			| Expression::Select(_)
			| Expression::Integer(_)
			| Expression::BigInt(_)
			| Expression::Float64(_)
			| Expression::Boolean(_)
			| Expression::String(_)
			| Expression::Undefined => Vec::new(),
			Expression::Take(operand, _)
			| Expression::SlotOf(operand, _)
			| Expression::Lent(operand)
			| Expression::Boxed(operand)
			| Expression::Wait(operand)
			| Expression::ProjectCall { value: operand, .. }
			| Expression::Optional { base: operand, .. }
			| Expression::Not(operand)
			| Expression::Negate(operand)
			| Expression::BitNot(operand)
			| Expression::MemberName(_, operand)
			| Expression::TypeOf(operand)
			| Expression::Length(operand) => vec![operand],
			Expression::Binary { left, right, .. } => vec![left, right],
			Expression::ReadString { text, argument, .. } => vec![text, argument],
			Expression::Conditional {
				condition,
				then_value,
				else_value,
			} => vec![condition, then_value, else_value],
			Expression::Object(_, fields) => fields.iter().collect(),
			Expression::Slice { bounds, .. } => bounds.iter().collect(),
			Expression::StringSlice(operands) => operands.iter().collect(),
			Expression::Call { arguments, .. } => arguments.iter().collect(),
			Expression::Template(parts) => parts
				.iter()
				.filter_map(|part| match part {
					TemplatePart::Text(_) => None,
					TemplatePart::Value(value) => Some(value),
				})
				.collect(),
		}
	}

	pub fn operands_mut(&mut self) -> Vec<&mut Expression> {
		match self {
			Expression::Caught
			| Expression::Place(_)
			| Expression::Iterate { .. }
			| Expression::TableKind(_)
			| Expression::Tag { .. }
			| Expression::TagIdentifier(_)
			| Expression::Layout(_)
			| Expression::Copy { .. }
			| Expression::Gather { .. }
			| Expression::Forward(_)
			| Expression::Loan { .. }
			| Expression::View { .. }
			| Expression::Select(_)
			| Expression::Integer(_)
			| Expression::BigInt(_)
			| Expression::Float64(_)
			| Expression::Boolean(_)
			| Expression::String(_)
			| Expression::Undefined => Vec::new(),
			Expression::Take(operand, _)
			| Expression::SlotOf(operand, _)
			| Expression::Lent(operand)
			| Expression::Boxed(operand)
			| Expression::Wait(operand)
			| Expression::ProjectCall { value: operand, .. }
			| Expression::Optional { base: operand, .. }
			| Expression::Not(operand)
			| Expression::Negate(operand)
			| Expression::BitNot(operand)
			| Expression::MemberName(_, operand)
			| Expression::TypeOf(operand)
			| Expression::Length(operand) => vec![operand],
			Expression::Binary { left, right, .. } => vec![left, right],
			Expression::ReadString { text, argument, .. } => vec![text, argument],
			Expression::Conditional {
				condition,
				then_value,
				else_value,
			} => vec![condition, then_value, else_value],
			Expression::Object(_, fields) => fields.iter_mut().collect(),
			Expression::Slice { bounds, .. } => bounds.iter_mut().collect(),
			Expression::StringSlice(operands) => operands.iter_mut().collect(),
			Expression::Call { arguments, .. } => arguments.iter_mut().collect(),
			Expression::Template(parts) => parts
				.iter_mut()
				.filter_map(|part| match part {
					TemplatePart::Text(_) => None,
					TemplatePart::Value(value) => Some(value),
				})
				.collect(),
		}
	}

	/// The place that the expression itself reads or gives.
	pub fn place(&self) -> Option<&Place> {
		match self {
			Expression::Place(place)
			| Expression::Slice { place, .. }
			| Expression::Iterate { place, .. }
			| Expression::TableKind(place)
			| Expression::Tag { place, .. }
			| Expression::Forward(place)
			| Expression::Loan { place, .. }
			| Expression::View { place, .. }
			| Expression::Copy { place, .. } => Some(place),
			_ => None,
		}
	}

	/// Every local the expression reads, each time it appears.
	pub fn reads(&self, found: &mut Vec<LocalId>) {
		if let Expression::Call {
			callee: Callee::Indirect(local) | Callee::Expose(_, local),
			..
		} = self
		{
			found.push(*local);
		}
		if let Some(place) = self.place() {
			found.push(place.local);
			read_indices(place, found);
		}
		if let Expression::Gather { parts, .. } = self {
			for part in parts {
				found.push(part.place.local);
				read_indices(&part.place, found);
			}
		}
		if let Expression::Take(_, places) = self {
			for place in places {
				found.push(place.local);
				read_indices(place, found);
			}
		}
		if let Expression::SlotOf(_, place) = self {
			found.push(place.local);
			read_indices(place, found);
		}
		if let Expression::Select(source) = self {
			for place in [&source.owner, &source.place] {
				found.push(place.local);
				read_indices(place, found);
			}
			if let Some(place) = source.guard.as_ref().and_then(fa_ir::Operand::place) {
				found.push(place.local);
				read_indices(place, found);
			}
		}
		if let Expression::Optional { place, .. } = self {
			read_indices(place, found);
		}
		if let Expression::Iterate {
			method: Iteration::Every(other) | Iteration::Some(other) | Iteration::Pair(other),
			..
		} = self
		{
			found.push(other.local);
			read_indices(other, found);
		}
		for operand in self.operands() {
			operand.reads(found);
		}
	}

	pub fn contains(&self, test: fn(&Expression) -> bool) -> bool {
		test(self)
			|| self
				.operands()
				.into_iter()
				.any(|operand| operand.contains(test))
	}

	pub fn changed_argument(&self) -> Option<&Expression> {
		if let Self::Call {
			callee: Callee::Builtin(method),
			arguments,
		} = self
			&& method.changes_first_argument()
		{
			return arguments.first();
		}
		None
	}

	/// Whether the expression gives what a call returned.
	pub fn is_call(&self) -> bool {
		matches!(self, Expression::Call { .. } | Expression::Wait(_))
	}

	/// Whether the expression is itself a call whose running can be seen: a call with effects.
	pub fn is_seen_call(&self) -> bool {
		match self {
			Expression::Take(..) | Expression::Wait(_) => true,
			Expression::Call { callee, .. } => match callee {
				Callee::Bind(_)
				| Callee::Capture(_)
				| Callee::String
				| Callee::Number
				| Callee::BigInt
				| Callee::AsIntN
				| Callee::AsUintN
				| Callee::IsArray
				| Callee::IsBytes
				| Callee::ToBytes
				| Callee::BytesToArray
				| Callee::FloatFunction(_)
				| Callee::Minimum
				| Callee::Maximum
				| Callee::Power
				| Callee::RoundToFloat32
				| Callee::FromCodePoint
				| Callee::Task(tasks::Helper::IsTask)
				| Callee::Observers(
					observers::Helper::Source
					| observers::Helper::Part
					| observers::Helper::Among
					| observers::Helper::Key
					| observers::Helper::IsObserver,
				) => false,
				Callee::Transform(operation) => grows_string(*operation),
				Callee::Helper { helper, .. } => {
					helper.checks_result()
						|| matches!(
							helper,
							Helper::Integer | Helper::BigPower | Helper::FilledBytes
						)
				}
				_ => true,
			},
			_ => false,
		}
	}

	/// Whether the expression is itself a call that can do more than compute its value or stop.
	pub fn runs_code(&self) -> bool {
		let computes = matches!(
			self,
			Expression::Call {
				callee: Callee::Helper { .. } | Callee::Transform(_),
				..
			}
		);
		self.is_seen_call() && !computes
	}

	/// The number of nested operations. A local or literal has depth zero.
	pub fn depth(&self) -> usize {
		match self {
			Self::Caught
			| Self::Place(_)
			| Self::Copy { .. }
			| Self::Gather { .. }
			| Self::Forward(_)
			| Self::Loan { .. }
			| Self::View { .. }
			| Self::Select(_)
			| Self::TagIdentifier(_)
			| Self::Layout(_)
			| Self::Integer(_)
			| Self::BigInt(_)
			| Self::Float64(_)
			| Self::Boolean(_)
			| Self::String(_)
			| Self::Undefined => 0,
			_ => {
				1 + self
					.operands()
					.into_iter()
					.map(Self::depth)
					.max()
					.unwrap_or(0)
			}
		}
	}
}

pub fn read_indices(place: &Place, found: &mut Vec<LocalId>) {
	for index in place.indices() {
		if let fa_ir::Operand::Place(index) = index {
			found.push(index.local);
		}
	}
}

impl Statement {
	pub fn try_catch(body: Vec<Statement>, error: LocalId, mut handler: Vec<Statement>) -> Self {
		handler.insert(
			0,
			Statement::Declare {
				local: error,
				value: Some(Expression::Caught),
			},
		);
		Statement::Try { body, handler }
	}

	/// Whether the statement reads or changes an observed place for the observers alone.
	pub fn is_observed(&self) -> bool {
		use observers::Helper::{Change, Read};
		let Statement::Expression(Expression::Call { callee, .. }) = self else {
			return false;
		};
		matches!(callee, Callee::Observers(Read | Change))
	}

	/// The expression of the statement itself, without those of its blocks.
	pub fn expression(&self) -> Option<&Expression> {
		match self {
			Statement::Declare { value, .. } | Statement::Return(value) => value.as_ref(),
			Statement::Assign { value, .. }
			| Statement::Expression(value)
			| Statement::Throw(value) => Some(value),
			Statement::If { condition, .. } | Statement::While { condition, .. } => Some(condition),
			Statement::Break(_)
			| Statement::Continue(_)
			| Statement::Try { .. }
			| Statement::ClearReference(_)
			| Statement::Resolve { .. }
			| Statement::Borrow { .. }
			| Statement::Drop { .. }
			| Statement::DeferChild { .. }
			| Statement::Finalize { .. }
			| Statement::Defer { .. }
			| Statement::DeferDrain
			| Statement::Live { .. } => None,
		}
	}

	pub fn expression_mut(&mut self) -> Option<&mut Expression> {
		match self {
			Statement::Declare { value, .. } | Statement::Return(value) => value.as_mut(),
			Statement::Assign { value, .. }
			| Statement::Expression(value)
			| Statement::Throw(value) => Some(value),
			Statement::If { condition, .. } | Statement::While { condition, .. } => Some(condition),
			Statement::Break(_)
			| Statement::Continue(_)
			| Statement::Try { .. }
			| Statement::ClearReference(_)
			| Statement::Resolve { .. }
			| Statement::Borrow { .. }
			| Statement::Drop { .. }
			| Statement::DeferChild { .. }
			| Statement::Finalize { .. }
			| Statement::Defer { .. }
			| Statement::DeferDrain
			| Statement::Live { .. } => None,
		}
	}

	pub fn blocks(&self) -> Vec<&Vec<Statement>> {
		match self {
			Statement::If {
				then_block,
				else_block,
				..
			} => vec![then_block, else_block],
			Statement::While { body, .. } => vec![body],
			Statement::Try { body, handler, .. } => vec![body, handler],
			_ => Vec::new(),
		}
	}

	pub fn blocks_mut(&mut self) -> Vec<&mut Vec<Statement>> {
		match self {
			Statement::If {
				then_block,
				else_block,
				..
			} => vec![then_block, else_block],
			Statement::While { body, .. } => vec![body],
			Statement::Try { body, handler, .. } => vec![body, handler],
			_ => Vec::new(),
		}
	}
}
