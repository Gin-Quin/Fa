//! A record in a union of several objects carries its alternative. A store can
//! introduce or remove that tag, even inside another record or collection.
//! Perform these conversions explicitly while literal field types are available.

use crate::check::Checker;
use crate::checked::{
	Block, Expression, ExpressionKind, Field, FieldMode, ObjectId, ObjectPart, Type, Types,
};
use crate::iteration::place;
use crate::scopes::Body;
use crate::values::Value;

impl Types {
	/// A change of object alternative requires rebuilding the containing value.
	/// A map also needs an explicit copy when the form of its values changes. The IR
	/// only accepts maps with exactly matching key and value types.
	pub(crate) fn changes_records(&self, source: Type, target: Type) -> bool {
		self.changed_pair(source, target, &mut Vec::new())
	}

	fn changed_pair(&self, source: Type, target: Type, active: &mut Vec<(Type, Type)>) -> bool {
		if source == target || active.contains(&(source, target)) {
			return false;
		}
		active.push((source, target));
		let changed = self.members(&source).iter().any(|&item| {
			let Some(dest) = self.alternative_for(target, item) else {
				return false;
			};
			match (item, dest) {
				(Type::Object(from), Type::Object(to)) => {
					let was_tagged = !self.is_tuple(from) && self.has_object_choice(source);
					let will_tag = !self.is_tuple(to) && self.has_object_choice(target);
					was_tagged != will_tag
						|| (was_tagged && !self.same_alternative(from, to))
						|| (from != to
							&& self.fields(to).iter().any(|target| {
								Field::find(self.fields(from), &target.name).is_some_and(
									|(_, source)| {
										self.changed_pair(
											source.value_type,
											target.value_type,
											active,
										)
									},
								)
							}))
				}
				(Type::Array(from), Type::Array(to)) => {
					self.changed_pair(self.item_type(from), self.item_type(to), active)
				}
				(Type::Table(_), Type::Table(_)) => {
					self.accepts(dest, item) && !self.same_storage(dest, item)
				}
				_ => false,
			}
		});
		active.pop();
		changed
	}

	/// Whether two objects are the same alternative of the unions that hold them.
	fn same_alternative(&self, left: ObjectId, right: ObjectId) -> bool {
		let storage = |id| self.storage_identity(Type::Object(id));
		left == right || storage(left) == storage(right)
	}

	/// Whether a place of one type can be written as the other. The engines hold both in the
	/// same form: a record keeps the order of its fields, a recursive type its declaration.
	pub(crate) fn same_storage(&self, left: Type, right: Type) -> bool {
		if left == right {
			return true;
		}
		if self.is_recursive(left) || self.is_recursive(right) {
			return false;
		}
		match (left, right) {
			(Type::Object(a), Type::Object(b)) => {
				let (a, b) = (self.fields(a), self.fields(b));
				a.len() == b.len()
					&& a.iter().zip(b).all(|(a, b)| {
						a.name == b.name && self.same_storage(a.value_type, b.value_type)
					})
			}
			(Type::Array(a), Type::Array(b)) => {
				a.storage == b.storage && self.same_storage(self.item_type(a), self.item_type(b))
			}
			(Type::Table(a), Type::Table(b)) => {
				a.kind == b.kind && self.same_storage(self.table_item(a), self.table_item(b))
			}
			(Type::Union(_), Type::Union(_)) => {
				let (a, b) = (self.members(&left), self.members(&right));
				let has_choice = self.has_object_choice(left);
				a.len() == b.len()
					&& a.iter().zip(b).all(|(&a, &b)| match (a, b) {
						(Type::Object(a), Type::Object(b)) if has_choice => {
							self.same_alternative(a, b)
						}
						_ => self.same_storage(a, b),
					})
			}
			_ => self.accepts(left, right) && self.accepts(right, left),
		}
	}

	/// A `readonly` field of a place that code seeing the place as `written` could change. The
	/// types have the same storage.
	pub(crate) fn opened_field(&self, stored: Type, written: Type) -> Option<(Type, usize)> {
		if stored == written {
			return None;
		}
		match (stored, written) {
			(Type::Object(a), Type::Object(b)) => {
				let fields = self.fields(a).iter().zip(self.fields(b)).enumerate();
				let mut opened = fields.map(|(index, (a, b))| {
					if a.mode == FieldMode::Readonly && b.mode != FieldMode::Readonly {
						return Some((stored, index));
					}
					self.opened_field(a.value_type, b.value_type)
				});
				opened.find_map(|field| field)
			}
			(Type::Array(a), Type::Array(b)) => {
				self.opened_field(self.item_type(a), self.item_type(b))
			}
			(Type::Table(a), Type::Table(b)) => {
				self.opened_field(self.table_item(a), self.table_item(b))
			}
			(Type::Union(_), Type::Union(_)) => {
				let members = self.members(&stored).iter().zip(self.members(&written));
				let mut opened = members.map(|(&a, &b)| self.opened_field(a, b));
				opened.find_map(|field| field)
			}
			_ => None,
		}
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

	/// A place that a test narrowed still stores its whole union, which needs no conversion.
	/// Converting a copy copies the parts that the target selects: the source keeps all of them.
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
		let mut path = Vec::new();
		let read = match &value.expression.kind {
			ExpressionKind::Copy(source) => source,
			_ => &value.expression,
		};
		let stored = place(&value.expression, None).map(|local| (local, source));
		if let Type::Union(union) = target
			&& let Some(local) = place(read, Some(&mut path))
			&& body.storage(&self.types, local, &path).is_none()
			&& self.place_type(body, local, &path) == Some(target)
		{
			let (value, copies) = value.copy_source();
			return Some(value.widened(self, union).copied_if(copies, &self.types));
		}
		if !self.check_object_choice(target, source, span) {
			return None;
		}
		let converted = self.nested(span, 1, |checker| match source {
			Type::Union(union) => {
				let members = checker.types.alternatives(union).to_vec();
				let (value, copies) = value.copy_source();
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
								let read = read.copied_if(copies, &checker.types);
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
			Type::Array(_) | Type::Table(_) => {
				let to = checker.types.alternative_for(target, source)?;
				// The collection kind and map keys stay the same, preserving length.
				let length = value.side();
				let mut copy = checker.collect_items(body, value, to)?;
				copy.interval = Some(length.interval);
				copy.origin = length.origin;
				Some(copy)
			}
			_ => Some(value),
		})?;
		Some(Value {
			stored,
			..converted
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
		let known = self.known_fields(body, &value, Type::Object(to));
		let (value, copies) = value.copy_source();
		let mut projected = self.held(body, value, span, |checker, body, local| {
			let mut parts = Vec::new();
			for (position, field) in checker.types.fields(to).to_vec().iter().enumerate() {
				let (index, _) = Field::find(checker.types.fields(from), &field.name)?;
				let object = Value::new(ExpressionKind::Local(local), Type::Object(from), span);
				let read = checker.field_at(object, from, index, span);
				let read = read.copied_if(copies, &checker.types);
				let value = checker.record_store(body, read, field.value_type)?;
				parts.push(ObjectPart::Value(position, value.expression));
			}
			Some(Value::new(
				ExpressionKind::Object(parts),
				Type::Object(to),
				span,
			))
		})?;
		projected.converted = known;
		Some(projected)
	}
}
