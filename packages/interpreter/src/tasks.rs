//! The tasks of a run, the order of their turns and their cancellation: section 3.5 of
//! `design/intermediate-representation.md`.
//!
//! A task is the activation of its function. Where it waits, the flow `Waits` leaves the blocks
//! and the calls without ending them. Each one notes its position, and resuming the task runs the
//! same code down to the wait again. Nothing of a task stays on the stack of the thread.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use fa_ir::{Builtin, Call, FunctionId, Integer, Operand, Start, Statement};
use fa_operations::turns::{Place, Turns};

use crate::{Datum, Flow, Frame, Metered, Shared};

/// The microseconds after which `task.turn` yields.
const LONG_TURN: u64 = 4_000;

const BLOCKED: &str = "a blocking call waits for a task that cannot run";

type Outcome<'run> = Result<Flow<'run>, i32>;

/// A started call. Its handle is the only owner of its outcome.
pub(super) struct Task<'run> {
	number: usize,
	/// The task can read what its starter lent.
	starter: RefCell<Option<Rc<Task<'run>>>>,
	/// Whether no handle designates the task.
	detached: bool,
	destructor: Option<FunctionId>,
	state: RefCell<State<'run>>,
	/// Where the task waits for its turn.
	place: Cell<Option<Place>>,
	/// Tells the task, where it waits, to leave its calls.
	cancelled: Cell<bool>,
	waiter: RefCell<Option<Rc<Wait<'run>>>>,
	_memory: Metered<'run, ()>,
}

enum State<'run> {
	/// Before its first turn too.
	Waits,
	Runs,
	Ended {
		/// The place of this end among all of them.
		rank: usize,
		way: Way,
		/// What the task gives, until it is taken or destroyed.
		outcome: Option<Flow<'run>>,
	},
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
	Succeeded,
	Failed,
	Cancelled,
}

/// The task that waits for others. It becomes ready once, and ignores the ends that follow.
struct Wait<'run> {
	/// No handle keeps a detached task.
	task: Rc<Task<'run>>,
	/// The successes still to come. A failure or a cancellation ends the wait at once.
	successes: Cell<usize>,
}

impl<'run> Task<'run> {
	fn end(&self) -> Option<(usize, Way)> {
		match &*self.state.borrow() {
			State::Ended { rank, way, .. } => Some((*rank, *way)),
			_ => None,
		}
	}

	fn runs(&self) -> bool {
		matches!(&*self.state.borrow(), State::Runs)
	}

	fn take_outcome(&self) -> Option<Flow<'run>> {
		match &mut *self.state.borrow_mut() {
			State::Ended { outcome, .. } => outcome.take(),
			_ => None,
		}
	}

	/// The nearest starter that has not ended. A task that ended has nothing left to cancel.
	fn living_starter(&self) -> Option<Rc<Task<'run>>> {
		let mut starter = self.starter.borrow().clone();
		while let Some(task) = &starter
			&& task.end().is_some()
		{
			let next = task.starter.borrow().clone();
			starter = next;
		}
		self.starter.replace(starter.clone());
		starter
	}
}

/// Who runs, who comes next, and the time. The interpreter has no clock: the time only advances
/// when a task lets it.
#[derive(Default)]
pub(super) struct Scheduler<'run> {
	turns: Turns<Rc<Task<'run>>>,
	/// The task of this turn, then those that it runs to their end before it goes on, and those
	/// that declared an observer whose code runs.
	running: Vec<Rc<Task<'run>>>,
	/// The activations of the tasks that wait, by the number of the task. A handle does not own
	/// them: a task and the tasks that it started would hold each other after a stop.
	waiting: HashMap<usize, Box<Frame<'run>>>,
	starts: usize,
	/// The cancellations that wait for the end of the turn.
	cancellations: VecDeque<Rc<Task<'run>>>,
	time: u64,
	turn_start: u64,
	ends: usize,
	detached: usize,
	/// The entry, while it waits for the detached tasks.
	draining: Option<Rc<Task<'run>>>,
	is_closing: bool,
	/// Whether a call keeps the thread until it ends.
	blocks: bool,
}

