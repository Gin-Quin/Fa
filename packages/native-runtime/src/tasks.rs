//! The tasks of a program: `design/intermediate-representation.md`, section 3.5.
//!
//! A task runs coroutines of LLVM. Each call that waits has a frame, and the task keeps the
//! innermost one. The state of this file is never lent while code of the program runs.

use alloc::boxed::Box;
use alloc::collections::{BTreeSet, VecDeque};
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::Cell;
use core::ffi::c_int;
use core::mem::{MaybeUninit, take};
use core::ptr::null_mut;

use fa_operations::turns::{Place, Turns, WAITS};

use crate::Global;
use crate::arrays::Array;
use crate::destructors;
use crate::memory::{fa_allocate, fa_release, shared};
use crate::output::fa_flush;
use crate::stacks;
use crate::stop;
use crate::threads::{self, Fresh, are_running, lane};
use crate::waits;
use crate::workers::{self, Action, Request};

/// The start of the frame of a coroutine. The handles of coroutines of C++ rely on it too.
#[repr(C)]
pub struct Frame {
	/// Goes on until the call waits again or ends, which frees the frame.
	resume: unsafe extern "C" fn(*mut Frame),
	/// Leaves the blocks of the call and frees the frame.
	destroy: unsafe extern "C" fn(*mut Frame),
	/// The frame of the call that waits for this one, or null. LLVM calls it the promise.
	caller: *mut Frame,
}

/// Does something with the value at an address.
type Function = unsafe extern "C" fn(*mut u8);

/// What a task gives.
#[repr(C)]
pub struct Outcome {
	/// The size of the block that receives the result or the error.
	size: usize,
	/// Give back the blocks of the result and of the error.
	release_result: Option<Function>,
	release_error: Option<Function>,
	/// The destructor of a result that nobody takes.
	finalize: Option<Function>,
}

static NO_OUTCOME: Outcome = Outcome {
	size: 0,
	release_result: None,
	release_error: None,
	finalize: None,
};

#[derive(Clone, Copy)]
struct End {
	/// Null after a success, else where the error stands. That of a forwarded callback stands
	/// outside of the task.
	status: *mut u8,
	/// The number of tasks that ended before.
	rank: u64,
	is_cancelled: bool,
	/// Whether the result or the error is still there.
	is_full: bool,
}

pub struct Task {
	/// The innermost frame that waits. Null while the task runs and once it has ended.
	frame: Cell<*mut Frame>,
	outcome: Cell<&'static Outcome>,
	/// The block of the outcome, or null.
	block: Cell<*mut u8>,
	kind: Kind,
	/// The worker for which the task runs, or zero for the code outside any worker.
	context: usize,
	end: Cell<Option<End>>,
	/// The task that started this one, which can read what it lent. Nothing for a detached one.
	starter: Cell<Option<Rc<Task>>>,
	is_detached: bool,
	/// How many times the task is among those that run: it has the thread, or lent it to one that it
	/// runs or cancels itself.
	runs: Cell<usize>,
	/// Where the task waits for a turn.
	place: Cell<Option<Place>>,
	/// The socket that the task waits for.
	socket: Cell<Option<c_int>>,
	/// The tasks that this one waits for, and how many successes make it go on.
	awaited: Cell<Vec<Rc<Task>>>,
	missing: Cell<usize>,
	/// The task that waits for this one, or for one that ends after it.
	waiter: Cell<Option<Rc<Task>>>,
}

/// What makes a task go on or end.
enum Kind {
	Call,
	/// Its worker gives it the turns, one action after the other.
	Action(Action),
	/// The task has no code: it ends with an action, which another thread can run.
	Request(Request),
}

struct Tasks {
	turns: Turns<Rc<Task>>,
	/// The task that has the turn, then those that it runs or cancels itself.
	running: Vec<Rc<Task>>,
	turn_start: u64,
	/// When the sockets were last asked.
	events_time: u64,
	/// The outermost frame that the current wait has suspended so far.
	suspended: *mut Frame,
	/// How the last coroutine ended.
	status: *mut u8,
	/// The cancellations that wait for the end of the turn.
	cancellations: VecDeque<Rc<Task>>,
	/// How many blocking calls are open.
	blocking_calls: usize,
	/// The contexts whose code waits in a blocking call, and their tasks that were ready meanwhile.
	blocked: Vec<usize>,
	postponed: Vec<Rc<Task>>,
	/// The tickets that these calls wait for.
	tickets: BTreeSet<u64>,
	/// How many tasks have ended.
	ends: u64,
	/// How many detached tasks have not ended, and the task that waits for them.
	detached: usize,
	drain: Option<Rc<Task>>,
	is_closing: bool,
}

impl Fresh for Tasks {
	const FRESH: Self = Self {
		turns: Turns::EMPTY,
		running: Vec::new(),
		turn_start: 0,
		events_time: 0,
		suspended: null_mut(),
		status: null_mut(),
		cancellations: VecDeque::new(),
		blocking_calls: 0,
		blocked: Vec::new(),
		postponed: Vec::new(),
		tickets: BTreeSet::new(),
		ends: 0,
		detached: 0,
		drain: None,
		is_closing: false,
	};
}

