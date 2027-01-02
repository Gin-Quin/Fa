//! What checking an expression gives: its value, with its interval, its condition and its
//! effects, a block as a value, one way to a joined value, and what the place of an expression
//! wants of it.

use std::rc::Rc;

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	Block, Category, Expression, ExpressionKind, FloatFunction, Integer, IntegerBase, LocalId,
	ObjectPart, Statement, Type, Types, UnionId,
};
use crate::facts::{Condition, Facts, Origin, Side};
use crate::intervals::Interval;
use crate::object_unions::Discriminant;
use crate::relations::ManySide;
use crate::scopes::Body;

/// What running some code may do: have an effect, reach a `break` of the innermost loop
/// around it, and complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effects {
	pub has_effect: bool,
	pub breaks: bool,
	pub completes: bool,
}

impl Effects {
	pub const NONE: Effects = Effects {
		has_effect: false,
		breaks: false,
		completes: true,
	};

	/// Code that has an effect, may reach a `break`, and may complete.
	pub const fn effect(breaks: bool, completes: bool) -> Effects {
		Effects {
			has_effect: true,
			breaks,
			completes,
		}
	}

	/// A branch completes if either way completes, and likewise for a `break`.
	pub fn either(self, other: Effects) -> Effects {
		Effects::effect(
			self.breaks || other.breaks,
			self.completes || other.completes,
		)
	}

	/// A path that can be skipped entirely.
	pub fn optional(self) -> Effects {
		Effects {
			completes: true,
			..self
		}
	}

	/// The effects of two pieces of code run one after the other.
	pub fn then(self, next: Effects) -> Effects {
		Effects {
			has_effect: self.has_effect || next.has_effect,
			breaks: self.breaks || next.breaks,
			completes: self.completes && next.completes,
		}
	}
}

/// What a call gives the facts in addition to its type.
pub enum CallFact {
	Result(Option<Side>),
	Predicate(Condition),
}

/// A checked expression, with its effects and what the facts need of it.
#[derive(Clone)]
pub struct Value {
	/// What was known of the scalar fields and sizes of a record when it was converted.
	pub(crate) converted: Vec<(Vec<String>, Type, Side)>,
	/// The owner and the type of the place from which a conversion built this value.
	pub(crate) stored: Option<(LocalId, Type)>,
	/// Only an unsuffixed literal can adapt to BigInt. A constant such as
	/// `Int64.maxValue` retains its type even when its value is known.
	pub integer_literal: bool,
	pub expression: Expression,
	/// When a read leaves a smaller union, tests still address the original positions.
	pub narrowed_from: Option<Box<(UnionId, Side)>>,
	/// The immutable owner captured when reading a literal field.
	pub discriminant: Option<Box<Discriminant>>,
	/// An integer payload is separate from the position of its alternative.
	pub integer_payload: Option<Box<Side>>,
	/// The interval of an integer, Boolean, collection length or union position. `None` means the range of its type.
	pub interval: Option<Interval>,
	/// The immutable value and exact offset, when known.
	pub origin: Option<Origin>,
	/// For a predicate call, comparison, `not`, `and` or `or`, what it says when it is true.
	pub condition: Option<Condition>,
	/// The side of a relation that this set of links stands for.
	pub(crate) side: Option<Rc<ManySide>>,
	pub effects: Effects,
}

impl Value {
	pub fn integer_literal(value: Integer, value_type: Type, span: SourceSpan) -> Self {
		Value {
			integer_literal: true,
			..Self::integer(value, value_type, span)
		}
	}

	pub fn integer(value: Integer, value_type: Type, span: SourceSpan) -> Self {
		Value::new(ExpressionKind::Integer(value), value_type, span)
			.with(Some(Interval::exact(value)), Effects::NONE)
	}

	pub fn boolean(value: bool, span: SourceSpan) -> Self {
		let interval = Interval::exact(i128::from(value));
		Value::new(ExpressionKind::Boolean(value), Type::Boolean, span)
			.with(Some(interval), Effects::NONE)
	}

	/// A float constant of the float type `float`, which holds the value exactly.
	pub fn float(value: f64, float: Type, span: SourceSpan) -> Self {
		Value::new(ExpressionKind::Float(value.to_bits()), float, span)
	}

