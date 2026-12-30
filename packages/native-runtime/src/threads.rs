//! The threads of a program: `design/threads.md`.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::vec::Vec;
use core::cell::{Cell, UnsafeCell};
use core::ffi::c_void;
use core::mem::MaybeUninit;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

use crate::locks::Shared;
use crate::memory::{fa_allocate, fa_release};
use crate::{tasks, waits};

/// What every thread reads all the time. Nothing that one of them writes stands in the same lines of
/// the caches, which would slow the others down.
#[repr(align(128))]
struct Known {
	/// Whether other threads than the first one run. Without any, nothing here costs more than
	/// this question.
	are_running: AtomicBool,
	/// Where the system keeps the address of the running [`Thread`].
	current: AtomicU32,
}

static KNOWN: Known = Known {
	are_running: AtomicBool::new(false),
	current: AtomicU32::new(0),
};

pub(crate) fn are_running() -> bool {
	KNOWN.are_running.load(Relaxed)
}

/// How a thread starts with a state of its own.
pub(crate) trait Fresh {
	const FRESH: Self;
}

impl<T> Fresh for Option<T> {
	const FRESH: Self = None;
}

impl<T> Fresh for Vec<T> {
	const FRESH: Self = Self::new();
}

impl<T> Fresh for VecDeque<T> {
	const FRESH: Self = Self::new();
}

impl<Key, Value> Fresh for BTreeMap<Key, Value> {
	const FRESH: Self = Self::new();
}

/// State of the runtime, which each thread has for itself. The first thread has its own here.
pub(crate) struct Global<T>(UnsafeCell<T>);

// SAFETY: only the first thread reaches the state inside.
unsafe impl<T> Sync for Global<T> {}

impl<T: Fresh> Global<T> {
	pub const fn new() -> Self {
		Self(UnsafeCell::new(T::FRESH))
	}

	/// Lends the state to `change`, which must not reach the same state again.
	pub fn with<R>(&self, change: impl FnOnce(&mut T) -> R) -> R {
		let state = match Thread::current() {
			None => self.0.get(),
			Some(thread) => thread.state(self),
		};
		// SAFETY: one thread, and no function of the runtime calls generated code from here.
		change(unsafe { &mut *state })
	}

	/// The same, unless the thread has no such state yet.
	pub fn with_known(&self, change: impl FnOnce(&mut T)) {
		let state = match Thread::current() {
			None => Some(self.0.get()),
			Some(thread) => thread.known(self),
		};
		if let Some(state) = state {
			// SAFETY: as above.
			change(unsafe { &mut *state });
		}
	}
}

/// The state that a thread made for one [`Global`].
#[derive(Clone, Copy)]
struct Owned {
	/// The address of this [`Global`].
	global: *const c_void,
	state: *mut c_void,
	release: unsafe fn(*mut c_void),
}

/// More than the number of [`Global`]s.
const STATES: usize = 24;

/// Another thread than the first one. Its table has a fixed size: an allocation reads some states.
struct Thread {
	/// The first thread is number 1.
	number: u32,
	states: [Cell<Option<Owned>>; STATES],
}

impl Thread {
	/// The running thread, or `None` for the first one.
	fn current<'a>() -> Option<&'a Self> {
		if !are_running() {
			return None;
		}
		// SAFETY: the address is null or that of the thread, which lasts as long as it runs.
		unsafe { (libc::pthread_getspecific(KNOWN.current.load(Relaxed)).cast::<Self>()).as_ref() }
	}

	fn known<T>(&self, global: &Global<T>) -> Option<*mut T> {
		let global = (&raw const *global).cast();
		let mut states = self.states.iter().map_while(Cell::get);
		states
			.find(|owned| owned.global == global)
			.map(|owned| owned.state.cast())
	}