impl Tasks {
	/// The running task, which waits from now on in the call of a frame. Without any when a
	/// blocking call keeps the thread.
	fn suspend(&mut self, frame: *mut Frame) -> Option<Rc<Task>> {
		if self.blocking_calls > 0 {
			return None;
		}
		let task = self.running.last().expect("a task runs").clone();
		task.frame.set(frame);
		self.suspended = frame;
		Some(task)
	}
}

static TASKS: Global<Tasks> = Global::new();

/// What the tasks ask of the observers.
#[derive(Clone, Copy)]
pub(crate) struct Observers {
	/// Runs the pending `watch` blocks, until nothing is left.
	pub run_pending: fn(),
	/// Makes a detached task end with the run that starts it, if there is one.
	pub keep_task: fn(&Rc<Task>),
	/// What runs from here to `resume_reads` reads for nobody.
	pub is_observing: fn() -> bool,
	pub ignore_reads: fn(),
	pub resume_reads: fn(),
	/// Runs code that belongs to no run under way.
	pub apart: fn(&mut dyn FnMut()),
}

/// The first observer fills it, so a program without any does not contain their code.
pub(crate) static OBSERVERS: Global<Option<Observers>> = Global::new();

/// What the tasks ask of the sockets.
#[derive(Clone, Copy)]
pub(crate) struct Events {
	/// Whether a task waits for a socket.
	pub are_awaited: fn() -> bool,
	/// Keeps the thread until a socket is ready, or until this time, then wakes the tasks.
	pub wait: fn(Option<u64>),
	/// The file that tells whether a socket is ready.
	pub file: fn() -> c_int,
	pub forget: fn(c_int),
}

/// The first wait fills it, as [`OBSERVERS`].
pub(crate) static EVENTS: Global<Option<Events>> = Global::new();

/// The times are in nanoseconds.
pub(crate) const MILLISECOND: u64 = 1_000_000;
const SECOND: u64 = 1000 * MILLISECOND;
/// How long a turn lasts before `task.turn` ends it.
const LONG_TURN: u64 = 4 * MILLISECOND;
/// How long the tasks that are ready hide the sockets.
const HIDDEN_EVENTS: u64 = MILLISECOND;

impl End {
	fn has_failed(self) -> bool {
		self.is_cancelled || !self.status.is_null()
	}
}

impl Task {
	fn new(outcome: &'static Outcome, starter: Option<Rc<Task>>, is_detached: bool) -> Rc<Self> {
		let context = TASKS.with(|tasks| tasks.running.last().map_or(0, |task| task.context));
		Self::of(Kind::Call, outcome, (starter, context), is_detached)
	}

	/// The task that waits for an action.
	pub(crate) fn waiting(request: Request) -> Rc<Self> {
		Self::of(Kind::Request(request), &NO_OUTCOME, (None, 0), false)
	}

	pub(crate) fn acting(action: Action, frame: *mut Frame, outcome: &'static Outcome) -> Rc<Self> {
		let origin = (None, action.worker());
		let task = Self::of(Kind::Action(action), outcome, origin, false);
		task.frame.set(frame);
		task
	}

	pub(crate) fn action(&self) -> Option<&Action> {
		match &self.kind {
			Kind::Action(action) => Some(action),
			_ => None,
		}
	}

	fn of(
		kind: Kind,
		outcome: &'static Outcome,
		(starter, context): (Option<Rc<Task>>, usize),
		is_detached: bool,
	) -> Rc<Self> {
		let block = match outcome.size {
			0 => null_mut(),
			size => fa_allocate(size),
		};
		Rc::new(Self {
			kind,
			context,
			frame: Cell::new(null_mut()),
			outcome: Cell::new(outcome),
			block: Cell::new(block),
			end: Cell::new(None),
			starter: Cell::new(starter),
			is_detached,
			runs: Cell::new(0),
			place: Cell::new(None),
			socket: Cell::new(None),
			awaited: Cell::new(Vec::new()),
			missing: Cell::new(0),
			waiter: Cell::new(None),
		})
	}

	fn starter(&self) -> Option<Rc<Self>> {
		let starter = self.starter.take();
		self.starter.set(starter.clone());
		starter
	}

	/// The nearest starter that has not ended. The task forgets the others, which have nothing
	/// left to cancel.
	fn living_starter(&self) -> Option<Rc<Self>> {
		let mut starter = self.starter.take();
		while let Some(ended) = starter.take_if(|task| task.end.get().is_some()) {
			starter = ended.starter();
		}
		self.starter.set(starter.clone());
		starter
	}

	/// Whether the task runs, or can have lent to one that runs. Each walk over the starters ends
	/// at a task that runs, which has its own walk.
	fn is_busy(&self) -> bool {
		let lent = |running: &Rc<Self>| {
			let mut starter = running.living_starter();
			while let Some(task) = starter.filter(|task| task.runs.get() == 0) {
				if core::ptr::eq(&*task, self) {
					return true;
				}
				starter = task.living_starter();
			}
			false
		};
		self.runs.get() > 0 || TASKS.with(|tasks| tasks.running.iter().any(lent))
	}

