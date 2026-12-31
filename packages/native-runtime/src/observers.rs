//! The sources and the observers of a program: `design/intermediate-representation.md`, section 3.6.
//!
//! The graph of this file is never lent while code of the program runs.

use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use core::cmp::Ordering;
use core::ptr::{null, null_mut};
use core::slice;

use fa_operations::integers::Integer;
use fa_operations::observers::{self, Graph, StepKind};

use crate::Global;
use crate::environments::{Environment, fa_environment_copy, fa_environment_release};
use crate::memory::shared;
use crate::stop;
use crate::tasks::{self, OBSERVERS, Observers, Task};
use crate::text::{Text, bytes, fa_text_copy, fa_text_release};
use crate::threads::{Fresh, share_rounds};

/// The place of a source holds the address of its node, or null while nobody needs one.
pub type Source = observers::Source<Step, Code>;
pub type Observer = observers::Observer<Step, Code>;

impl Fresh for Graph<Step, Code> {
	const FRESH: Self = Self::EMPTY;
}

static GRAPH: Global<Graph<Step, Code>> = Global::new();

/// A step of a path as generated code writes it.
#[repr(C)]
pub struct GivenStep {
	kind: StepKind,
	/// A string or the address of an [`Integer`], by the kind.
	value: *mut u8,
}

/// The same step for the graph, which keeps it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
	Name(Name),
	Length,
	Items,
	Present,
	Position(Integer),
}

/// An owner of a string. Two units can hold the same name at two addresses.
pub struct Name(Text);

/// A function value without parameters, as generated code stores it.
#[repr(C)]
struct Function {
	code: FunctionCode,
	environment: *mut Environment,
}

/// Writes the result at the second address. The third one receives an error, which the function of
/// an observer never has.
type FunctionCode = unsafe extern "C" fn(*mut Environment, *mut u8, *mut u8) -> *mut u8;

/// `Function<(): Void>?`, as generated code stores it: a null address is `none`.
#[repr(C)]
struct GivenCleanup {
	code: Option<FunctionCode>,
	environment: *mut Environment,
}

/// What the program gave to an observer, and what its last run left.
pub struct Code {
	function: RefCell<Option<Function>>,
	/// The task that declared the observer, whose places the functions borrow.
	declarer: Option<Rc<Task>>,
	cleanup: Cell<Option<Function>>,
	/// The detached tasks that the run started.
	tasks: RefCell<Vec<Rc<Task>>>,
}

impl GivenStep {
	/// # Safety
	/// The value is what the kind says.
	unsafe fn keep(&self) -> Step {
		match self.kind {
			// SAFETY: the caller lends the string.
			StepKind::Name => Step::Name(Name(unsafe { fa_text_copy(self.value.cast()) })),
			StepKind::Length => Step::Length,
			StepKind::Items => Step::Items,
			StepKind::Present => Step::Present,
			// SAFETY: the caller lends the integer.
			StepKind::Position => Step::Position(unsafe { self.value.cast::<Integer>().read() }),
		}
	}
}

impl Name {
	fn bytes(&self) -> &[u8] {
		// SAFETY: the name owns its string.
		unsafe { bytes(self.0) }
	}
}

impl Clone for Name {
	fn clone(&self) -> Self {
		// SAFETY: the name owns its string.
		Self(unsafe { fa_text_copy(self.0) })
	}
}

impl Drop for Name {
	fn drop(&mut self) {
		// SAFETY: the name owns its string.
		unsafe { fa_text_release(self.0) }
	}
}

impl PartialEq for Name {
	fn eq(&self, other: &Self) -> bool {
		self.bytes() == other.bytes()
	}
}

impl Eq for Name {}

impl PartialOrd for Name {
	fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
		Some(self.cmp(other))
	}
}

impl Ord for Name {
	fn cmp(&self, other: &Self) -> Ordering {
		self.bytes().cmp(other.bytes())
	}
}

impl Function {
	fn call(&self, result: *mut u8) {
		// SAFETY: the generator gives the code of a function value with its environment, and the
		// place of its result.
		unsafe { (self.code)(self.environment, result, null_mut()) };
	}
}

