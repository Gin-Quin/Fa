//! The workers of a program: `design/threads.md`.
//!
//! A lane is a thread with a scheduler of its own. The first one is the thread of the program. An
//! action stays on the lane that receives it, and its worker with it as long as it has some. The
//! lanes only share messages, so no task of the runtime is ever read by two threads.

use alloc::collections::{BTreeMap, VecDeque};
use alloc::rc::Rc;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::cell::Cell;
use core::ffi::{c_int, c_void};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering::*};

use crate::Global;
use crate::environments::{Environment, fa_environment_copy, fa_environment_release};
use crate::locks::{Shared, look};
use crate::output::fa_flush;
use crate::shown::{Follow, Shown};
use crate::strings;
use crate::tasks::{self, Events, Frame, Outcome, Task, milliseconds_until};
use crate::threads::{self, cores, lane};
use crate::waits::{self, Lanes};

/// More lanes than any program needs. A ticket holds the number of its lane.
pub(crate) const LANES: usize = 256;
/// The number of the threads that only take rounds of a loop. No lane has it.
pub(crate) const HELPER: usize = LANES - 1;

struct Lane {
	mail: Shared<Mail>,
	/// The accepted actions that have not ended.
	actions: AtomicU32,
	/// A file of the system that ends the sleep of the thread.
	bell: AtomicI32,
}

struct Mail {
	messages: VecDeque<Message>,
	/// Whether the thread sleeps. Then, whether nothing but a message can end its sleep.
	sleep: Option<bool>,
}

/// What a lane asks of another one.
enum Message {
	Act(Act),
	/// The caller of an action no longer waits for it.
	Withdraw {
		worker: usize,
		number: u64,
	},
	/// The outcome of an action, for the task that waits for it.
	Answer {
		waiting: *const Task,
		outcome: &'static Outcome,
		status: *mut u8,
		block: *mut u8,
	},
	Wake(u64),
	/// A worker shows something else, or nothing any more.
	Follow(Follow, Arc<Shown>),
	/// No action is left anywhere.
	Rest,
	Stop,
}

// SAFETY: what a message designates belongs to the lane that receives it.
unsafe impl Send for Message {}

struct Act {
	action: Action,
	frame: *mut Frame,
	outcome: &'static Outcome,
}

/// A call in the queue of a worker.
pub(crate) struct Action {
	number: u64,
	/// The handle of the worker, which lives until the end of the action.
	handle: *mut Environment,
	worker: *const Worker,
	/// The task that waits for the outcome, and its lane.
	caller: Option<(usize, *const Task)>,
	has_begun: Cell<bool>,
}

/// What a waiting task has to say when it is cancelled.
pub(crate) struct Request {
	number: u64,
	worker: usize,
	lane: usize,
}

/// What stands after the contents of a worker.
#[repr(C)]
pub struct Worker {
	/// Its lane, shifted by [`COUNT`], and its number of actions. Without any, it can go to another
	/// lane.
	place: AtomicU64,
	shown: Option<Arc<Shown>>,
}

/// The generator leaves this room for it.
const _: () = assert!(size_of::<Worker>() == 16);

const COUNT: u32 = 32;

static LANE: [Lane; LANES] = [const {
	Lane {
		mail: Shared::new(Mail {
			messages: VecDeque::new(),
			sleep: None,
		}),
		actions: AtomicU32::new(0),
		bell: AtomicI32::new(-1),
	}
}; LANES];

/// The threads of the lanes after the first one. Its lock lets one lane open at a time.
static THREADS: Shared<Vec<libc::pthread_t>> = Shared::new(Vec::new());
/// How many lanes there are, or zero before the first action.
static OPEN: AtomicU32 = AtomicU32::new(0);
/// The actions, and the tasks without a handle of the lanes after the first one.
static WORK: AtomicU64 = AtomicU64::new(0);

/// The actions of each worker that has some on this lane. The first one keeps the worker until its
/// end, and only this one can be ready.
static QUEUES: Global<BTreeMap<usize, VecDeque<Rc<Task>>>> = Global::new();

/// Whether the program has lanes.
pub(crate) fn are_open() -> bool {
	OPEN.load(Relaxed) > 0
}

/// Whether the end of the program has to wait for a lane.
pub(crate) fn have_work() -> bool {
	WORK.load(Acquire) > 0
}

pub(crate) fn add_work() {
	WORK.fetch_add(1, Relaxed);
}

pub(crate) fn end_work() {
	if WORK.fetch_sub(1, AcqRel) == 1 {
		post(0, Message::Rest);
	}
}

fn post(lane: usize, message: Message) {
	let lane = &LANE[lane];
	let slept = lane.mail.with(|mail| {
		mail.messages.push_back(message);
		let slept = mail.sleep.take();
		if slept == Some(true) {
			waits::add_active();
		}
		slept.is_some()
	});
	if slept {
		let one = 1u64;
		// SAFETY: the system reads eight bytes.
		unsafe { libc::write(lane.bell.load(Relaxed), (&raw const one).cast(), 8) };
	}
}