	/// The task counts as one that runs, until [`Task::leave`].
	pub(crate) fn enter(self: &Rc<Self>) {
		self.runs.update(|runs| runs + 1);
		TASKS.with(|tasks| tasks.running.push(self.clone()));
	}

	pub(crate) fn leave(&self) {
		TASKS.with(|tasks| tasks.running.pop());
		self.runs.update(|runs| runs - 1);
	}

	/// The task also goes on when a socket is ready.
	pub(crate) fn wait_for_socket(&self, socket: c_int) {
		self.socket.set(Some(socket));
	}

	/// Makes a task ready.
	pub(crate) fn wake(self: Rc<Self>) {
		self.stop_waiting();
		let place = TASKS.with(|tasks| tasks.turns.make_ready(self.clone()));
		self.place.set(Some(place));
	}

	/// Forgets what the task waits for.
	fn stop_waiting(&self) {
		if let Some(place) = self.place.take() {
			TASKS.with(|tasks| tasks.turns.remove(place));
		}
		if let (Some(socket), Some(events)) = (self.socket.take(), events()) {
			(events.forget)(socket);
		}
		for task in self.awaited.take() {
			task.waiter.take();
		}
	}

	/// Gives the task the thread until it waits or ends.
	fn run(self: Rc<Self>) {
		self.place.take();
		if let Kind::Action(action) = &self.kind {
			action.begin();
		}
		self.enter();
		let mut frame = self.frame.replace(null_mut());
		// SAFETY: the task keeps the frames of its calls, from the innermost one. Each one is
		// suspended, and resumed once.
		let status = unobserved(|| unsafe {
			loop {
				let Frame { resume, caller, .. } = frame.read();
				resume(frame);
				if !self.frame.get().is_null() {
					break None;
				}
				if caller.is_null() {
					break Some(TASKS.with(|tasks| tasks.status));
				}
				frame = caller;
			}
		});
		self.leave();
		if let Some(status) = status {
			self.finish(status, false);
		}
	}

	fn finish(&self, status: *mut u8, is_cancelled: bool) {
		let end = End {
			status,
			rank: TASKS.with(|tasks| {
				tasks.ends += 1;
				tasks.ends
			}),
			is_cancelled,
			is_full: !is_cancelled,
		};
		self.end.set(Some(end));
		if let Some(waiter) = self.waiter.take() {
			waiter.missing.update(|missing| missing - 1);
			if end.has_failed() || waiter.missing.get() == 0 {
				waiter.wake();
			} else {
				self.waiter.set(Some(waiter));
			}
		}
		if let Kind::Action(action) = &self.kind {
			action.end(self);
		}
		if self.is_detached {
			TASKS.with(|tasks| tasks.detached -= 1);
			end_drain();
			if lane() > 0 {
				workers::end_work();
			}
		}
	}

	/// Takes the outcome of a task that has ended, with its status and its block. The block is null
	/// when nothing stands there.
	pub(crate) fn give_outcome(&self) -> (&'static Outcome, *mut u8, *mut u8) {
		let end = self.end.get().expect("a task that has ended");
		self.end.set(Some(End {
			is_full: false,
			..end
		}));
		let block = match end.is_full {
			true => self.block.replace(null_mut()),
			false => null_mut(),
		};
		(self.outcome.get(), end.status, block)
	}

	/// Ends the task that waited for an action with what it gives, unless it was cancelled.
	pub(crate) fn answer(&self, outcome: &'static Outcome, status: *mut u8, block: *mut u8) {
		self.outcome.set(outcome);
		self.block.set(block);
		match self.end.get() {
			None => self.finish(status, false),
			// Dropping the task releases the outcome.
			Some(end) => self.end.set(Some(End {
				status,
				is_full: !block.is_null(),
				..end
			})),
		}
	}

	/// `task.cancel`.
	pub(crate) fn cancel(self: Rc<Self>) {
		if self.end.get().is_some() {
			return unobserved(|| self.discard_outcome());
		}
		if let Kind::Request(request) = &self.kind {
			request.withdraw();
			return self.finish(null_mut(), true);
		}
		if self.is_busy() {
			return TASKS.with(|tasks| tasks.cancellations.push_back(self));
		}
		self.enter();
		self.stop_waiting();
		let mut frame = self.frame.replace(null_mut());
		unobserved(|| {
			while !frame.is_null() {
				// SAFETY: as in `run`. A frame is destroyed after those of the calls that it waits for.
				unsafe {
					let Frame {
						destroy, caller, ..
					} = frame.read();
					destroy(frame);
					frame = caller;
				}
			}
		});
		self.leave();
		self.finish(null_mut(), true);
	}

	/// Cancels a task that has ended.
	fn discard_outcome(&self) {
		let Some(end) = self.end.get().filter(|end| end.is_full) else {
			return;
		};
		self.end.set(Some(End {
			is_cancelled: true,
			is_full: false,
			..end
		}));
		if let (Some(finalize), true) = (self.outcome.get().finalize, end.status.is_null()) {
			// SAFETY: the block holds a result, and `end` says that nobody took it.
			unsafe { finalize(self.block.get()) };
		}
		self.release_outcome(end);
		// It is now the first of the failures that this task waits for.
		if let Some(waiter) = self.waiter.take() {
			waiter.wake();
		}
	}

