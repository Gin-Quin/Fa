//! Who depends on what: `design/intermediate-representation.md`, section 3.6.
//!
//! A change marks what depends on it, and computes nothing. An observer runs later, when a program
//! reads its value or when the pending ones run. The graph never runs the code of an observer: it
//! says which one must run, and the engine runs it between [`Graph::begin`] and [`Graph::finish`].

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
			if source.parts.borrow().is_empty() {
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
		while let Some((observer, freshness)) = marked.pop() {
			if self.observes(&observer) {
				continue;
			}
			let earlier = observer.freshness.get();
			observer.freshness.set(earlier.max(freshness));
			if earlier != Freshness::Fresh {
				continue;
			}
			if observer.is_derived.get() {
				let readers = readers(&observer.readers).into_iter();
				marked.extend(readers.map(|reader| (reader, Freshness::Doubtful)));
			} else {
				self.pending.insert(observer.number, observer);
			}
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

	/// The next pending `watch` block, in the order of the declarations. It then runs, unless
	/// [`Graph::next`] finds that nothing it read has changed.
	pub fn next_pending(&mut self) -> Result<Option<Rc<Observer<Step, Code>>>, Endless> {
		if self.pending.is_empty() {
			(self.position, self.round) = (0, 0);
			return Ok(None);
		}
		let mut after = self.pending.range(self.position + 1..);
		let number = after.next().map(|(number, _)| *number);
		let number = number.unwrap_or_else(|| {
			self.round += 1;
			*self.pending.first_key_value().expect("a pending block").0
		});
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

#[cfg(test)]
mod tests {
	extern crate std;

	use std::boxed::Box;
	use std::cell::Cell;
	use std::vec;

	use super::*;

	type Code = RefCell<Box<dyn FnMut(&mut World) -> bool>>;
	type Observer = Rc<super::Observer<&'static str, Code>>;
	type Source = Rc<super::Source<&'static str, Code>>;

	/// An engine whose programs are closures, and what they did.
	#[derive(Default)]
	struct World {
		graph: Graph<&'static str, Code>,
		log: Vec<i64>,
	}

	/// A `state` variable.
	#[derive(Clone, Default)]
	struct State(Source, Rc<Cell<i64>>);

	/// A derived value and its cache.
	#[derive(Clone)]
	struct Derived(Observer, Rc<Cell<i64>>);

	impl World {
		fn read(&mut self, state: &State) -> i64 {
			self.graph.read(&state.0, []);
			state.1.get()
		}

		fn write(&mut self, state: &State, value: i64) {
			self.graph.change(&state.0, []);
			state.1.set(value);
		}

		fn run(&mut self, observer: &Observer) -> bool {
			self.graph.begin(Some(observer));
			let changed = observer.code.borrow_mut()(self);
			self.graph.finish(changed)
		}

		fn refresh(&mut self, observer: &Observer) {
			let mut pull = self.graph.pull(observer);
			while let Some(stale) = self.graph.next(&mut pull) {
				self.run(&stale);
			}
		}

		fn derive(&mut self, mut compute: impl FnMut(&mut World) -> i64 + 'static) -> Derived {
			let value = Rc::new(Cell::new(i64::MIN));
			let cache = value.clone();
			let observer = self.graph.observer(RefCell::new(Box::new(move |world| {
				let next = compute(world);
				cache.replace(next) != next
			})));
			self.graph.derive(&observer);
			Derived(observer, value)
		}

		fn value(&mut self, derived: &Derived) -> i64 {
			self.refresh(&derived.0);
			self.graph.read_derived(&derived.0);
			derived.1.get()
		}

		fn watch(&mut self, mut block: impl FnMut(&mut World) + 'static) -> Observer {
			let observer = self.graph.observer(RefCell::new(Box::new(move |world| {
				block(world);
				false
			})));
			self.run(&observer);
			observer
		}

		fn flush(&mut self) -> Result<(), Endless> {
			while let Some(watch) = self.graph.next_pending()? {
				self.refresh(&watch);
			}
			Ok(())
		}

		/// What the program did since the last call.
		fn done(&mut self) -> Vec<i64> {
			self.flush().unwrap();
			core::mem::take(&mut self.log)
		}
	}

	#[test]
	fn a_derived_value_runs_when_something_reads_it_after_a_change() {
		let world = &mut World::default();
		let number = State::default();
		let input = number.clone();
		let double = world.derive(move |world| {
			world.log.push(0);
			world.read(&input) * 2
		});
		assert_eq!(world.done(), []);
		assert_eq!([world.value(&double), world.value(&double)], [0, 0]);
		assert_eq!(world.done(), [0]);
		world.write(&number, 3);
		world.write(&number, 4);
		assert_eq!(world.done(), []);
		assert_eq!([world.value(&double), world.value(&double)], [8, 8]);
		assert_eq!(world.done(), [0]);
	}

	#[test]
	fn only_what_the_last_run_read_counts() {
		let world = &mut World::default();
		let [full, last] = [(); 2].map(|()| State::default());
		world.write(&full, 1);
		let (full_read, last_read) = (full.clone(), last.clone());
		world.watch(move |world| {
			let label = if world.read(&full_read) == 1 {
				world.read(&last_read)
			} else {
				-1
			};
			world.log.push(label);
		});
		world.write(&last, 5);
		assert_eq!(world.done(), [0, 5]);
		world.write(&full, 0);
		assert_eq!(world.done(), [-1]);
		world.write(&last, 6);
		assert_eq!(world.done(), []);
		world.write(&full, 1);
		assert_eq!(world.done(), [6]);
	}

	#[test]
	fn a_block_runs_once_with_values_that_agree() {
		let world = &mut World::default();
		let number = State::default();
		let [first, second] = [1, 2].map(|added| {
			let number = number.clone();
			world.derive(move |world| world.read(&number) + added)
		});
		world.watch(move |world| {
			let sum = world.value(&first) * 10 + world.value(&second);
			world.log.push(sum);
		});
		assert_eq!(world.done(), [12]);
		world.write(&number, 5);
		assert_eq!(world.done(), [67]);
	}

	#[test]
	fn an_equal_derived_value_stops_there() {
		let world = &mut World::default();
		let number = State::default();
		let input = number.clone();
		let is_large = world.derive(move |world| i64::from(world.read(&input) > 10));
		world.watch(move |world| {
			let is_large = world.value(&is_large);
			world.log.push(is_large);
		});
		assert_eq!(world.done(), [0]);
		world.write(&number, 5);
		assert_eq!(world.done(), []);
		world.write(&number, 11);
		assert_eq!(world.done(), [1]);
	}

	/// A value guards the next one: a run that the change of the first makes useless never starts.
	#[test]
	fn dependencies_are_checked_in_the_order_of_the_reads() {
		let world = &mut World::default();
		let number = State::default();
		let guard = {
			let number = number.clone();
			world.derive(move |world| i64::from(world.read(&number) == 0))
		};
		let guarded = {
			let number = number.clone();
			world.derive(move |world| {
				let number = world.read(&number);
				assert_eq!(number, 0);
				number
			})
		};
		world.watch(move |world| {
			if world.value(&guard) == 1 {
				world.value(&guarded);
			}
			world.log.push(0);
		});
		world.write(&number, 1);
		assert_eq!(world.done(), [0, 0]);
	}

	/// The path of a read, that of a change, and whether the change is one for the reader.
	#[test]
	fn a_change_reaches_what_contains_it_and_what_it_contains() {
		let cases: [(&[&str], &[&str], bool); 9] = [
			(&[], &[], true),
			(&[], &["items", "0"], true),
			(&["items", "0"], &[], true),
			(&["items", "0"], &["items", "0"], true),
			(&["items", "0"], &["items"], true),
			(&["items", "0", "name"], &["items"], true),
			(&["items", "0"], &["items", "1"], false),
			(&["items"], &["length"], false),
			(&["items", "0", "name"], &["items", "0", "age"], false),
		];
		for (read, change, expected) in cases {
			let world = &mut World::default();
			let people = Source::default();
			let place = people.clone();
			world.watch(move |world| {
				world.graph.read(&place, read.iter().copied());
				world.log.push(0);
			});
			world.log.clear();
			world.graph.change(&people, change.iter().copied());
			assert_eq!(
				world.done().len(),
				usize::from(expected),
				"{read:?} {change:?}"
			);
		}
	}

	/// A function knows that it has one of two places, and not which one.
	#[test]
	fn a_source_among_others_stands_for_each_of_them() {
		let world = &mut World::default();
		let [first, second, other] = [(); 3].map(|()| Source::default());
		let among = super::Source::among([
			super::Source::among([first.part("items"), second.clone()]),
			second,
		]);
		assert_eq!(among.places.len(), 2);
		let name = among.part("name");
		let place = first.clone();
		world.watch(move |world| {
			world.graph.read(&name, ["length"]);
			world.log.push(0);
		});
		world.watch(move |world| {
			world.graph.read(&place, ["items", "0"]);
			world.log.push(1);
		});
		assert_eq!(world.done(), [0, 1]);
		for (source, step, expected) in [
			(&first, "items", &[0, 1][..]),
			(&first, "length", &[]),
			(&among, "length", &[0, 1]),
			(&other, "items", &[]),
		] {
			world.graph.change(source, [step]);
			assert_eq!(world.done(), expected, "{step}");
		}
	}

	#[test]
	fn a_handle_on_a_part_belongs_to_its_whole() {
		let world = &mut World::default();
		let people = Source::default();
		let place = people.clone();
		world.watch(move |world| {
			world.graph.read(&place, []);
			world.log.push(0);
		});
		let first = people.part("0");
		assert!(Rc::ptr_eq(&first, &people.part("0")));
		world.graph.change(&first, ["name"]);
		assert_eq!(world.done(), [0, 0]);
		drop(first);
		assert!(people.parts.borrow().is_empty());
	}

	#[test]
	fn pending_blocks_run_in_the_order_of_their_declarations() {
		let world = &mut World::default();
		let [first, second] = [(); 2].map(|()| State::default());
		for block in 1..=3 {
			let (first, second) = (first.clone(), second.clone());
			world.watch(move |world| {
				world.log.push(block);
				if block == 2 {
					let next = world.read(&first);
					world.write(&second, next);
				} else {
					world.read(&second);
				}
			});
		}
		assert_eq!(world.done(), [1, 2, 3, 1]);
		world.write(&first, 1);
		assert_eq!(world.done(), [2, 3, 1]);
	}

	#[test]
	fn blocks_that_never_stop_are_an_error() {
		for (last, expected) in [(100, Ok(())), (101, Err(Endless))] {
			let world = &mut World::default();
			let [there, back] = [(); 2].map(|()| State::default());
			for (from, to, added) in [(&there, &back, 0), (&back, &there, 1)] {
				let (from, to) = (from.clone(), to.clone());
				world.watch(move |world| {
					let next = world.read(&from) + added;
					if next <= last {
						world.write(&to, next);
					}
				});
			}
			assert_eq!(world.flush(), expected, "{last}");
		}
	}

	#[test]
	fn a_run_takes_over_what_a_derived_value_of_its_own_read() {
		let world = &mut World::default();
		let [number, other] = [(); 2].map(|()| State::default());
		let (input, unrelated) = (number.clone(), other.clone());
		world.watch(move |world| {
			let input = input.clone();
			let local = State::default();
			let own = local.clone();
			let sum = world.derive(move |world| world.read(&input) + world.read(&own));
			world.value(&sum);
			world.read(&unrelated);
			// It exists only during the run, which the change cannot make useless.
			world.write(&local, 7);
			let value = world.value(&sum);
			world.log.push(value);
			assert!(world.graph.end(&sum.0));
		});
		assert_eq!(world.done(), [7]);
		world.write(&number, 1);
		assert_eq!(world.done(), [8]);
		world.write(&other, 1);
		assert_eq!(world.done(), [8]);
	}

	/// The guard comes first, although the block read it again after its own derived value.
	#[test]
	fn what_a_run_takes_over_keeps_the_order_of_the_reads() {
		let world = &mut World::default();
		let number = State::default();
		let [guard, guarded] = [true, false].map(|is_guard| {
			let number = number.clone();
			world.derive(move |world| {
				let number = world.read(&number);
				assert!(is_guard || number == 0);
				i64::from(number == 0)
			})
		});
		world.watch(move |world| {
			let (first, second) = (guard.clone(), guarded.clone());
			let own = world.derive(move |world| match world.value(&first) {
				0 => 0,
				_ => world.value(&second),
			});
			world.value(&own);
			let value = world.value(&guard);
			world.log.push(value);
			assert!(world.graph.end(&own.0));
		});
		world.write(&number, 1);
		assert_eq!(world.done(), [1, 0]);
	}

	#[test]
	fn an_observer_that_ends_leaves_nothing() {
		let world = &mut World::default();
		let number = State::default();
		let input = number.clone();
		let watch = world.watch(move |world| {
			world.read(&input);
			world.log.push(0);
		});
		world.write(&number, 1);
		assert!(world.graph.end(&watch));
		assert_eq!(world.done(), [0]);
		assert!(number.0.readers.borrow().is_empty());
		assert_eq!(Rc::strong_count(&watch), 1);
	}

	#[test]
	fn an_observer_can_end_during_its_run() {
		let world = &mut World::default();
		let number = State::default();
		let input = number.clone();
		let itself: Rc<RefCell<Option<Observer>>> = Rc::default();
		let found = itself.clone();
		let watch = world.watch(move |world| {
			world.read(&input);
			if let Some(itself) = found.take() {
				assert!(!world.graph.end(&itself));
			}
			world.read(&input);
		});
		itself.replace(Some(watch.clone()));
		world.graph.begin(None);
		world.graph.finish(false);
		assert!(world.run(&watch));
		assert!(number.0.readers.borrow().is_empty());
	}

	/// The code of another task or of a cleanup can run in the middle of a run.
	#[test]
	fn code_that_no_observer_runs_for_neither_reads_nor_spares_it() {
		let world = &mut World::default();
		let [number, other] = [(); 2].map(|()| State::default());
		let (input, unread) = (number.clone(), other.clone());
		world.watch(move |world| {
			let value = world.read(&input);
			world.log.push(value);
			world.graph.begin(None);
			world.read(&unread);
			if value == 0 {
				world.write(&input, 1);
			}
			world.graph.finish(false);
		});
		assert_eq!(world.done(), [0, 1]);
		world.write(&other, 1);
		assert_eq!(world.done(), []);
	}

	/// The cleanup function belongs to the run that declared its observer, and to no other.
	#[test]
	fn a_cleanup_spares_only_the_run_that_declared_its_observer() {
		for (is_inner, expected) in [(true, vec![0]), (false, vec![0, 1])] {
			let world = &mut World::default();
			let number = State::default();
			let earlier = world.watch(|_| {});
			world.watch(move |world| {
				let value = world.read(&number);
				world.log.push(value);
				if value == 0 {
					let inner = world.watch(|_| {});
					world.graph.end(&inner);
					let cleaned = if is_inner { &inner } else { &earlier };
					world.graph.begin_cleanup(cleaned);
					world.write(&number, 1);
					world.graph.finish(false);
				}
			});
			assert_eq!(world.done(), expected, "{is_inner}");
		}
	}

	#[test]
	fn long_chains_do_not_use_the_stack() {
		const LENGTH: i64 = 200_000;
		let world = &mut World::default();
		let number = State::default();
		let mut last = {
			let number = number.clone();
			world.derive(move |world| world.read(&number))
		};
		let mut chain = vec![last.0.clone()];
		for _ in 0..LENGTH {
			let previous = last.clone();
			last = world.derive(move |world| world.value(&previous) + 1);
			chain.push(last.0.clone());
			world.value(&last);
		}
		world.write(&number, 5);
		assert_eq!(world.value(&last), LENGTH + 5);
		drop(last);
		while let Some(observer) = chain.pop() {
			world.graph.end(&observer);
		}

		let mut part = number.0.part("next");
		for _ in 0..LENGTH {
			part = part.part("next");
		}
		world.graph.change(&number.0, []);
	}
}
