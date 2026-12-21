//! Closed integer expressions in type arguments and tuple positions.
//! A known interval on a runtime value cannot make it a constant.

use crate::check::Checker;
use crate::checked::{ArithmeticOperator, Integer, IntegerBase, Target};
use crate::expressions::signed;
use crate::intervals::{self, Interval};
use crate::syntax::{self, View};

struct Constant {
	value: Integer,
	/// Literals adapt to a wide neighbour or destination.
	base: Option<IntegerBase>,
}

impl Constant {
	/// An intermediate result must fit before the next operation. The caller
	/// checks the final value against its own bounds and reports its own error.
	fn operand(&self, target: Target, computation: IntegerBase) -> Option<Interval> {
		let exact = Interval::exact(self.value);
		let range = match self.base {
			Some(base) => Interval::of(base.whole(target)),
			None if computation.is_wide() => return Some(exact),
			None => Interval::bounds(target),
		};
		range.contains(exact).then_some(exact)
	}

	fn base(&self) -> IntegerBase {
		self.base.unwrap_or(IntegerBase::Integer)
	}
}

impl Checker<'_> {
	pub fn constant_integer(&mut self, index: usize, hint: IntegerBase) -> Option<Integer> {
		Some(self.constant_expression(index, hint)?.value)
	}

	fn constant_expression(&mut self, index: usize, hint: IntegerBase) -> Option<Constant> {
		self.nested(self.span(index), 1, |checker| {
			Some(match syntax::view(checker.tree, index) {
				View::Integer(literal) => Constant {
					value: signed(literal),
					base: None,
				},
				View::Access([receiver, field]) => {
					let (base, value) = checker.integer_property(*receiver, *field)?;
					Constant {
						value,
						base: Some(base),
					}
				}
				View::Negate(inner) => {
					let operand = checker.constant_expression(inner, hint)?;
					let base = IntegerBase::intermediate(&[operand.base()], Some(hint));
					let value = -operand.operand(checker.target, base)?.minimum;
					Constant {
						value,
						base: Some(base),
					}
				}
				View::Arithmetic { operator, operands } => {
					use ArithmeticOperator::*;
					let (first, rest) = operands.split_first()?;
					let mut result = checker.constant_expression(*first, hint)?;
					for &operand in rest {
						let right = checker.constant_expression(operand, hint)?;
						match operator {
							Divide => return None,
							FloorDivide | FloorRemainder if right.value == 0 => return None,
							Power if right.value < 0 => return None,
							_ => {}
						}
						let base =
							IntegerBase::intermediate(&[result.base(), right.base()], Some(hint));
						let left = result.operand(checker.target, base)?;
						let right = right.operand(checker.target, base)?;
						let exact = intervals::arithmetic(operator, left, right);
						if exact.minimum != exact.maximum {
							return None;
						}
						result = Constant {
							value: exact.minimum,
							base: Some(base),
						};
					}
					result
				}
				_ => return None,
			})
		})
	}
}