	/// Gives back the blocks of the result or of the error.
	fn release_outcome(&self, end: End) {
		let release = match end.status {
			status if status.is_null() => self.outcome.get().release_result,
			status if status == self.block.get() => self.outcome.get().release_error,
			_ => None,
		};
		if let Some(release) = release {
			// SAFETY: the block holds what the status says, and nobody took it.
			unsafe { release(self.block.get()) };
		}
	}
}

impl Drop for Task {
	fn drop(&mut self) {
		if let Some(end) = self.end.get().filter(|end| end.is_full) {
			self.release_outcome(end);
		}
		// SAFETY: the task owns its block.
		unsafe { fa_release(self.block.get()) };
		// A chain of any length does not use the stack.
		let mut starter = self.starter.take();
		while let Some(task) = starter.and_then(Rc::into_inner) {
			starter = task.starter.take();
		}
	}
}

fn events() -> Option<Events> {
	EVENTS.with(|events| *events)
}

fn observers() -> Option<Observers> {
	OBSERVERS.with(|observers| *observers)
}

/// Whether an observer runs, which depends on what this thread reads.
pub(crate) fn is_observing() -> bool {
	observers().is_some_and(|observers| (observers.is_observing)())
}

/// Runs code that reads for no observer.
fn unobserved<R>(code: impl FnOnce() -> R) -> R {
	let Some(observers) = observers() else {
		return code();
	};
	(observers.ignore_reads)();
	let result = code();
	(observers.resume_reads)();
	result
}

fn run_pending_blocks() {
	if let Some(observers) = observers() {
		(observers.run_pending)();
	}
}

/// The task that runs. A program whose entry cannot wait has none.
pub(crate) fn running() -> Option<Rc<Task>> {
	TASKS.with(|tasks| tasks.running.last().cloned())
}

/// Starts a task whose first frame waits before its call. Gives its handle, or null when it is
/// detached.
#[unsafe(no_mangle)]
pub extern "C" fn fa_task_start(
	frame: *mut Frame,
	outcome: &'static Outcome,
	is_detached: bool,
) -> *const Task {
	let (starter, is_blocked) = TASKS.with(|tasks| {
		tasks.detached += usize::from(is_detached);
		let starter = tasks.running.last().filter(|_| !is_detached);
		(starter.cloned(), tasks.blocking_calls > 0)
	});
	if is_detached && lane() > 0 {
		workers::add_work();
	}
	// A task that starts the next one and ends, again and again, would keep them all.
	if let Some(starter) = &starter {
		starter.living_starter();
	}
	let task = Task::new(outcome, starter, is_detached);
	task.frame.set(frame);
	if is_detached && let Some(observers) = observers() {
		(observers.keep_task)(&task);
	}
	if is_blocked {
		task.clone().run();
	} else {
		task.clone().wake();
	}
	if is_detached {
		core::ptr::null()
	} else {
		Rc::into_raw(task)
	}
}

/// Another reference to a task, for the coroutine that borrows its handle. Only the handle
/// decides when the task ends.
///
/// # Safety
/// `task` is a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_task_copy(task: *const Task) -> *const Task {
	// SAFETY: the caller lends the handle.
	Rc::into_raw(unsafe { shared(task) })
}

/// Forgets a handle.
///
/// # Safety
/// `task` is null or a live handle, which is empty afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_task_release(task: *const Task) {
	if !task.is_null() {
		// SAFETY: the handle held this reference.
		drop(unsafe { Rc::from_raw(task) });
	}
}

/// Gives its turn now to a task that stands in a queue.
///
/// # Safety
/// `task` is a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_task_begin(task: *const Task) {
	// SAFETY: the caller lends the handle.
	let task = unsafe { shared(task) };
	if let Some(place) = task.place.take() {
		TASKS.with(|tasks| tasks.turns.remove(place));
		task.run();
	}
}

/// Ends a task, or remembers to do it at the end of the turn.
///
/// # Safety
/// `task` is a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_task_cancel(task: *const Task) {
	// SAFETY: the caller lends the handle.
	unsafe { shared(task) }.cancel();
}

/// # Safety
/// `task` is a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_task_is_cancelled(task: *const Task) -> bool {
	// SAFETY: the caller lends the handle.
	unsafe { (*task).end.get() }.is_some_and(|end| end.is_cancelled)
}

/// How a task ended. The caller takes the result or the error out of the block of the task.
///
/// # Safety
/// `task` is a live handle. The task has ended, was not cancelled and is still full.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_task_result(task: *const Task) -> *mut u8 {
	// SAFETY: the caller lends the handle.
	let cell = unsafe { &(*task).end };
	let end = cell.get().expect("a task that has ended");
	cell.set(Some(End {
		is_full: false,
		..end
	}));
	end.status
}

/// Where a task leaves its result or its error.
///
/// # Safety
/// `task` is a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_task_block(task: *const Task) -> *mut u8 {
	// SAFETY: the caller lends the handle.
	unsafe { (*task).block.get() }
}

/// The same for the task that runs.
#[unsafe(no_mangle)]
pub extern "C" fn fa_running_task_block() -> *mut u8 {
	TASKS.with(|tasks| tasks.running.last().expect("a task runs").block.get())
}

