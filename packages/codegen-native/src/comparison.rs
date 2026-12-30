//! Comparing two values. Their types can differ: the shared alternatives and fields decide.

use fa_ir::{BinaryOperator, Type};

use crate::floats::is_float;
use crate::integers::hull;
use crate::layout::{Layout, Number, field_offset, integers};
use crate::llvm::{BOOLEAN, Word};
use crate::module::Writer;
use crate::runtime;
use crate::type_functions::TypeFunction;
use crate::unsupported::{Result, unsupported};

/// Whether NaN equals itself, at every depth of the values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Equality {
	/// It does not, as for `==`.
	Values,
	/// It does, as every key of a set or a map.
	Keys,
}

impl Writer<'_, '_> {
	/// Whether the values at two addresses are equal.
	pub fn equal(
		&mut self,
		equality: Equality,
		(left, first): (&Type, &Word),
		(right, second): (&Type, &Word),
	) -> Result<Word> {
		let machines = (Layout::of(left).scalar, Layout::of(right).scalar);
		if let (Some(one), Some(other)) = machines {
			let sides = [self.load(one, first), self.load(other, second)];
			let same = self.compare(BinaryOperator::Equal, [left, right], sides.clone())?;
			if equality == Equality::Values || !is_float(left) {
				return Ok(same);
			}
			let [one, other] = sides.map(|side| self.is_nan(&side));
			let both = self.combine("and", &one, &other);
			return Ok(self.combine("or", &same, &both));
		}
		let function = TypeFunction::Equal(equality, left.clone(), right.clone());
		self.compute_type_function(function, BOOLEAN, &[first, second])
	}

	/// Returns whether two values are equal, from the function of their types.
	pub fn return_equal(
		&mut self,
		equality: Equality,
		(left, first): (&Type, &Word),
		(right, second): (&Type, &Word),
	) -> Result<()> {
		match (left, right) {
			_ if Layout::of(left).scalar.is_some() && Layout::of(right).scalar.is_some() => {
				let same = self.equal(equality, (left, first), (right, second))?;
				self.close(format_args!("ret {same}"));
				Ok(())
			}
			(Type::Union(_), _) | (_, Type::Union(_)) => {
				self.return_equal_alternatives(equality, (left, first), (right, second))
			}
			(Type::Recursive(_), _) | (_, Type::Recursive(_)) => {
				self.return_equal_blocks(equality, (left, first), (right, second))
			}
			(Type::Record(_) | Type::Tagged(_), Type::Record(_) | Type::Tagged(_)) => {
				// The type that accepts the other one names the fields to compare.
				if left.accepts_for_equality(right) {
					self.return_equal_fields(equality, (left, first), (right, second))
				} else {
					self.return_equal_fields(equality, (right, second), (left, first))
				}
			}
			(Type::Array(..), _) if left.is_pool() => {
				self.return_equal_pools(equality, (left, first), (right, second))
			}
			(Type::Array(..) | Type::Bytes, Type::Array(..) | Type::Bytes) => {
				self.return_equal_items(equality, (left, first), (right, second))
			}
			(Type::Set(_) | Type::Map(_), _) if left == right => {
				self.return_equal_entries(equality, left, first, second)
			}
			(Type::None, _) | (_, Type::None) => {
				self.close(format_args!("ret i1 {}", left == right));
				Ok(())
			}
			_ => unsupported(format_args!("comparing {left} with {right}")),
		}
	}

	/// One test for each pair of alternatives that can be equal.
	fn return_equal_alternatives(
		&mut self,
		equality: Equality,
		(left, first): (&Type, &Word),
		(right, second): (&Type, &Word),
	) -> Result<()> {
		for (one, other) in comparable(left, right) {
			let held = self.holds_alternative(left, first, one);
			let other_held = self.holds_alternative(right, second, other);
			let both = self.result(BOOLEAN, format_args!("and {held}, {}", other_held.name));
			let [pair, next] = [(); 2].map(|()| self.label());
			self.branch(&both, &pair, &next);
			self.place(&pair);
			let sides = [self.payload(left, first), self.payload(right, second)];
			let same = self.equal(equality, (one, &sides[0]), (other, &sides[1]))?;
			self.close(format_args!("ret {same}"));
			self.place(&next);
		}
		self.close("ret i1 false");
		Ok(())
	}

