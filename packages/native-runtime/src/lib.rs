//! The runtime of a native Fa program: what LLVM has no instruction for.
//! `design/native-code.md` specifies it.
//!
//! Generated code calls the `fa_` functions with addresses that it owns. Each function turns
//! them into references or slices at once and leaves the work to safe code.

#![no_std]

extern crate alloc;

pub mod arrays;
pub mod big_integers;
pub mod bytes;
pub mod columnars;
pub mod destructors;
pub mod environments;
pub mod fields;
pub mod files;
pub mod growing_arrays;
pub mod hashes;
pub mod locks;
pub mod memory;
pub mod numbers;
pub mod observers;
pub mod output;
pub mod pools;
pub mod processes;
#[cfg(feature = "program")]
mod program;
pub mod recursive;
pub mod shown;
pub mod sockets;
mod stacks;
pub mod stop;
pub mod strings;
pub mod tables;
pub mod tasks;
pub mod text;
pub mod threads;
pub mod waits;
pub mod workers;

use threads::Global;
