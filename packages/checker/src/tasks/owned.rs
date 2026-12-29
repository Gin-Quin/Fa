//! A `start` that nothing keeps, in the code of a component. Its task belongs to the instance, which
//! cancels it when it ends. The task uses the places of the component as an event handler does.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	Category, Expression, ExpressionKind, FunctionType, LocalId, ObjectPart, Statement, Type,
};
use crate::codes;
use crate::scopes::Body;
use crate::values::{BlockValue, Value};

/// The name of what an instance receives, which stands for the instance in all its code. The source
/// can't write it.
pub(crate) const INSTANCE: &str = "%instance";

impl<'tree> Checker<'tree> {
	/// Gives to the instance the function of a task, with the values of its parameters. An instance
	/// rendered to a value ends at once, before the task could run.
	pub(super) fn started_by_instance(
		&mut self,
		body: &mut Body<'tree>,
		instance: LocalId,
		task: Expression,
		span: SourceSpan,
	) -> Option<Expression> {
		let ExpressionKind::IndirectCall { callee, arguments } = task.kind else {
			return None;
		};
		let ExpressionKind::Closure(function, mut captures) = callee.kind else {
			return None;
		};
		for mut argument in arguments {
			if self.types.ownership(argument.value_type) == Category::Unique {
				let message = "The task of a component would copy this value, which can't be copied. Let the code of the task make it, or start the task in a function outside the component";
				self.error(codes::UNIQUE_COPY, message, argument.span);
				return None;
			}
			argument.wrap(ExpressionKind::Copy);
			captures.push(argument);
		}
		let signature = FunctionType {
			is_async: true,
			is_lent: true,
			..FunctionType::of_block(Type::Void)
		};
		let ty = self.add_signature(signature);
		let code = Value::new(ExpressionKind::Closure(function, captures), ty, span);
		if !matches!(body.local(instance)?.value_type, Some(Type::Integer(_))) {
			let local = body.temporary(span, ty)?;
			let value = code.expression;
			let mut block = BlockValue::empty();
			block.push(Statement::Declare { local, value });
			return Some(block.into_value(span).expression);
		}
		let start = self.manager_function("start")?;
		let (Type::Function(id), ExpressionKind::Closure(function, _)) =
			(start.value_type(), &start.expression.kind)
		else {
			return None;
		};
		let work = ExpressionKind::Object(vec![ObjectPart::Value(0, code.expression)]);
		let work = Value::new(work, self.types.function(id).parameters[1], span);
		let number = self.local_value(body, instance, span)?;
		let kind = ExpressionKind::Call {
			callee: self.record_call(*function, span)?,
			arguments: vec![number.expression, work.expression],
		};
		Some(Value::new(kind, Type::Void, span).expression)
	}
}
