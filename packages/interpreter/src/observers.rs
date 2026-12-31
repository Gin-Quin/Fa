//! Who depends on what, and the code that runs again after a change: section 3.6 of
//! `design/intermediate-representation.md`.
//!
//! The graph says which observer must run next. Its code then runs inside what asks for it, like
//! a call.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use fa_ir::{Builtin, Call, Constant, Integer, Operand, Place, SourcePath, SourceStep, Type};
use fa_operations::observers::{self, Endless};

use crate::places::Reference;
use crate::tasks::Task;
use crate::{Datum, Flow, Frame, Metered, Run, Shared};

pub(super) type Graph<'run> = observers::Graph<Step<'run>, Code<'run>>;
pub(super) type Source<'run> = observers::Source<Step<'run>, Code<'run>>;
type Observer<'run> = observers::Observer<Step<'run>, Code<'run>>;

/// The bytes that the source of a part takes on x86-64, with its first reader and its entries in the
/// maps of the graph.
const PART: usize = 560;

/// The way to a part of a place. Its memory is that of the source of this part, which keeps it.
type Step<'run> = Rc<Metered<'run, Part<'run>>>;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Part<'run> {
	Field(String),
	Length,
	Items,
	Position(Integer),
	Key(Rc<Metered<'run, Vec<u16>>>),
	Present,
}

/// A source, then the steps from it to a part.
type Way<'run> = (Rc<Source<'run>>, Vec<Step<'run>>);

/// The only handle of an observer.
pub(super) struct Subscription<'run> {
	observer: Rc<Observer<'run>>,
	run: &'run Run<'run>,
}

/// What an observer runs, and what its last run left.
pub(super) struct Code<'run> {
	/// The task that declared the observer. The code reads what this task lends to it.
	task: Option<Rc<Task<'run>>>,
	/// There is none before `observer.watch` or `observer.derive`, nor after the end.
	function: RefCell<Option<Datum<'run>>>,
	cleanup: RefCell<Option<Datum<'run>>>,
	/// The detached tasks that the run started.
	tasks: RefCell<Vec<Rc<Task<'run>>>>,
	_memory: Metered<'run, ()>,
}

/// What a worker shows to the others.
pub(super) struct Shown<'run> {
	contents: Weak<Reference<'run>>,
	source: Rc<Source<'run>>,
	/// Each field, by its position in the contents and its name, as the last action left it.
	fields: Vec<(usize, &'run str, Datum<'run>)>,
}

/// The program promises to end each observer that has code.
impl Drop for Subscription<'_> {
	fn drop(&mut self) {
		let has_code = self.observer.code.function.borrow().is_some();
		if has_code && !self.observer.has_ended() {
			self.run.has_lost_observer.set(true);
		}
	}
}

impl<'run> Shared<'run> {
	/// Runs the pending `watch` blocks until none is left.
	pub(super) fn run_pending(self: &Rc<Self>) -> Result<(), i32> {
		loop {
			if self.run.has_lost_observer.get() {
				let reason = "an observer dropped before its end";
				return Err(self.run.internal_error(reason));
			}
			let next = self.graph.borrow_mut().next_pending(|_| true);
			let stop = |Endless| self.run.stop("the watch blocks keep running each other");
			let Some(watch) = next.map_err(stop)? else {
				return Ok(());
			};
			self.refresh(&watch)?;
		}
	}

	fn refresh(self: &Rc<Self>, observer: &Rc<Observer<'run>>) -> Result<(), i32> {
		let mut pull = self.graph.borrow().pull(observer);
		loop {
			let next = self.graph.borrow().next(&mut pull);
			let Some(stale) = next else { return Ok(()) };
			self.run_code(&stale)?;
		}
	}

	/// Runs the code of an observer once more.
	fn run_code(self: &Rc<Self>, observer: &Rc<Observer<'run>>) -> Result<(), i32> {
		let code = &observer.code;
		self.end_run(observer)?;
		// A cleanup function can end its own observer.
		let Some(function) = code.function.borrow().clone() else {
			return Ok(());
		};
		self.graph.borrow_mut().begin(Some(observer));
		let result = self.call_code(code, function)?;
		let has_changed = matches!(result, Some(Datum::Boolean(true)));
		code.cleanup
			.replace(result.filter(|result| matches!(result, Datum::Closure(..))));
		if self.graph.borrow_mut().finish(has_changed) {
			self.end_code(observer)?;
		}
		Ok(())
	}