	fn return_equal_fields(
		&mut self,
		equality: Equality,
		(expected, first): (&Type, &Word),
		(given, second): (&Type, &Word),
	) -> Result<()> {
		let expected = expected.fields().expect("a record or a member");
		let given = given.fields().expect("a record or a member");
		let different = self.label();
		for (index, field) in expected.iter().enumerate() {
			if field.is_private() {
				continue;
			}
			let position = field.position_in(given, index).expect("validated equality");
			let one = self.offset(first, field_offset(expected, index));
			let other = self.offset(second, field_offset(given, position));
			let peer = &given[position];
			let same = self.equal(
				equality,
				(&field.value_type, &one),
				(&peer.value_type, &other),
			)?;
			self.go_on_if(&same, &different);
		}
		self.close("ret i1 true");
		self.place(&different);
		self.close("ret i1 false");
		Ok(())
	}

	/// Compares two scalars.
	pub fn compare(
		&mut self,
		operator: BinaryOperator,
		types: [&Type; 2],
		sides: [Word; 2],
	) -> Result<Word> {
		if let [Some(left), Some(right)] = types.map(integers) {
			let common = Number::of(hull([left, right]));
			let sides = [
				self.resize(&sides[0], Number::of(left), common),
				self.resize(&sides[1], Number::of(right), common),
			];
			return Ok(self.compare_words(operator, common.signed, &sides));
		}
		if types.into_iter().all(is_float) {
			let sides = sides.map(|side| self.widen(side));
			let test = float_condition(operator);
			let test = format_args!("fcmp {test} {}, {}", sides[0], sides[1].name);
			return Ok(self.result(BOOLEAN, test));
		}
		match types {
			[Type::Boolean, Type::Boolean] | [Type::Pointer, Type::Pointer] => {
				Ok(self.compare_words(operator, false, &sides))
			}
			[Type::String, Type::String] => Ok(self.compare_texts(operator, &sides)),
			[Type::BigInt, Type::BigInt] => {
				Ok(self.compare_order(operator, &runtime::BIG_ORDER, &sides))
			}
			[left, right] => unsupported(format_args!("comparing {left} with {right}")),
		}
	}

	fn compare_words(
		&mut self,
		operator: BinaryOperator,
		signed: bool,
		[left, right]: &[Word; 2],
	) -> Word {
		let test = condition(operator, signed);
		self.result(BOOLEAN, format_args!("icmp {test} {left}, {}", right.name))
	}

	fn compare_texts(&mut self, operator: BinaryOperator, sides: &[Word; 2]) -> Word {
		match operator {
			BinaryOperator::Equal => self.compute(&runtime::TEXT_EQUAL, sides),
			BinaryOperator::NotEqual => {
				let equal = self.compute(&runtime::TEXT_EQUAL, sides);
				self.not(&equal)
			}
			_ => self.compare_order(operator, &runtime::TEXT_ORDER, sides),
		}
	}

	/// A comparison from a function that gives a negative number, zero or a positive one.
	fn compare_order(
		&mut self,
		operator: BinaryOperator,
		order: &runtime::Function,
		sides: &[Word; 2],
	) -> Word {
		let order = self.compute(order, sides);
		let test = condition(operator, true);
		self.result(BOOLEAN, format_args!("icmp {test} {order}, 0"))
	}
}

/// The alternatives of two types whose values can be equal. An integer also equals one of the
/// other storage kind.
fn comparable<'a>(left: &'a Type, right: &'a Type) -> impl Iterator<Item = (&'a Type, &'a Type)> {
	let is_integer = |part: &&Type| matches!(part, Type::Integer(_));
	let integers = (left.alternatives().iter().filter(is_integer)).flat_map(move |one| {
		let others = right.alternatives().iter().filter(is_integer);
		others.map(move |other| (one, other))
	});
	let others =
		(left.shared(right)).filter(move |(one, other)| !(is_integer(one) && is_integer(other)));
	integers.chain(others)
}

/// The test of LLVM for a comparison of floats. With NaN only `not_equal` holds.
fn float_condition(operator: BinaryOperator) -> &'static str {
	use BinaryOperator::*;
	match operator {
		Equal => "oeq",
		NotEqual => "une",
		Less => "olt",
		LessOrEqual => "ole",
		Greater => "ogt",
		GreaterOrEqual => "oge",
		_ => unreachable!("a comparison"),
	}
}

/// The test of LLVM for a comparison of integers.
fn condition(operator: BinaryOperator, signed: bool) -> &'static str {
	use BinaryOperator::*;
	match (operator, signed) {
		(Equal, _) => "eq",
		(NotEqual, _) => "ne",
		(Less, true) => "slt",
		(Less, false) => "ult",
		(LessOrEqual, true) => "sle",
		(LessOrEqual, false) => "ule",
		(Greater, true) => "sgt",
		(Greater, false) => "ugt",
		(GreaterOrEqual, true) => "sge",
		(GreaterOrEqual, false) => "uge",
		_ => unreachable!("a comparison"),
	}
}