	fn state<T: Fresh>(&self, global: &Global<T>) -> *mut T {
		/// # Safety
		/// The state is a box of this type, which nothing uses afterwards.
		unsafe fn release<T>(state: *mut c_void) {
			// SAFETY: the caller gives the box.
			drop(unsafe { Box::from_raw(state.cast::<T>()) });
		}
		self.known(global).unwrap_or_else(|| {
			let state = Box::into_raw(Box::new(T::FRESH));
			let mut places = self.states.iter();
			let place = places.find(|place| place.get().is_none());
			place.expect("a place for each state").set(Some(Owned {
				global: (&raw const *global).cast(),
				state: state.cast(),
				release: release::<T>,
			}));
			state
		})
	}
}

impl Drop for Thread {
	fn drop(&mut self) {
		// The end of a state can read those made before it.
		for place in self.states.iter().rev() {
			if let Some(owned) = place.take() {
				// SAFETY: the thread ends, and its table was the only one to know this state.
				unsafe { (owned.release)(owned.state) };
			}
		}
	}
}

/// The number of the running thread. None is zero.
pub(crate) fn number() -> u32 {
	Thread::current().map_or(1, |thread| thread.number)
}

/// Runs some rounds in a row, from the first number to the last one as the loop writes it. Gives
/// null, or the address of the error once it stands there.
type Code = unsafe extern "C" fn(frame: *mut u8, first: i64, end: i64, error: *mut u8) -> *mut u8;

/// A loop whose rounds several threads take.
#[repr(C)]
pub struct Rounds {
	first: i64,
	/// The number of the last round, or the one after it.
	end: i64,
	is_inclusive: bool,
	/// How many threads the program asks for. Zero leaves the choice to the runtime.
	threads: i64,
	code: Code,
	frame: *mut u8,
	/// The place of the error that leaves the loop, with its size and what gives back its blocks.
	error: *mut u8,
	error_size: usize,
	release_error: Option<unsafe extern "C" fn(*mut u8)>,
}

/// What the threads of a loop share. The rounds count from zero.
struct Work<'a> {
	rounds: &'a Rounds,
	count: u64,
	/// How many threads take rounds: those that the loop asks for, then those that the system gives.
	threads: AtomicU64,
	/// The first round that nobody has taken.
	next: AtomicU64,
	/// The start of the first group that failed, or `count`. The groups after it are useless.
	failed: AtomicU64,
	/// Held by the thread that writes its error.
	failure: Shared<()>,
}

// SAFETY: the rounds write different parts of the frame, and the errors come one at a time.
unsafe impl Sync for Work<'_> {}

impl Work<'_> {
	/// Takes rounds until none is left.
	fn run(&self) {
		let error = match self.rounds.error_size {
			0 => null_mut(),
			size => fa_allocate(size),
		};
		while let Some((start, end)) = self.take() {
			let number = |round: u64| self.rounds.first.wrapping_add_unsigned(round);
			let end = number(end - u64::from(self.rounds.is_inclusive));
			// SAFETY: the generator wrote the code for this frame and for this error.
			let status =
				unsafe { (self.rounds.code)(self.rounds.frame, number(start), end, error) };
			if !status.is_null() {
				self.fail(start, error);
			}
		}
		// SAFETY: this thread allocated the block.
		unsafe { fa_release(error) };
	}

	/// The next group of rounds. The groups get smaller, so that the threads end together.
	fn take(&self) -> Option<(u64, u64)> {
		let mut start = self.next.load(Relaxed);
		loop {
			let left = self.failed.load(Relaxed).checked_sub(start)?;
			if left == 0 {
				return None;
			}
			let end = start + (left / self.threads.load(Relaxed) / 2).max(1);
			match (self.next).compare_exchange_weak(start, end, Relaxed, Relaxed) {
				Ok(_) => return Some((start, end)),
				Err(taken) => start = taken,
			}
		}
	}

	/// Keeps the error of the first round that fails, as if the rounds were in order: every round
	/// before it runs too.
	fn fail(&self, start: u64, error: *mut u8) {
		self.failure.with(|()| {
			let known = self.failed.load(Relaxed);
			let useless = if start < known {
				self.rounds.error
			} else {
				error
			};
			if let Some(release) = self.rounds.release_error
				&& (start > known || known < self.count)
			{
				// SAFETY: the place holds an error that nobody reads.
				unsafe { release(useless) };
			}
			if start < known {
				// SAFETY: both places have the size of the error, which moves.
				unsafe {
					(self.rounds.error).copy_from_nonoverlapping(error, self.rounds.error_size)
				};
				self.failed.store(start, Relaxed);
			}
		});
	}
}

