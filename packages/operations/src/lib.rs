//! The algorithms that the interpreter and the runtime of native programs share, so that the two
//! engines cannot disagree. They know nothing of either.

#![no_std]

extern crate alloc;

pub mod text;
