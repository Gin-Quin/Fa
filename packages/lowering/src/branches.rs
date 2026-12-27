//! The result of a branch can show data of a resource created for it. This temporary is
//! declared before the conditional: it lives to the end of the statement, as outside a branch.

use super::{Builder, Destination, Statement, Value};
use fa_checker::checked::{Block, Category, Expression, ExpressionKind, Statement as Source, Type};
use fa_ir::{LocalId, Place};

pub(super) struct Reserved {
	local: LocalId,
	/// The result of the loop around the declaration. A `break` gives a value to another one.
	enclosing: Option<LocalId>,
}

/// The resources that a result only reads, in the order of their creation.
#[derive(Default)]
struct Temporaries(Vec<(*const Expression, Type)>);

impl Builder<'_> {
	pub(super) fn reserve_temporaries(&mut self, expression: &Expression) {
		let mut found = Temporaries::default();
		let moved = self.creates_resource(expression);
		match &expression.kind {
			ExpressionKind::If { .. }
			| ExpressionKind::Catch { .. }
			| ExpressionKind::Do(_)
			| ExpressionKind::Loop { .. } => self.parts(expression, moved, &mut found),
			ExpressionKind::Fallback { right, .. } => self.temporaries(right, moved, &mut found),
			ExpressionKind::OptionalField { field, .. } => {
				self.temporaries(field, moved, &mut found);
			}
			_ => return,
		}
		for (expression, value_type) in found.0 {
			if !self.reserved.contains_key(&expression) {
				let local = self.result(Destination::Temporary, value_type);
				let enclosing = self.enclosing.result;
				self.reserved
					.insert(expression, Reserved { local, enclosing });
			}
		}
	}

	/// Create the resource of a branch in the temporary declared for it.
	pub(super) fn reserved_temporary(&mut self, expression: &Expression) -> Option<Place> {
		let Reserved { local, enclosing } =
			self.reserved.remove(&std::ptr::from_ref(expression))?;
		// A `continue` can leave the value of an earlier round.
		let replaced = (enclosing != self.enclosing.result).then_some(expression.value_type);
		self.store_resource(local.into(), expression, replaced);
		Some(local.into())
	}

	/// The old value survives a failing right side, including one that reads the place before
	/// replacing it.
	pub(super) fn store_resource(
		&mut self,
		place: Place,
		value: &Expression,
		replaced: Option<Type>,
	) {
		let previous = self.notes.enter(self.context.types, value);
		let stored = self.expression(value, Destination::Temporary);
		self.emit(Statement::Assign {
			place,
			value: Value::Use(stored),
		});
		if let Some(ty) = replaced {
			self.notes.replacement(ty);
		}
		self.notes.leave(previous);
	}

	fn creates_resource(&self, expression: &Expression) -> bool {
		use ExpressionKind::*;
		match &expression.kind {
			Local(_)
			| ReadView { .. }
			| Field { .. }
			| SharedField { .. }
			| Index { .. }
			| OptionalField { .. } => false,
			Sequence(block) => {
				(block.result.as_ref()).is_some_and(|result| self.creates_resource(result))
			}
			_ => self.context.types.ownership(expression.value_type) == Category::Unique,
		}
	}

	/// A part that moves into the result of the branch needs no other owner.
	fn temporaries(&self, expression: &Expression, moved: bool, found: &mut Temporaries) {
		if !expression.value_type.has_values() {
			return;
		}
		let created = self.creates_resource(expression);
		let is_call = matches!(
			expression.kind,
			ExpressionKind::Call { .. }
				| ExpressionKind::IndirectCall { .. }
				| ExpressionKind::Await(_)
		);
		self.parts(expression, created && !is_call, found);
		// Nothing shows the inside of a task: its handle ends with the branch.
		if created && !moved && !matches!(expression.value_type, Type::Task(_)) {
			found.0.push((expression, expression.value_type));
		}
	}

	fn parts(&self, expression: &Expression, moved: bool, found: &mut Temporaries) {
		let mut result = |block: &Block| {
			if let Some(result) = &block.result {
				self.temporaries(result, moved, found);
			}
		};
		match &expression.kind {
			ExpressionKind::If {
				then_block,
				else_block,
				..
			} => {
				result(then_block);
				else_block.iter().for_each(result);
			}
			ExpressionKind::Catch { body, handler, .. } => {
				result(body);
				result(handler);
			}
			ExpressionKind::Do(block) => result(block),
			// The awaited call and its `await` are one operation, which gives one value.
			ExpressionKind::Await(call) => self.parts(call, moved, found),
			ExpressionKind::Sequence(block) => {
				for statement in &block.statements {
					if let Source::Declare { value, .. } | Source::Borrow { value, .. } = statement
					{
						self.temporaries(value, false, found);
					}
				}
				if let Some(result) = &block.result {
					self.temporaries(result, moved, found);
				}
			}
			ExpressionKind::Loop { body } => {
				body.any_break(&mut |value| {
					self.temporaries(value, moved, found);
					false
				});
			}
			_ => {
				expression.any_operand(&mut |operand| {
					self.temporaries(operand, moved, found);
					false
				});
			}
		}
	}
}
