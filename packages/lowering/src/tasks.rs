//! Tasks: the operations on a handle, which stays in its place until its scope ends.

use fa_checker::checked::{self, Expression, ExpressionKind, Type};
use fa_ir::{Builtin, Call, Callee, FunctionId, Operand, Start, Statement, Value};

use super::{Builder, Destination, Projection};

impl Builder<'_> {
	/// The task receives what a call of the function would.
	pub(super) fn start(&mut self, call: &Expression) -> Start {
		let (function, arguments) = match &call.kind {
			ExpressionKind::Call {
				callee: checked::Callee::Function(function),
				arguments,
			} => (*function, self.function_arguments(*function, arguments)),
			ExpressionKind::IndirectCall { callee, arguments } => {
				let ExpressionKind::Closure(function, captures) = &callee.kind else {
					unreachable!("the checker names the function of a task")
				};
				let mut operands = self.captures(*function, captures);
				operands.append(&mut self.function_arguments(*function, arguments));
				(*function, operands)
			}
			_ => unreachable!("the checker gives a task one call"),
		};
		Start {
			function: FunctionId(function.0),
			arguments,
			destructor: None,
		}
	}

	/// A task reads or changes the places around its block.
	fn captures(&mut self, function: checked::FunctionId, captures: &[Expression]) -> Vec<Operand> {
		let context = self.context;
		let inputs = context.functions[function.0 as usize].inputs();
		let inputs = inputs.zip(captures).map(|(input, capture)| {
			if let ExpressionKind::Local(local) = capture.kind
				&& input.is_derived
			{
				return self.followed(local);
			}
			let place = self.project(capture, Projection::Place);
			if input.writes_through {
				Operand::Borrow(place)
			} else {
				Operand::Place(place)
			}
		});
		inputs.collect()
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
