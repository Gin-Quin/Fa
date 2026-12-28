//! The functions that a task can call. The failure of a function given to a parameter that does not
//! declare it crosses the functions up to the call that lent it. A task has no such call.

use fa_ir::{Callee, LocalId, Operand, Statement, Type, Value};

use super::super::flow::Point;
use super::code::Root;
use super::walk::Walk;
use super::{Access, Problem, Refusal};

impl Walk<'_, '_> {
	/// Finds the parameters whose function a task can call. Refuses to lend them a function whose
	/// failure they do not declare.
	pub fn started_callbacks(&mut self) {
		for (here, &statement) in self.code.flow.steps.iter().enumerate() {
			let (arguments, is_started): (&[Operand], &dyn Fn(usize) -> bool) = match statement {
				Statement::Declare {
					value: Some(Value::Closure(id, captures)),
					..
				} => (captures, &|input| {
					self.summaries[id.index()].started.contains(&local(input))
				}),
				_ => match (statement.start(), statement.call()) {
					(Some(start), _) => (&start.arguments, &|_| true),
					(_, Some(call)) => (&call.arguments, &|input| self.starts(call.callee, input)),
					_ => continue,
				},
			};
			let started = (0..arguments.len()).filter(|&input| is_started(input));
			for input in started.collect::<Vec<_>>() {
				match &arguments[input] {
					Operand::Forward(_) => self.refusals.push(failing(here, input)),
					argument => self.start_callback(argument),
				}
			}
		}
	}

	/// Whether a task that the callee starts can call this argument.
	fn starts(&self, callee: Callee, input: usize) -> bool {
		let is_started = |function: usize, input| {
			let started = &self.summaries[function].started;
			started.contains(&local(input))
		};
		match callee {
			Callee::Function(id) => is_started(id.index(), input),
			Callee::Indirect(function) => match self.code.closure(&function.into()) {
				Some((_, (id, captures))) => is_started(id.index(), captures.len() + input),
				// It can be any function of this type.
				None => {
					let given = &self.code.function.signature(function).parameters;
					let functions = self.code.program.functions.iter().enumerate();
					let mut functions = functions.filter_map(|(id, function)| {
						let captured = function.parameter_count.checked_sub(given.len())?;
						let parameter = &function.locals[captured + input];
						(parameter.value_type == given[input].value_type)
							.then_some((id, captured + input))
					});
					functions.any(|(id, input)| is_started(id, input))
				}
			},
			Callee::Builtin(_) => false,
		}
	}

	fn start_callback(&mut self, argument: &Operand) {
		let Some(place) = argument.place() else {
			return;
		};
		if let Some((_, (_, captures))) = self.code.closure(place) {
			captures
				.iter()
				.for_each(|capture| self.start_callback(capture));
		} else if let Root::Local(local) = self.code.spot(place).root
			&& local.index() < self.code.function.parameter_count
			&& let Type::Function(_) = self.code.function.local(local).value_type
		{
			self.summary.started.insert(local);
		}
	}
}

fn local(position: usize) -> LocalId {
	LocalId(position as u32)
}

fn failing(here: Point, input: usize) -> Refusal {
	Refusal {
		problem: Problem::Failing,
		point: here,
		input: Some(input),
		spot: None,
		access: Access::Read,
		began: here,
	}
}
