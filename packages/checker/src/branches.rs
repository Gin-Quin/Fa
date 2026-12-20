//! Branches: `do` blocks and `if` chains, as statements or as values, and the join of the
//! values of several ways.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ExpressionKind, IntegerType, Statement, Type};
use crate::codes;
use crate::facts::Facts;
use crate::intervals::Interval;
use crate::scopes::{Body, OffsetRule, gather};
use crate::statements;
use crate::syntax::{self, View, later};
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
		Some(block.into_value(span))
	}
}

impl BlockValue {
	pub fn prepend(&mut self, statement: Statement, effects: Effects) {
		self.block.statements.insert(0, statement);
		self.effects = effects.then(self.effects);
	}

	pub fn into_value(self, span: SourceSpan) -> Value {
		// like an `if`, a `do` that drops its value is a statement, whose own code warns
		let effects = Effects::effect(self.effects.breaks, self.effects.completes);
		let kind = ExpressionKind::Do(self.block);
		Value::new(kind, self.value_type, span).with(self.interval, effects)
	}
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
				checker.condition(body, index, ConditionOf::If)
			})
		})
	}

	/// Each link names its expression, test and block. The test supplies the facts
	/// of both paths, whether it is a written condition or a pattern.
	pub fn if_chain(
		&mut self,
		body: &mut Body<'tree>,
		links: &[(usize, usize, usize)],
		end: ChainEnd,
		wants: Wants,
		mut test: impl FnMut(&mut Self, &mut Body<'tree>, usize) -> (Option<Value>, Facts, Facts),
	) -> Option<Value> {
		// an `if` is never an intermediate result: its value has a type
		let wants = match wants {
			Wants::Operand => Wants::Value,
			wants => wants,
		};
		let needs_else = matches!(wants.value(), Wants::Value | Wants::Type(_));
		let branch_wants = if matches!(end, ChainEnd::Open) && !needs_else {
			Wants::Discard
		} else {
			wants
		};
		let mut ends = None;
		let mut branches = Vec::with_capacity(links.len());
		for &(_, condition, then_body) in links {
			let (condition, when_true, when_false) = test(self, body, condition);
			body.facts = when_true;
			let then_branch = statements::block(self, body, then_body, branch_wants);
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
		self.build_if(links, branches, else_branch, end, wants)
	}

	/// The `if` of a checked chain, built from its last link: the `if` of each link is the
	/// `else` block of the link before.
	fn build_if(
		&mut self,
		links: &[(usize, usize, usize)],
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
			let (condition, then_branch) = branch?;
			let (value_type, interval) = match (&else_branch, else_body) {
				(Some(else_branch), Some(else_body)) => {
					let then_way = Way::of_branch(&then_branch, self.span(then_body));
					let else_way = Way::of_branch(else_branch, self.span(else_body));
					let joined = self.join(then_way, else_way, wants)?;
					(joined.value_type(), joined.interval)
				}
				_ => (Type::Void, None),
			};
			let else_effects = else_branch.as_ref().map(|branch| branch.effects);
			let effects = Effects::effect(
				then_branch.effects.breaks || else_effects.is_some_and(|effects| effects.breaks),
				then_branch.effects.completes
					|| else_effects.is_none_or(|effects| effects.completes),
			);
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
			(Some(Type::Integer(first_type)), Some(Type::Integer(second_type))) => {
				let ways = [(first, second_type), (second, first_type)];
				let integer = self.join_integers(ways, wants, span)?;
				let interval = known(first.interval, Type::Integer(first_type))
					.hull(known(second.interval, Type::Integer(second_type)));
				(Some(Type::Integer(integer)), Some(interval))
			}
			// the optional of what the other values give together, whose presence is unknown: a
			// way that is an optional of known presence is read as its inner type or `None`
			(Some(first_type), Some(second_type))
				if first_type.may_be_none() || second_type.may_be_none() =>
			{
				let value_type = match wants.value() {
					// each way went where the optional is expected
					Wants::Type(expected) if expected.may_be_none() => expected,
					_ => {
						let first = Way {
							value_type: self.without_none(first_type),
							..first
						};
						let second = Way {
							value_type: self.without_none(second_type),
							..second
						};
						let joined = self.join(first, second, wants)?;
						self.optional(joined.value_type())
					}
				};
				(Some(value_type), None)
			}
			(Some(first), Some(second)) => {
				let value_type = match self.wanted(wants) {
					Wants::Type(expected) => expected,
					_ => self.accepting_type(first, second).or_else(|| {
						self.later(later("a union of two types", 1), span);
						None
					})?,
				};
				(Some(value_type), None)
			}
		};
		Some(Way {
			value_type,
			interval: value_type.and(interval),
			is_literal: first.is_literal && second.is_literal,
			span,
		})
	}

	/// The type of two ways that give two integer types: the type expected, or else the type of
	/// the way that is not a literal, which the literal must fit. Each way comes with the type of
	/// the other one.
	fn join_integers(
		&mut self,
		ways: [(Way, IntegerType); 2],
		wants: Wants,
		span: SourceSpan,
	) -> Option<IntegerType> {
		if let Wants::Type(Type::Integer(expected)) = self.wanted(wants) {
			return Some(expected);
		}
		for (way, other) in ways {
			if way.is_literal {
				let interval = known(way.interval, way.value_type());
				let fits = self.fits(way.span, true, interval, other, OffsetRule::Checked);
				return fits.then_some(other);
			}
		}
		let [(_, second), (_, first)] = ways;
		if Interval::of(first).is_disjoint(Interval::of(second)) {
			self.later(later("a union of two types", 1), span);
		} else {
			let message = format!(
				"The values are {} and {}, whose ranges overlap: write the type of the value",
				self.describe(Type::Integer(first)),
				self.describe(Type::Integer(second))
			);
			self.error(codes::OVERLAPPING_BRANCHES, message, span);
		}
		None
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