/// Asks a lane to look again at what a worker shows.
pub(crate) fn ask(lane: usize, follow: Follow, shown: Arc<Shown>) {
	post(lane, Message::Follow(follow, shown));
}

/// Makes ready the task that waits with this ticket, on its lane.
fn wake_ticket(ticket: u64) {
	post(waits::lane_of(ticket), Message::Wake(ticket));
}

/// Opens one more lane. The first call also opens that of the program.
fn open() -> Option<usize> {
	extern "C" fn enter(lane: *mut c_void) -> *mut c_void {
		threads::enter(lane as usize, tasks::run_lane);
		null_mut()
	}

	let ring = |lane: usize| {
		// SAFETY: the call only makes a file.
		let bell = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
		LANE[lane].bell.store(bell, Relaxed);
		bell >= 0
	};
	if !are_open() && !ring(0) {
		return None;
	}
	if !are_open() {
		waits::open_lanes(Lanes {
			wait: tasks::wait_on_lane,
			wake: wake_ticket,
		});
		OPEN.store(1, Relaxed);
		threads::begin();
	}
	THREADS.with(|threads| {
		let lane = OPEN.load(Relaxed) as usize;
		if lane > most() || !ring(lane) {
			return None;
		}
		OPEN.fetch_add(1, Relaxed);
		let Some(thread) = threads::start(enter, lane as *mut c_void) else {
			OPEN.fetch_sub(1, Relaxed);
			LANE[lane].close_bell();
			return None;
		};
		threads.push(thread);
		Some(lane)
	})
}

/// The threads that run actions, at most.
fn most() -> usize {
	(cores() as usize).min(HELPER - 1)
}

impl Lane {
	fn close_bell(&self) {
		// SAFETY: nothing rings the bell any more.
		unsafe { libc::close(self.bell.swap(-1, Relaxed)) };
	}
}

/// The lane for a worker that has no action: its last one if it is free, else another free one, a
/// new one, or the one with the fewest actions.
fn choose(last: usize) -> usize {
	let actions = |lane: &usize| LANE[*lane].actions.load(Relaxed);
	let lanes = OPEN.load(Relaxed) as usize;
	let others = || 1..lanes;
	(Some(last).filter(|last| *last > 0 && actions(last) == 0))
		.or_else(|| others().find(|lane| actions(lane) == 0))
		.or_else(|| (lanes <= most()).then(open).flatten())
		.or_else(|| others().min_by_key(actions))
		.unwrap_or(0)
}

impl Worker {
	pub(crate) fn new(shown: Option<Arc<Shown>>) -> Self {
		let place = AtomicU64::new(0);
		Self { place, shown }
	}

	pub(crate) fn shown(&self) -> Option<&Arc<Shown>> {
		self.shown.as_ref()
	}

	/// Counts one more action, and gives the lane that runs it.
	fn enter(&self) -> usize {
		let mut place = self.place.load(Relaxed);
		loop {
			let (last, count) = ((place >> COUNT) as usize, place as u32);
			let lane = if count == 0 { choose(last) } else { last };
			let next = (lane as u64) << COUNT | u64::from(count + 1);
			match (self.place).compare_exchange(place, next, AcqRel, Relaxed) {
				Ok(_) => return lane,
				Err(known) => place = known,
			}
		}
	}
}

/// Puts a call at the end of the queue of its worker. Gives the handle of a task that waits for the
/// outcome, or null when nothing keeps one.
///
/// # Safety
/// `handle` is a live handle of the worker, and `worker` stands after its contents.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_task_send(
	frame: *mut Frame,
	outcome: &'static Outcome,
	is_detached: bool,
	handle: *mut Environment,
	worker: *const Worker,
) -> *const Task {
	static NUMBERS: AtomicU64 = AtomicU64::new(0);
	let number = NUMBERS.fetch_add(1, Relaxed);
	add_work();
	// SAFETY: the caller lends the handle, whose block holds the worker.
	let (handle, lane) = unsafe { (fa_environment_copy(handle), (*worker).enter()) };
	LANE[lane].actions.fetch_add(1, Relaxed);
	let waiting = (!is_detached).then(|| {
		Task::waiting(Request {
			number,
			worker: worker as usize,
			lane,
		})
	});
	let caller = (waiting.as_ref()).map(|task| (threads::lane(), Rc::into_raw(task.clone())));
	let action = Action {
		number,
		handle,
		worker,
		caller,
		has_begun: Cell::new(false),
	};
	let act = Act {
		action,
		frame,
		outcome,
	};
	post(lane, Message::Act(act));
	waiting.map_or(null_mut(), |task| Rc::into_raw(task).cast_mut())
}

impl Action {
	pub(crate) fn begin(&self) {
		self.has_begun.set(true);
	}

	/// The address that tells its worker from the other ones.
	pub(crate) fn worker(&self) -> usize {
		self.worker as usize
	}

