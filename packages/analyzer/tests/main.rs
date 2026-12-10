//! The light tests of the analyzer, one module per file, in one executable
//! (`cargo test -p fa-analyzer --test main [<module>::]`): an analyzer edit
//! links it once instead of once per file. `cases.rs` and `corpus.rs` (the
//! heavy ones) and `boundary.rs` (trybuild, run by the landing) stay
//! executables of their own. A new test file is a module here: `Cargo.toml`
//! turns off the discovery of test targets.
mod async_method_effects;
mod benchmark;
mod engine_contract;
mod foreign_targets;
mod forms;
mod held_operands;
mod optional_chains;
mod param_functions;
mod pipeline;
mod reactive_receivers;
mod record_sizes;
mod string_constants;
mod string_contract;
mod string_spec_examples;
mod value_semantics_table;
mod workers;
