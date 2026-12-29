//! What the functions used as values do for the code that calls them.
//!
//! A task can call one: the failure of a function given to a parameter that does not declare it
//! crosses the functions up to the call that lent it, and a task has no such call. One can also
//! change a copy of its argument.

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
		let is_started = |(function, parameter): (usize, LocalId)| {
			let started = &self.summaries[function].started;
			started.contains(&parameter)
		};
		match callee {
			Callee::Function(id) => is_started((id.index(), local(input))),
			Callee::Indirect(function) => self.receivers(function, input).any(is_started),
			Callee::Builtin(_) => false,
		}
	}

	/// Whether a function that waits, called through a value, can change a copy of its argument.
	pub fn changes_copy(&self, callee: Callee, input: usize) -> bool {
		let Callee::Indirect(function) = callee else {
			return false;
		};
		(self.receivers(function, input)).any(|(function, parameter)| {
			let mut copies = self.summaries[function].copies.iter();
			copies.any(|spot| spot.root == Root::Local(parameter))
		})
	}

	/// The functions that a call through a value can run, each one with the parameter that receives
	/// the input: the one that the value names, or any function of this type.
	fn receivers(&self, function: LocalId, input: usize) -> impl Iterator<Item = (usize, LocalId)> {
		let named = self.code.closure(&function.into());
		let named = named.map(|(_, (id, captures))| (id.index(), local(captures.len() + input)));
		let given = &self.code.function.signature(function).parameters;
		let all = self.codes.iter().enumerate();
		let all = all.filter(move |(_, code)| named.is_none() && code.is_value);
		let all = all.filter_map(move |(id, code)| {
			let captured = code.function.parameter_count.checked_sub(given.len())?;
			let parameter = local(captured + input);
			let has_type = code.function.local(parameter).value_type == given[input].value_type;
			has_type.then_some((id, parameter))
		});
		named.into_iter().chain(all)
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
