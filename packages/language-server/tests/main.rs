//! The light tests of the language server, one module per file, in one
//! executable (`cargo test -p fa-language-server --test main [<module>::]`):
//! an edit links it once instead of once per file. Executables of their own:
//! `memory.rs` (the heavy one), `package.rs` (it measures the memory of its
//! process), and `dependencies.rs` and `disk.rs` (each sets `FA_CACHE` for
//! its whole process). A new test file is a module here: `Cargo.toml` turns
//! off the discovery of test targets.
mod documentation;
mod lsp;
mod stdio;