	fn end(self: &Rc<Self>, observer: &Rc<Observer<'run>>) -> Result<(), i32> {
		if self.graph.borrow_mut().end(observer) {
			self.end_code(observer)?;
		}
		Ok(())
	}

	fn end_code(self: &Rc<Self>, observer: &Observer<'run>) -> Result<(), i32> {
		self.end_run(observer)?;
		observer.code.function.take();
		Ok(())
	}

	/// Ends what the last run left. The cleanup function can end its own observer: the tasks still
	/// wait for the end of this function.
	fn end_run(self: &Rc<Self>, observer: &Observer<'run>) -> Result<(), i32> {
		let code = &observer.code;
		let (cleanup, tasks) = (code.cleanup.take(), code.tasks.take());
		if let Some(cleanup) = cleanup {
			self.graph.borrow_mut().begin_cleanup(observer);
			self.call_code(code, cleanup)?;
			self.graph.borrow_mut().finish(false);
		}
		for task in tasks {
			self.cancel(&task)?;
		}
		Ok(())
	}

	/// Calls a function without parameters, in the name of the task that declared the observer.
	fn call_code(
		self: &Rc<Self>,
		code: &Code<'run>,
		function: Datum<'run>,
	) -> Result<Option<Datum<'run>>, i32> {
		let Datum::Closure(function, captures) = function else {
			unreachable!("validated code of an observer")
		};
		let captures = captures.value.iter().cloned().map(Some).collect();
		let mut frame = Frame::new(self, function, captures)?;
		match self.for_task(code.task.as_ref(), || frame.execute())? {
			Flow::Return(result) => Ok(result),
			_ => Ok(None),
		}
	}

	/// Shows the first contents of a worker.
	pub(super) fn open_worker(&self, cell: &'run Type, contents: &Rc<Reference<'run>>) {
		let Type::Cell(worker) = cell else {
			unreachable!("validated worker")
		};
		let fields: Vec<_> = (worker.shown())
			.map(|(position, field)| (position, &*field.name, contents.field(position)))
			.collect();
		if !fields.is_empty() {
			let shown = Shown {
				contents: Rc::downgrade(contents),
				source: Rc::default(),
				fields,
			};
			let address = Rc::as_ptr(contents) as usize;
			self.tasks.borrow_mut().shown.insert(address, shown);
		}
	}

	/// Shows together what an action that ends has changed.
	pub(super) fn show(&self, worker: usize) -> Result<(), i32> {
		let mut tasks = self.tasks.borrow_mut();
		let Some(shown) = tasks.shown.get_mut(&worker) else {
			return Ok(());
		};
		let Some(contents) = shown.contents.upgrade() else {
			return Ok(());
		};
		for (position, name, value) in &mut shown.fields {
			let last = contents.field(*position);
			if !Datum::equal((value, &last, false), false) {
				*value = last;
				let step = self.run.hold(PART, || Part::Field((*name).to_owned()))?;
				let mut graph = self.graph.borrow_mut();
				graph.change(&shown.source, [Rc::new(step)]);
			}
		}
		Ok(())
	}

	/// Runs what reads for no observer.
	pub(super) fn unobserved<T>(&self, run: impl FnOnce() -> Result<T, i32>) -> Result<T, i32> {
		self.graph.borrow_mut().begin(None);
		let result = run()?;
		self.graph.borrow_mut().finish(false);
		Ok(result)
	}

	/// The observer that runs cancels this detached task at the end of what its run leaves.
	pub(super) fn keep_for_run(&self, task: &Rc<Task<'run>>) {
		if let Some(observer) = self.graph.borrow().observing() {
			observer.code.tasks.borrow_mut().push(task.clone());
		}
	}
}

