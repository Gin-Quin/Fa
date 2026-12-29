//! Branches: `do` blocks and `if` chains, as statements or as values, and the join of the
//! values of several ways.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{Block, ExpressionKind, Kind, Statement, Type, UnionSource};
use crate::codes;
use crate::facts::Facts;
use crate::intervals::Interval;
use crate::scopes::{Body, OffsetRule, gather};
use crate::statements;
use crate::syntax::{self, View};
use crate::values::{BlockValue, ConditionOf, Effects, Value, Wants, Way, known};

impl<'tree> Checker<'tree> {
	/// A `do` block, part of the body around it: its value is the value of its block, which
	/// gets what the place of the `do` wants.
	pub fn do_block(
		&mut self,
		body: &mut Body<'tree>,
		block: usize,
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let block = statements::block(self, body, block, wants)?;
		let wants_value = !matches!(wants, Wants::Discard | Wants::Any);
		if wants_value && block.effects.completes && block.value_type == Type::Void {
			self.error(
				codes::DO_WITHOUT_VALUE,
				"This `do` block gives no value: end it with the expression that gives it",
				span,
			);
			return None;
		}
		Some(block.into_scope(span))
	}
}

impl BlockValue {
	pub fn empty() -> Self {
		Self {
			block: Default::default(),
			value_type: Type::Void,
			interval: None,
			effects: Effects::NONE,
		}
	}

	pub fn prepend(&mut self, statement: Statement, effects: Effects) {
		self.block.statements.insert(0, statement);
		self.effects = effects.then(self.effects);
	}

	pub fn into_value(self, span: SourceSpan) -> Value {
		self.finish(span, ExpressionKind::Sequence)
	}

	/// The same, where the end of the block ends what it declares.
	pub fn into_scope(self, span: SourceSpan) -> Value {
		self.finish(span, ExpressionKind::Do)
	}

	fn finish(self, span: SourceSpan, expression: impl FnOnce(Block) -> ExpressionKind) -> Value {
		// like an `if`, a `do` that drops its value is a statement, whose own code warns
		let effects = Effects::effect(self.effects.breaks, self.effects.completes);
		let kind = expression(self.block);
		Value::new(kind, self.value_type, span).with(self.interval, effects)
	}
}

/// Both outcomes and the optional let in the matching block. The test returns
/// this in a box to keep both sets of facts off the stack of a nested match.
pub struct BranchTest {
	pub outcomes: (Option<Value>, Facts, Facts),
	pub binding: Option<statements::Binding>,
}

#[derive(Clone, Copy)]
pub enum ChainEnd {
	Open,
	Else(usize),
	/// The final test holds on every path that reaches it.
	Exhaustive,
}

impl<'tree> Checker<'tree> {
	/// An `if`, as a statement or as a value: `wants` says which. An `else if` chain is
	/// checked link by link, without recursion, but each link nests one level deeper.
	pub fn if_expression(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
	) -> Option<Value> {
		let mut links = Vec::new();
		let mut last_else = Some(index);
		while let Some(current) = last_else {
			let View::If {
				condition,
				then_body,
				else_body,
			} = syntax::view(self.tree, current)
			else {
				break;
			};
			links.push((current, condition, then_body));
			last_else = else_body;
		}
		let span = self.span(index);
		let end = last_else.map_or(ChainEnd::Open, ChainEnd::Else);
		self.nested(span, links.len().saturating_sub(1), |checker| {
			checker.if_chain(body, &links, end, wants, |checker, body, index| {
				Some(Box::new(BranchTest {
					outcomes: checker.condition(body, index, ConditionOf::If),
					binding: None,
				}))
			})
		})
	}

