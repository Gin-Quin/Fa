//! Shares the work of a stage of the compiler between the cores of the machine, and the large values
//! that these cores read.

use std::num::NonZero;
use std::panic::resume_unwind;
use std::sync::Mutex;
use std::thread;

mod kept;
pub use kept::kept;

/// The compiler is recursive: a worker has the stack that the main thread has.
const STACK_SIZE: usize = 8 * 1024 * 1024;

/// How many functions make an input: the work on one of them is less than what a thread costs.
pub const BATCH: usize = 64;

pub fn cores() -> usize {
	thread::available_parallelism().map_or(1, NonZero::get)
}

/// Does the same work for each input, on as many cores as the machine has, and gives the
/// results in the order of the inputs.
pub fn in_parallel<Input: Send, Output: Send>(
	inputs: impl IntoIterator<Item = Input, IntoIter: ExactSizeIterator + Send>,
	work: impl Fn(Input) -> Output + Sync,
) -> Vec<Output> {
	let inputs = inputs.into_iter();
	let workers = cores().min(inputs.len());
	if workers < 2 {
		return inputs.map(work).collect();
	}
	let next = Mutex::new(inputs.enumerate());
	let work_on_next = || {
		let mut outputs = Vec::new();
		loop {
			let taken = next.lock().expect("taking an input cannot fail").next();
			let Some((place, input)) = taken else {
				return outputs;
			};
			outputs.push((place, work(input)));
		}
	};
	let mut outputs: Vec<_> = thread::scope(|scope| {
		let start = |_| {
			let worker = thread::Builder::new().stack_size(STACK_SIZE);
			let worker = worker.spawn_scoped(scope, work_on_next);
			worker.expect("the system gives one thread for each core")
		};
		let workers: Vec<_> = (0..workers).map(start).collect();
		let finish = |worker: thread::ScopedJoinHandle<_>| worker.join();
		let outputs = workers.into_iter().map(finish);
		outputs
			.flat_map(|outputs| outputs.unwrap_or_else(|panic| resume_unwind(panic)))
			.collect()
	});
	outputs.sort_unstable_by_key(|&(place, _)| place);
	outputs.into_iter().map(|(_, output)| output).collect()
}

#[cfg(test)]
mod tests {
	use super::in_parallel;

	#[test]
	fn the_results_have_the_order_of_the_inputs() {
		let inputs: Vec<_> = (0..1000).map(|number| number.to_string()).collect();
		let outputs = in_parallel(inputs.clone(), |text| text + "!");
		let expected: Vec<_> = inputs.into_iter().map(|text| text + "!").collect();
		assert_eq!(outputs, expected);
		assert_eq!(in_parallel([7], |number| number + 1), [8]);
		assert!(in_parallel([0; 0], |number| number).is_empty());
	}

	#[test]
	#[should_panic(expected = "the third one")]
	fn a_panic_reaches_the_caller() {
		in_parallel(0..8, |number| assert_ne!(number, 3, "the third one"));
	}
}