impl<'run> Frame<'run> {
	pub(super) fn observer(&self) -> Result<Datum<'run>, i32> {
		let memory = self.run.hold(size_of::<Observer>(), || ())?;
		let observer = self.shared.graph.borrow_mut().observer(Code {
			task: self.shared.current_task(),
			function: RefCell::default(),
			cleanup: RefCell::default(),
			tasks: RefCell::default(),
			_memory: memory,
		});
		let run = self.run;
		Ok(Datum::Observer(Rc::new(Subscription { observer, run })))
	}

	pub(super) fn observer_operation(&self, operation: Builtin, call: &Call) -> Result<(), i32> {
		let Datum::Observer(subscription) = self.read(&call.arguments[0])? else {
			unreachable!("validated observer")
		};
		let observer = &subscription.observer;
		if observer.has_ended() {
			return Err(self.internal_error("an observer that has ended"));
		}
		match operation {
			Builtin::ObserverEnd => self.shared.end(observer),
			Builtin::ObserverRefresh => {
				if !observer.is_derived() {
					return Err(self.internal_error("an observer without a derived value"));
				}
				self.shared.refresh(observer)?;
				self.shared.graph.borrow_mut().read_derived(observer);
				Ok(())
			}
			_ => {
				let function = self.read(&call.arguments[1])?;
				self.release_moves(&call.arguments)?;
				if observer.code.function.replace(Some(function)).is_some() {
					return Err(self.internal_error("an observer that already has code"));
				}
				if operation == Builtin::ObserverWatch {
					return self.shared.run_code(observer);
				}
				self.shared.graph.borrow_mut().derive(observer);
				Ok(())
			}
		}
	}

	/// A field that a worker shows.
	pub(super) fn read_worker(&self, call: &Call) -> Result<Datum<'run>, i32> {
		let [worker, Operand::Constant(Constant::String(name))] = &call.arguments[..] else {
			unreachable!("validated read of a worker")
		};
		let Datum::Cell(_, contents) = self.read(worker)? else {
			unreachable!("validated worker")
		};
		let tasks = self.shared.tasks.borrow();
		let shown = &tasks.shown[&(Rc::as_ptr(&contents) as usize)];
		let step = self.run.hold(PART, || Part::Field(name.clone()))?;
		let mut graph = self.shared.graph.borrow_mut();
		graph.read(&shown.source, [Rc::new(step)]);
		let mut fields = shown.fields.iter();
		let (.., value) = fields.find(|(_, field, _)| field == name).expect("a field");
		Ok(value.clone())
	}

	/// A handle on a source counts as much as this source: it can be the only one to need it.
	fn source(&self, source: Rc<Source<'run>>) -> Result<Datum<'run>, i32> {
		let handle = self.run.hold(size_of::<Source>(), || source)?;
		Ok(Datum::Source(Rc::new(handle)))
	}

	pub(super) fn new_source(&self) -> Result<Datum<'run>, i32> {
		self.source(Rc::default())
	}

	/// There is none for a place that nothing can observe.
	fn follow_source(&self, path: &SourcePath) -> Result<Option<Way<'run>>, i32> {
		let steps = path.steps.iter().map(|step| self.source_step(step));
		let steps = steps.collect::<Result<_, i32>>()?;
		Ok(match self.load(&path.source)? {
			Datum::Source(source) => Some((source.value.clone(), steps)),
			_ => None,
		})
	}

	fn source_step(&self, step: &SourceStep) -> Result<Step<'run>, i32> {
		let part = match step {
			SourceStep::Field(name) => Part::Field(name.clone()),
			SourceStep::Length => Part::Length,
			SourceStep::Items => Part::Items,
			SourceStep::Item(item) => match self.read(item)? {
				Datum::Text(key) => Part::Key(key),
				position => Part::Position(position.integer()),
			},
			SourceStep::Present => Part::Present,
		};
		Ok(Rc::new(self.run.hold(PART, || part)?))
	}

	pub(super) fn part_of_source(&self, path: &SourcePath) -> Result<Datum<'run>, i32> {
		let Some((source, steps)) = self.follow_source(path)? else {
			return Ok(Datum::None);
		};
		let part = (steps.into_iter()).fold(source, |source, step| source.part(step));
		self.source(part)
	}

	pub(super) fn source_among(&self, places: &[Place]) -> Result<Datum<'run>, i32> {
		let places = places.iter().map(|place| self.load(place));
		let places = places.collect::<Result<Vec<_>, i32>>()?;
		self.source(Source::among(places.into_iter().filter_map(
			|place| match place {
				Datum::Source(source) => Some(source.value.clone()),
				_ => None,
			},
		)))
	}

	pub(super) fn read_source(&self, path: &SourcePath) -> Result<(), i32> {
		if let Some((source, steps)) = self.follow_source(path)? {
			self.shared.graph.borrow_mut().read(&source, steps);
		}
		Ok(())
	}

	pub(super) fn change_source(&self, path: &SourcePath) -> Result<(), i32> {
		if let Some((source, steps)) = self.follow_source(path)? {
			self.shared.graph.borrow_mut().change(&source, steps);
		}
		Ok(())
	}
}