/// Lets the running task wait until as many of these tasks as `missing` have succeeded, or until
/// one of them fails. Gives whether it is suspended: a blocking call waits here.
fn wait_for(tasks: Vec<Rc<Task>>, missing: usize, frame: *mut Frame) -> bool {
	let Some(waiter) = TASKS.with(|tasks| tasks.suspend(frame)) else {
		let ends = || tasks.iter().filter_map(|task| task.end.get());
		let expected = ends().count() + missing;
		wait_here(Box::new(move || {
			let ends = || tasks.iter().filter_map(|task| task.end.get());
			ends().any(End::has_failed) || ends().count() == expected
		}));
		return false;
	};
	for task in &tasks {
		task.waiter.set(Some(waiter.clone()));
	}
	waiter.missing.set(missing);
	waiter.awaited.set(tasks);
	true
}

/// Keeps the code that runs, and the other tasks of its worker, until `is_over`. The other workers of
/// the thread go on.
fn wait_here(is_over: Box<dyn Fn() -> bool>) {
	if !workers::are_open() {
		stop::blocked_forever();
	}
	let (context, running, calls) = TASKS.with(|tasks| {
		let context = tasks.running.last().map_or(0, |task| task.context);
		tasks.blocked.push(context);
		(
			context,
			take(&mut tasks.running),
			take(&mut tasks.blocking_calls),
		)
	});
	// What this code has begun says nothing about that of the other workers.
	let rounds = threads::set_rounds(None);
	let mut is_over = Some(is_over);
	let mut wait = || stacks::wait(is_over.take().expect("a single wait"));
	destructors::apart(|| match observers() {
		Some(observers) => (observers.apart)(&mut wait),
		None => wait(),
	});
	threads::set_rounds(rounds);
	let postponed = TASKS.with(|tasks| {
		(tasks.running, tasks.blocking_calls) = (running, calls);
		tasks.blocked.retain(|blocked| *blocked != context);
		let is_own = |task: &mut Rc<Task>| task.context == context;
		tasks.postponed.extract_if(.., is_own).collect::<Vec<_>>()
	});
	for task in postponed
		.into_iter()
		.filter(|task| task.end.get().is_none())
	{
		task.wake();
	}
}

/// Whether a blocking call keeps the code of the worker of this task, or that outside any worker.
pub(crate) fn is_kept(task: Option<&Task>) -> bool {
	let context = task.map_or(0, |task| task.context);
	TASKS.with(|tasks| tasks.blocked.contains(&context))
}

/// Every function that can wait receives the frame of its caller and says whether that caller
/// has to suspend itself.
///
/// # Safety
/// `task` is a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_task_wait(task: *const Task, frame: *mut Frame) -> bool {
	// SAFETY: the caller lends the handle.
	let task = unsafe { shared(task) };
	task.end.get().is_none() && wait_for([task].into(), 1, frame)
}