	/// Each link names its expression, test and block. The test supplies the facts
	/// of both paths, whether it is a written condition or a pattern.
	pub fn if_chain<Test: Copy>(
		&mut self,
		body: &mut Body<'tree>,
		links: &[(usize, Test, usize)],
		end: ChainEnd,
		wants: Wants,
		mut test: impl FnMut(&mut Self, &mut Body<'tree>, Test) -> Option<Box<BranchTest>>,
	) -> Option<Value> {
		let wants = wants.branch();
		let needs_else = matches!(wants.value(), Wants::Value | Wants::Type(_));
		let branch_wants = if matches!(end, ChainEnd::Open) && !needs_else && wants != Wants::Item {
			Wants::Discard
		} else {
			wants
		};
		let mut ends = None;
		let mut branches = Vec::with_capacity(links.len());
		for &(index, condition, then_body) in links {
			let BranchTest {
				outcomes: (condition, when_true, when_false),
				binding,
			} = *test(self, body, condition)?;
			if condition
				.as_ref()
				.is_some_and(|value| !value.effects.completes)
			{
				body.rejoin(ends);
				let terminal = condition?.into_block();
				return self.build_if(
					body,
					&links[..branches.len()],
					branches,
					Some(terminal),
					ChainEnd::Else(index),
					wants,
				);
			}
			body.facts = when_true;
			let then_branch = statements::branch(self, body, then_body, branch_wants, binding);
			gather(&mut ends, std::mem::replace(&mut body.facts, when_false));
			branches.push(condition.zip(then_branch));
		}
		let else_branch = match end {
			ChainEnd::Else(index) => statements::block(self, body, index, branch_wants),
			ChainEnd::Exhaustive => {
				body.facts.never_reached();
				None
			}
			ChainEnd::Open => None,
		};
		body.rejoin(ends);
		if needs_else && matches!(end, ChainEnd::Open) {
			let (last, _, _) = links.last()?;
			self.error(
				codes::IF_WITHOUT_ELSE,
				"An `if` used as a value needs an `else`, so that it always has a value",
				self.span(*last),
			);
			return None;
		}
		self.build_if(body, links, branches, else_branch, end, wants)
	}

	/// The `if` of a checked chain, built from its last link: the `if` of each link is the
	/// `else` block of the link before.
	fn build_if<Test>(
		&mut self,
		body: &mut Body<'tree>,
		links: &[(usize, Test, usize)],
		mut branches: Vec<Option<(Value, BlockValue)>>,
		else_branch: Option<BlockValue>,
		end: ChainEnd,
		wants: Wants,
	) -> Option<Value> {
		let (mut else_body, mut else_branch) = match end {
			ChainEnd::Open => (None, None),
			ChainEnd::Else(index) => (Some(index), Some(else_branch?)),
			ChainEnd::Exhaustive => {
				let (_, _, index) = *links.last()?;
				let (test, mut branch) = branches.pop()??;
				// A bound in an alternative can have effects even when the test always holds.
				if test.effects.has_effect {
					branch.prepend(Statement::Expression(test.expression), test.effects);
				}
				(Some(index), Some(branch))
			}
		};
		if branches.is_empty() {
			return Some(else_branch?.into_value(self.span(else_body?)));
		}
		let mut value: Option<Value> = None;
		for (&(index, _, then_body), branch) in links.iter().zip(branches).rev() {
			if let Some(inner) = value.take() {
				else_branch = Some(inner.into_block());
			}
			let (condition, mut then_branch) = branch?;
			let (value_type, interval) = match (&else_branch, else_body) {
				(Some(else_branch), Some(else_body)) => {
					let then_way = Way::of_branch(&then_branch, self.span(then_body));
					let else_way = Way::of_branch(else_branch, self.span(else_body));
					let joined = self.join(then_way, else_way, wants)?;
					(joined.value_type(), joined.interval)
				}
				_ => (Type::Void, None),
			};
			self.joined_block(body, &mut then_branch.block, value_type)?;
			if let Some(other) = &mut else_branch {
				self.joined_block(body, &mut other.block, value_type)?;
			}
			let else_effects = else_branch
				.as_ref()
				.map_or(Effects::NONE, |branch| branch.effects);
			let effects = then_branch.effects.either(else_effects);
			let kind = ExpressionKind::If {
				condition: Box::new(condition.expression),
				then_block: then_branch.block,
				else_block: else_branch.take().map(|branch| branch.block),
			};
			let span = self.span(index);
			value = Some(
				Value::new(kind, value_type, span).with(interval, condition.effects.then(effects)),
			);
			else_body = Some(index);
		}
		value
	}

	/// The type and the interval of the values of two ways, from those that complete: the
	/// branches of an `if`, or the `break`s of a `loop` one after the other.
	pub fn join(&mut self, first: Way, second: Way, wants: Wants) -> Option<Way> {
		let span = SourceSpan::new(first.span.start, second.span.end);
		let (value_type, interval) = match (first.value_type, second.value_type) {
			(Some(Type::Integer(_)), Some(Type::Integer(_)))
				if let Wants::Type(expected) = wants.value()
					&& self.types.multiple_integers(expected) =>
			{
				// Each arm was checked against the disjoint set. Its hull
				// alone might include values in one of the gaps.
				(Some(expected), None)
			}
			(Some(first_type), Some(second_type)) if first_type == second_type => {
				let interval = first.interval.zip(second.interval);
				(
					first.value_type,
					interval.map(|(first, second)| first.hull(second)),
				)
			}
			(_, None) => (first.value_type, first.interval),
			(None, _) => (second.value_type, second.interval),
			(Some(Type::Void), _) => return self.way_without_value(first.span),
			(_, Some(Type::Void)) => return self.way_without_value(second.span),
			(Some(left), Some(right)) => {
				let value_type = match wants.value() {
					Wants::Type(expected) => expected,
					_ => self.inferred_union(first, second, span)?,
				};
				let interval = if matches!(value_type, Type::Integer(_)) {
					let range = |way: Way, ty| match ty {
						Type::Union(_) if let Some(number) = self.types.integer_hull(ty) => {
							Interval::of(number)
						}
						_ => known(way.interval, ty),
					};
					Some(range(first, left).hull(range(second, right)))
				} else {
					None
				};
				(Some(value_type), interval)
			}
		};
		Some(Way {
			value_type,
			interval: value_type.and(interval),
			is_literal: first.is_literal && second.is_literal,
			span,
		})
	}

	/// An integer literal adapts to the integer alternative of the other way.
	fn inferred_union(&mut self, first: Way, second: Way, span: SourceSpan) -> Option<Type> {
		for (way, other) in [(first, second), (second, first)] {
			if way.is_literal
				&& matches!(way.value_type(), Type::Integer(_))
				&& let Some(Type::Integer(integer)) =
					self.types.alternative(other.value_type(), Kind::Number)
			{
				let interval = known(way.interval, way.value_type());
				if self.types.multiple_integers(other.value_type()) {
					return self
						.fits_union(way.span, true, interval, other.value_type())
						.then_some(other.value_type());
				}
				return self
					.fits(way.span, true, interval, integer, OffsetRule::Checked)
					.then_some(other.value_type());
			}
		}
		self.union(
			[first.value_type(), second.value_type()],
			UnionSource::Join,
			span,
		)
	}

	fn way_without_value(&mut self, span: SourceSpan) -> Option<Way> {
		self.error(
			codes::BRANCH_WITHOUT_VALUE,
			"This branch gives no value, but the other one does: end it with a value",
			span,
		);
		None
	}
}
