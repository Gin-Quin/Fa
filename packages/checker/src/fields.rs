//! A Fields declaration gives its leaves consecutive bits. With no empty group, the
//! ordered list of dotted leaf paths also describes the full shape of the declaration.

use std::collections::HashSet;

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, ExpressionKind, FieldsId, FlagOperator, Integer, IntegerType, Kind, Type,
};
use crate::codes;
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::{Value, Wants};

enum Keys<'a> {
	Declaration(&'a mut Vec<String>),
	Literal(FieldsId, &'a mut u128),
}

impl<'tree> Checker<'tree> {
	pub fn fields_type(&mut self, items: &[usize]) -> Option<Type> {
		let mut paths = Vec::new();
		self.keys(&mut Keys::Declaration(&mut paths), "", items)?;
		Some(self.types.add_flags(paths))
	}

	pub fn expected_flags(&self, wants: Wants) -> Option<Type> {
		match self.wanted(wants, Kind::Number) {
			Wants::Type(t @ Type::Fields(_)) => Some(t),
			_ => None,
		}
	}

	/// Only paths qualified by a Fields type select a flag pattern. A tagged
	/// member beside a set in a union keeps its ordinary type pattern.
	pub fn flag_pattern(&mut self, body: &Body, index: usize, subject: Type) -> Option<Type> {
		let expected = self.expected_flags(Wants::Type(subject))?;
		let qualifier = match syntax::view(self.tree, index) {
			View::Object(_) if syntax::key_set(self.tree, index) => return Some(expected),
			View::Access([first, ..]) => *first,
			View::TypedObject { type_name, .. } => type_name,
			_ => return None,
		};
		matches!(self.type_qualifier(body, qualifier), Some(Type::Fields(_))).then_some(expected)
	}

	/// Only a literal needs the type of the other operand. A computed operand
	/// keeps its own type, in particular its optional alternatives.
	pub fn key_set_wants(&self, index: usize, expected: Wants, fallback: Wants) -> Wants {
		if let Some(fields) = self.expected_flags(expected)
			&& matches!(syntax::view(self.tree, index), View::Object(_))
		{
			Wants::Type(fields)
		} else {
			fallback
		}
	}

	pub fn key_set(&mut self, id: FieldsId, items: &[usize], span: SourceSpan) -> Option<Value> {
		let mut bits = 0;
		self.keys(&mut Keys::Literal(id, &mut bits), "", items)?;
		Some(Value::new(
			ExpressionKind::Flags(bits),
			Type::Fields(id),
			span,
		))
	}

	fn keys(&mut self, keys: &mut Keys, prefix: &str, items: &[usize]) -> Option<()> {
		let mut names = HashSet::new();
		for &item in items {
			let span = self.span(item);
			let Some((name, children)) = syntax::flag(self.tree, item) else {
				self.error(
					codes::INVALID_FLAG,
					"Write a flag name or a group of flags",
					span,
				);
				return None;
			};
			let name = self.text(name);
			if let Some(later) = syntax::marked_name(name) {
				self.later(later, span);
				return None;
			}
			if !names.insert(name) {
				self.error(
					codes::INVALID_FLAG,
					format!("The flag `{name}` occurs twice in this group"),
					span,
				);
				return None;
			}
			let path = format!("{prefix}{name}");
			match keys {
				Keys::Declaration(paths) => match children {
					Some([]) => {
						self.error(
							codes::INVALID_FLAG,
							"A declared group must contain at least one flag",
							span,
						);
						return None;
					}
					Some(_) => (),
					None if paths.len() == 128 => {
						self.error(
							codes::TOO_MANY_FLAGS,
							"A Fields type can have at most 128 flags, including those in groups",
							span,
						);
						return None;
					}
					None => {
						paths.push(path);
						continue;
					}
				},
				Keys::Literal(id, bits) => {
					let mask = self.flag_mask(*id, &path, children.is_some(), span)?;
					if children.is_none() {
						**bits |= mask;
					}
				}
			}
			if let Some(children) = children {
				self.nested(span, 1, |checker| {
					checker.keys(keys, &format!("{path}."), children)
				})?;
			}
		}
		Some(())
	}

	/// A plain name includes every leaf below the path. Explicit braces require a group,
	/// even if the group is empty in this literal.
	fn flag_mask(
		&mut self,
		id: FieldsId,
		path: &str,
		group: bool,
		span: SourceSpan,
	) -> Option<u128> {
		let mut bits = 0;
		for (index, leaf) in self.types.flags(id).iter().enumerate() {
			if let Some(rest) = leaf.strip_prefix(path)
				&& (rest.starts_with('.') || (!group && rest.is_empty()))
			{
				bits |= 1_u128 << index;
			}
		}
		if bits == 0 {
			let what = if group { "group" } else { "flag" };
			self.error(
				codes::UNKNOWN_FLAG,
				format!("This Fields type has no {what} `{path}`"),
				span,
			);
			return None;
		}
		Some(bits)
	}

	pub fn qualified_flags(
		&mut self,
		id: FieldsId,
		names: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let mut path = Vec::new();
		for &index in names {
			let View::Name(name) = syntax::view(self.tree, index) else {
				self.error(
					codes::INVALID_FLAG,
					"Expected a flag name",
					self.span(index),
				);
				return None;
			};
			path.push(self.text(name));
		}
		let bits = self.flag_mask(id, &path.join("."), false, span)?;
		Some(Value::new(
			ExpressionKind::Flags(bits),
			Type::Fields(id),
			span,
		))
	}

	pub fn flags_integer(
		&mut self,
		value: Value,
		id: FieldsId,
		integer: IntegerType,
		span: SourceSpan,
	) -> Option<Value> {
		let count = self.types.flags(id).len();
		let range = Interval {
			minimum: Integer::ZERO,
			maximum: (Integer::ONE << count) - 1,
		};
		if !Interval::of(integer).contains(range) {
			let name = integer.name(self.target);
			self.error(
                codes::CONVERSION_TOO_NARROW,
                format!("A set of {count} flags may not fit in `{name}`. Choose an integer type that holds all {count} bits."),
                span,
            );
			return None;
		}
		let kind = ExpressionKind::ToInteger(Box::new(value.expression));
		Some(Value::new(kind, Type::Integer(integer), span).with(Some(range), value.effects))
	}

	pub fn flag_arithmetic(
		&mut self,
		left: Value,
		right: Value,
		operator: ArithmeticOperator,
		span: SourceSpan,
	) -> Option<Value> {
		let operator = match operator {
			ArithmeticOperator::Add => FlagOperator::Union,
			ArithmeticOperator::Subtract => FlagOperator::Difference,
			_ => {
				self.error(
					codes::TYPE_MISMATCH,
					"Use `+` to combine flags or `-` to remove them",
					span,
				);
				return None;
			}
		};
		self.flag_operation(left, right, operator, span)
	}

	fn flag_operation(
		&mut self,
		left: Value,
		right: Value,
		operator: FlagOperator,
		span: SourceSpan,
	) -> Option<Value> {
		if left.value_type() != right.value_type() {
			self.error(
				codes::TYPE_MISMATCH,
				"Both operands must have the same flags in the same order and groups",
				span,
			);
			return None;
		}
		let result = if operator == FlagOperator::Subset {
			Type::Boolean
		} else {
			left.value_type()
		};
		let kind = ExpressionKind::FlagsOperation {
			operator,
			left: Box::new(left.expression),
			right: Box::new(right.expression),
		};
		Some(Value::new(kind, result, span).with(None, left.effects.then(right.effects)))
	}

	/// A key set has no effects. Resolve its type from the other operand.
	pub fn key_set_operands(
		&mut self,
		body: &mut Body<'tree>,
		value: usize,
		other: usize,
		wants: Wants,
	) -> Option<(Value, Value)> {
		if syntax::key_set(self.tree, value) {
			// Without a Fields context the names read locals in a shorthand object.
			// They see the facts before any writes in the right operand.
			let before = body.facts.clone();
			let right = self.operand(body, other, wants)?;
			let wants = self.key_set_wants(value, Wants::Type(right.value_type()), wants);
			let after = std::mem::replace(&mut body.facts, before);
			let left = self.operand(body, value, wants);
			body.facts = after;
			return Some((left?, right));
		}
		let left = self.operand(body, value, wants)?;
		let wants = self.key_set_wants(other, Wants::Type(left.value_type()), wants);
		Some((left, self.operand(body, other, wants)?))
	}

	pub fn flag_membership(
		&mut self,
		item: Value,
		set: Value,
		negated: bool,
		span: SourceSpan,
	) -> Option<Value> {
		let item = self.present(item, "is in")?;
		let set = self.present(set, "is in")?;
		let test = self.flag_operation(item, set, FlagOperator::Subset, span)?;
		Some(if negated { Self::negation(test) } else { test })
	}
}