/// Runs the rounds of a loop, on several threads when it is worth it. Gives null, or the place of
/// the error that leaves the loop.
///
/// # Safety
/// The generator wrote `rounds` for the code that it holds.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_run_rounds(rounds: &Rounds) -> *mut u8 {
	let count = i128::from(rounds.end) - i128::from(rounds.first) + i128::from(rounds.is_inclusive);
	// Nobody sees the end of a loop over all the integers.
	let count = u64::try_from(count.max(0)).unwrap_or(u64::MAX);
	if count == 0 {
		return null_mut();
	}
	let threads = match u64::try_from(rounds.threads) {
		// The rounds of an inner loop stay on the thread of the outer one.
		_ if are_running() => 1,
		// An observer depends on what its thread reads.
		_ if tasks::is_observing() => 1,
		Ok(threads @ 1..) => threads.min(count),
		_ => cores().min(count),
	};
	if threads == 1 {
		// SAFETY: the generator wrote the code for this frame and for this error.
		return unsafe { (rounds.code)(rounds.frame, rounds.first, rounds.end, rounds.error) };
	}
	let work = Work {
		rounds,
		count,
		threads: AtomicU64::new(threads),
		next: AtomicU64::new(0),
		failed: AtomicU64::new(count),
		failure: Shared::new(()),
	};
	share(&work);
	match work.failed.into_inner() < count {
		true => rounds.error,
		false => null_mut(),
	}
}

/// The number of threads that the system lets the program use at once.
fn cores() -> u64 {
	let mut set = MaybeUninit::<libc::cpu_set_t>::zeroed();
	// SAFETY: the system writes at most this size.
	unsafe {
		libc::sched_getaffinity(0, size_of::<libc::cpu_set_t>(), set.as_mut_ptr());
		libc::CPU_COUNT(set.assume_init_ref()).max(1) as u64
	}
}

/// Works on this thread and on new ones, until all of them end.
fn share(work: &Work) {
	extern "C" fn enter(work: *mut c_void) -> *mut c_void {
		static LAST: AtomicU32 = AtomicU32::new(1);
		let thread = Thread {
			number: LAST.fetch_add(1, Relaxed) + 1,
			states: [const { Cell::new(None) }; STATES],
		};
		// SAFETY: the first thread keeps the work until this one ends.
		unsafe {
			libc::pthread_setspecific(KNOWN.current.load(Relaxed), (&raw const thread).cast());
			#[cfg(feature = "program")]
			crate::program::report_stack_overflows();
			(*work.cast::<Work>()).run();
		}
		waits::leave();
		null_mut()
	}

	static IS_READY: AtomicBool = AtomicBool::new(false);
	let mut threads = Vec::new();
	// SAFETY: the threads end before the work does.
	unsafe {
		if !IS_READY.swap(true, Relaxed) {
			let mut key = 0;
			libc::pthread_key_create(&mut key, None);
			KNOWN.current.store(key, Relaxed);
		}
		crate::strings::forget_any_cursor();
		KNOWN.are_running.store(true, Relaxed);
		waits::enter();
		for created in 1..work.threads.load(Relaxed) {
			let mut thread = MaybeUninit::uninit();
			let argument = (&raw const *work).cast_mut().cast();
			waits::enter();
			// A system that refuses a thread leaves the rounds to the others.
			if libc::pthread_create(thread.as_mut_ptr(), null(), enter, argument) != 0 {
				waits::leave();
				work.threads.store(created, Relaxed);
				break;
			}
			threads.push(thread.assume_init());
		}
		work.run();
		waits::leave();
		for thread in threads {
			libc::pthread_join(thread, null_mut());
		}
		KNOWN.are_running.store(false, Relaxed);
		crate::strings::forget_any_cursor();
		tasks::wake_tickets(waits::close());
	}
}
