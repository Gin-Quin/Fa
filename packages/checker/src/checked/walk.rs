//! Walk the expressions and statements that remain after checking. Stop when
//! the visitor returns true. This covers omitted defaults exactly where used.

use std::collections::BTreeSet;

use super::{
	Block, Expression, ExpressionKind, IndexInput, LocalId, PathStep, Range, Statement,
	TemplatePart,
};

pub enum Visit<'a> {
	Statement(&'a Statement),
	Expression(&'a Expression),
}

impl Visit<'_> {
	/// The locals written in this part, each with whether the part declares it.
	fn locals(&self, found: &mut dyn FnMut(LocalId, bool)) {
		match self {
			Visit::Statement(statement) => match statement {
				Statement::Declare { local, .. }
				| Statement::Derive { local, .. }
				| Statement::Borrow { local, .. } => found(*local, true),
				Statement::Reuse { local, .. } | Statement::Assign { local, .. } => {
					found(*local, false);
				}
				Statement::For {
					local,
					code_point,
					parallel,
					..
				} => {
					let threads = parallel.and_then(|parallel| parallel.threads);
					threads.iter().for_each(|&local| found(local, false));
					found(*local, true);
					code_point.iter().for_each(|&local| found(local, true));
				}
				Statement::While { binding, .. } => {
					binding.iter().for_each(|&local| found(local, true));
				}
				_ => {}
			},
			Visit::Expression(expression) => match &expression.kind {
				ExpressionKind::Local(local)
				| ExpressionKind::ReadView { local, .. }
				| ExpressionKind::Is { local, .. } => found(*local, false),
				ExpressionKind::OptionalField { local, .. }
				| ExpressionKind::Catch { error: local, .. } => found(*local, true),
				ExpressionKind::Index {
					input: Some(input), ..
				} => match input {
					IndexInput::View(Some(local))
					| IndexInput::Length(local)
					| IndexInput::Within(local)
					| IndexInput::Find(local)
					| IndexInput::MapSlot { table: local, .. } => found(*local, true),
					IndexInput::View(None) | IndexInput::Returned { .. } => {}
				},
				_ => {}
			},
		}
	}
}

impl Expression {
	/// The locals that this code uses and does not declare.
	pub(crate) fn free_locals(&self) -> BTreeSet<LocalId> {
		free_locals(|visit| self.any(visit))
	}

	/// The locals that this code declares.
	pub(crate) fn declared_locals(&self, found: &mut dyn FnMut(LocalId)) {
		self.any(&mut |visit| {
			visit.locals(&mut |local, is_declared| {
				if is_declared {
					found(local);
				}
			});
			false
		});
	}

	pub fn any(&self, visit: &mut dyn FnMut(Visit) -> bool) -> bool {
		use ExpressionKind::*;
		if visit(Visit::Expression(self)) {
			return true;
		}
		match &self.kind {
			If {
				condition,
				then_block,
				else_block,
			} => {
				condition.any(visit)
					|| then_block.any(visit)
					|| else_block.as_ref().is_some_and(|block| block.any(visit))
			}
			Catch { body, handler, .. } => body.any(visit) || handler.any(visit),
			Do(block) | Sequence(block) | Loop { body: block } => block.any(visit),
			_ => self.any_operand(&mut |operand| operand.any(visit)),
		}
	}

