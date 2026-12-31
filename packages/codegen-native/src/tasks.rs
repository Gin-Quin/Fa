//! Tasks: starting a call, waiting for it and ending it: `design/native-code.md`, section 4.
//!
//! A task begins with a coroutine that keeps the arguments until its first turn, then calls the
//! function.

use fa_ir::{
	Builtin, Call, Callee, Function, FunctionId, Integer, Local, Operand, Overflow, Ownership,
	Range, Start, Statement, Type,
};
use fa_operations::integers::Operator;
use fa_operations::turns::WAITS;

use crate::arrays::POSITION;
use crate::calls::Ending;
use crate::closures::Capture;
use crate::convention::{Convention, Slots, passing};
use crate::coroutines::frame;
use crate::function::{Body, write_body};
use crate::integers::{Bounded, Operation};
use crate::layout::Layout;
use crate::llvm::{BOOLEAN, Label, Machine, Word, list};
use crate::module::{HIDDEN, Module, Writer};
use crate::runtime;
use crate::type_functions::{Transfer, TypeFunction};
use crate::unsupported::Result;

/// Writes the function that destroys the arguments of a call that never runs: the blocks that
/// the call would own, and the destructors that the start of its body registers. Only the unit of
/// the function can write it, and does not know whether a task calls the function.
pub fn write_discard(module: &mut Module<'_>, id: FunctionId) -> Result<()> {
	let function = module.program.function(id);
	let has_tasks = (module.program.functions.iter()).any(|function| function.is_async);
	if !has_tasks || !owns_arguments(function) {
		return Ok(());
	}
	let statements = &function.body.statements;
	let registrations = (statements.iter())
		.position(|statement| !matches!(statement, Statement::Defer { .. }))
		.unwrap_or(statements.len());
	let convention = Convention::discard(function);
	write_body(module, id, convention, HIDDEN, &statements[..registrations])
}

fn owns_arguments(function: &Function) -> bool {
	(function.parameters().iter()).any(|parameter| parameter.ownership == Ownership::Owned)
}

/// Whether a call that lasts more than one turn keeps its own copy of an argument that it only
/// reads: a value without places.
pub fn is_copied(value_type: &Type) -> bool {
	match value_type {
		Type::Union(alternatives) => alternatives.iter().all(is_copied),
		Type::None => true,
		_ => Layout::of(value_type).scalar.is_some(),
	}
}

