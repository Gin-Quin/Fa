//! Facts about the parts of an immutable literal. An alias shares the table
//! entry of its source, so repeating it in a literal never expands its parts.

use rustc_hash::FxHashMap as HashMap;

use crate::checked::{Expression, ExpressionKind, Integer, LocalId, ObjectPart, Type};
use crate::intervals::Interval;

#[derive(Clone, Default)]
pub struct LiteralParts {
	locals: HashMap<LocalId, usize>,
	parts: Vec<Part>,
}

#[derive(Clone)]
enum Part {
	Integer(Integer),
	Boolean(bool),
	Text(Interval),
	Fields(Vec<Option<usize>>),
	Items(Vec<Option<usize>>),
}

impl LiteralParts {
	pub fn remember(&mut self, local: LocalId, value: &Expression) {
		if matches!(value.value_type, Type::Object(_) | Type::Array(_))
			&& let Some(index) = self.record(value)
		{
			self.locals.insert(local, index);
		}
	}

	fn record(&mut self, value: &Expression) -> Option<usize> {
		let part = match &value.kind {
			ExpressionKind::Copy(source) | ExpressionKind::StoreItems(source) => {
				return self.record(source);
			}
			ExpressionKind::Integer(value) => Part::Integer(*value),
			ExpressionKind::Boolean(value) => Part::Boolean(*value),
			ExpressionKind::String(text) => Part::Text(Interval::units(text)),
			ExpressionKind::Array(items) => {
				Part::Items(items.iter().map(|item| self.record(item)).collect())
			}
			ExpressionKind::Object(fields) => {
				let mut parts = vec![None; fields.len()];
				for field in fields {
					let ObjectPart::Value(position, value) = field else {
						return None;
					};
					*parts.get_mut(*position)? = self.record(value);
				}
				Part::Fields(parts)
			}
			_ => return self.projection(value),
		};
		let index = self.parts.len();
		self.parts.push(part);
		Some(index)
	}

	fn projection(&self, value: &Expression) -> Option<usize> {
		match &value.kind {
			ExpressionKind::Copy(source) | ExpressionKind::StoreItems(source) => {
				self.projection(source)
			}
			ExpressionKind::Local(local) => self.locals.get(local).copied(),
			ExpressionKind::Field { object, field } => {
				let Part::Fields(fields) = &self.parts[self.projection(object)?] else {
					return None;
				};
				*fields.get(*field)?
			}
			ExpressionKind::Index { array, index, .. } => {
				let ExpressionKind::Integer(index) = index.operand.kind else {
					return None;
				};
				let Part::Items(items) = &self.parts[self.projection(array)?] else {
					return None;
				};
				*items.get(usize::try_from(index).ok()?)?
			}
			_ => None,
		}
	}

	/// A union uses its interval for the alternative's position. Never give it
	/// the length or range of the payload.
	pub fn interval(&self, value: &Expression) -> Option<Interval> {
		self.interval_of(self.projection(value)?, value.value_type)
	}

	pub fn field_interval(&self, local: LocalId, path: &[usize], ty: Type) -> Option<Interval> {
		let mut part = *self.locals.get(&local)?;
		for &position in path {
			let Part::Fields(fields) = &self.parts[part] else {
				return None;
			};
			part = (*fields.get(position)?)?;
		}
		self.interval_of(part, ty)
	}

	fn interval_of(&self, part: usize, ty: Type) -> Option<Interval> {
		match (&self.parts[part], ty) {
			(Part::Integer(value), Type::Integer(_)) => Some(Interval::exact(*value)),
			(Part::Boolean(value), Type::Boolean) => Some(Interval::exact(i128::from(*value))),
			(Part::Text(length), Type::String) => Some(*length),
			(Part::Items(items), Type::Array(_)) => Some(Interval::exact(items.len() as i128)),
			_ => None,
		}
	}
}
