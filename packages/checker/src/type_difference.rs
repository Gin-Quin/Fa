//! Type subtraction resolves to existing union alternatives, ranges and enumeration subsets.
//! Nothing needs to test for an excluded member at run time.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{IntegerType, Type};
use crate::codes;
use crate::integer_set::IntegerSet;
use crate::intervals::Interval;

impl Checker<'_> {
	pub fn type_difference(&mut self, operands: &[usize]) -> Option<Type> {
		let (&first, rest) = operands.split_first()?;
		let mut left = self.written_type(first, false)?;
		for &index in rest {
			let right = self.written_type(index, false)?;
			if right != Type::Never {
				left = self.exclude(left, right, self.span(index))?;
			}
		}
		Some(left)
	}

	fn exclude(&mut self, left: Type, right: Type, span: SourceSpan) -> Option<Type> {
		let removed = self.types.members(&right).to_vec();
		let mut matched = vec![false; removed.len()];
		let mut kept = Vec::new();
		let mixed = self.types.both_integer_kinds(left);
		for item in self.types.members(&left).to_vec() {
			if item == Type::Never {
				continue;
			}
			if let Type::Integer(integer) = item {
				kept.extend(remaining_ranges(integer, mixed, &removed, &mut matched));
				continue;
			}
			let mut remainder = Some(item);
			for (&cut, found) in removed.iter().zip(&mut matched) {
				match (item, cut) {
					(Type::Enumeration(id), Type::Enumeration(excluded))
						if id.same_declaration(excluded) =>
					{
						// A subset occupies one union position. Each excluded member must exist.
						let missing = self
							.types
							.enumeration_members(excluded)
							.find(|member| !self.types.includes_member(id, member.value));
						if let Some(missing) = missing {
							let member =
								format!("{}.{}", self.types.enumeration(id).name, missing.name);
							return self.missing_alternative(&member, left, span);
						}
						let values: Vec<_> = self
							.types
							.enumeration_members(id)
							.map(|member| member.value)
							.filter(|&value| !self.types.includes_member(excluded, value))
							.collect();
						remainder = (!values.is_empty())
							.then(|| Type::Enumeration(self.types.enumeration_subset(id, values)));
					}
					(Type::Boolean, Type::BooleanLiteral(value)) => {
						remainder = Some(Type::BooleanLiteral(!value));
					}
					_ if self.types.accepts(cut, item) => remainder = None,
					_ if self.types.accepts(item, cut) => {
						let message = format!(
							"Cannot split `{}` to exclude `{}`. List the alternatives to keep",
							self.type_name(item),
							self.type_name(cut)
						);
						self.error(codes::UNSPLITTABLE_TYPE, message, span);
						return None;
					}
					_ => continue,
				}
				*found = true;
			}
			kept.extend(remainder);
		}
		if let Some(missing) = matched.iter().position(|&found| !found) {
			return self.missing_alternative(&self.type_name(removed[missing]), left, span);
		}
		let remaining = self.types.union(kept);
		self.record_error_difference(left, right, remaining);
		Some(remaining)
	}

	fn missing_alternative(&mut self, member: &str, left: Type, span: SourceSpan) -> Option<Type> {
		let message = format!("`{member}` removes no member of `{}`", self.type_name(left));
		self.error(codes::MISSING_ALTERNATIVE, message, span);
		None
	}
}

/// One cut may cross several ranges and a range may be cut into several pieces.
/// As in a type test, a union with both integer representations distinguishes them.
fn remaining_ranges(
	integer: IntegerType,
	mixed: bool,
	removed: &[Type],
	matched: &mut [bool],
) -> impl Iterator<Item = Type> {
	let whole = Interval::of(integer);
	let mut remaining = IntegerSet::new(whole);
	for (&cut, found) in removed.iter().zip(matched) {
		if let Type::Integer(range) = cut
			&& (!mixed || range.base.is_wide() == integer.base.is_wide())
		{
			let interval = Interval::of(range);
			*found |= !whole.is_disjoint(interval);
			remaining.remove(interval);
		}
	}
	remaining.into_intervals().map(move |range| {
		Type::Integer(IntegerType {
			minimum: range.minimum,
			maximum: range.maximum,
			..integer
		})
	})
}