impl<'a> Body<'_, 'a> {
	/// Starts a task. Gives its handle.
	pub fn start(&mut self, start: &Start, is_detached: bool) -> Result<Word> {
		let function = self.writer.module.program.function(start.function);
		let (mut arguments, mut captures) = (Vec::new(), Vec::new());
		for (operand, parameter) in start.arguments.iter().zip(function.parameters()) {
			let value_type = &parameter.value_type;
			let ownership = passing(parameter.ownership, parameter.is_followed, value_type);
			let is_mutable = ownership == Ownership::Mutable;
			captures.push(match operand {
				_ if !is_mutable && Layout::of(value_type).scalar.is_some() => {
					arguments.push(self.take(operand, value_type)?);
					Capture::Value
				}
				Operand::Place(place) | Operand::Borrow(place)
					if is_mutable
						|| !is_copied(value_type) && !is_copied(self.stored_type(place)) =>
				{
					let (address, stored) = self.designate(place)?;
					let machine = address.machine;
					arguments.push(address);
					Capture::Place(stored.clone(), machine)
				}
				Operand::Constant(_) if parameter.is_followed => {
					arguments.push(self.lasting_constant(operand, value_type)?);
					Capture::Place(value_type.clone(), Machine::Pointer)
				}
				_ => {
					let slot = self.writer.temporary(value_type);
					self.store_operand(operand, value_type, &slot)?;
					arguments.push(slot);
					Capture::Value
				}
			});
		}
		let handle = arguments.first().cloned();
		let coroutine = TypeFunction::Start(start.function, captures);
		let arguments: Vec<_> = arguments.iter().collect();
		let frame = (self.writer).compute_type_function(coroutine, Machine::Pointer, &arguments)?;
		let outcome = self.writer.outcome(start)?;
		let mut inputs = vec![frame, outcome, Word::boolean(is_detached)];
		if !start.is_action {
			return Ok(self.writer.compute(&runtime::TASK_START, &inputs));
		}
		let worker = &function.locals[0].value_type;
		let Type::Cell(cell) = worker.unfold() else {
			unreachable!("validated action")
		};
		let handle = handle.expect("the first argument");
		let place = (self.writer).after_contents(&handle, &cell.contents.value_type);
		inputs.extend([handle, place]);
		Ok(self.writer.compute(&runtime::TASK_SEND, &inputs))
	}

	/// The answer of a call whose callee can wait, once it has a status.
	pub fn wait_for(&mut self, answer: &Word, endings: &[Ending]) -> Result<Word> {
		let [cancelled, end] = [(); 2].map(|()| self.writer.label());
		let status = self.writer.wait_for(answer, &cancelled);
		self.writer.jump(&end);
		self.leave_when_cancelled(&cancelled, endings)?;
		self.writer.place(&end);
		Ok(status)
	}

	/// Suspends the function when a condition holds. It then goes on at a label, or here.
	fn suspend_if(&mut self, waits: &Word, resumed: Option<&Label>) -> Result<()> {
		let [suspend, end, cancelled] = [(); 3].map(|()| self.writer.label());
		self.writer.branch(waits, &suspend, &end);
		self.writer.place(&suspend);
		self.writer.suspend(&cancelled);
		self.writer.jump(resumed.unwrap_or(&end));
		self.leave_when_cancelled(&cancelled, &[])?;
		self.writer.place(&end);
		Ok(())
	}

	/// Writes what a cancellation does: it leaves every block, as a `return` does.
	fn leave_when_cancelled(&mut self, cancelled: &Label, endings: &[Ending]) -> Result<()> {
		self.writer.place(cancelled);
		self.end_all(endings)?;
		self.leave(0)?;
		self.writer.free_frame();
		Ok(())
	}

	/// Runs the pending blocks, then waits for the detached tasks. Nothing can cancel the entry.
	pub fn drain(&mut self) {
		if !self.convention.waits {
			self.writer.compute(&runtime::TASK_DRAIN, &[Word::null()]);
			return;
		}
		let [again, suspend, end, cancelled] = [(); 4].map(|()| self.writer.label());
		self.writer.place(&again);
		let waits = self.writer.compute(&runtime::TASK_DRAIN, &[frame()]);
		self.writer.branch(&waits, &suspend, &end);
		self.writer.place(&suspend);
		self.writer.suspend(&cancelled);
		self.writer.jump(&again);
		self.writer.place(&cancelled);
		self.writer.close("unreachable");
		self.writer.place(&end);
	}

	/// An operation on tasks or on the time. Its result goes to `target`.
	pub fn task_call(&mut self, call: &Call, target: Option<(&Type, &Word)>) -> Result<()> {
		use Builtin::*;
		let Callee::Builtin(builtin) = call.callee else {
			unreachable!("an operation on tasks")
		};
		let (result, value_type) = match (builtin, call.arguments.as_slice()) {
			(Sleep, [duration]) if call.blocks => {
				let duration = self.word(duration)?;
				self.keep_thread(&runtime::TASK_SLEEP, duration);
				return Ok(());
			}
			(Sleep, [duration]) => {
				let duration = self.word(duration)?;
				return self.wait(&runtime::TASK_SLEEP, Some(duration));
			}
			(TaskYield, _) => return self.wait(&runtime::TASK_YIELD, None),
			(TaskPark, [ticket]) => {
				let ticket = self.word(ticket)?;
				return self.wait(&runtime::TASK_PARK, Some(ticket));
			}
			(TaskWake, [ticket]) => {
				let ticket = self.word(ticket)?;
				self.writer.call(&runtime::TASK_WAKE, &[ticket]);
				return Ok(());
			}
			(TaskTicket, _) => (self.writer.compute(&runtime::TASK_TICKET, &[]), &POSITION),
			(TaskTurn, _) => return self.wait(&runtime::TASK_TURN, None),
			(TaskWait, [task]) => {
				let (task, _) = self.task(task)?;
				if call.blocks {
					self.keep_thread(&runtime::TASK_WAIT, task);
					return Ok(());
				}
				return self.wait(&runtime::TASK_WAIT, Some(task));
			}
			(WorkerRead, [worker, name]) => {
				return self.read_worker([worker, name], target.expect("the place of a value"));
			}
			(TaskBegin | TaskCancel, [task]) => {
				let (task, _) = self.task(task)?;
				let function = match builtin {
					TaskBegin => &runtime::TASK_BEGIN,
					_ => &runtime::TASK_CANCEL,
				};
				self.writer.call(function, &[task]);
				return Ok(());
			}
			(TaskResult, [task]) => return self.take_outcome(task, target),
			(TaskFirst | TaskFirstFailed, [tasks]) => {
				(self.first(tasks, builtin == TaskFirstFailed)?, &POSITION)
			}
			(TaskIsCancelled, [task]) => {
				let (task, _) = self.task(task)?;
				let answer = self.writer.compute(&runtime::TASK_IS_CANCELLED, &[task]);
				(answer, &Type::Boolean)
			}
			_ => (
				self.writer.compute(&runtime::TASK_IS_CLOSING, &[]),
				&Type::Boolean,
			),
		};
		let (to, target) = target.expect("the place of a result");
		self.writer.store_as(result, value_type, to, target)
	}

	/// The task of a handle, which stays in its place, and its type.
	fn task(&mut self, handle: &Operand) -> Result<(Word, Type)> {
		let value_type = self.operand_type(handle);
		Ok((self.read(handle, &value_type)?, value_type))
	}

	/// Calls a function of the runtime that says whether this one has to wait.
	fn wait(&mut self, function: &runtime::Function, input: Option<Word>) -> Result<()> {
		let inputs: Vec<_> = input.into_iter().chain([frame()]).collect();
		let waits = self.writer.compute(function, &inputs);
		self.suspend_if(&waits, None)
	}

	/// A number of milliseconds or a ticket, in 64 bits.
	fn word(&mut self, number: &Operand) -> Result<Word> {
		let number = Operation {
			operator: Operator::Add,
			left: self.integer(number)?,
			right: Bounded::constant(Integer::ZERO),
		};
		let file = &self.function.file;
		(self.writer).settle(&number, Range::NATIVE_INTEGER, &Overflow::Saturate, file)
	}

	/// The same function, which ends the wait before it answers.
	fn keep_thread(&mut self, function: &runtime::Function, input: Word) {
		self.writer.call(&runtime::OPEN_BLOCKING_CALL, &[]);
		self.writer.compute(function, &[input, Word::null()]);
		self.writer.call(&runtime::CLOSE_BLOCKING_CALL, &[]);
	}

	/// The position of the first task that ends, or that fails.
	fn first(&mut self, tasks: &Operand, only_failures: bool) -> Result<Word> {
		let again = self.writer.label();
		self.writer.place(&again);
		let position = self.with_adjacent_items(tasks, |body, tasks| {
			let inputs = [tasks, Word::boolean(only_failures), frame()];
			body.writer.compute(&runtime::TASK_FIRST, &inputs)
		})?;
		let waits = format!("icmp eq {position}, {WAITS}");
		let waits = self.writer.result(BOOLEAN, waits);
		self.suspend_if(&waits, Some(&again))?;
		Ok(position)
	}

	/// Takes the result of a task that has ended, or fails with its error.
	fn take_outcome(&mut self, task: &Operand, target: Option<(&Type, &Word)>) -> Result<()> {
		let (task, value_type) = self.task(task)?;
		let Type::Task(given) = &value_type else {
			unreachable!("validated task")
		};
		let block = (self.writer).compute(&runtime::TASK_BLOCK, std::slice::from_ref(&task));
		let status = self.writer.compute(&runtime::TASK_RESULT, &[task]);
		let failure = (given.errors.as_ref()).map(|errors| (errors, block.clone()));
		self.check(&status, failure.as_slice(), false, &[])?;
		if let Some((to, target)) = target {
			(self.writer).transfer(Transfer::Move, &given.result, &block, to, target)?;
			self.writer.release(&given.result, &block)?;
		}
		Ok(())
	}
}

