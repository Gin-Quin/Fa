//! The light tests of the JavaScript generator, one module per file, in one
//! executable (`cargo test -p fa-codegen-js --test main [<module>::]`): a
//! generator edit links it once instead of once per file. `long_when.rs`
//! (the heavy one) stays an executable of its own. A new test file is a
//! module here: `Cargo.toml` turns off the discovery of test targets.
mod async_declarations;
mod callbacks;
mod golden;
mod helpers_run_alone;
mod method_origins;
mod pipeline;
mod reference_abi;
mod runtime_names;
mod shared_moves;
mod strings;
mod worker_messages;

#[path = "../../analyzer/tests/support/fixture_notation.rs"]
mod fixture_notation;