impl Scheduler<'_> {
	pub(super) fn has_waiting(&self) -> bool {
		!self.waiting.is_empty()
	}
}

impl<'run> Scheduler<'run> {
	fn current(&self) -> Rc<Task<'run>> {
		self.running.last().expect("a turn").clone()
	}

	fn make_ready(&mut self, task: Rc<Task<'run>>) {
		let place = self.turns.make_ready(task.clone());
		task.place.set(Some(place));
	}

	/// The task of the next turn. There is none when every task waits for another one.
	fn next(&mut self) -> Option<Rc<Task<'run>>> {
		loop {
			while let Some(sleeper) = self.turns.wake(self.time) {
				self.make_ready(sleeper);
			}
			if let Some(task) = self.turns.next_turn() {
				task.place.take();
				return Some(task);
			}
			self.time = self.turns.first_end()?;
		}
	}

	/// Whether the current task waits: a blocking call keeps the thread for this time.
	fn sleep(&mut self, milliseconds: Integer, blocks: bool) -> bool {
		let milliseconds = milliseconds.clamp(Integer::ZERO, Integer::from(u64::MAX));
		let duration = milliseconds.as_u64().saturating_mul(1_000);
		let end = self.time.saturating_add(duration);
		if blocks || self.blocks {
			self.time = end;
			return false;
		}
		let task = self.current();
		let place = self.turns.sleep_until(end, task.clone());
		task.place.set(Some(place));
		true
	}

	/// Whether the current task yields. `task.turn` only does it after a long turn.
	fn give_turn(&mut self, long: bool) -> bool {
		if self.blocks {
			return false;
		}
		if long {
			self.time += 1;
			if self.time - self.turn_start <= LONG_TURN {
				return false;
			}
		}
		let task = self.current();
		let place = self.turns.give_turn(task.clone());
		task.place.set(Some(place));
		true
	}

	/// Tells the task that waits for `task` how it ended.
	fn notify(&mut self, task: &Task<'run>, way: Way) {
		if let Some(wait) = &*task.waiter.borrow() {
			let left = match way {
				Way::Succeeded => wait.successes.get().saturating_sub(1),
				Way::Failed | Way::Cancelled => 0,
			};
			let is_answered = wait.successes.replace(left) > 0 && left == 0;
			// A cancelled task leaves its wait, and its drops can end the tasks that it waited for.
			if is_answered && matches!(&*wait.task.state.borrow(), State::Waits) {
				self.make_ready(wait.task.clone());
			}
		}
	}

	fn end(&mut self, task: &Rc<Task<'run>>, outcome: Flow<'run>) {
		let (way, outcome) = match outcome {
			Flow::Cancelled => (Way::Cancelled, None),
			Flow::Throw(_) => (Way::Failed, Some(outcome)),
			_ => (Way::Succeeded, Some(outcome)),
		};
		let rank = self.ends;
		self.ends += 1;
		task.state.replace(State::Ended { rank, way, outcome });
		self.notify(task, way);
		if task.detached {
			self.detached -= 1;
			if self.detached == 0
				&& let Some(entry) = self.draining.take()
			{
				self.make_ready(entry);
			}
		}
	}

	/// Whether the task runs or can have lent to code that runs, that of another task or of an
	/// observer. Each walk over the starters ends at a task that runs, which has its own walk.
	fn is_busy(&self, task: &Rc<Task<'run>>) -> bool {
		let lent = |running: &Rc<Task<'run>>| {
			let mut starter = running.living_starter();
			while let Some(other) = starter
				&& !other.runs()
			{
				if Rc::ptr_eq(&other, task) {
					return true;
				}
				starter = other.living_starter();
			}
			false
		};
		(self.running.iter()).any(|running| Rc::ptr_eq(running, task) || lent(running))
	}
}

