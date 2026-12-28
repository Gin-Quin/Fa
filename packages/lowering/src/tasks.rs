//! Tasks: the operations on a handle, which stays in its place until its scope ends.

use fa_checker::checked::{self, Expression, ExpressionKind, Type};
use fa_ir::{Builtin, Call, Callee, FunctionId, Operand, Start, Statement, Value};

use super::closures::Lent;
use super::{Builder, Destination, Projection};

impl Builder<'_> {
	/// The task receives what a call of the function would.
	pub(super) fn start(&mut self, call: &Expression) -> Start {
		let (function, arguments) = match &call.kind {
			ExpressionKind::Call {
				callee: checked::Callee::Function(function),
				arguments,
			} => {
				let arguments = self.function_arguments(*function, arguments);
				(FunctionId(function.0), arguments)
			}
			ExpressionKind::IndirectCall { callee, arguments } => {
				let (ExpressionKind::Closure(function, _), Lent::Closure(closure)) =
					(&callee.kind, self.lend(callee, false))
				else {
					unreachable!("the checker names the function of a task")
				};
				let arguments = self.function_arguments(*function, arguments);
				self.enter_call(closure, arguments)
			}
			_ => unreachable!("the checker gives a task one call"),
		};
		Start {
			function,
			arguments,
			destructor: None,
		}
	}

	pub(super) fn throw(&mut self, error: &Expression) {
		let error = self.operand(error);
		self.emit(Statement::Throw(error));
	}

	/// Waits for the task, then gives the call that takes its outcome.
	pub(super) fn join(&mut self, task: &Expression, cancelled: Option<&Expression>) -> Call {
		let place = Operand::Place(self.project(task, Projection::Place));
		let call = |builtin| Call::new(Callee::Builtin(builtin), vec![place.clone()]);
		self.emit(Statement::Call(call(Builtin::TaskWait)));
		if let Some(error) = cancelled {
			let test = Value::Call(call(Builtin::TaskIsCancelled));
			let test = self.write(Destination::Temporary, Type::Boolean, test);
			self.when(test, |builder| builder.throw(error));
		}
		call(Builtin::TaskResult)
	}
}