	/// A literal, including a minus parsed as a unary operation.
	pub fn literal_float(&self) -> Option<f64> {
		match &self.expression.kind {
			ExpressionKind::Float(bits) => Some(f64::from_bits(*bits)),
			ExpressionKind::Negate { operand, .. }
				if let ExpressionKind::Float(bits) = operand.kind =>
			{
				Some(-f64::from_bits(bits))
			}
			_ => None,
		}
	}

	/// A literal or its immutable copy. Infinity and NaN are named constants.
	pub fn known_float(&self, body: Option<&Body>) -> Option<f64> {
		match self.expression.kind {
			ExpressionKind::Local(local) => body?.local(local)?.literal_float,
			_ => self.literal_float().filter(|value| value.is_finite()),
		}
	}

	pub fn float_method(self, function: FloatFunction, span: SourceSpan) -> Self {
		let result = match function {
			FloatFunction::IsNan | FloatFunction::IsFinite => Type::Boolean,
			_ => self.value_type(),
		};
		let kind = ExpressionKind::FloatFunction {
			function,
			operand: Box::new(self.expression),
		};
		Value::new(kind, result, span).with(None, self.effects)
	}

	/// Explicit conversion to the float type `float`, also used for both operands of integer
	/// division.
	pub fn into_float(self, float: Type) -> Self {
		if self.value_type() == float {
			return self;
		}
		let span = self.span();
		let kind = ExpressionKind::ToFloat(Box::new(self.expression));
		Value::new(kind, float, span).with(None, self.effects)
	}

	pub fn new(kind: ExpressionKind, value_type: Type, span: SourceSpan) -> Self {
		Value {
			integer_literal: false,
			converted: Vec::new(),
			stored: None,
			narrowed_from: None,
			discriminant: None,
			integer_payload: None,
			expression: Expression {
				kind,
				value_type,
				span,
			},
			interval: None,
			origin: None,
			condition: None,
			side: None,
			effects: Effects::NONE,
		}
	}

	pub fn holds(&self, checker: &Checker, union: UnionId, item: Type) -> Condition {
		let (source, side) = self
			.narrowed_from
			.as_deref()
			.copied()
			.unwrap_or((union, self.side()));
		if let Some(discriminant) = &self.discriminant
			&& let Some(condition) = discriminant.holds(checker, item)
		{
			return condition;
		}
		side.at_position(checker.position(source, item))
	}

	/// The value as a side of a bound.
	pub fn side(&self) -> Side {
		Side {
			interval: known(self.interval, self.value_type()),
			origin: self.origin,
		}
	}

	/// The value as a side that the facts keep in a place of type `place`: a local, a parameter,
	/// a returned value. A condition is the side of its remembered test (design/checker.md,
	/// section 5.9), and a union place keeps the position of the alternative.
	pub fn saved(&self, checker: &Checker, facts: &mut Facts, place: Type) -> Side {
		match (place, &self.condition) {
			(Type::Union(union), _) => self.position_in(checker, union),
			(Type::Integer(_), _) if matches!(self.value_type(), Type::Union(_)) => {
				self.numeric_side(&checker.types)
			}
			(Type::Float, _) if self.value_type() != Type::Float => {
				Side::within(Interval::exact(0))
			}
			(Type::String, _) if self.value_type() != Type::String => {
				Side::within(checker.printed_length(self))
			}
			_ if checker.is_range(place) => checker.start_presence(self),
			(_, Some(condition)) => facts.test(condition),
			_ => self.side(),
		}
	}

	/// A read of the whole union in a place where a test left fewer alternatives.
	pub(crate) fn widened(self, checker: &Checker, union: UnionId) -> Self {
		let side = match self.narrowed_from.as_deref() {
			Some(&(original, side)) if original == union => side,
			_ => self.position_in(checker, union),
		};
		let span = self.span();
		let mut whole = Self::new(self.expression.kind, Type::Union(union), span)
			.with(Some(side.interval), self.effects);
		whole.origin = side.origin;
		whole
	}

