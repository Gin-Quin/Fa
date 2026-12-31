//! Who depends on what: `design/intermediate-representation.md`, section 3.6.
//!
//! A change marks what depends on it, and computes nothing. An observer runs later, when a program
//! reads its value or when the pending ones run. The graph never runs the code of an observer: it
//! says which one must run, and the engine runs it between [`Graph::begin`] and [`Graph::finish`].

#[cfg(test)]
mod tests;

use alloc::collections::BTreeMap;
use alloc::rc::{Rc, Weak};
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use core::slice;

/// How many times in a row the pending `watch` blocks can run, from the first declared to the last.
const ROUNDS: u32 = 100;

/// What a step of a path is in native code. The generator and the runtime share it.
#[repr(u64)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepKind {
	/// A field, or an item whose key is a string.
	Name,
	Length,
	Items,
	Present,
	/// An item whose key is an integer.
	Position,
}

/// A place that observers read, or a part of one. A program changes the part of a value under it.
pub struct Source<Step: Ord, Code> {
	parent: Option<(Rc<Self>, Step)>,
	/// A part exists as long as someone reads it or has a handle on it.
	parts: RefCell<BTreeMap<Step, Weak<Self>>>,
	/// The places that this source stands for, when it is no place of its own.
	places: Vec<Rc<Self>>,
	readers: Readers<Step, Code>,
}

/// A derived value or a `watch` block. It is part of cycles until [`Graph::end`].
pub struct Observer<Step: Ord, Code> {
	/// In the order of the declarations.
	number: u64,
	/// The number of the last run that had begun when it was declared.
	declared: u64,
	is_derived: Cell<bool>,
	freshness: Cell<Freshness>,
	/// The number of its last run.
	run: Cell<u64>,
	/// What the last run read, in this order.
	dependencies: RefCell<Vec<Dependency<Step, Code>>>,
	/// Who reads the derived value.
	readers: Readers<Step, Code>,
	/// Whether the run of a reader put this derived value out of date, which tells nothing to this
	/// reader: the next change does.
	is_silent: Cell<bool>,
	/// Whether it ended while it was running.
	ended: Cell<bool>,
	/// What the engine runs.
	pub code: Code,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Freshness {
	Fresh,
	/// A derived value that it read may have changed.
	Doubtful,
	Stale,
}

/// By the numbers of the observers.
type Readers<Step, Code> = RefCell<BTreeMap<u64, Reader<Step, Code>>>;

struct Reader<Step: Ord, Code> {
	observer: Rc<Observer<Step, Code>>,
	/// The last run that read.
	run: u64,
}

enum Dependency<Step: Ord, Code> {
	Source(Rc<Source<Step, Code>>),
	Derived(Rc<Observer<Step, Code>>),
}

/// What runs, and who it reads for.
enum Activity<Step: Ord, Code> {
	Run(Running<Step, Code>),
	/// Code that reads for nobody. It belongs to the runs up to this number, which had begun when
	/// the observer that it cleans was declared.
	Unobserved(u64),
}

struct Running<Step: Ord, Code> {
	observer: Rc<Observer<Step, Code>>,
	/// What the run before this one read.
	previous: Vec<Dependency<Step, Code>>,
}

pub struct Graph<Step: Ord, Code> {
	observers: u64,
	runs: u64,
	/// The innermost activity is the last.
	running: Vec<Activity<Step, Code>>,
	/// The `watch` blocks to run, by number.
	pending: BTreeMap<u64, Rc<Observer<Step, Code>>>,
	/// The number of the last pending block that ran, and how many times the blocks started again.
	position: u64,
	round: u32,
}

/// Runs that wait while other code has the thread.
pub struct Runs<Step: Ord, Code>(Vec<Activity<Step, Code>>);

/// The observers to bring up to date, each for the one before it.
pub struct Pull<Step: Ord, Code>(Vec<(Rc<Observer<Step, Code>>, usize)>);

/// The pending `watch` blocks keep making each other pending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Endless;

impl<Step: Ord, Code> Default for Source<Step, Code> {
	fn default() -> Self {
		Self {
			parent: None,
			parts: RefCell::default(),
			places: Vec::new(),
			readers: RefCell::default(),
		}
	}
}

impl<Step: Ord, Code> Drop for Source<Step, Code> {
	/// Leaves the place it is a part of, which may be the last use of that one.
	fn drop(&mut self) {
		let mut parent = self.parent.take();
		while let Some((source, step)) = parent {
			source.parts.borrow_mut().remove(&step);
			parent = Rc::into_inner(source).and_then(|mut source| source.parent.take());
		}
	}
}

impl<Step: Ord + Clone, Code> Source<Step, Code> {
	/// What stands for a part of one of these places, when nothing says which part of which one. Who
	/// reads it depends on all of them.
	pub fn among(sources: impl IntoIterator<Item = Rc<Self>>) -> Rc<Self> {
		let mut among = Self::default();
		for source in sources {
			let places = match source.places.is_empty() {
				true => slice::from_ref(&source),
				false => &source.places,
			};
			for place in places {
				if !among.places.iter().any(|known| Rc::ptr_eq(known, place)) {
					among.places.push(place.clone());
				}
			}
		}
		Rc::new(among)
	}

