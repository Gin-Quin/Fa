//! A local operand is read when its instruction runs. Preserve its earlier value if
//! evaluating another operand can assign it before then.

use fa_checker::checked::{
	Block, Callee, Expression, ExpressionKind, LocalId, Range, Statement, TemplatePart,
};

pub(super) fn writes(expression: &Expression, local: &dyn Fn(LocalId) -> bool) -> bool {
	use ExpressionKind::*;
	let changes = |value: &Expression| writes(value, local);
	match &expression.kind {
		Flags(_)
		| BigInt(_)
		| Integer(_)
		| Float(_)
		| Boolean(_)
		| String(_)
		| None
		| Local(_)
		| Is { .. } => false,
		Negate { operand, .. }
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
		| ToBigInt(operand)
		| ToPercentage(operand)
		| ToInteger(operand) => changes(operand),
		Bits {
			receiver, argument, ..
		} => changes(receiver) || argument.as_deref().is_some_and(changes),
		Tag(_, data) => data.as_deref().is_some_and(changes),
		Throw(error) => changes(error),
		Field { object, .. } | SharedField { object, .. } => changes(object),
		Index { array, index, .. } => changes(array) || changes(index),
		ReadString { text, index, .. } => changes(text) || changes(index),
		SearchString { text, search, .. } => changes(text) || changes(search),
		FilledBytes(operands) => operands.iter().any(changes),
		Slice(operands) => operands.iter().any(changes),
		Transform(_, operands) => operands.iter().any(changes),
		InRange { item, range } => changes(item) || changes(range),
		KeyIndex { table, key, .. } => changes(table) || changes(key),
		InArray { item, array } | FindInArray { array, item } => changes(item) || changes(array),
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
		Call {
			callee: Callee::Builtin(builtin),
			arguments,
		} if builtin.changes_array() => {
			depends_on(&arguments[0], &local) || arguments.iter().any(changes)
		}
		IndirectCall { callee, arguments } => changes(callee) || arguments.iter().any(changes),
		Closure(_, arguments) | Call { arguments, .. } | Array(arguments) => {
			arguments.iter().any(changes)
		}
		Template(parts) => parts
			.iter()
			.any(|part| matches!(part, TemplatePart::Expression(value) if changes(value))),
		If {
			condition,
			then_block,
			else_block,
		} => {
			changes(condition)
				|| block_writes(then_block, local)
				|| else_block
					.as_ref()
					.is_some_and(|block| block_writes(block, local))
		}
		Catch { body, handler, .. } => block_writes(body, local) || block_writes(handler, local),
		Do(block) | Loop { body: block } => block_writes(block, local),
	}
}

/// A place depends on its root local and on any local it uses as an index.
pub(super) fn depends_on(expression: &Expression, written: &impl Fn(LocalId) -> bool) -> bool {
	match &expression.kind {
		ExpressionKind::Local(local) => written(*local),
		ExpressionKind::Field { object, .. } | ExpressionKind::SharedField { object, .. } => {
			depends_on(object, written)
		}
		ExpressionKind::Index { array, index, .. } => {
			depends_on(array, written) || depends_on(index, written)
		}
		ExpressionKind::Do(block) => block
			.result
			.as_ref()
			.is_some_and(|result| depends_on(result, written)),
		_ => false,
	}
}

pub(super) fn block_writes(block: &Block, local: &dyn Fn(LocalId) -> bool) -> bool {
	use Statement::*;
	block.statements.iter().any(|statement| match statement {
		Assign {
			local: target,
			value,
			..
		} => local(*target) || writes(value, local),
		Declare { value, .. }
		| Expression(value)
		| Return(Some(value))
		| Break(Some(value))
		| Assert {
			condition: value, ..
		} => writes(value, local),
		For { range, body, .. } => {
			block_writes(body, local)
				|| match range.as_ref() {
					Range::Direct { start, end, .. } => {
						writes(start, local) || end.as_ref().is_some_and(|end| writes(end, local))
					}
					Range::Stored(value) => writes(value, local),
				}
		}
		While {
			condition, body, ..
		} => writes(condition, local) || block_writes(body, local),
		Break(None) | Continue | Return(None) => false,
	}) || block
		.result
		.as_ref()
		.is_some_and(|value| writes(value, local))
}