	/// Shows what the worker has become, gives the outcome to the task that waits for it, then the
	/// worker to its next action.
	pub(crate) fn end(&self, task: &Task) {
		// SAFETY: the action holds the handle.
		let shown = unsafe { (*self.worker).shown() };
		// An action that never began can end in the middle of another one.
		if let Some(shown) = shown.filter(|_| self.has_begun.get()) {
			shown.update(self.handle);
		}
		if let Some((lane, waiting)) = self.caller {
			let (outcome, status, block) = task.give_outcome();
			let answer = Message::Answer {
				waiting,
				outcome,
				status,
				block,
			};
			post(lane, answer);
		}
		let next = QUEUES.with(|queues| {
			let queue = queues.get_mut(&self.worker()).expect("a queue");
			let place = queue.iter().position(|other| core::ptr::eq(&**other, task));
			let place = place.expect("an action of the queue");
			queue.remove(place);
			if queue.is_empty() {
				queues.remove(&self.worker());
				return None;
			}
			queue.front().filter(|_| place == 0).cloned()
		});
		next.into_iter().for_each(Task::wake);
		LANE[lane()].actions.fetch_sub(1, Relaxed);
		// SAFETY: the action holds the handle until here.
		unsafe {
			(*self.worker).place.fetch_sub(1, AcqRel);
			fa_environment_release(self.handle);
		}
		end_work();
	}
}

impl Request {
	pub(crate) fn withdraw(&self) {
		let (worker, number) = (self.worker, self.number);
		post(self.lane, Message::Withdraw { worker, number });
	}
}

impl Act {
	fn accept(self) {
		let worker = self.action.worker();
		let task = Task::acting(self.action, self.frame, self.outcome);
		let is_first = QUEUES.with(|queues| {
			let queue = queues.entry(worker).or_default();
			queue.push_back(task.clone());
			queue.len() == 1
		});
		if is_first {
			task.wake();
		}
	}
}

/// Takes the messages of this lane. Tells whether there were some.
pub(crate) fn receive() -> bool {
	let messages = LANE[lane()]
		.mail
		.with(|mail| core::mem::take(&mut mail.messages));
	let has_received = !messages.is_empty();
	if has_received {
		// Another thread can have written a text in a block that this one knew.
		strings::forget_any_cursor();
	}
	for message in messages {
		match message {
			Message::Act(act) => act.accept(),
			Message::Withdraw { worker, number } => {
				let is_it = |task: &&Rc<Task>| {
					let action = task.action().expect("an action");
					action.number == number && !action.has_begun.get()
				};
				let task = QUEUES.with(|queues| queues.get(&worker)?.iter().find(is_it).cloned());
				task.into_iter().for_each(Task::cancel);
			}
			Message::Answer {
				waiting,
				outcome,
				status,
				block,
			} => {
				// SAFETY: the message holds a reference to the task, which belongs to this lane.
				unsafe { Rc::from_raw(waiting) }.answer(outcome, status, block);
			}
			Message::Wake(ticket) => tasks::wake_waiter(ticket),
			Message::Follow(follow, shown) => follow(&shown),
			Message::Rest => tasks::end_drain(),
			Message::Stop => tasks::close(),
		}
	}
	has_received
}

/// Sleeps until a message, a time, or a socket.
pub(crate) fn rest(end: Option<u64>, events: Option<Events>) {
	let lane = &LANE[lane()];
	let has_mail = || lane.mail.with(|mail| !mail.messages.is_empty());
	if look(has_mail) {
		return;
	}
	fa_flush();
	let can_end = end.is_some() || events.is_some();
	let sleeps = lane.mail.with(|mail| {
		let sleeps = mail.messages.is_empty();
		if sleeps {
			mail.sleep = Some(!can_end);
			if !can_end {
				waits::end_active();
			}
		}
		sleeps
	});
	if !sleeps {
		return;
	}
	let file = |file: c_int| libc::pollfd {
		fd: file,
		events: libc::POLLIN,
		revents: 0,
	};
	// The system ignores a negative number.
	let sockets = events.map_or(-1, |events| (events.file)());
	let mut files = [file(lane.bell.load(Relaxed)), file(sockets)];
	let time = end.map_or(-1, milliseconds_until);
	let mut count = 0u64;
	// SAFETY: the system reads and writes both requests, then eight bytes.
	unsafe {
		libc::poll(files.as_mut_ptr(), 2, time);
		libc::read(files[0].fd, (&raw mut count).cast(), 8);
	}
	lane.mail.with(|mail| {
		if mail.sleep.take() == Some(true) {
			waits::add_active();
		}
	});
	if let Some(events) = events.filter(|_| files[1].revents != 0) {
		(events.wait)(Some(0));
	}
}

/// Ends the lanes once the entry has ended.
pub(crate) fn close() {
	if !are_open() {
		return;
	}
	let threads = THREADS.with(core::mem::take);
	for lane in 1..=threads.len() {
		post(lane, Message::Stop);
	}
	for thread in threads {
		// SAFETY: nothing else waits for the thread.
		unsafe { libc::pthread_join(thread, null_mut()) };
	}
	// The outcome of an action that nobody waited for can still be here.
	receive();
	QUEUES.with(|queues| *queues = BTreeMap::new());
	for lane in LANE.iter().take(OPEN.swap(0, Relaxed) as usize) {
		lane.close_bell();
		lane.mail.with(|mail| mail.messages = VecDeque::new());
	}
	threads::end();
	waits::close();
}
