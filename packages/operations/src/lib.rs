//! The algorithms that the interpreter and the runtime of native programs share, so that the two
//! engines cannot disagree. They know nothing of either.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod big_integers;
pub mod fields;
pub mod floats;
pub mod integers;
pub mod observers;
pub mod text;
pub mod turns;