	/// The source of a part, made when nobody has it.
	pub fn part(self: &Rc<Self>, step: Step) -> Rc<Self> {
		if !self.places.is_empty() {
			return self.clone();
		}
		if let Some(part) = self.existing(&step) {
			return part;
		}
		let mut part = Self::default();
		part.parent = Some((self.clone(), step.clone()));
		let part = Rc::new(part);
		self.parts.borrow_mut().insert(step, Rc::downgrade(&part));
		part
	}

	/// Whether someone reads a part of the source.
	pub fn has_parts(&self) -> bool {
		!self.parts.borrow().is_empty()
	}

	fn existing(&self, step: &Step) -> Option<Rc<Self>> {
		self.parts.borrow().get(step)?.upgrade()
	}
}

impl<Step: Ord, Code> Clone for Dependency<Step, Code> {
	fn clone(&self) -> Self {
		match self {
			Self::Source(source) => Self::Source(source.clone()),
			Self::Derived(observer) => Self::Derived(observer.clone()),
		}
	}
}

impl<Step: Ord, Code> Dependency<Step, Code> {
	fn readers(&self) -> &Readers<Step, Code> {
		match self {
			Self::Source(source) => &source.readers,
			Self::Derived(observer) => &observer.readers,
		}
	}
}

impl<Step: Ord, Code> Activity<Step, Code> {
	fn observer(&self) -> Option<&Rc<Observer<Step, Code>>> {
		match self {
			Self::Run(running) => Some(&running.observer),
			Self::Unobserved(_) => None,
		}
	}
}

impl<Step: Ord, Code> Observer<Step, Code> {
	/// Whether the observer is that of a derived value.
	pub fn is_derived(&self) -> bool {
		self.is_derived.get()
	}

	pub fn has_ended(&self) -> bool {
		self.ended.get()
	}

	fn record(self: &Rc<Self>, dependency: Dependency<Step, Code>) {
		if self.joins(&dependency) {
			self.dependencies.borrow_mut().push(dependency);
		}
	}

	/// Whether the observer becomes a reader that its current run was not.
	fn joins(self: &Rc<Self>, dependency: &Dependency<Step, Code>) -> bool {
		let run = self.run.get();
		let reader = Reader {
			observer: self.clone(),
			run,
		};
		let earlier = (dependency.readers().borrow_mut()).insert(self.number, reader);
		earlier.is_none_or(|earlier| earlier.run != run)
	}

	/// Whether the current run already read this whole source.
	fn has_read(&self, source: &Source<Step, Code>) -> bool {
		let readers = source.readers.borrow();
		(readers.get(&self.number)).is_some_and(|reader| reader.run == self.run.get())
	}
}

impl<Step: Ord, Code> Default for Graph<Step, Code> {
	fn default() -> Self {
		Self::EMPTY
	}
}

impl<Step: Ord, Code> Graph<Step, Code> {
	pub const EMPTY: Self = Self {
		observers: 0,
		runs: 0,
		running: Vec::new(),
		pending: BTreeMap::new(),
		position: 0,
		round: 0,
	};
}

impl<Step: Ord + Clone, Code> Graph<Step, Code> {
	pub fn observer(&mut self, code: Code) -> Rc<Observer<Step, Code>> {
		self.observers += 1;
		Rc::new(Observer {
			number: self.observers,
			declared: self.runs,
			is_derived: Cell::new(false),
			freshness: Cell::new(Freshness::Fresh),
			run: Cell::new(0),
			dependencies: RefCell::default(),
			readers: RefCell::default(),
			ended: Cell::new(false),
			is_silent: Cell::new(false),
			code,
		})
	}

	/// Makes the observer that of a derived value, which nothing computed yet.
	pub fn derive(&mut self, observer: &Observer<Step, Code>) {
		observer.is_derived.set(true);
		observer.freshness.set(Freshness::Stale);
	}

	/// The code that runs from now on reads for this observer, or for none.
	pub fn begin(&mut self, observer: Option<&Rc<Observer<Step, Code>>>) {
		self.runs += 1;
		self.running.push(match observer {
			Some(observer) => {
				observer.run.set(self.runs);
				observer.freshness.set(Freshness::Fresh);
				Activity::Run(Running {
					observer: observer.clone(),
					previous: observer.dependencies.take(),
				})
			}
			None => Activity::Unobserved(0),
		});
	}

