//! Which parts of a value does the destination actually receive? A
//! structural conversion can drop fields at any depth. Its IR layout
//! alone cannot say whether a particular field is a resource.

use fa_checker::checked::{Category, Cleanup, Type};
use fa_ir::{Callee, Kind, Operand, PathStep, Place, Statement, Value};

use super::{Analysis, called, notes::Source, value};

impl Analysis<'_> {
	/// Recover source ownership along a projection. The offset in a
	/// union counts every earlier alternative's fields.
	pub(super) fn slot(&self, place: &Place) -> (Option<Type>, bool) {
		let mut ty = Some(self.notes.ty(place.local));
		let mut protected = false;
		place.resolve(self.function, |record, step| {
			let Some(start) = ty.take() else { return };
			let Some(&member) =
				self.types
					.members(&start)
					.iter()
					.find(|&&member| match (record.kind(), member) {
						(Kind::Object, Type::Object(id)) => !self.types.is_tuple(id),
						(Kind::Tuple, Type::Object(id)) => self.types.is_tuple(id),
						(Kind::Tagged(name), Type::Object(id)) => self.types.object_tag(id) == name,
						(Kind::Tagged(name), Type::Tagged(id)) => {
							self.types.tagged(id).ir_tag() == name
						}
						(Kind::Tuple | Kind::Bytes, Type::Array(_)) => true,
						(Kind::Map | Kind::Set, Type::Table(id)) => {
							id.is_map() == (record.kind() == Kind::Map)
						}
						_ => false,
					})
			else {
				return;
			};
			let tagged = matches!(record.kind(), Kind::Tagged(_));
			protected |= !tagged && self.types.destructor(member).is_some();
			ty = match (member, step) {
				(Type::Object(id), PathStep::Position(i)) if !tagged => self
					.types
					.fields(id)
					.get(*i - record.offset)
					.map(|field| field.value_type),
				(Type::Object(_), PathStep::Position(_)) => Some(member),
				(Type::Tagged(id), PathStep::Position(_)) => self.types.tagged(id).data(),
				(_, PathStep::Shared { name, .. }) => {
					let data = if let Type::Tagged(id) = member {
						self.types.tagged(id).data()
					} else {
						Some(member)
					};
					if let Some(Type::Object(id)) = data {
						self.types
							.fields(id)
							.iter()
							.find(|field| &field.name == name)
							.map(|field| field.value_type)
					} else {
						None
					}
				}
				(_, PathStep::Index(_) | PathStep::Byte(_)) => self.types.collection_item(member),
				_ => Some(member),
			};
		});
		(ty, protected)
	}

	pub(super) fn source(&self, place: &Place, source: Option<Source>) -> Option<Type> {
		let Some(stored) = self.slot(place).0 else {
			return source.map(|s| s.ty);
		};
		// Narrowing at the use can exclude unique alternatives.
		if let Type::Union(id) = stored
			&& let Some(s) = source
			&& self
				.types
				.members(&s.ty)
				.iter()
				.all(|member| self.types.alternatives(id).contains(member))
		{
			return Some(s.ty);
		}
		Some(stored)
	}

	pub(super) fn destination(&self, point: usize, index: usize) -> Option<Type> {
		let statement = self.flow.steps[point];
		let site = &self.notes.statements[point];
		if let Some(change) = statement.call().and_then(|call| call.array_change()) {
			return self.types.collection_item(self.slot(change.place).0?);
		}
		match called(statement) {
			Some(Callee::Function(id)) => return self.contracts.owned(id, index),
			Some(Callee::Indirect(local)) => {
				let Type::Function(id) = self.notes.ty(local) else {
					return None;
				};
				let function = self.types.function(id);
				return self
					.contracts
					.takes(self.function, statement, index)
					.then(|| function.parameter(index));
			}
			_ => {}
		}
		let ty = match statement {
			Statement::Return(_) => return self.notes.result,
			Statement::Declare { local, .. } => self.notes.ty(*local),
			Statement::Assign { place, .. } => {
				site.destruction().replaced.or_else(|| self.slot(place).0)?
			}
			_ => return None,
		};
		match value(statement)? {
			Value::Use(_) => Some(ty),
			Value::Record(_) if let Type::Object(id) = ty => self
				.types
				.fields(id)
				.get(index)
				.map(|field| field.value_type),
			Value::Array(_) => self.types.collection_item(ty),
			Value::Tag(_, _) if let Type::Tagged(id) = ty => self.types.tagged(id).data(),
			_ => None,
		}
	}

	pub(super) fn projected(
		&self,
		source: Type,
		target: Type,
		place: &Place,
		operand: &Operand,
		omitted: &mut Vec<(Place, Type, Type)>,
	) -> Result<Category, Category> {
		let target = self.types.alternative_for(target, source).unwrap_or(target);
		let from = self.types.ownership(source);
		let to = self.types.ownership(target);
		if source == target {
			return Ok(from);
		}
		if to == Category::Ordinary || matches!(operand, Operand::Copy(_)) {
			return Ok(to);
		}
		if from == Category::Unique || to == Category::Unique {
			match self.types.cleanup_projection(source, target) {
				Cleanup::Same => {}
				Cleanup::Partial => omitted.push((place.clone(), source, target)),
				Cleanup::Incompatible => return Err(to),
			}
		}
		Ok(from)
	}
}