impl Writer<'_, '_> {
	/// What the runtime knows about the result and the error of a task.
	fn outcome(&mut self, start: &Start) -> Result<Word> {
		let function = self.module.program.function(start.function);
		let given = [Some(&function.result), function.errors.as_ref()];
		let sizes = (given.iter().flatten()).map(|value_type| Layout::of(value_type).size);
		// The status of a failure is the address of its error, even of one without data.
		let size = (sizes.max().expect("a result")).max(u64::from(given[1].is_some()));
		let functions = [
			self.release_of(given[0])?,
			self.release_of(given[1])?,
			match start.destructor {
				Some(destructor) => {
					let destroy = TypeFunction::Destroy(destructor, Machine::Pointer);
					self.type_function(destroy)?
				}
				None => Word::null(),
			},
		];
		Ok(self.module.outcome(size, &functions))
	}

	/// The function that gives back the blocks of a value, or null when it has none.
	pub fn release_of(&mut self, value_type: Option<&Type>) -> Result<Word> {
		match value_type {
			Some(value_type) if Layout::of(value_type).managed => {
				self.type_function(TypeFunction::Release(value_type.clone()))
			}
			_ => Ok(Word::null()),
		}
	}

	/// Writes the coroutine of a task. Gives its parameters.
	pub fn enter_task(&mut self, id: FunctionId, captures: &[Capture]) -> Result<String> {
		let function = self.module.program.function(id);
		self.open_coroutine(&frame());
		let mut received = Vec::new();
		let (mut arguments, mut endings) = (Vec::new(), Vec::new());
		for (parameter, capture) in function.parameters().iter().zip(captures) {
			arguments.push(self.keep_argument(parameter, capture, &mut received, &mut endings)?);
		}
		let callee = self.callee(id, &arguments)?;
		let [never_runs, cancelled] = [(); 2].map(|()| self.label());
		self.suspend(&never_runs);

		let block = self.compute(&runtime::RUNNING_TASK_BLOCK, &[]);
		let slots = Slots {
			environment: Word::null(),
			result: block.clone(),
			error: block,
		};
		let answer = self.call_for_status(&callee, slots, arguments.clone());
		let status = match callee.waits {
			true => self.wait_for(&answer, &cancelled),
			false => answer,
		};
		self.end_loans(&endings)?;
		self.return_status(&status);

		self.place(&never_runs);
		if owns_arguments(function) {
			self.discard(id, arguments);
		}
		self.place(&cancelled);
		self.end_loans(&endings)?;
		self.free_frame();
		self.close_coroutine();
		Ok(list(&received).to_string())
	}