	/// A conversion can move every possible position by the same distance, so a test of the
	/// original still narrows the copy. Otherwise only the interval carries over.
	fn position_in(&self, checker: &Checker, union: UnionId) -> Side {
		if let Type::Integer(source) = self.value_type() {
			let mixed = checker.types.both_integer_kinds(Type::Union(union));
			let range = self.side().interval;
			let positions = checker
				.types
				.alternatives(union)
				.iter()
				.enumerate()
				.filter_map(|(position, item)| {
					let Type::Integer(integer) = item else {
						return None;
					};
					let compatible = !mixed || source.base.is_wide() == integer.base.is_wide();
					(compatible && !Interval::of(*integer).is_disjoint(range))
						.then(|| Interval::exact(position as i128))
				});
			if let Some(range) = positions.reduce(Interval::hull) {
				return Side::within(range);
			}
		}
		let Type::Union(given) = self.value_type() else {
			return Side::within(Interval::exact(checker.position(union, self.value_type())));
		};
		let (source, side) =
			(self.narrowed_from.as_deref().copied()).unwrap_or((given, self.side()));
		let items = checker.types.alternatives(given);
		let positions = items.iter().map(|&item| checker.position(union, item));
		let mut moves = (items.iter().zip(positions.clone()))
			.map(|(&item, position)| position - checker.position(source, item));
		let distance = moves.next().unwrap();
		let moved = side.plus(distance);
		if moves.all(|other| other == distance)
			&& Interval::of_type(Type::Union(union)).is_some_and(|all| all.contains(moved.interval))
		{
			moved
		} else {
			let intervals = positions.map(Interval::exact);
			Side::within(intervals.reduce(Interval::hull).unwrap())
		}
	}

	/// A predicate has only the effects of its arguments. A call of a function of type `Never`
	/// never completes.
	pub fn called(mut self, fact: CallFact, arguments: Effects) -> Self {
		match fact {
			CallFact::Predicate(condition) => {
				self.effects = arguments;
				self.condition = Some(condition);
			}
			CallFact::Result(side) => {
				let completes = self.value_type() != Type::Never;
				self.effects = arguments.then(Effects::effect(false, completes));
				if let Some(side) = side {
					self.interval = Some(side.interval);
					self.origin = side.origin;
				}
			}
		}
		self
	}

	/// What a `Boolean` says when it is true: its own condition, or else that it is 1.
	pub fn condition(&self) -> Condition {
		let own = self.condition.clone();
		own.unwrap_or_else(|| Condition::holds(self.side()))
	}

	/// The exact value of this side, when known.
	pub fn constant(&self) -> Option<Integer> {
		self.interval
			.filter(|interval| interval.minimum == interval.maximum)
			.map(|interval| interval.minimum)
	}

	pub fn offset_by(&self, constant: Option<Integer>) -> Option<Origin> {
		Some(self.origin?.plus(constant?))
	}

	pub fn with(mut self, interval: Option<Interval>, effects: Effects) -> Self {
		self.interval = interval;
		self.effects = effects;
		self
	}

	/// A construction can copy ordinary items. For structures, transfer
	/// the entire input once before iterating over its elements.
	pub(crate) fn stored_collection(self, types: &Types) -> Self {
		if types
			.collection_item(self.value_type())
			.is_some_and(|ty| types.ownership(ty) == Category::Structure)
		{
			self.store_items()
		} else {
			self.copied()
		}
	}

	/// Filter, spreads and projections into new collections iterate over
	/// the source once. Only retained structural items need its ownership.
	pub(crate) fn giving_items(self, types: &Types, item: Type) -> Self {
		if types.ownership(item) == Category::Structure {
			self.store_items()
		} else {
			self
		}
	}

	/// A generated traversal can select its items individually once the
	/// enclosing store accounts for their source. A unique item must still
	/// report an attempted duplication, including on an empty loop.
	pub(crate) fn stored_item(self, types: &Types) -> Self {
		if types.ownership(self.value_type()) == Category::Ordinary {
			self
		} else {
			self.copied()
		}
	}

	fn store_items(mut self) -> Self {
		self.expression = Expression {
			value_type: self.value_type(),
			span: self.span(),
			kind: ExpressionKind::StoreItems(Box::new(self.expression)),
		};
		self
	}

	/// The source of a `copy`, and whether there is one.
	pub(crate) fn copy_source(mut self) -> (Self, bool) {
		match self.expression.kind {
			ExpressionKind::Copy(source) => {
				self.expression = *source;
				(self, true)
			}
			_ => (self, false),
		}
	}

