//! Bound simultaneous program runs or compilations, including during unwinding.

use std::sync::{Condvar, Mutex};

pub struct Limiter {
	running: Mutex<usize>,
	changed: Condvar,
}

impl Limiter {
	pub const fn new() -> Self {
		Self {
			running: Mutex::new(0),
			changed: Condvar::new(),
		}
	}

	pub fn run<R>(&self, limit: usize, f: impl FnOnce() -> R) -> R {
		assert!(limit > 0);
		let mut running = self
			.changed
			.wait_while(self.running.lock().unwrap(), |count| *count >= limit)
			.unwrap();
		*running += 1;
		drop(running);
		let _permit = Permit(self);
		f()
	}
}

struct Permit<'a>(&'a Limiter);

impl Drop for Permit<'_> {
	fn drop(&mut self) {
		*self.0.running.lock().unwrap() -= 1;
		self.0.changed.notify_one();
	}
}

#[test]
fn a_panic_releases_the_only_permit() {
	let limiter = Limiter::new();
	let failure = std::panic::catch_unwind(|| limiter.run(1, || panic!("first job")));
	assert_eq!(
		failure.unwrap_err().downcast_ref::<&str>(),
		Some(&"first job")
	);
	assert_eq!(*limiter.running.lock().unwrap(), 0);
	assert_eq!(limiter.run(1, || 42), 42);
}