	/// The code that runs from now on is the cleanup function of this observer, until
	/// [`Graph::finish`]. It reads for nobody.
	pub fn begin_cleanup(&mut self, observer: &Observer<Step, Code>) {
		self.running.push(Activity::Unobserved(observer.declared));
	}

	/// Ends the innermost run, which changed the derived value or not. The answer is whether the
	/// observer ended meanwhile: nothing refers to it any more.
	pub fn finish(&mut self, changed: bool) -> bool {
		let Some(Activity::Run(Running { observer, previous })) = self.running.pop() else {
			return false;
		};
		for dependency in previous {
			let mut readers = dependency.readers().borrow_mut();
			if (readers.get(&observer.number))
				.is_some_and(|reader| reader.run != observer.run.get())
			{
				readers.remove(&observer.number);
			}
		}
		if changed {
			self.mark(readers(&observer.readers), Freshness::Stale);
		}
		let ended = observer.ended.get();
		if ended {
			self.detach(&observer);
		}
		ended
	}

	/// Takes the runs under way, for code that belongs to none of them.
	pub fn set_runs_apart(&mut self) -> Runs<Step, Code> {
		Runs(core::mem::take(&mut self.running))
	}

	/// Goes back to these runs.
	pub fn resume_runs(&mut self, runs: Runs<Step, Code>) {
		self.running = runs.0;
	}

	/// The current observer.
	pub fn observing(&self) -> Option<&Rc<Observer<Step, Code>>> {
		self.running.last()?.observer()
	}

	/// Whether the code that runs now belongs to the run of this observer. An observer never reads
	/// what its own code changes, except a value that exists only during its run.
	fn observes(&self, observer: &Rc<Observer<Step, Code>>) -> bool {
		(self.running.iter().rev())
			.take_while(|activity| match activity {
				Activity::Run(_) => true,
				Activity::Unobserved(declared) => *declared >= observer.run.get(),
			})
			.filter_map(Activity::observer)
			.any(|running| Rc::ptr_eq(running, observer))
	}

	/// The current observer depends on the part of the source at the end of the steps.
	pub fn read(&mut self, source: &Rc<Source<Step, Code>>, steps: impl IntoIterator<Item = Step>) {
		let Some(observer) = self.observing() else {
			return;
		};
		if !source.places.is_empty() {
			return (source.places.iter()).for_each(|place| self.read(place, None));
		}
		let mut source = source.clone();
		let mut steps = steps.into_iter();
		while !observer.has_read(&source) {
			match steps.next() {
				Some(step) => source = source.part(step),
				None => return observer.record(Dependency::Source(source)),
			}
		}
	}

	/// The current observer depends on a derived value, which is up to date.
	pub fn read_derived(&mut self, derived: &Rc<Observer<Step, Code>>) {
		if let Some(observer) = self.observing() {
			observer.record(Dependency::Derived(derived.clone()));
		}
	}

	/// Marks who read the part of the source at the end of the steps, something that contains it or
	/// something in it. A step is not asked for when nobody has a part of its place.
	pub fn change(
		&mut self,
		source: &Rc<Source<Step, Code>>,
		steps: impl IntoIterator<Item = Step>,
	) {
		if !source.places.is_empty() {
			return (source.places.iter()).for_each(|place| self.change(place, None));
		}
		let mut found = Vec::new();
		let mut above = source.parent.as_ref();
		while let Some((source, _)) = above {
			found.extend(readers(&source.readers));
			above = source.parent.as_ref();
		}
		let mut changed = Some(source.clone());
		let mut steps = steps.into_iter();
		while let Some(source) = changed.take() {
			found.extend(readers(&source.readers));
			if !source.has_parts() {
				break;
			}
			let Some(step) = steps.next() else {
				let mut inside = parts(&source);
				while let Some(part) = inside.pop() {
					found.extend(readers(&part.readers));
					inside.extend(parts(&part));
				}
				break;
			};
			changed = source.existing(&step);
		}
		self.mark(found, Freshness::Stale);
	}

