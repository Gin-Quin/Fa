//! The algorithms that the interpreter and the runtime of native programs share, so that the two
//! engines cannot disagree. They know nothing of either.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod fields;
pub mod floats;
pub mod integers;
mod text;

pub use text::escape;