impl<'run> Shared<'run> {
	/// Runs the entry or a test, which is the root of the tasks, until it ends.
	pub(super) fn run_root(self: &Rc<Self>, function: FunctionId) -> Outcome<'run> {
		let frame = Frame::new(self, function, Vec::new())?;
		let root = self.task(frame, None, false)?;
		self.tasks.borrow_mut().make_ready(root.clone());
		loop {
			let mut tasks = self.tasks.borrow_mut();
			let Some(task) = tasks.next() else {
				return Err(self.run.stop("every task waits, and nothing can wake one"));
			};
			tasks.turn_start = tasks.time;
			drop(tasks);
			self.resume(&task)?;
			self.end_turn()?;
			if let Some(outcome) = root.take_outcome() {
				return Ok(outcome);
			}
		}
	}

	/// Runs the pending blocks and carries out the cancellations that wait, until none is left.
	fn end_turn(self: &Rc<Self>) -> Result<(), i32> {
		loop {
			self.run_pending()?;
			let next = self.tasks.borrow_mut().cancellations.pop_front();
			let Some(task) = next else { return Ok(()) };
			self.cancel(&task)?;
		}
	}

	pub(super) fn current_task(&self) -> Option<Rc<Task<'run>>> {
		self.tasks.borrow().running.last().cloned()
	}

	/// Runs code that reads what this task lends to it. The task cannot be cancelled meanwhile.
	pub(super) fn for_task<T>(
		&self,
		task: Option<&Rc<Task<'run>>>,
		run: impl FnOnce() -> Result<T, i32>,
	) -> Result<T, i32> {
		let before = self.tasks.borrow().running.len();
		self.tasks.borrow_mut().running.extend(task.cloned());
		let result = run()?;
		self.tasks.borrow_mut().running.truncate(before);
		Ok(result)
	}

	fn task(
		self: &Rc<Self>,
		frame: Box<Frame<'run>>,
		destructor: Option<FunctionId>,
		detached: bool,
	) -> Result<Rc<Task<'run>>, i32> {
		// A detached task reads nothing of its starter.
		let starter = self.current_task().filter(|_| !detached);
		// The starters that ended are left out here too: a task that starts the next one and ends,
		// again and again, would keep them all.
		starter
			.as_ref()
			.and_then(|starter| starter.living_starter());
		let memory = self.run.hold(size_of::<(Task, Frame)>(), || ())?;
		let mut tasks = self.tasks.borrow_mut();
		tasks.starts += 1;
		let number = tasks.starts;
		tasks.waiting.insert(number, frame);
		Ok(Rc::new(Task {
			number,
			starter: RefCell::new(starter),
			detached,
			destructor,
			state: RefCell::new(State::Waits),
			place: Cell::new(None),
			cancelled: Cell::new(false),
			waiter: RefCell::default(),
			_memory: memory,
		}))
	}

	/// Gives the thread to a task until it waits or ends.
	fn resume(&self, task: &Rc<Task<'run>>) -> Result<(), i32> {
		let mut tasks = self.tasks.borrow_mut();
		let mut frame = (tasks.waiting.remove(&task.number)).expect("a task that waits");
		tasks.running.push(task.clone());
		drop(tasks);
		task.state.replace(State::Runs);
		let flow = self.unobserved(|| {
			if task.cancelled.get() && frame.position.is_empty() {
				frame.destroy_arguments()
			} else {
				frame.execute()
			}
		})?;
		let mut tasks = self.tasks.borrow_mut();
		tasks.running.pop();
		if let Flow::Waits = flow {
			task.state.replace(State::Waits);
			tasks.waiting.insert(task.number, frame);
		} else {
			tasks.end(task, flow);
		}
		Ok(())
	}

	/// Ends a task without an outcome.
	pub(super) fn cancel(self: &Rc<Self>, task: &Rc<Task<'run>>) -> Result<(), i32> {
		if task.end().is_none() {
			if self.tasks.borrow().is_busy(task) {
				let mut tasks = self.tasks.borrow_mut();
				tasks.cancellations.push_back(task.clone());
				return Ok(());
			}
			if let Some(place) = task.place.take() {
				self.tasks.borrow_mut().turns.remove(place);
			}
			task.cancelled.set(true);
			return self.resume(task);
		}
		let Some(outcome) = task.take_outcome() else {
			return Ok(());
		};
		if let State::Ended { way, .. } = &mut *task.state.borrow_mut() {
			*way = Way::Cancelled;
		}
		if let (Flow::Return(Some(result)), Some(destructor)) = (outcome, task.destructor) {
			self.unobserved(|| self.destroy(destructor, result))?;
		}
		self.tasks.borrow_mut().notify(task, Way::Cancelled);
		Ok(())
	}
}