impl Clone for Function {
	fn clone(&self) -> Self {
		Self {
			// SAFETY: the function owns its environment.
			environment: unsafe { fa_environment_copy(self.environment) },
			..*self
		}
	}
}

impl Drop for Function {
	fn drop(&mut self) {
		// SAFETY: the function owns its environment.
		unsafe { fa_environment_release(self.environment) }
	}
}

impl Code {
	/// Calls a function of the observer. It can borrow places of the task that declared the
	/// observer, so this task counts as one that runs.
	fn call(&self, function: &Function, result: *mut u8) {
		let Some(declarer) = &self.declarer else {
			return function.call(result);
		};
		declarer.enter();
		function.call(result);
		declarer.leave();
	}

	/// Runs a `watch` block, and keeps its cleanup function.
	fn watch(&self, block: &Function) {
		let mut cleanup = GivenCleanup {
			code: None,
			environment: null_mut(),
		};
		self.call(block, (&raw mut cleanup).cast());
		let environment = cleanup.environment;
		let cleanup = cleanup.code.map(|code| Function { code, environment });
		self.cleanup.set(cleanup);
	}

	/// Computes a derived value. The answer is whether it changed.
	fn derive(&self, compute: &Function) -> bool {
		let mut changed = false;
		self.call(compute, (&raw mut changed).cast());
		changed
	}
}

/// Ends what the last run left. The cleanup function can end the observer itself, whose tasks
/// still wait for the end of this function.
fn end_last_run(observer: &Observer) {
	let code = &observer.code;
	let (cleanup, tasks) = (code.cleanup.take(), code.tasks.take());
	if let Some(cleanup) = cleanup {
		GRAPH.with(|graph| graph.begin_cleanup(observer));
		code.call(&cleanup, null_mut());
		GRAPH.with(|graph| graph.finish(false));
	}
	tasks.into_iter().for_each(Task::cancel);
}

fn end(observer: &Observer) {
	end_last_run(observer);
	observer.code.function.take();
}

const FOR_TASKS: Observers = Observers {
	run_pending,
	keep_task,
	is_observing,
	ignore_reads: || GRAPH.with(|graph| graph.begin(None)),
	resume_reads: || {
		GRAPH.with(|graph| graph.finish(false));
	},
	apart: |code| {
		let runs = GRAPH.with(Graph::set_runs_apart);
		code();
		GRAPH.with(|graph| graph.resume_runs(runs));
	},
};

/// Whether an observer runs, which depends on what this thread reads.
pub(crate) fn is_observing() -> bool {
	GRAPH.with(|graph| graph.observing().is_some())
}

/// The observer that runs depends on the part of a source at this position.
pub(crate) fn read_position(source: &Rc<Source>, position: usize) {
	GRAPH.with(|graph| graph.read(source, [at(position)]));
}

/// Marks the observers that read these parts.
pub(crate) fn change_positions(source: &Rc<Source>, positions: impl Iterator<Item = usize>) {
	GRAPH.with(|graph| positions.for_each(|position| graph.change(source, [at(position)])));
}

fn at(position: usize) -> Step {
	Step::Position(Integer::from(position as u64))
}

fn keep_task(task: &Rc<Task>) {
	if let Some(observer) = GRAPH.with(|graph| graph.observing().cloned()) {
		observer.code.tasks.borrow_mut().push(task.clone());
	}
}

fn run_pending() {
	let can_run = |code: &Code| !tasks::is_kept(code.declarer.as_deref());
	loop {
		match GRAPH.with(|graph| graph.next_pending(can_run)) {
			Ok(Some(observer)) => refresh(&observer),
			Ok(None) => return,
			Err(observers::Endless) => stop::endless_blocks(),
		}
	}
}

/// Brings an observer up to date.
fn refresh(observer: &Rc<Observer>) {
	let mut pull = GRAPH.with(|graph| graph.pull(observer));
	while let Some(stale) = GRAPH.with(|graph| graph.next(&mut pull)) {
		run(&stale);
	}
}

