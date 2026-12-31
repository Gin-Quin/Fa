//! Integer types limited by a condition on their values, like `Integer where self is in 1..=12`.
//! The condition stands for a set of integers known where the type is read: the type is then one
//! range, or a union of separate ranges, and nothing is left of the condition at run time.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ComparisonOperator, IntegerBase, IntegerType, Target, Type};
use crate::codes;
use crate::constants::{Constant, ConstantError};
use crate::integer_set::IntegerSet;
use crate::intervals::Interval;
use crate::syntax::{self, LogicOperator, View};

/// What a condition limits, and whether one of its constants comes from a generic parameter.
struct Limited {
	base: IntegerBase,
	whole: Interval,
	is_generic: bool,
}

impl<'tree> Checker<'tree> {
	/// `base where condition`. A condition with a generic parameter can leave no value.
	pub(crate) fn refinement(&mut self, base: usize, condition: usize) -> Option<Type> {
		let ty = self.written_type(base, false)?;
		if ty == Type::Never {
			return Some(ty);
		}
		let integers: Vec<_> = self.types.integers(ty).collect();
		let Some(first) = integers.first().filter(|first| {
			self.types.only_integers(ty) && integers.iter().all(|other| other.base == first.base)
		}) else {
			let message = format!(
				"A condition limits one integer type, and this is {}. Inside another type, write the limited one in parentheses, like `(Integer where self >= 0)?`",
				self.describe(ty)
			);
			self.error(codes::INVALID_RANGE, message, self.span(base));
			return None;
		};
		let mut limited = Limited {
			base: first.base,
			whole: Interval::of(first.base.whole(self.target)),
			is_generic: false,
		};
		let accepted = self.accepted_integers(&mut limited, condition)?;
		let ranges = integers.iter().map(|integer| Interval::of(*integer));
		let ranges = IntegerSet::from_intervals(ranges).intersection(&accepted);
		if ranges.is_empty() && !limited.is_generic {
			let message = format!("No {} meets this condition", self.type_name(ty));
			self.error(codes::INVALID_RANGE, message, self.span(condition));
			return None;
		}
		let ranges = ranges.into_intervals().map(|range| {
			Type::Integer(IntegerType {
				base: limited.base,
				minimum: range.minimum,
				maximum: range.maximum,
			})
		});
		Some(self.types.union(ranges))
	}

	/// The integers of the base type that meet the condition.
	fn accepted_integers(&mut self, limited: &mut Limited, condition: usize) -> Option<IntegerSet> {
		let span = self.span(condition);
		self.nested(span, 1, |checker| {
			let whole = limited.whole;
			match syntax::view(checker.tree, condition) {
				View::Not(inner) => {
					let accepted = checker.accepted_integers(limited, inner)?;
					Some(accepted.complement(whole))
				}
				View::Logic { operator, operands } => {
					let sets = operands
						.iter()
						.map(|&operand| checker.accepted_integers(limited, operand))
						.collect::<Option<Vec<_>>>()?;
					Some(match operator {
						LogicOperator::And => sets
							.iter()
							.fold(IntegerSet::new(whole), |all, set| all.intersection(set)),
						LogicOperator::Or => IntegerSet::from_intervals(
							sets.into_iter().flat_map(IntegerSet::into_intervals),
						),
					})
				}
				View::Comparison {
					operands,
					operators,
				} => {
					let mut accepted = IntegerSet::new(whole);
					for (pair, operator) in operands.windows(2).zip(operators) {
						let link = checker.compared_with_self(limited, pair, operator, span)?;
						accepted = accepted.intersection(&link);
					}
					Some(accepted)
				}
				View::Is {
					value,
					pattern,
					negated,
				} if checker.is_self(value) => {
					if checker.tree.has_range(pattern) {
						checker.range_without_in(value, pattern, negated);
						return None;
					}
					checker.matched_by_self(limited, pattern, negated)
				}
				View::IsIn {
					value,
					collection,
					negated,
				} if checker.is_self(value) && checker.tree.has_range(collection) => {
					checker.matched_by_self(limited, collection, negated)
				}
				_ => checker.unknown_condition(span),
			}
		})
	}

	fn is_self(&self, index: usize) -> bool {
		syntax::identifier(self.tree, syntax::ungrouped(self.tree, index))
			.is_some_and(|name| self.text(name) == "self")
	}

	fn unknown_condition<T>(&mut self, span: SourceSpan) -> Option<T> {
		self.error(
			codes::INVALID_RANGE,
			"The condition of a type compares `self` with constant integers, like `self >= 0`, `self != 0` or `self is in 1..=12`, joined with `and`, `or` and `not`",
			span,
		);
		None
	}