	fn mark(&mut self, observers: Vec<Rc<Observer<Step, Code>>>, freshness: Freshness) {
		let mut marked: Vec<_> = (observers.into_iter())
			.map(|observer| (observer, freshness))
			.collect();
		let mut derived = Vec::new();
		let mut is_silent = false;
		while let Some((observer, freshness)) = marked.pop() {
			if self.observes(&observer) {
				is_silent = true;
				continue;
			}
			let earlier = observer.freshness.get();
			observer.freshness.set(earlier.max(freshness));
			if !observer.is_silent.replace(false) && earlier != Freshness::Fresh {
				continue;
			}
			if observer.is_derived.get() {
				let readers = readers(&observer.readers).into_iter();
				marked.extend(readers.map(|reader| (reader, Freshness::Doubtful)));
				derived.push(observer);
			} else {
				self.pending.insert(observer.number, observer);
			}
		}
		if is_silent {
			derived
				.iter()
				.for_each(|derived| derived.is_silent.set(true));
		}
	}

	/// Brings an observer up to date: [`Graph::next`] gives what must run, one after the other.
	pub fn pull(&self, observer: &Rc<Observer<Step, Code>>) -> Pull<Step, Code> {
		Pull(Vec::from([(observer.clone(), 0)]))
	}

	pub fn next(&self, pull: &mut Pull<Step, Code>) -> Option<Rc<Observer<Step, Code>>> {
		loop {
			let (observer, checked) = pull.0.last_mut()?;
			match observer.freshness.get() {
				Freshness::Fresh => drop(pull.0.pop()),
				Freshness::Stale => return pull.0.pop().map(|(observer, _)| observer),
				Freshness::Doubtful => {
					let dependency =
						observer
							.dependencies
							.borrow()
							.get(*checked)
							.map(|read| match read {
								Dependency::Derived(derived) => Some(derived.clone()),
								Dependency::Source(_) => None,
							});
					*checked += 1;
					match dependency {
						Some(Some(derived)) => pull.0.push((derived, 0)),
						Some(None) => {}
						None => observer.freshness.set(Freshness::Fresh),
					}
				}
			}
		}
	}

	/// The next pending `watch` block among those that can run, in the order of the declarations. It
	/// then runs, unless [`Graph::next`] finds that nothing it read has changed.
	pub fn next_pending(
		&mut self,
		can_run: impl Fn(&Code) -> bool,
	) -> Result<Option<Rc<Observer<Step, Code>>>, Endless> {
		let next = |first: u64| {
			let mut pending = self.pending.range(first..);
			let next = pending.find(|(_, observer)| can_run(&observer.code));
			next.map(|(number, _)| *number)
		};
		let after = next(self.position + 1);
		let Some(number) = after.or_else(|| next(0)) else {
			(self.position, self.round) = (0, 0);
			return Ok(None);
		};
		self.round += u32::from(after.is_none());
		if self.round == ROUNDS {
			return Err(Endless);
		}
		self.position = number;
		Ok(self.pending.remove(&number))
	}

	/// Ends an observer. The answer is whether nothing refers to it any more, so that the engine
	/// can end its code. When it is running, [`Graph::finish`] says it instead.
	pub fn end(&mut self, observer: &Rc<Observer<Step, Code>>) -> bool {
		observer.ended.set(true);
		let mut running = self.running.iter().filter_map(Activity::observer);
		let ends = !running.any(|running| Rc::ptr_eq(running, observer));
		if ends {
			self.detach(observer);
		}
		ends
	}

	/// What still reads a derived value that ends then depends on what this one read.
	fn detach(&mut self, observer: &Rc<Observer<Step, Code>>) {
		self.pending.remove(&observer.number);
		let dependencies = observer.dependencies.take();
		for dependency in &dependencies {
			dependency.readers().borrow_mut().remove(&observer.number);
		}
		let readers = readers(&observer.readers);
		observer.readers.take();
		for reader in &readers {
			let mut own = reader.dependencies.borrow_mut();
			let position = own.iter().rposition(
				|own| matches!(own, Dependency::Derived(derived) if Rc::ptr_eq(derived, observer)),
			);
			// The run in progress did not read it.
			let Some(position) = position else { continue };
			// The order says what to check first, so the later reads join again after the new ones.
			let later = own.split_off(position).split_off(1);
			for dependency in &later {
				dependency.readers().borrow_mut().remove(&reader.number);
			}
			let read = dependencies.iter().chain(&later);
			own.extend(read.filter(|read| reader.joins(read)).cloned());
		}
		if observer.freshness.get() != Freshness::Fresh {
			self.mark(readers, Freshness::Stale);
		}
	}
}

fn readers<Step: Ord, Code>(readers: &Readers<Step, Code>) -> Vec<Rc<Observer<Step, Code>>> {
	(readers.borrow().values())
		.map(|reader| reader.observer.clone())
		.collect()
}

fn parts<Step: Ord, Code>(source: &Source<Step, Code>) -> Vec<Rc<Source<Step, Code>>> {
	(source.parts.borrow().values())
		.filter_map(Weak::upgrade)
		.collect()
}