/// The position of the task that ended first, or of the first one that failed. Without any, gives
/// -1 when all of them have succeeded, else [`WAITS`].
///
/// # Safety
/// `tasks` is an array of live handles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_task_first(
	tasks: &Array,
	only_failures: bool,
	frame: *mut Frame,
) -> i64 {
	// SAFETY: the caller lends the array and the handles.
	let tasks: Vec<_> = unsafe {
		let handles = tasks.as_slice::<*const Task>().iter();
		handles.map(|&task| shared(task)).collect()
	};
	loop {
		let ends = (tasks.iter().enumerate())
			.filter_map(|(position, task)| Some((position, task.end.get()?)))
			.filter(|(_, end)| end.has_failed() || !only_failures);
		if let Some((position, _)) = ends.min_by_key(|(_, end)| end.rank) {
			return position as i64;
		}
		let missing = (tasks.iter())
			.filter(|task| task.end.get().is_none())
			.count();
		if missing == 0 {
			return -1;
		}
		let missing = if only_failures { missing } else { 1 };
		if wait_for(tasks.clone(), missing, frame) {
			return WAITS;
		}
	}
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_task_yield(frame: *mut Frame) -> bool {
	TASKS.with(|tasks| {
		let task = tasks.suspend(frame);
		if let Some(task) = &task {
			let place = tasks.turns.give_turn(task.clone());
			task.place.set(Some(place));
		}
		task.is_some()
	})
}

/// The number that names the next wait of the running task.
#[unsafe(no_mangle)]
pub extern "C" fn fa_task_ticket() -> i64 {
	waits::ticket() as i64
}

/// The task waits for a wake with this ticket, or for a cancellation.
#[unsafe(no_mangle)]
pub extern "C" fn fa_task_park(ticket: i64, frame: *mut Frame) -> bool {
	let is_parked = TASKS.with(|tasks| {
		let task = tasks.suspend(frame)?;
		let place = tasks.turns.park(ticket as u64, task.clone());
		task.place.set(Some(place));
		Some(())
	});
	if is_parked.is_none() {
		waits::wait(ticket as u64);
	}
	is_parked.is_some()
}

/// Keeps the thread of a lane for the code that runs until this ticket is woken.
pub(crate) fn wait_on_lane(ticket: u64) {
	TASKS.with(|tasks| tasks.tickets.insert(ticket));
	wait_here(Box::new(move || {
		!TASKS.with(|tasks| tasks.tickets.contains(&ticket))
	}));
}

/// Makes ready the task that waits with this ticket, unless it left.
#[unsafe(no_mangle)]
pub extern "C" fn fa_task_wake(ticket: i64) {
	let ticket = ticket as u64;
	if !wake_ticket(ticket) && are_running() {
		waits::wake(ticket);
	}
}

/// Tells whether a task of this thread waited with this ticket.
fn wake_ticket(ticket: u64) -> bool {
	let task = TASKS.with(|tasks| tasks.turns.take_parked(ticket));
	task.map(Task::wake).is_some()
}

/// The same on the thread that waits, for a blocking call too.
pub(crate) fn wake_waiter(ticket: u64) {
	if !wake_ticket(ticket) {
		TASKS.with(|tasks| tasks.tickets.remove(&ticket));
	}
}

/// Makes ready the tasks that other threads have woken.
pub(crate) fn wake_tickets(tickets: BTreeSet<u64>) {
	for ticket in tickets {
		wake_ticket(ticket);
	}
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_task_turn(frame: *mut Frame) -> bool {
	let is_long = now() - TASKS.with(|tasks| tasks.turn_start) > LONG_TURN;
	is_long && fa_task_yield(frame)
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_task_sleep(milliseconds: i64, frame: *mut Frame) -> bool {
	let end = end_after(milliseconds);
	let waits = suspend_until(end, frame).is_some();
	if !waits {
		sleep_until(end);
	}
	waits
}

/// The time after so many milliseconds.
pub(crate) fn end_after(milliseconds: i64) -> u64 {
	let duration = (milliseconds.max(0) as u64).saturating_mul(MILLISECOND);
	now().saturating_add(duration)
}

/// The running task, which sleeps from now on. Without any when a blocking call keeps the thread.
pub(crate) fn suspend_until(end: u64, frame: *mut Frame) -> Option<Rc<Task>> {
	TASKS.with(|tasks| {
		let task = tasks.suspend(frame)?;
		let place = tasks.turns.sleep_until(end, task.clone());
		task.place.set(Some(place));
		Some(task)
	})
}

/// The milliseconds until a time, for the calls of the system.
pub(crate) fn milliseconds_until(end: u64) -> c_int {
	let left = end.saturating_sub(now()).div_ceil(MILLISECOND);
	c_int::try_from(left).unwrap_or(c_int::MAX)
}

/// Runs the pending blocks at the end of the entry, then waits for the detached tasks. An entry
/// that cannot wait has no frame, and leaves them.
#[unsafe(no_mangle)]
pub extern "C" fn fa_task_drain(frame: *mut Frame) -> bool {
	run_pending_blocks();
	TASKS.with(|tasks| {
		if tasks.detached == 0 && !workers::have_work() || frame.is_null() {
			tasks.is_closing = true;
			return false;
		}
		tasks.drain = tasks.suspend(frame);
		true
	})
}

/// Makes ready the entry that waits for the detached tasks, once this thread has none left. It then
/// asks for those of the other threads.
pub(crate) fn end_drain() {
	let drain = TASKS.with(|tasks| tasks.drain.take_if(|_| tasks.detached == 0));
	drain.into_iter().for_each(Task::wake);
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_task_is_closing() -> bool {
	TASKS.with(|tasks| tasks.is_closing)
}

/// Suspends the caller of a call that waits.
///
/// # Safety
/// `frame` is that of the caller of the last function that suspended itself.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_task_await(frame: *mut Frame) {
	let callee = TASKS.with(|tasks| core::mem::replace(&mut tasks.suspended, frame));
	// SAFETY: the callee is suspended, and nothing else knows its frame.
	unsafe { (*callee).caller = frame };
}

/// Remembers how a call that can wait ended, for a caller that waits for it.
#[unsafe(no_mangle)]
pub extern "C" fn fa_task_return(status: *mut u8) {
	TASKS.with(|tasks| tasks.status = status);
}

/// How the call that the caller waited for ended.
#[unsafe(no_mangle)]
pub extern "C" fn fa_task_status() -> *mut u8 {
	TASKS.with(|tasks| tasks.status)
}

/// Keeps the thread until [`fa_close_blocking_call`].
#[unsafe(no_mangle)]
pub extern "C" fn fa_open_blocking_call() {
	TASKS.with(|tasks| tasks.blocking_calls += 1);
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_close_blocking_call() {
	TASKS.with(|tasks| tasks.blocking_calls -= 1);
}

/// Makes the task of the entry, which runs from now on.
#[unsafe(no_mangle)]
pub extern "C" fn fa_open_tasks() {
	let root = Task::new(&NO_OUTCOME, None, false);
	let turn_start = now();
	TASKS.with(|tasks| {
		tasks.running.push(root);
		tasks.turn_start = turn_start;
	});
}

/// Gives the turns until the task of the entry has ended. Gives its status.
#[unsafe(no_mangle)]
pub extern "C" fn fa_run_tasks() -> *mut u8 {
	let root = TASKS
		.with(|tasks| tasks.running.pop())
		.expect("a task runs");
	if root.frame.get().is_null() {
		root.finish(fa_task_status(), false);
	}
	loop {
		end_turn();
		stacks::go_on(true);
		if let Some(end) = root.end.get()
			&& !workers::have_work()
		{
			workers::close();
			return end.status;
		}
		give_turn();
	}
}

/// Gives the turns of a thread of the workers, until the program ends it.
pub(crate) fn run_lane() {
	while !TASKS.with(|tasks| tasks.is_closing) {
		give_turn();
		end_turn();
		stacks::go_on(true);
	}
}

/// Ends the thread after this turn.
pub(crate) fn close() {
	TASKS.with(|tasks| tasks.is_closing = true);
}

/// Runs the pending blocks and carries out the cancellations that wait, until nothing is left. Those
/// of a worker that a blocking call keeps are for the end of its own turn.
pub(crate) fn end_turn() {
	let next_cancellation = |tasks: &mut Tasks| {
		let is_free = |task: &Rc<Task>| !tasks.blocked.contains(&task.context);
		let position = tasks.cancellations.iter().position(is_free)?;
		tasks.cancellations.remove(position)
	};
	run_pending_blocks();
	while let Some(task) = TASKS.with(next_cancellation) {
		task.cancel();
		run_pending_blocks();
	}
}

pub(crate) fn give_turn() {
	let has_received = workers::are_open() && workers::receive();
	// What the workers show can have changed.
	if has_received {
		end_turn();
	}
	let now = now();
	let events = events().filter(|events| (events.are_awaited)());
	if let Some(events) = events
		&& now - TASKS.with(|tasks| tasks.events_time) > HIDDEN_EVENTS
	{
		TASKS.with(|tasks| tasks.events_time = now);
		(events.wait)(Some(now));
	}
	while let Some(task) = TASKS.with(|tasks| tasks.turns.wake(now)) {
		task.wake();
	}
	let next = TASKS.with(|tasks| {
		tasks.turn_start = now;
		tasks.turns.next_turn().ok_or(tasks.turns.first_end())
	});
	if let Err(end) = next
		&& workers::are_open()
	{
		// A message can be what a blocking call waits for.
		if !has_received {
			workers::rest(end, events);
		}
		return;
	}
	if next.is_err() {
		// Someone can read what the program wrote while it waits.
		fa_flush();
	}
	match (next, events) {
		(Ok(task), _) if TASKS.with(|tasks| tasks.blocked.contains(&task.context)) => {
			task.place.take();
			TASKS.with(|tasks| tasks.postponed.push(task));
		}
		(Ok(task), _) => task.run(),
		(Err(end), Some(events)) => (events.wait)(end),
		(Err(Some(end)), None) => sleep_until(end),
		(Err(None), None) => stop::nothing_to_run(),
	}
}

/// The time of a clock that never goes back.
pub(crate) fn now() -> u64 {
	time_of(libc::CLOCK_MONOTONIC)
}

/// The milliseconds since the beginning of 1970, for `std.time.now`.
#[unsafe(no_mangle)]
pub extern "C" fn fa_read_clock() -> i64 {
	(time_of(libc::CLOCK_REALTIME) / MILLISECOND) as i64
}

fn time_of(clock: libc::clockid_t) -> u64 {
	let mut time = MaybeUninit::<libc::timespec>::uninit();
	// SAFETY: the system fills the time.
	let time = unsafe {
		libc::clock_gettime(clock, time.as_mut_ptr());
		time.assume_init()
	};
	time.tv_sec as u64 * SECOND + time.tv_nsec as u64
}

/// Keeps the thread until a time.
fn sleep_until(end: u64) {
	let time = libc::timespec {
		tv_sec: (end / SECOND) as libc::time_t,
		tv_nsec: (end % SECOND) as libc::c_long,
	};
	// SAFETY: the time is readable. A signal ends a sleep too early.
	while unsafe {
		libc::clock_nanosleep(
			libc::CLOCK_MONOTONIC,
			libc::TIMER_ABSTIME,
			&time,
			null_mut(),
		)
	} == libc::EINTR
	{}
}

/// Forgets every task, for the search of leaks.
#[cfg(feature = "checked")]
pub(crate) fn forget() {
	drop(TASKS.with(|tasks| core::mem::replace(tasks, Tasks::FRESH)));
}

#[cfg(test)]
mod tests {
	extern crate std;

	use core::cell::RefCell;
	use std::boxed::Box;
	use std::vec;

	use super::*;

	static NOTHING: Outcome = Outcome {
		size: 0,
		release_result: None,
		release_error: None,
		finalize: None,
	};

	/// A coroutine written by hand: its body says whether it waits.
	#[repr(C)]
	struct Script {
		frame: Frame,
		body: Box<dyn FnMut(*mut Frame) -> bool>,
	}

	unsafe extern "C" fn resume(frame: *mut Frame) {
		let script = frame.cast::<Script>();
		// SAFETY: `script` made this frame, which ends once.
		unsafe {
			if !((*script).body)(frame) {
				fa_task_return(null_mut());
				destroy(frame);
			}
		}
	}

	unsafe extern "C" fn destroy(frame: *mut Frame) {
		// SAFETY: as above.
		drop(unsafe { Box::from_raw(frame.cast::<Script>()) });
	}

	fn script(body: impl FnMut(*mut Frame) -> bool + 'static) -> *mut Frame {
		let frame = Frame {
			resume,
			destroy,
			caller: null_mut(),
		};
		let body = Box::new(body);
		Box::into_raw(Box::new(Script { frame, body })).cast()
	}

	/// What the tasks of a test do, in order.
	type Journal = Rc<RefCell<Vec<&'static str>>>;

	/// Writes a word when the frame that holds it ends.
	struct Drops(Journal, &'static str);

	impl Drop for Drops {
		fn drop(&mut self) {
			self.0.borrow_mut().push(self.1);
		}
	}

	/// Runs a program whose entry is `body`, from its first turn.
	fn run(body: impl FnMut(*mut Frame) -> bool + 'static) {
		fa_open_tasks();
		let entry = script(body);
		// SAFETY: the entry starts as a task does, without the executor.
		unsafe { resume(entry) };
		assert!(fa_run_tasks().is_null());
		drop(TASKS.with(|tasks| core::mem::replace(tasks, Tasks::FRESH)));
	}

	/// All in one test: the tasks of a program belong to one thread.
	#[test]
	fn tasks_take_turns_and_leave_their_frames() {
		turns();
		sleeps();
		cancellation();
	}

	fn turns() {
		let journal = Journal::default();
		let start = |words: [&'static str; 2]| {
			let journal = journal.clone();
			let mut words = words.into_iter();
			let body = move |frame| {
				journal.borrow_mut().push(words.next().expect("a turn"));
				words.len() > 0 && fa_task_yield(frame)
			};
			fa_task_start(script(body), &NOTHING, false)
		};
		let tasks = [start(["a", "c"]), start(["b", "d"])];
		let mut left = vec![tasks[1], tasks[0]];
		run(move |frame| {
			while let Some(task) = left.pop() {
				// SAFETY: the handles live until the end of the test.
				if unsafe { fa_task_wait(task, frame) } {
					return true;
				}
			}
			false
		});
		assert_eq!(*journal.borrow(), ["a", "b", "c", "d"]);
		for task in tasks {
			// SAFETY: the last use of the handle.
			unsafe { fa_task_release(task) };
		}
	}

	fn sleeps() {
		let journal = Journal::default();
		let inner = journal.clone();
		run(move |frame| {
			let turn = inner.borrow().len();
			let sleep = |word, duration| {
				let journal = inner.clone();
				let mut is_first = true;
				let body = move |frame| {
					if core::mem::take(&mut is_first) {
						return fa_task_sleep(duration, frame);
					}
					journal.borrow_mut().push(word);
					false
				};
				fa_task_start(script(body), &NOTHING, true);
			};
			if turn == 0 {
				sleep("long", 4);
				sleep("short", 1);
				sleep("past", -5);
			}
			fa_task_drain(frame)
		});
		assert_eq!(*journal.borrow(), ["past", "short", "long"]);
	}

	fn cancellation() {
		let journal = Journal::default();
		let inner = Drops(journal.clone(), "inner");
		let outer = Drops(journal.clone(), "outer");
		let callee = script(move |frame| {
			let _ = &inner;
			fa_task_sleep(i64::MAX, frame)
		});
		let caller = script(move |frame| {
			let _ = &outer;
			// SAFETY: a call that waits, as generated code writes it.
			unsafe {
				resume(callee);
				fa_task_await(frame);
			}
			true
		});
		let task = fa_task_start(caller, &NOTHING, false);
		let entry = journal.clone();
		let mut is_first = true;
		run(move |frame| {
			if core::mem::take(&mut is_first) {
				return fa_task_yield(frame);
			}
			// SAFETY: the handle lives until the end of the test.
			unsafe {
				assert!(!fa_task_is_cancelled(task));
				fa_task_cancel(task);
				assert!(fa_task_is_cancelled(task));
				assert!(!fa_task_wait(task, frame));
			}
			entry.borrow_mut().push("cancelled");
			false
		});
		assert_eq!(*journal.borrow(), ["inner", "outer", "cancelled"]);
		// SAFETY: the last use of the handle.
		unsafe { fa_task_release(task) };
	}

	#[test]
	fn a_long_chain_of_starters_does_not_use_the_stack() {
		let first = Task::new(&NOTHING, None, false);
		let chain = || {
			(0..1_000_000).fold(first.clone(), |starter, _| {
				Task::new(&NOTHING, Some(starter), false)
			})
		};
		drop(chain());
		assert_eq!(Rc::strong_count(&first), 1);

		let last = Task::new(&NOTHING, Some(first.clone()), false);
		assert!(
			last.living_starter()
				.is_some_and(|starter| Rc::ptr_eq(&starter, &first))
		);
		first.end.set(Some(End {
			status: null_mut(),
			rank: 0,
			is_cancelled: false,
			is_full: true,
		}));
		assert!(last.living_starter().is_none());
		assert_eq!(Rc::strong_count(&first), 1);
	}
}