fn run(observer: &Rc<Observer>) {
	end_last_run(observer);
	let code = &observer.code;
	// The last cleanup function can have ended the observer.
	let Some(function) = code.function.borrow().clone() else {
		return;
	};
	GRAPH.with(|graph| graph.begin(Some(observer)));
	let changed = match observer.is_derived() {
		true => code.derive(&function),
		false => {
			code.watch(&function);
			false
		}
	};
	if GRAPH.with(|graph| graph.finish(changed)) {
		end(observer);
	}
}

/// The node of a source, made when its place has none.
fn node(place: &mut *const Source) -> Rc<Source> {
	if place.is_null() {
		*place = Rc::into_raw(Rc::default());
	}
	// SAFETY: a place holds one reference to its node.
	unsafe { shared(*place) }
}

/// The steps of a path, each one kept when the graph asks for it.
///
/// # Safety
/// `steps` holds `count` steps, which live for `'a` with their values.
unsafe fn path<'a>(steps: *const GivenStep, count: usize) -> impl Iterator<Item = Step> + 'a {
	// SAFETY: the caller lends the steps and their values.
	unsafe { slice::from_raw_parts(steps, count).iter() }.map(|step| unsafe { step.keep() })
}

/// Makes the node of a source before another place shares it.
#[unsafe(no_mangle)]
pub extern "C" fn fa_source_open(place: &mut *const Source) {
	if !share_rounds() {
		node(place);
	}
}

/// Another handle: that of the source at the end of a path. Null while threads share the rounds of a
/// loop, since nothing observes a value then.
///
/// # Safety
/// `steps` holds `count` steps.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_source_part(
	place: &mut *const Source,
	steps: *const GivenStep,
	count: usize,
) -> *const Source {
	if share_rounds() {
		return null();
	}
	// SAFETY: the caller lends the path.
	let steps = unsafe { path(steps, count) };
	Rc::into_raw(steps.fold(node(place), |source, step| source.part(step)))
}

/// A handle on what stands for a part of one of these places. Null in the same case.
///
/// # Safety
/// `places` holds `count` addresses, each one that of the place of a source or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_source_among(
	places: *const *mut *const Source,
	count: usize,
) -> *const Source {
	if share_rounds() {
		return null();
	}
	// SAFETY: the caller lends the addresses.
	let places = unsafe { slice::from_raw_parts(places, count) }.iter();
	// SAFETY: nothing else uses a place while its node is made. Two addresses can be the same.
	let nodes = places.filter_map(|place| unsafe { place.as_mut() }.map(node));
	Rc::into_raw(Source::among(nodes))
}

/// The observer that runs, if there is one, depends on the source at the end of a path.
///
/// # Safety
/// `steps` holds `count` steps.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_source_read(
	place: &mut *const Source,
	steps: *const GivenStep,
	count: usize,
) {
	GRAPH.with(|graph| {
		if graph.observing().is_some() {
			// SAFETY: the caller lends the path.
			graph.read(&node(place), unsafe { path(steps, count) });
		}
	});
}

/// What depends on the source at the end of a path is out of date.
///
/// # Safety
/// `source` is a live handle and `steps` holds `count` steps.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_source_change(
	source: *const Source,
	steps: *const GivenStep,
	count: usize,
) {
	// SAFETY: the caller lends the handle and the path.
	let (source, steps) = unsafe { (shared(source), path(steps, count)) };
	GRAPH.with(|graph| graph.change(&source, steps));
}

/// Forgets a handle.
///
/// # Safety
/// `source` is null or a live handle, which is empty afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_source_release(source: *const Source) {
	if !source.is_null() {
		// SAFETY: the handle held this reference.
		drop(unsafe { Rc::from_raw(source) });
	}
}

/// Declares an observer, for the task that runs.
#[unsafe(no_mangle)]
pub extern "C" fn fa_observer_create() -> *const Observer {
	OBSERVERS.with(|observers| *observers = Some(FOR_TASKS));
	let code = Code {
		function: RefCell::default(),
		declarer: tasks::running(),
		cleanup: Cell::default(),
		tasks: RefCell::default(),
	};
	Rc::into_raw(GRAPH.with(|graph| graph.observer(code)))
}