	/// A part read from the source of a `copy`.
	pub(crate) fn copied_if(self, copies: bool, types: &Types) -> Self {
		if copies {
			self.stored_item(types)
		} else {
			self
		}
	}

	/// A storage operation that already has permission to copy its input.
	pub fn copied(mut self) -> Self {
		self.expression = Expression {
			value_type: self.value_type(),
			span: self.span(),
			kind: ExpressionKind::Copy(Box::new(self.expression)),
		};
		self
	}

	/// The value of a folded chain, which covers the whole chain, parentheses included.
	pub fn at(mut self, span: SourceSpan) -> Self {
		self.expression.span = span;
		self
	}

	pub fn value_type(&self) -> Type {
		self.expression.value_type
	}

	pub fn span(&self) -> SourceSpan {
		self.expression.span
	}

	/// An operation cut short by an operand. Running it means evaluating the prefix,
	/// including the operand that leaves, with no store or operation afterwards.
	pub fn stopped(statements: Vec<Statement>, effects: Effects, span: SourceSpan) -> Self {
		debug_assert!(!effects.completes);
		let kind = ExpressionKind::Sequence(Block {
			statements,
			result: None,
		});
		Value::new(kind, Type::Never, span).with(None, effects)
	}

	pub fn after(self, first: Value) -> Self {
		let span = SourceSpan::new(first.span().start, self.span().end);
		Self::stopped(
			vec![
				Statement::Expression(first.expression),
				Statement::Expression(self.expression),
			],
			first.effects.then(self.effects),
			span,
		)
	}

	pub fn stopped_operands(
		expressions: impl IntoIterator<Item = Expression>,
		effects: Effects,
		span: SourceSpan,
	) -> Self {
		let prefix = expressions.into_iter().map(Statement::Expression);
		Self::stopped(prefix.collect(), effects, span)
	}

	pub fn stopped_object(parts: Vec<ObjectPart>, effects: Effects, span: SourceSpan) -> Self {
		let expressions = parts.into_iter().map(|part| match part {
			ObjectPart::Value(_, value)
			| ObjectPart::ConfigurationDefault(_, value)
			| ObjectPart::Spread { source: value, .. } => value,
		});
		Self::stopped_operands(expressions, effects, span)
	}

	pub fn into_statement(self) -> (Statement, Effects) {
		(Statement::Expression(self.expression), self.effects)
	}

	/// The block made of this expression alone.
	pub fn into_block(self) -> BlockValue {
		let has_value = self.effects.completes && self.value_type() != Type::Void;
		let value_type = if has_value {
			self.value_type()
		} else {
			Type::Void
		};
		let block = if has_value {
			Block {
				statements: Vec::new(),
				result: Some(Box::new(self.expression)),
			}
		} else {
			Block {
				statements: vec![Statement::Expression(self.expression)],
				result: None,
			}
		};
		BlockValue {
			block,
			value_type,
			interval: self.interval,
			effects: self.effects,
		}
	}
}

impl Side {
	/// The same test for a comparison, a fallback and a narrowed read.
	pub fn at_position(self, position: impl Into<Integer>) -> Condition {
		Condition::equal(self, Side::within(Interval::exact(position)))
	}

	pub fn may_equal(self, facts: &Facts, number: Integer) -> bool {
		self.interval.contains(Interval::exact(number)) && facts.may_equal(self, number)
	}

	/// A remembered test can exclude a position inside the interval.
	pub fn possible_positions(self, facts: &Facts) -> impl Iterator<Item = usize> {
		(self.interval.minimum.as_i128()..=self.interval.maximum.as_i128())
			.filter(move |&position| self.may_equal(facts, position.into()))
			.map(|position| position as usize)
	}
}

/// A checked block: its value is its result, `Void` when it has none.
pub struct BlockValue {
	pub block: Block,
	pub value_type: Type,
	pub interval: Option<Interval>,
	pub effects: Effects,
}

impl BlockValue {
	/// Adds a statement that acts, and completes.
	pub(crate) fn push(&mut self, statement: Statement) {
		self.effects = self.effects.then(Effects::effect(false, true));
		self.block.statements.push(statement);
	}
}

