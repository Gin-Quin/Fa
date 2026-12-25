//! The algorithms that the interpreter and the runtime of native programs share, so that the two
//! engines cannot disagree. They know nothing of either.

#![no_std]

mod text;

pub use text::escape;