	/// One link of a comparison: `self` on one side, a constant on the other.
	fn compared_with_self(
		&mut self,
		limited: &mut Limited,
		pair: &[usize],
		operator: ComparisonOperator,
		span: SourceSpan,
	) -> Option<IntegerSet> {
		use ComparisonOperator::*;
		let whole = limited.whole;
		let (constant, self_first) = match *pair {
			[left, right] if self.is_self(left) && !self.is_self(right) => (right, true),
			[left, right] if self.is_self(right) && !self.is_self(left) => (left, false),
			_ => return self.unknown_condition(span),
		};
		let is_strict = matches!(operator, Less | Greater);
		let is_upper = match operator {
			Equal | NotEqual => {
				let value = self.limit(limited, constant, whole)?.value;
				let equal = IntegerSet::new(Interval::exact(value));
				return Some(match operator {
					Equal => equal,
					_ => equal.complement(whole),
				});
			}
			Less | LessOrEqual => self_first,
			Greater | GreaterOrEqual => !self_first,
		};
		let range = match is_upper {
			true => self.up_to(limited, constant, is_strict)?.1,
			false => {
				let past = Interval {
					minimum: whole.minimum - i128::from(is_strict),
					..whole
				};
				let value = self.limit(limited, constant, past)?.value;
				Interval {
					minimum: value + i128::from(is_strict),
					..whole
				}
			}
		};
		Some(IntegerSet::from_intervals([range]))
	}

	/// The integers up to a constant, which can be one past the end of the type when it is
	/// itself left out.
	fn up_to(
		&mut self,
		limited: &mut Limited,
		constant: usize,
		is_strict: bool,
	) -> Option<(bool, Interval)> {
		let whole = limited.whole;
		let past = Interval {
			maximum: whole.maximum + i128::from(is_strict),
			..whole
		};
		let end = self.limit(limited, constant, past)?;
		let range = Interval {
			maximum: end.value - i128::from(is_strict),
			..whole
		};
		Some((end.from_parameter, range))
	}

	/// The integers that a pattern accepts: a constant, a range, or several of them.
	fn matched_by_self(
		&mut self,
		limited: &mut Limited,
		pattern: usize,
		negated: bool,
	) -> Option<IntegerSet> {
		let mut ranges = Vec::new();
		for alternative in self.tree.alternatives(pattern) {
			let Some(range) = syntax::range(self.tree, alternative) else {
				let value = self.limit(limited, alternative, limited.whole)?.value;
				ranges.push(Interval::exact(value));
				continue;
			};
			let mut is_generic = false;
			let mut matched = limited.whole;
			if let Some(end) = range.end {
				(is_generic, matched) = self.up_to(limited, end, !range.inclusive)?;
			}
			if let Some(start) = range.start {
				let start = self.limit(limited, start, limited.whole)?;
				is_generic |= start.from_parameter;
				matched.minimum = start.value;
			}
			if matched.minimum > matched.maximum && !is_generic {
				let message = format!("The range `{}` is empty", self.tree.text(alternative));
				self.error(codes::INVALID_RANGE, message, range.span);
				return None;
			}
			ranges.push(matched);
		}
		let accepted = IntegerSet::from_intervals(ranges);
		Some(match negated {
			true => accepted.complement(limited.whole),
			false => accepted,
		})
	}

	/// A constant compared with `self`, among those that the type allows there.
	fn limit(
		&mut self,
		limited: &mut Limited,
		index: usize,
		allowed: Interval,
	) -> Option<Constant> {
		let span = self.span(index);
		let constant = match self.constant_expression(index, limited.base) {
			Ok(constant) => constant,
			Err(ConstantError::Reported) => return None,
			Err(ConstantError::Invalid) => {
				self.error(
					codes::INVALID_RANGE,
					"The condition of a type compares `self` with constant integers: this value is not one",
					span,
				);
				return None;
			}
		};
		limited.is_generic |= constant.from_parameter;
		if allowed.contains(Interval::exact(constant.value)) {
			return Some(constant);
		}
		// only `Integer` has other bounds on JavaScript
		let (code, host) = match (limited.base, i64::try_from(constant.value)) {
			(IntegerBase::Integer, Ok(_)) if self.target == Target::Bun => {
				(codes::OUTSIDE_JAVASCRIPT_BOUNDS, " on JavaScript")
			}
			_ => (codes::INVALID_RANGE, ""),
		};
		let message = format!(
			"{} is outside the range of `{}`, which holds {} to {}{host}",
			constant.value,
			limited.base.name(),
			limited.whole.minimum,
			limited.whole.maximum
		);
		self.error(code, message, span);
		None
	}

	/// The bounds of an integer type were its arguments. Its message gives the condition that
	/// replaces them.
	pub(crate) fn retired_bounds(
		&mut self,
		base: IntegerBase,
		arguments: &[usize],
		span: SourceSpan,
	) {
		let bound = |wanted: &str| {
			arguments.iter().find_map(|&argument| {
				let (name, value) = syntax::supplied_argument(self.tree, argument)?;
				(self.text(name) == wanted).then(|| self.tree.text(value))
			})
		};
		let condition = match (bound("min"), bound("max")) {
			(Some(minimum), Some(maximum)) => match maximum.strip_suffix(" - 1") {
				Some(end) => format!("self is in {minimum}..{end}"),
				None => format!("self is in {minimum}..={maximum}"),
			},
			(Some(minimum), None) => format!("self >= {minimum}"),
			(None, Some(maximum)) => format!("self <= {maximum}"),
			(None, None) => "self >= 0".to_owned(),
		};
		let message = format!(
			"An integer type is limited by a condition: write `{} where {condition}`",
			base.name()
		);
		self.error(codes::INVALID_RANGE, message, span);
	}
}