/// What a join reads of one way to a value: a branch of an `if`, the value of a `break`.
#[derive(Clone, Copy)]
pub struct Way {
	/// `None` for a way that never completes: it adds nothing.
	pub value_type: Option<Type>,
	pub interval: Option<Interval>,
	/// A literal, or an `if` whose values are: it adapts to the other ways.
	pub is_literal: bool,
	pub span: SourceSpan,
}

impl Way {
	pub fn of_branch(branch: &BlockValue, span: SourceSpan) -> Way {
		Way {
			value_type: branch.effects.completes.then_some(branch.value_type),
			interval: branch.interval,
			is_literal: branch.block.result.as_deref().is_none_or(is_literal),
			span,
		}
	}

	pub fn of_value(value: &Value) -> Way {
		Way {
			value_type: value.effects.completes.then_some(value.value_type()),
			interval: value.interval,
			is_literal: is_literal(&value.expression),
			span: value.span(),
		}
	}

	pub fn value_type(&self) -> Type {
		self.value_type.unwrap_or(Type::Void)
	}

	pub fn interval(&self) -> Option<Interval> {
		self.interval
	}
}

/// What the place of an expression does with its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wants {
	/// A statement: the value is dropped, to no place of its own; an `if` needs no `else`.
	Discard,
	/// The body of a function whose result is inferred: any value, or none.
	Any,
	/// A value of any type.
	Value,
	/// A call used directly by `use` or `reuse` may return a designation.
	Reference,
	/// A value of any type that goes to no place of its own: an operator computes with it, or it
	/// is printed or written in a template. Arithmetic there is an intermediate result, checked
	/// against `Integer` only.
	Operand,
	/// A numeric operand can adapt to a wide destination or its other operand.
	NumericOperand(Option<IntegerBase>),
	/// A number that a function gives to code which only reads it, like the order of two items.
	/// It is exact like an operand, in each branch too.
	Number,
	/// An item of the list literal around this code, or none: the code adds it to the list.
	Item,
	/// A constructor supplies a type for list literals in its source.
	/// A stored inline array keeps its capacity until the copy.
	ArraySource(Type),
	/// A value of this type.
	Type(Type),
	/// A value of this type that `copy` duplicates: its source keeps its parts.
	Copy(Type),
	/// A value of this type that the function returns: each value that an `if` does not hand
	/// to its arms proves the guarantees of the function.
	Result(Type),
}

impl Wants {
	/// The value of a branch has a type even when used as an intermediate result.
	pub fn branch(self) -> Wants {
		match self {
			Wants::Operand | Wants::NumericOperand(_) => Wants::Value,
			wants => wants,
		}
	}

	/// What the place wants of a value, besides the guarantees.
	pub fn value(self) -> Wants {
		match self {
			Wants::Result(expected) | Wants::Copy(expected) => Wants::Type(expected),
			wants => wants,
		}
	}
}

/// Where the condition appears, for the advice when the facts decide it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConditionOf {
	If,
	When,
	While,
	Assert,
	Where,
	Ensures,
}

/// The interval of an integer or a `Boolean`: the one known, or else the range of its type.
pub fn known(interval: Option<Interval>, value_type: Type) -> Interval {
	interval
		.or(Interval::of_type(value_type))
		.unwrap_or(Interval::exact(0))
}

/// Whether every result is an integer literal and can adapt in a join.
fn is_literal(expression: &Expression) -> bool {
	match &expression.kind {
		ExpressionKind::Integer(_) => true,
		ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => {
			block.result.as_deref().is_some_and(is_literal)
		}
		ExpressionKind::Catch { body, handler, .. } => [body, handler]
			.into_iter()
			.all(|block| block.result.as_deref().is_none_or(is_literal)),
		ExpressionKind::If {
			then_block,
			else_block,
			..
		} => std::iter::once(then_block)
			.chain(else_block)
			.all(|block| block.result.as_deref().is_none_or(is_literal)),
		_ => false,
	}
}

#[cfg(test)]
mod tests {
	use super::{Facts, Interval};

	#[test]
	fn a_remembered_test_can_exclude_a_middle_position() {
		let mut facts = Facts::new();
		let side = facts.new_value(Interval {
			minimum: 0.into(),
			maximum: 2.into(),
		});
		let (_, remaining) = facts.outcomes(&side.at_position(1));
		assert_eq!(remaining.resolve(side).interval, side.interval);
		assert!(side.possible_positions(&remaining).eq([0, 2]));
	}
}