/// Another reference to an observer, for a call that keeps its handle while it waits.
///
/// # Safety
/// `observer` is a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_observer_copy(observer: *const Observer) -> *const Observer {
	// SAFETY: the caller lends the handle.
	Rc::into_raw(unsafe { shared(observer) })
}

/// Forgets a handle.
///
/// # Safety
/// `observer` is null or a live handle, which is empty afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_observer_release(observer: *const Observer) {
	if !observer.is_null() {
		// SAFETY: the handle held this reference.
		drop(unsafe { Rc::from_raw(observer) });
	}
}

/// Gives an observer the code of a `watch` block and runs it.
///
/// # Safety
/// `observer` is a live handle. The function value gives a [`GivenCleanup`], and is empty
/// afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_observer_watch(
	observer: *const Observer,
	code: FunctionCode,
	environment: *mut Environment,
) {
	// SAFETY: the caller lends the handle.
	let observer = unsafe { shared(observer) };
	(observer.code.function).replace(Some(Function { code, environment }));
	run(&observer);
}

/// Gives an observer the code that computes a derived value.
///
/// # Safety
/// `observer` is a live handle. The function value gives a Boolean, and is empty afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_observer_derive(
	observer: *const Observer,
	code: FunctionCode,
	environment: *mut Environment,
) {
	// SAFETY: the caller lends the handle.
	let observer = unsafe { shared(observer) };
	(observer.code.function).replace(Some(Function { code, environment }));
	GRAPH.with(|graph| graph.derive(&observer));
}

/// Brings a derived value up to date. The observer that runs depends on it.
///
/// # Safety
/// `observer` is a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_observer_refresh(observer: *const Observer) {
	// SAFETY: the caller lends the handle.
	let observer = unsafe { shared(observer) };
	refresh(&observer);
	GRAPH.with(|graph| graph.read_derived(&observer));
}

/// Ends an observer, or remembers to do it at the end of its run.
///
/// # Safety
/// `observer` is a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_observer_end(observer: *const Observer) {
	// SAFETY: the caller lends the handle.
	let observer = unsafe { shared(observer) };
	if GRAPH.with(|graph| graph.end(&observer)) {
		end(&observer);
	}
}

/// Forgets the graph, for the search of leaks.
#[cfg(feature = "checked")]
pub(crate) fn forget() {
	drop(GRAPH.with(core::mem::take));
}

#[cfg(test)]
mod tests {

	use super::*;
	use crate::text::join;

	#[test]
	fn a_name_is_the_same_at_two_addresses() {
		let [first, second] = [join([b"na", b"me"]), join([b"n", b"ame"])];
		assert_ne!(first, second);
		assert!(Name(first) == Name(second));
	}

	/// The only test with the graph of the program, which belongs to one thread.
	#[test]
	fn a_source_has_a_node_once_a_run_reads_it() {
		let mut place = null();
		let read = |place: &mut *const Source| {
			// SAFETY: a path without steps.
			unsafe { fa_source_read(place, [].as_ptr(), 0) };
		};
		read(&mut place);
		assert!(place.is_null());

		let observer = GRAPH.with(|graph| {
			let observer = graph.observer(Code {
				function: RefCell::default(),
				declarer: None,
				cleanup: Cell::default(),
				tasks: RefCell::default(),
			});
			graph.begin(Some(&observer));
			observer
		});
		read(&mut place);
		assert!(!place.is_null());
		GRAPH.with(|graph| graph.finish(false));
		let is_pending = || {
			GRAPH
				.with(|graph| graph.next_pending(|_| true))
				.is_ok_and(|next| next.is_some())
		};
		assert!(!is_pending());
		// SAFETY: a live handle and a path without steps, then the last use of the handle.
		unsafe {
			fa_source_change(place, [].as_ptr(), 0);
			fa_source_release(place);
		}
		assert!(is_pending());
		GRAPH.with(|graph| graph.end(&observer));
	}
}
