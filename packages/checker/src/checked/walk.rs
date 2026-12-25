//! Walk the expressions and statements that remain after checking. Stop when
//! the visitor returns true. This covers omitted defaults exactly where used.

use super::{Block, Expression, ExpressionKind, PathStep, Range, Statement, TemplatePart};

pub enum Visit<'a> {
	Statement(&'a Statement),
	Expression(&'a Expression),
}

impl Expression {
	pub fn any(&self, visit: &mut dyn FnMut(Visit) -> bool) -> bool {
		use ExpressionKind::*;
		if visit(Visit::Expression(self)) {
			return true;
		}
		let mut changes = |value: &Expression| value.any(visit);
		match &self.kind {
			Arguments
			| Flags(_)
			| BigInt(_)
			| Integer(_)
			| Float(_)
			| Boolean(_)
			| String(_)
			| None
			| Local(_)
			| Is { .. } => false,
			ReadView { value: operand, .. }
			| Negate { operand, .. }
			| ObjectAlternative(_, operand)
			| FlagNames(operand)
			| Not(operand)
			| Length(operand)
			| EncodeUtf8(operand)
			| DecodeUtf8(operand)
			| DecodeUtf8Lossy(operand)
			| ToBytes(operand)
			| BytesToArray(operand)
			| Capacity(operand, _)
			| FloatFunction { operand, .. }
			| ToFloat(operand)
			| ParseInteger(operand)
			| ParseFloat(operand)
			| Copy(operand)
			| StoreItems(operand)
			| ToBigInt(operand)
			| ToPercentage(operand)
			| ToInteger(operand) => changes(operand),
			Bits {
				receiver, argument, ..
			} => changes(receiver) || argument.as_deref().is_some_and(changes),
			Tag(_, data) => data.as_deref().is_some_and(changes),
			Throw(error) => changes(error),
			Field { object, .. } | SharedField { object, .. } => changes(object),
			Index { array, index, .. } => changes(array) || changes(&index.operand),
			ReadString { text, index, .. } => changes(text) || changes(index),
			SearchString { text, search, .. } => changes(text) || changes(search),
			FilledBytes(operands) => operands.iter().any(changes),
			Slice(operands) => operands.iter().any(changes),
			Transform(_, operands) => operands.iter().any(changes),
			InRange { item, range } => changes(item) || changes(range),
			KeyIndex { table, key, .. } => changes(table) || changes(key),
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
			If {
				condition,
				then_block,
				else_block,
			} => {
				changes(condition)
					|| then_block.any(visit)
					|| else_block.as_ref().is_some_and(|block| block.any(visit))
			}
			Catch { body, handler, .. } => body.any(visit) || handler.any(visit),
			Do(block) | Sequence(block) | Loop { body: block } => block.any(visit),
		}
	}
}
impl Block {
	pub fn any(&self, visit: &mut dyn FnMut(Visit) -> bool) -> bool {
		use Statement::*;
		self.statements.iter().any(|statement| {
			visit(Visit::Statement(statement))
				|| match statement {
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
									start.any(visit)
										|| end.as_ref().is_some_and(|end| end.any(visit))
								}
								Range::Stored(value) => value.any(visit),
							}
					}
					While {
						condition, body, ..
					} => condition.any(visit) || body.any(visit),
					Reserve(_) | Break(None) | Continue | Return(None) => false,
				}
		}) || self.result.as_ref().is_some_and(|value| value.any(visit))
	}
}