	/// Keeps an argument in the frame of the task. Gives what the function receives.
	fn keep_argument<'t>(
		&mut self,
		parameter: &'t Local,
		capture: &'t Capture,
		received: &mut Vec<Word>,
		endings: &mut Vec<Ending<'t>>,
	) -> Result<Word> {
		let value_type = &parameter.value_type;
		let ownership = passing(parameter.ownership, parameter.is_followed, value_type);
		let mut receive = |machine| {
			let argument = Word::new(machine, Convention::argument(received.len()));
			received.push(argument.clone());
			argument
		};
		match capture {
			Capture::Value => {
				let layout = Layout::of(value_type);
				let given = receive(layout.scalar.unwrap_or(Machine::Pointer));
				let slot = self.temporary(value_type);
				match layout.scalar {
					Some(_) => self.store(&given, &slot),
					None => self.copy_bytes(&given, &slot, layout.size),
				}
				if ownership == Ownership::Borrowed {
					endings.push(Ending::Release(value_type, slot.clone()));
				}
				Ok(layout.scalar.map_or(slot, |_| given))
			}
			// An observer that the task leaves keeps the address of the place.
			Capture::Place(stored, machine) if parameter.is_followed => {
				let address = receive(*machine);
				self.lend_argument(address, stored, (ownership, value_type), true, endings)
			}
			Capture::Place(stored, machine) if ownership == Ownership::Mutable => {
				let mut address = receive(*machine);
				// A view belongs to a function that can end before the task.
				if let Type::Array(..) | Type::Bytes = stored.unfold() {
					let (array, header) = self.open(stored, &address);
					let is_view = self.is_view(&header);
					let view = self.temporary(array);
					self.copy_bytes(&header, &view, Layout::of(array).size);
					let view = self.enclose(stored, view);
					let place = format!("select {is_view}, {view}, {address}");
					address = self.result(Machine::Pointer, place);
				}
				self.lend_argument(address, stored, (ownership, value_type), true, endings)
			}
			Capture::Place(stored, machine) => {
				let address = receive(*machine);
				let slot = self.temporary(value_type);
				self.lend_value(stored, &address, value_type, &slot)?;
				endings.push(Ending::ReleaseLent(stored, value_type, slot.clone()));
				Ok(slot)
			}
		}
	}

	/// Destroys the arguments that a call would own.
	fn discard(&mut self, id: FunctionId, arguments: Vec<Word>) {
		let convention = self.module.discard_convention(id);
		let nowhere = Slots {
			environment: Word::null(),
			result: Word::null(),
			error: Word::null(),
		};
		self.emit(convention.call(nowhere, arguments));
	}
}