	/// The direct operands, without the condition and the blocks of a conditional or a loop.
	pub fn any_operand(&self, changes: &mut dyn FnMut(&Expression) -> bool) -> bool {
		use ExpressionKind::*;
		match &self.kind {
			Arguments
			| Cleared
			| Flags(_)
			| BigInt(_)
			| Integer(_)
			| Float(_)
			| Boolean(_)
			| String(_)
			| None
			| Local(_)
			| Is { .. }
			| If { .. }
			| Catch { .. }
			| Do(_)
			| Sequence(_)
			| Loop { .. } => false,
			ReadView { value: operand, .. }
			| Negate { operand, .. }
			| ObjectAlternative(_, operand)
			| FlagNames(operand)
			| Not(operand)
			| Length(operand, _)
			| EncodeUtf8(operand)
			| DecodeUtf8(operand)
			| DecodeUtf8Lossy(operand)
			| ToBytes(operand)
			| BytesToArray(operand)
			| Capacity(operand, _)
			| Shown(operand, _)
			| FloatFunction { operand, .. }
			| ToFloat(operand)
			| ParseInteger(operand)
			| ParseFloat(operand)
			| Copy(operand)
			| Share(operand)
			| Contents { cell: operand, .. }
			| StoreItems(operand)
			| ToBigInt(operand)
			| ToPercentage(operand)
			| ToInteger(operand) => changes(operand),
			Bits {
				receiver, argument, ..
			} => changes(receiver) || argument.as_deref().is_some_and(changes),
			Item(item) => changes(&item.value),
			Tag(_, data) => data.as_deref().is_some_and(changes),
			Throw(operand)
			| Await(operand)
			| Start { call: operand, .. }
			| Watch(operand)
			| Join { task: operand, .. } => changes(operand),
			Field { object, .. } | SharedField { object, .. } => changes(object),
			Index { array, index, .. } => changes(array) || changes(&index.operand),
			ReadString { text, index, .. } => changes(text) || changes(index),
			SearchString { text, search, .. } => changes(text) || changes(search),
			FilledBytes(operands) => operands.iter().any(changes),
			Slice(operands) => operands.iter().any(changes),
			Transform(_, operands) => operands.iter().any(changes),
			InRange { item, range } => changes(item) || changes(range),
			KeyIndex { table, key, .. } => changes(table) || changes(key),
			Slot { pool, element } => changes(pool) || changes(element),
			Departures { pool, slot } => changes(pool) || changes(slot),
			InArray { item, array } | FindInArray { array, item } => {
				changes(item) || changes(array)
			}
			Object(parts) => parts.iter().any(|part| changes(part.evaluated())),
			Arithmetic { left, right, .. }
			| FlagsOperation { left, right, .. }
			| FloatExtremum { left, right, .. }
			| Concatenate { left, right }
			| And { left, right }
			| Or { left, right }
			| Fallback { left, right } => changes(left) || changes(right),
			Comparison { first, rest } => {
				changes(first) || rest.iter().any(|(_, value)| changes(value))
			}
			IndirectCall { callee, arguments } => changes(callee) || arguments.iter().any(changes),
			Gather(items) => items.iter().any(|item| changes(&item.value)),
			Closure(_, arguments) | Call { arguments, .. } | Array(arguments) => {
				arguments.iter().any(changes)
			}
			Template(parts) => parts
				.iter()
				.any(|part| matches!(part, TemplatePart::Expression(value) if changes(value))),
			OptionalField {
				receiver,
				absent,
				field,
				..
			} => changes(receiver) || changes(absent) || changes(field),
		}
	}
}

impl Statement {
	pub fn any(&self, visit: &mut dyn FnMut(Visit) -> bool) -> bool {
		use Statement::*;
		visit(Visit::Statement(self))
			|| match self {
				Assign { path, value, .. } => {
					path.iter().any(|step| match step {
						PathStep::Index(_, index) => index.operand.any(visit),
						PathStep::View(_, index) => index.any(visit),
						PathStep::Field(..) | PathStep::Shared(_) | PathStep::Within => false,
					}) || value.any(visit)
				}
				Borrow { value, .. }
				| Reuse { value, .. }
				| Declare { value, .. }
				| Derive { compute: value, .. }
				| Expression(value)
				| Return(Some(value))
				| Break(Some(value))
				| Assert {
					condition: value, ..
				} => value.any(visit),
				For { range, body, .. } => {
					body.any(visit)
						|| match range.as_ref() {
							Range::Direct { start, end, .. } => {
								start.any(visit) || end.as_ref().is_some_and(|end| end.any(visit))
							}
							Range::Stored(value) => value.any(visit),
						}
				}
				While {
					condition, body, ..
				} => condition.any(visit) || body.any(visit),
				Break(None) | Continue | Return(None) => false,
			}
	}
}

/// A declaration is outside the code that uses it, or before it.
fn free_locals(walk: impl FnOnce(&mut dyn FnMut(Visit) -> bool) -> bool) -> BTreeSet<LocalId> {
	let mut used = BTreeSet::new();
	let mut declared = BTreeSet::new();
	walk(&mut |visit| {
		visit.locals(&mut |local, is_declared| {
			if is_declared {
				declared.insert(local);
			} else {
				used.insert(local);
			}
		});
		false
	});
	&used - &declared
}

impl Block {
	/// The locals that this code uses and does not declare.
	pub(crate) fn free_locals(&self) -> BTreeSet<LocalId> {
		free_locals(|visit| self.any(visit))
	}

	pub(crate) fn every_local(&self, found: &mut dyn FnMut(LocalId)) {
		self.any(&mut |visit| {
			visit.locals(&mut |local, _| found(local));
			false
		});
	}

	/// Visit the values that the `break`s of this loop give, without those of the loops inside.
	pub fn any_break(&self, visit: &mut dyn FnMut(&Expression) -> bool) -> bool {
		let mut inner = 0;
		self.any(&mut |visited| {
			match visited {
				Visit::Expression(Expression {
					kind: ExpressionKind::Loop { body },
					..
				}) if inner == 0 => {
					body.any(&mut |nested| {
						let gives = matches!(nested, Visit::Statement(Statement::Break(Some(_))));
						inner += usize::from(gives);
						false
					});
				}
				Visit::Statement(Statement::Break(Some(_))) if inner > 0 => inner -= 1,
				Visit::Statement(Statement::Break(Some(value))) => return visit(value),
				_ => {}
			}
			false
		})
	}

	pub fn any(&self, visit: &mut dyn FnMut(Visit) -> bool) -> bool {
		self.statements.iter().any(|statement| statement.any(visit))
			|| self.result.as_ref().is_some_and(|value| value.any(visit))
	}
}