impl<'run> Frame<'run> {
	/// The arguments are read or lent now. The body runs from the first turn of the task, or at
	/// once inside a blocking call.
	pub(super) fn start(&self, start: &Start, detached: bool) -> Result<Rc<Task<'run>>, i32> {
		let frame = self.activate(start.function, Vec::new(), &start.arguments)?;
		let task = self.shared.task(frame, start.destructor, detached)?;
		if detached {
			self.shared.keep_for_run(&task);
		}
		let mut tasks = self.shared.tasks.borrow_mut();
		tasks.detached += usize::from(detached);
		if tasks.blocks {
			drop(tasks);
			self.shared.resume(&task)?;
		} else {
			tasks.make_ready(task.clone());
		}
		Ok(task)
	}

	fn is_cancelled(&self) -> bool {
		self.shared.tasks.borrow().current().cancelled.get()
	}

	/// The body never runs. The registrations that open it say what the task owned.
	fn destroy_arguments(&mut self) -> Outcome<'run> {
		let function = self.function;
		let is_parameter = |statement: &&Statement| {
			matches!(statement, Statement::Defer { local, .. }
				if local.index() < function.parameter_count)
		};
		let statements = &function.body.statements;
		let opening = statements.iter().take_while(is_parameter).count();
		self.cleanup(&statements[..opening], Flow::Cancelled)
	}

	/// Whether a drain has to wait. An attached task can start a detached one before the entry
	/// gets its turn, so each turn looks again.
	pub(super) fn waits_for_detached_tasks(&self) -> bool {
		let mut tasks = self.shared.tasks.borrow_mut();
		let waits = self.function.is_async && tasks.detached > 0;
		if waits {
			tasks.draining = Some(tasks.current());
		} else {
			tasks.is_closing = true;
		}
		waits
	}

	/// Runs a call that keeps the thread, whatever it calls.
	pub(super) fn without_waiting<T>(&self, call: impl FnOnce() -> T) -> T {
		let before = std::mem::replace(&mut self.shared.tasks.borrow_mut().blocks, true);
		let result = call();
		self.shared.tasks.borrow_mut().blocks = before;
		result
	}

	pub(super) fn task_operation(&self, operation: Builtin, call: &Call) -> Outcome<'run> {
		let boolean = |value| Ok(Flow::Return(Some(Datum::Boolean(value))));
		let Some(handle) = call.arguments.first() else {
			let mut tasks = self.shared.tasks.borrow_mut();
			if operation == Builtin::TaskTicket {
				let ticket = tasks.turns.ticket();
				return Ok(Flow::Return(Some(Datum::Integer(ticket.into(), None))));
			}
			return boolean(tasks.is_closing);
		};
		if operation == Builtin::TaskWake {
			let ticket = self.read(handle)?.integer().as_u64();
			let mut tasks = self.shared.tasks.borrow_mut();
			if let Some(task) = tasks.turns.take_parked(ticket) {
				tasks.make_ready(task);
			}
			return Ok(Flow::Completed);
		}
		let task = self.handles(handle)?.remove(0);
		match operation {
			Builtin::TaskIsCancelled => {
				boolean(task.end().is_some_and(|(_, way)| way == Way::Cancelled))
			}
			Builtin::TaskCancel => {
				self.shared.cancel(&task)?;
				Ok(Flow::Completed)
			}
			Builtin::TaskBegin => {
				if let Some(place) = task.place.take() {
					self.shared.tasks.borrow_mut().turns.remove(place);
					self.shared.resume(&task)?;
				}
				Ok(Flow::Completed)
			}
			_ => (task.take_outcome())
				.ok_or_else(|| self.internal_error("a task without an outcome")),
		}
	}

	/// The operations that can let other tasks run before they end. They run again when the task
	/// is resumed.
	pub(super) fn wait(&mut self, operation: Builtin, call: &Call) -> Outcome<'run> {
		let resumed = self.position.pop().is_some();
		if resumed && self.is_cancelled() {
			return Ok(Flow::Cancelled);
		}
		let waits = match operation {
			Builtin::TaskWait | Builtin::TaskFirst | Builtin::TaskFirstFailed => {
				let waited = self.handles(&call.arguments[0])?;
				let failures = operation == Builtin::TaskFirstFailed;
				if let Some(position) = answer(&waited, failures) {
					let position = Datum::Integer(position.into(), None);
					return Ok(Flow::Return(Some(position)));
				}
				if waited.is_empty() {
					return Err(self.internal_error("a wait for the first of no task"));
				}
				self.wait_for(&waited, failures)?;
				true
			}
			_ if resumed => false,
			Builtin::TaskPark => {
				let ticket = self.read(&call.arguments[0])?.integer().as_u64();
				let mut tasks = self.shared.tasks.borrow_mut();
				if tasks.blocks {
					return Err(self.run.stop(BLOCKED));
				}
				let task = tasks.current();
				let place = tasks.turns.park(ticket, task.clone());
				task.place.set(Some(place));
				true
			}
			Builtin::Sleep => {
				let milliseconds = self.read(&call.arguments[0])?.integer();
				let mut tasks = self.shared.tasks.borrow_mut();
				tasks.sleep(milliseconds, call.blocks)
			}
			_ => {
				let mut tasks = self.shared.tasks.borrow_mut();
				tasks.give_turn(operation == Builtin::TaskTurn)
			}
		};
		if !waits {
			return Ok(Flow::Completed);
		}
		self.position.push(0);
		Ok(Flow::Waits)
	}

	/// The tasks of a handle or of an array of handles.
	fn handles(&self, operand: &Operand) -> Result<Vec<Rc<Task<'run>>>, i32> {
		let handle = |value: &Datum<'run>| match value {
			Datum::Task(task) => task.clone(),
			_ => unreachable!("validated task"),
		};
		Ok(match &self.read(operand)? {
			Datum::Record(_, items) => items.value.iter().map(handle).collect(),
			value => vec![handle(value)],
		})
	}

	fn wait_for(&self, waited: &[Rc<Task<'run>>], failures: bool) -> Result<(), i32> {
		let tasks = self.shared.tasks.borrow();
		if tasks.blocks {
			return Err(self.run.stop(BLOCKED));
		}
		let living = waited.iter().filter(|task| task.end().is_none()).count();
		let wait = Rc::new(Wait {
			task: tasks.current(),
			successes: Cell::new(if failures { living } else { 1 }),
		});
		for task in waited {
			task.waiter.replace(Some(wait.clone()));
		}
		Ok(())
	}
}

/// The position of the task whose end answers a wait: the first one, or the first failure or
/// cancellation. It is -1 when every task succeeded, and there is no answer yet otherwise.
fn answer(tasks: &[Rc<Task>], failures: bool) -> Option<i128> {
	let ends = (tasks.iter().enumerate())
		.filter_map(|(position, task)| Some((task.end()?, position)))
		.filter(|((_, way), _)| !failures || *way != Way::Succeeded);
	let first = ends.min_by_key(|((rank, _), _)| *rank);
	let succeeded = || failures && tasks.iter().all(|task| task.end().is_some());
	(first.map(|(_, position)| position as i128)).or_else(|| succeeded().then_some(-1))
}
