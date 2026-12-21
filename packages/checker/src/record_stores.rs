//! A record in a union of several objects carries its alternative. A store can
//! introduce or remove that tag, even below an optional, a field or an array.
//! Perform these conversions explicitly while literal field types are available.

use crate::array_methods::Change;
use crate::check::Checker;
use crate::checked::{
	ArrayId, Block, Expression, ExpressionKind, Field, ObjectId, ObjectPart, Range, Statement,
	Type, Types,
};
use crate::scopes::Body;
use crate::values::{Effects, Value};

impl Types {
	/// The common case is a plain structural store. Only a change of object
	/// alternative requires rebuilding the containing value.
	pub(crate) fn changes_records(&self, source: Type, target: Type) -> bool {
		if source == target {
			return false;
		}
		self.members(&source).iter().any(|&item| {
			let Some(dest) = self.alternative_for(target, item) else {
				return false;
			};
			match (item, dest) {
				(Type::Object(from), Type::Object(to)) => {
					let was_tagged = !self.is_tuple(from) && self.has_object_choice(source);
					let will_tag = !self.is_tuple(to) && self.has_object_choice(target);
					was_tagged != will_tag
						|| (was_tagged && from != to)
						|| (from != to
							&& self.fields(to).iter().any(|target| {
								Field::find(self.fields(from), &target.name).is_some_and(
									|(_, source)| {
										self.changes_records(source.value_type, target.value_type)
									},
								)
							}))
				}
				(Type::Array(from), Type::Array(to)) => {
					self.changes_records(self.item_type(from), self.item_type(to))
				}
				_ => false,
			}
		})
	}
}

impl<'tree> Checker<'tree> {
	/// In an inferred join the destination was unknown while the arm was
	/// checked. Its effects and facts have already been collected.
	pub fn joined_record(
		&mut self,
		body: &mut Body<'tree>,
		expression: Expression,
		target: Type,
	) -> Option<Expression> {
		if !self.types.changes_records(expression.value_type, target) {
			return Some(expression);
		}
		let source = Value::new(expression.kind, expression.value_type, expression.span);
		Some(self.record_store(body, source, target)?.expression)
	}

	pub fn joined_block(
		&mut self,
		body: &mut Body<'tree>,
		block: &mut Block,
		target: Type,
	) -> Option<()> {
		if let Some(result) = block.result.take() {
			block.result = Some(Box::new(self.joined_record(body, *result, target)?));
		}
		Some(())
	}

	pub fn record_store(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		target: Type,
	) -> Option<Value> {
		let source = value.value_type();
		let narrowed_object = value
			.narrowed_from
			.as_deref()
			.is_some_and(|&(original, _)| {
				self.types.has_object_choice(Type::Union(original))
					&& self.types.object_alternatives(source).count() == 1
			});
		if !narrowed_object && !self.types.changes_records(source, target) {
			return Some(value);
		}
		let span = value.span();
		if !self.check_object_choice(target, source, span) {
			return None;
		}
		self.nested(span, 1, |checker| match source {
			Type::Union(union) => {
				let members = checker.types.alternatives(union).to_vec();
				checker.nested(span, members.len(), |checker| {
					// Use the original local to unpack a narrowed record. Otherwise,
					// read the source as it was in its arm before the facts joined.
					checker.capture(
						body,
						value,
						span,
						!narrowed_object,
						|checker, body, local| {
							let mut result = None;
							for &member in members.iter().rev() {
								let read = Value::new(ExpressionKind::Local(local), member, span);
								let item = checker.record_store(body, read, target)?;
								result = Some(if let Some(other) = result {
									let test =
										checker.alternative_test(body, local, member, span)?;
									Value::choice(test, item, other, target, span)
								} else {
									item
								});
							}
							result
						},
					)
				})
			}
			Type::Object(from) => {
				let Type::Object(to) = checker.types.alternative_for(target, source)? else {
					return None;
				};
				let value = if checker.types.changes_records(source, Type::Object(to)) {
					checker.project_fields(body, value, from, to)?
				} else {
					value
				};
				Some(checker.object_alternative(value, target))
			}
			Type::Array(from) => {
				let to = checker.types.array_id(target)?;
				checker.project_items(body, value, from, to)
			}
			_ => Some(value),
		})
	}

	fn project_fields(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		from: ObjectId,
		to: ObjectId,
	) -> Option<Value> {
		let span = value.span();
		self.held(body, value, span, |checker, body, local| {
			let mut parts = Vec::new();
			for (position, field) in checker.types.fields(to).to_vec().iter().enumerate() {
				let (index, _) = Field::find(checker.types.fields(from), &field.name)?;
				let object = Value::new(ExpressionKind::Local(local), Type::Object(from), span);
				let read = checker.field_at(object, from, index, span);
				let value = checker.record_store(body, read, field.value_type)?;
				parts.push(ObjectPart::Value(position, value.expression));
			}
			Some(Value::new(
				ExpressionKind::Object(parts),
				Type::Object(to),
				span,
			))
		})
	}

	/// A converted copy has exactly the source length. Each iteration reads
	/// an initialized item and appends its converted value to a fresh array.
	fn project_items(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		from: ArrayId,
		to: ArrayId,
	) -> Option<Value> {
		let span = value.span();
		let length = value.side();
		let target = Type::Array(to);
		let mut copy = self.held(body, value, span, |checker, body, local| {
			let integer = Type::Integer(checker.integer());
			let index = body.temporary(span, integer)?;
			let output = body.temporary(span, target)?;
			let empty = Value::new(ExpressionKind::Array(Vec::new()), target, span);
			let source = Value::new(ExpressionKind::Local(local), Type::Array(from), span);
			let start = Value::integer(0.into(), integer, span);
			let end = checker.length(source.clone(), span);
			let range = Range::Direct {
				start: start.expression,
				end: Some(Box::new(end.expression)),
				inclusive: false,
				span,
			};
			let read = ExpressionKind::Index {
				array: Box::new(source.expression),
				length: None,
				index: Box::new(Value::new(ExpressionKind::Local(index), integer, span).expression),
			};
			let item = Value::new(read, checker.types.item_type(from), span);
			let converted = checker.record_store(body, item, checker.types.item_type(to))?;
			let result = Value::new(ExpressionKind::Local(output), target, span);
			let push = Change::Push.call(vec![result.clone(), converted], Type::Void, span);
			let block = Block {
				statements: vec![
					Statement::Declare {
						local: output,
						value: empty.expression,
					},
					Statement::For {
						local: index,
						code_point: None,
						range: Box::new(range),
						body: push.into_block().block,
						body_completes: true,
					},
				],
				result: Some(Box::new(result.expression)),
			};
			Some(
				Value::new(ExpressionKind::Do(block), target, span)
					.with(Some(length.interval), Effects::NONE),
			)
		})?;
		copy.origin = length.origin;
		Some(copy)
	}
}
