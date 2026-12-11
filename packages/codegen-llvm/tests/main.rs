//! The light tests of the backend, one module per file, in one executable
//! (`cargo test -p fa-codegen-llvm --test main [<module>::]`): a backend edit
//! links it once instead of once per file. `programs.rs` and `both_levels.rs`
//! stay executables of their own (the heavy ones). A new test file is a
//! module here: `Cargo.toml` turns off the discovery of test targets.
mod abi;
mod array_extents;
mod array_string_references;
mod async_ir;
mod c_library;
mod capture_graphs;
mod checks;
mod coroutines;
mod division;
mod division_boundaries;
mod fills;
mod foreign;
mod growing_loops;
mod inline_array_matrix;
mod map_layouts;
mod memory;
mod object_cache;
mod reversals;
mod runtime;
mod stack_probes;
mod unique_sections;

// One limit of the compilations at once for the whole process.
#[path = "../../analyzer/tests/support/workers.rs"]
mod workers;

#[cfg(fa_llvm)]
#[path = "../../analyzer/tests/support/package_paths.rs"]
mod package_paths;
