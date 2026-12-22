//! Closed integer expressions in type arguments and tuple positions.
//! A known interval on a runtime value cannot make it a constant.

use crate::check::Checker;
use crate::checked::{ArithmeticOperator, Integer, IntegerBase, Target};
use crate::expressions::signed;
use crate::intervals::{self, Interval};
use crate::syntax::{self, View};

pub(crate) struct Constant {
	pub value: Integer,
	pub from_parameter: bool,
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

/// A malformed constant needs the diagnostic of its use. A limit error
/// has already been reported, once for the entire file.
pub enum ConstantError {
	Invalid,
	Limit,
}

impl Checker<'_> {
	pub fn constant_integer(
		&mut self,
		index: usize,
		hint: IntegerBase,
	) -> Result<Integer, ConstantError> {
		Ok(self.constant_expression(index, hint)?.value)
	}

	pub(crate) fn constant_expression(
		&mut self,
		index: usize,
		hint: IntegerBase,
	) -> Result<Constant, ConstantError> {
		let view = syntax::view(self.tree, index);
		let levels = match &view {
			View::Arithmetic { operands, .. } => operands.len() - 1,
			_ => 1,
		};
		self.nested(self.span(index), levels, |checker| {
			Some(checker.evaluate_integer(view, hint))
		})
		.ok_or(ConstantError::Limit)?
	}

	fn evaluate_integer(
		&mut self,
		view: View,
		hint: IntegerBase,
	) -> Result<Constant, ConstantError> {
		use ConstantError::Invalid;
		Ok(match view {
			View::Name(name) => Constant {
				value: self.bound_integer(self.text(name)).ok_or(Invalid)?,
				from_parameter: true,
				base: None,
			},
			View::Integer(literal) => Constant {
				value: signed(literal),
				from_parameter: false,
				base: None,
			},
			View::Access([receiver, field]) => {
				let (base, value) = self.integer_property(*receiver, *field).ok_or(Invalid)?;
				Constant {
					value,
					from_parameter: false,
					base: Some(base),
				}
			}
			View::Negate(inner) => {
				let operand = self.constant_expression(inner, hint)?;
				let base = IntegerBase::intermediate(&[operand.base()], Some(hint));
				let value = -operand.operand(self.target, base).ok_or(Invalid)?.minimum;
				Constant {
					value,
					from_parameter: operand.from_parameter,
					base: Some(base),
				}
			}
			View::Arithmetic { operator, operands } => {
				use ArithmeticOperator::*;
				let (first, rest) = operands.split_first().ok_or(Invalid)?;
				let mut result = self.constant_expression(*first, hint)?;
				for &operand in rest {
					let right = self.constant_expression(operand, hint)?;
					match operator {
						Divide => return Err(Invalid),
						FloorDivide | FloorRemainder if right.value == 0 => return Err(Invalid),
						Power if right.value < 0 => return Err(Invalid),
						_ => {}
					}
					let base =
						IntegerBase::intermediate(&[result.base(), right.base()], Some(hint));
					let from_parameter = result.from_parameter || right.from_parameter;
					let left = result.operand(self.target, base).ok_or(Invalid)?;
					let right = right.operand(self.target, base).ok_or(Invalid)?;
					let exact = intervals::arithmetic(operator, left, right);
					if exact.minimum != exact.maximum {
						return Err(Invalid);
					}
					result = Constant {
						value: exact.minimum,
						from_parameter,
						base: Some(base),
					};
				}
				result
			}
			_ => return Err(Invalid),
		})
	}
}
