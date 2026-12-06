//! Builds nothing: its build-dependencies (`Cargo.toml`) give the procedural
//! macros of the tests the workspace's features, so that `-p fa-analyzer`
//! and `--workspace` builds share them.
use proc_macro2 as _;
use quote as _;
use syn as _;

fn main() {
	println!("cargo:rerun-if-changed=build.rs");
}
