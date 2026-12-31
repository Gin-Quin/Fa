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
		while let Some(watch) = self.graph.next_pending(|_| true)? {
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
fn a_block_that_changes_what_it_reads_still_follows_the_next_changes() {
	let world = &mut World::default();
	let number = State::default();
	let input = number.clone();
	let double = world.derive(move |world| world.read(&input) * 2);
	let next = world.derive(move |world| world.value(&double) + 1);
	let changed = number.clone();
	world.watch(move |world| {
		let value = world.value(&next);
		world.log.push(value);
		if value > 20 {
			world.write(&changed, 0);
		}
	});
	assert_eq!(world.done(), [1]);
	for _ in 0..2 {
		world.write(&number, 50);
		assert_eq!(world.done(), [101]);
		world.write(&number, 3);
		world.write(&number, 4);
		assert_eq!(world.done(), [9]);
	}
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
