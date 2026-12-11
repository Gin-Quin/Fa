# Repository Guidelines

## Agents: read your role's instructions first
Fa is developed by agents with distinct roles. Your launch prompt names your role; before anything else, read its file (it overrides nothing here: this file stays the reference for commands and conventions).

| Role | Model | Instructions |
|---|---|---|
| Orchestrator (the lead: cuts tasks, launches agents, integrates, keeps the records) | Claude Opus 5.5, thinking xhigh | `design/agents/orchestrator.md` |
| Architect / advisor (decides questions, designs mechanisms; read-only) | Claude Fable 5.2, thinking high | `design/agents/architect.md` |
| Engineer (implements one small task, runs its own reviewer) | Claude Opus 5.5, thinking high | `design/agents/engineer.md` |
| Reviewer (bugs, performance degradations, code smells; changes nothing) | GPT Sol 6.1, thinking high | `design/agents/reviewer.md` |
| Performance engineer (run, compile and check time, memory; copy-versus-move) | Gemini 4 Neon, thinking high | `design/agents/performance-engineer.md` |
| Cleanup architect (every 20 merges: architecture, development environment, cleanup) | Claude Fable 5.2, thinking high | `design/agents/cleanup-architect.md` |

**Minimal code, also through the reviews** (owner, 2026-12-09): a branch holds the least code that solves the problem its task states; review rounds must not make it grow. A reviewer that finds a fix of one of its findings oversized (a new mechanism, a list of cases, a branch over its size limit) asks for it to be reverted and solved in a cleaner, smaller way; the engineer does so (`design/agents/reviewer.md`, `design/agents/engineer.md`).

The owner starts an orchestrator by naming the role in the prompt (for example "Tu es l'orchestrateur de Fa : reprends le développement"); the orchestrator names the role in every launch prompt it writes. An agent whose prompt names no role (a one-off question, a design discussion) follows this file only.

## Project records
Each list lives in one file; don't copy one into another, link to it.

| File | What it holds | Status |
|---|---|---|
| `documentation/` | The specification of the language (rendered by the website); `:::implementation` sections hold the implementation notes; `documentation/reference/language-reference.md` is the condensed reference; a ` ```fa planned ` block is the code of a feature specified but not implemented yet (skipped by the tests) | living, the source of truth |
| `design/decisions.md` | Every arbitration (implementation and language), by heading | living |
| `design/todo.md` | The single list of open work; its section 0 is the queue, in order | living |
| `design/journal.md` | History: one entry per landing or milestone | living, append only |
| `design/compiler-architecture.md` | The crates and the pipeline, with links to the component designs | living |
| `design/analyzer-design.md`, `design/resolved-forms.md`, `design/analyzer-data-model.md`, `design/parallel-pipeline.md`, `design/compilation-with-llvm.md`, `design/async.md`, `design/pool-links.md` | Component designs | living (update with the code) |
| `design/components.md` | Components and renderers: the decisions with their reasons, the renderers planned, the open questions (nothing implemented) | living |
| `design/agents/` | Instructions per agent role (above) | living |
| `design/reviews/` | Dated audits, reviews and readings, and their programs (`repros/`, still cited by `design/todo.md` as reproductions) | historical, dated |
| `design/archive/` | Superseded records still referenced (November briefs and plans, the Goose performance report, the first lead's handover): its `README.md` lists them | historical: not current; read only when a reference sends you there |
| `/home/castor/fa-lead/STATE.md`, `TASKS.md` (outside the repository) | The orchestrator's resume point and the board of the current wave | the orchestrator's |

## Project Structure & Module Organization
Fa is organized as a Rust workspace rooted in `Cargo.toml`, with active crates under `packages/` (`parser`, `codebase-parser`, `language-server`, `analyzer`, `interpreter` (compile-time evaluation, lowered from the analysis), `codegen-llvm`, `codegen-js`, `formatter` (`fa format`), `cli` (the `fa` command); see `design/compiler-architecture.md` for the planned crates). Built artifacts land in `target/`. The website is under `packages/website` (SvelteKit, without SveltePress): a landing page, and the documentation rendered at build time from the Markdown files of the top-level `documentation/` directory. Every Markdown page must be listed in `packages/website/src/lib/docs/navigation.ts` (the build fails otherwise), and the Fa snippets of the landing page live in `packages/website/src/lib/landing/snippets.ts`. The articles of the website (`/articles`) are the Markdown files of `packages/website/articles/`, listed in `packages/website/src/lib/articles/articles.ts`, with their images in `packages/website/static/articles/<slug>/`. A `:::implementation` … `:::` section of a page holds the implementation details (layouts, algorithms, native and JavaScript compilation): the website removes it, and you must read it before implementing the feature it describes (see `documentation/README.md`). The specs for the Fa language lives in `documentation/`. Design records that are not language pages live in `design/` (the list is under "Project records" above). If you find any ambiguity, indicate it to me before writing or editing code and ask a question how to resolve the ambiguity. Keep language assets grouped by package; avoid duplicating source across crates.

## Build, Test, and Development Commands
- `just install`: installs Bun or Cargo dependencies for all packages.
- `cargo build --workspace`: compiles all Rust crates; use `-p <crate>` for granular builds.
- `just setup-llvm` (or `scripts/setup-llvm.sh`): downloads LLVM 18 and lld with `apt-get download` and extracts them into `~/.local/llvm18` without root, then prints the variable to export: `export LLVM_SYS_181_PREFIX="$HOME/.local/llvm18/usr/lib/llvm-18"`. The `fa-codegen-llvm` crate (`packages/codegen-llvm`) compiles its LLVM code and runs its LLVM tests only when this variable is set at build time; otherwise its tests print a skip message, so `cargo test --workspace` works without LLVM. `cargo run -p fa-codegen-llvm --release --example report` prints binary sizes and timings. `cargo run -p fa-codegen-llvm --example build -- file.fa --target=native|wasm [--run -- arguments…]` compiles a standalone file; its tests run the programs of `packages/codegen-llvm/tests/programs/` and the printing cases of the analyzer on every target. The C part of its runtime (`packages/codegen-llvm/runtime/fa_runtime.c`) is checked in as IR: after editing it, run `packages/codegen-llvm/runtime/generate.sh` (needs `FA_LLVM_WITH_CLANG=1 scripts/setup-llvm.sh`).
- `cargo check --workspace`: fast type-check for Rust code before committing.
- `cargo test --workspace`: runs all Rust test suites.
- `just test` (`scripts/test-workspace.sh [cargo options] [-- test arguments]`, needs `jq`): runs exactly what `cargo test --workspace` runs, with the test binaries running concurrently instead of one after another; use it instead of `cargo test --workspace` for a complete validation. It builds them with `cargo test --workspace --no-run`, then runs at most `FA_TEST_JOBS` binaries at once (default 3, one agent's share of the machine: raise it when alone on it, e.g. `FA_TEST_JOBS=6 taskset -c 0-6 just test`), each from its package's folder with `LD_LIBRARY_PATH` set to the folders of the shared libraries the build made and the `linked_paths` of its build scripts, then `rustc --print target-libdir`, then the inherited `LD_LIBRARY_PATH`, plus `cargo test --workspace --doc` as one more job unless a target selector (`--lib`, `--test <name>`…) leaves the doc tests out, as for cargo (`--doc` alone is refused: run `cargo test --workspace --doc`); the longest first, from the durations of the previous complete run in `target/test-workspace-times.tsv` (a binary without a recorded time starts before the others). Each binary prints its block (`Running …`, its output, its `test result:` line, and cargo's `error: test failed, to rerun pass …` line if it failed) when it ends; the last lines sum the results and list the failed binaries (the output of each is also kept in `target/test-failures/`, the newest twenty, the file named beside it), and the exit code is 1 if the build or any test failed, or a job ended without its completion record or with a non-zero status (a killed worker); `FA_TEST_JOBS` must be a positive integer. The options before `--` select the binaries as for cargo (`just test --exclude fa-codegen-llvm` for the suite without the LLVM programs, `just test -p fa` for the binaries and doc tests of `fa` only, `-p` repeatable), the arguments after it are given to every binary (`just test -- --ignored`). `just test --light` leaves out the five heavy binaries the engineer's gate runs under the machine's lock (`fa-codegen-llvm`'s `main`, `programs`, `both_levels`, `fa`'s `programs`, `packages`; listed in the script, named after its summary), runs the rest as above, and keeps the recorded times; a complete run (no option but `--workspace`, no test arguments) rewrites the times with the binaries that ran, a partial one merges its own.
- `cargo test -p <crate> <test_name>`: runs a specific test (e.g., `cargo test -p fa-parser function_calls_no_parameters`).
- `cargo test -- <test_name>`: runs all tests matching the pattern across workspace.
- `bun test packages/codegen-js/runtime`: runs the tests of the JavaScript runtime of Fa (`packages/codegen-js/runtime/*.js`, plain ES2022 modules with JSDoc). Each helper starts at a `// @fa-helper <name> deps: <helpers>` line, which `fa-codegen-js` uses to extract a helper with its dependencies (`collect_helpers`); its Rust tests check that the declared dependencies match the code and that every helper runs alone in Bun.
- `cargo run -p fa -- check|build|run|test <file.fa | package>` and `fa new package <name>`: the `fa` command (`packages/cli`, `src/project.rs` finds the program): a `.fa` file is a standalone program with the files next to it (a file of `scripts/` runs in its package), a folder (or none: the current one) is the closest package (`package.fa`, else `CLI001`). `check` prints the diagnostics of every file, `build --target=bun|node|web [--output=<dir>]` writes `main.js` (a standalone file using no other file) or one ES module per Fa file plus `main.js` and `$runtime.js` (default `build/<target>/`, `<package>/<build.output>/<target>/` for a package), `run` compiles for Bun into `~/.cache/fa/run/` and runs it with Bun (`PATH` or `~/.bun/bin`), forwarding the arguments after the file and the exit code; `test` runs the `*.test.fa` files' tests on Bun (`skip`/`only`, fresh module-level values per test, `TEST004`; `--watch` runs them again after each change); `new package` scaffolds the hello-world package (its name must be an identifier, `CLI008`), `new workspace [<name>]` a workspace. For `native`, `native-freestanding` and `wasm`, a package is compiled per unit of the pipeline and linked (ThinLTO for `fa build`, cached objects for `fa run`; `FA_SPLIT=0` compiles it as one module, `FA_LTO=full` links with whole-program LTO; step 6 of `design/parallel-pipeline.md`). `build` of a package without `--target` builds every target of its `targets` (each outcome reported); `--output=<dir>` writes into `<dir>/<target>/`; `check --format=json` prints one JSON object per diagnostic on stdout; usage errors exit with 1. `fa run --target=native` and `fa test --target=native` don't link an executable: LLVM's JIT loads the program in the process of `fa-native` (`packages/codegen-llvm/src/jit.rs`: the object, or the cached objects of a package, linked in memory; thread-local variables emulated), `fa run` runs it there and `fa test` compiles the tests once without optimization and forks one child per test; `FA_JIT=0` keeps the linked executable (as do a program that links C libraries and a program the JIT can't load), `FA_JIT_TRACE=1` says which one runs; tested by `cargo test -p fa --test jit`. The `fa` binary does not link LLVM (startup time): the `native`/`wasm` targets of `build` and `run` are compiled by the second binary of the package, `fa-native` (`src/native_main.rs`: the same command line with the LLVM backend registered, `src/native.rs`), which `fa` finds next to its own executable, else on the `PATH` (`cargo build -p fa` builds both). Every tool finds its project with `fa_codebase_parser::discover`. In a workspace (`workspace.fa`, `packages/` scanned by `fa_codebase_parser::scan_workspace`, `src/workspace.rs`), the commands take a package name, and without one run for every package that implements them. `develop [<package>]` runs the application on Bun and swaps the edited modules in the running program, or restarts it (`src/develop.rs`: polling watcher, `Session::update`; `src/hot.rs`: hot reloading by module swap, D43), `preview` runs the output of `fa build`, `update [<key>...]` re-resolves the dependencies, `help [<command>]` describes a command. Dependencies (`src/dependencies.rs`): sibling packages, Git sources through the `git` command, remote files and folders, `dependencies.lock` (SHA-256, D45) and the cache (`$FA_CACHE`), mounted for the analyzer by `fa_analyzer::mounts::MountedResolver`; see "Workspaces, dependencies and development mode" in `design/decisions.md`.
- `cargo test -p fa --test programs`: the end-to-end tests: every `packages/cli/tests/programs/*.fa`, runnable analyzer case with `-- prints:` / `-- exit:`, and LLVM `async-*.fa` program runs on Bun (`fa run`), Node (`fa build --target=node`, then Node), and a Node VM exposing web-standard globals (`fa build --target=web`). Missing Bun skips its tests; missing Node (`~/.local/bin/node`, then PATH) skips Node/web. All targets share stdout, exit-code, `-- stderr:` substring and `-- args:` comparisons, `-- overflow-checks:`, `-- asynchronous:` and `-- skip-target:` (including `bun`, `node`, `web`). Node/web count documented target refusals as negative tests (`AN004`, `FFI008`, `CONC001`, `CONC010`, and JavaScript integer limits `E-NUM-19`); other failures are ratcheted in `packages/cli/tests/expected-skips/{node,web}.txt`: unlisted failures, listed successes and stale entries fail. `FA_UPDATE_SKIPS=1` refreshes the lists only on a full run; review the diff. `FA_PROGRAMS=filter` selects paths, `FA_VERBOSE=1` lists results. Three programs run concurrently across all targets, with a 512 MiB resident-memory limit per child on Linux and a timeout of 20 seconds times the load per core when it is above one (`time_limit` of `packages/analyzer/tests/support/time_limit.rs`, shared with the LLVM programs and the `fa develop` waits of the workspaces tests). Bun retains its existing `-- pending:` behavior; Node/web run those programs against their ratchets. See the testing notes in `design/compiler-architecture.md`.
- `cargo test -p fa-analyzer --test boundary -- --ignored`: the boundary between the engines and the raw analyzed tree (`design/resolved-forms.md` §5.1): `trybuild` compiles the sources of `packages/analyzer/tests/boundary/` against the analyzer, and those that read a marked raw item outside a function marked `#[expect(deprecated, reason = "raw: <slice>")]`, or keep a stale mark, must fail with their `.stderr` (`TRYBUILD=overwrite` rewrites them). Ignored in the regular suite because it builds the analyzer again in `target/tests/trybuild` (about 40 seconds and 556 MB after an edit of the analyzer); run it before landing a branch that touches the marks, the engines' roots or the analyzer's raw interfaces, and in the landing's complete validation.
- `cargo test -p fa --test programs generated_string_differential -- --nocapture`: independent seeded string/Bytes differential corpus, compile-time statics plus Bun, Node and web, and LLVM native/wasm/native-freestanding with leak checks when enabled (O0 in the quick tier, O0/O3 in the full tier). The regular quick tier samples every operation, subject class and storage form with three parallel workers. `FA_STRINGS_DIFFERENTIAL_FULL=1` runs the complete corpus; `FA_PROGRAMS` filters its generated shard names. The full required tier must pass before any string implementation change lands. The explicit `DEFERRED_CASE_CLASSES` list reports the two field-enumeration classes deferred by the lead to `design/todo.md#o34c-static-type-field-enumeration`; `FA_STRINGS_DIFFERENTIAL_DEFERRED=1` opts into those acceptance cases. See `packages/cli/tests/strings-differential/README.md`.
- `scripts/ir-oracle.sh <empty directory>`: the IR oracle of the whole-program pipeline (`design/resolved-forms.md` §7.1): builds `fa-codegen-llvm`'s `build` example once in release (LLVM 18 from `~/.local/llvm18` unless `LLVM_SYS_181_PREFIX` is set) and writes the O0 IR of every input of `scripts/ir-oracle-inputs.txt` (26 benchmarks; every `benchmarks/**/main.fa` must be listed, as an input or `refused` with its reason) as `<benchmark>.ll`, in about 5 seconds; run it before and after a change, then `scripts/ir-oracle.sh --compare <before> <after>` prints each differing file and its first differing function, and exits 1 if any differs.
- `cargo test -p fa --test cited_reproductions`: every program `design/todo.md` cites under `design/reviews/repros/` (a `.fa` file; a folder: its package, its `main.fa`, else each `.fa` file in it) exists and passes `fa check`, unless its first line says `-- refused: <code>` and `fa check` reports that code; a cited file of another kind (a generator) only has to exist. The older uncited programs there are history, not checked.
- `scripts/stall-fixtures.sh [quota] [runs] [filter]` (default `1% 3`): builds each single-file fixture that calls `sleep` for Bun (natively with `FA_STALL_TARGET=native`: the executable of `fa build`), runs it once freely, then under a CPU quota (`systemd-run --user`, stalls of about 100 ms), and lists those whose output differs from the free run or from their `-- prints:`; exits 1 if any (`design/decisions.md`, "A fixture's printed order follows from events"). Not in the gate: run it on the fixtures you add or change.
- `scripts/valgrind-fixtures.sh [-O0|-O3] [filter]`: builds every single-file fixture that prints (a `-- prints:` comment) of the analyzer's cases, the CLI programs and the LLVM programs with the `build` example (release) at `--target=native <level> --leak-check`, and runs it from its folder under `valgrind -q --error-exitcode=9` (120 s at most, `FA_VALGRIND_JOBS` jobs, default 3, on cores 0 to 6); the filter selects paths as `FA_PROGRAMS` does. Verdicts: clean, errors (Valgrind's, or a leak), not-built (counted, not a failure), not-run, timeout, and expected for the programs the script lists with their reason and those of `packages/codegen-llvm/tests/expected-skips/native.txt` (not run); the last line sums them, the exit code is 1 on errors, a timeout or a run that does not start; rows and the outputs of the programs that are not clean in `target/tmp/valgrind-fixtures/`. Not in the gate (about 15 minutes): the validation of a batch that changes the C runtime, and the cleanup audit.
- `cargo test -p fa --test packages`: the multi-file end-to-end tests: the package fixtures of `packages/cli/tests/packages/` through `fa run`/`fa test`/`fa build`, `fa new package`, and every multi-file analyzer case (`-- file:` sections) with `-- prints:`.
- `cargo test -p fa --test workspaces`: the workspace fixture of `packages/cli/tests/workspaces/`, Git dependencies served by local bare repositories (`FA_GITHUB_BASE`, `git+file://`), remote files (`file://`), the lockfile and `fa update`, and `fa develop` / `fa test --watch` with a scripted change (`FA_DEVELOP_RUNS`); offline.
- `cargo test -p fa --test c_library` and `cargo test -p fa-codegen-llvm --test main c_library::`: a package built as a C library (`build.cLibrary`: `packages/cli/tests/c-library/`, `lower/c_library.rs`, `header.rs`): its header compiled with `-std=c11 -Wall -Wextra -Werror -pedantic`, its C program linked statically and dynamically and run (under Valgrind when installed), loaded with `dlopen`, the leak check at unload; the checks of the API (`FFI012`–`FFI014`, `REQ006`).
- `cargo test -p fa-codegen-js --test main golden::`: compares the JavaScript generated for `packages/codegen-js/tests/golden/*.fa` with the `.js` files next to them; `FA_UPDATE_GOLDEN=1` rewrites them (review the diff).
- `cargo run -p fa -- format [<files or folders>...] [--check]`: formats Fa code with `fa-formatter` (`packages/formatter`, choices in `design/decisions.md`); `cargo test -p fa-formatter --test corpus -- --nocapture` checks the tree preservation, the idempotence and the comments on every ```fa block of the documentation and every `.fa` file of the repository, and prints the counts; `cargo run --release -p fa-formatter --example benchmark` measures the throughput.
- `cargo run -p fa -- migrate-generics [--write] [--verify] [--rust] [--verbose] <files or folders>` (hidden, `packages/cli/src/migrate.rs` over `fa_analyzer::migrate`): moves the parenthesized generic lists to angle brackets ("Generics with angle brackets" and "Generic functions carry their list on the function value" in `design/decisions.md`): declarations (`type Pair<Left, Right>`, `function first = <Item>(…) => …`) and applications told apart from calls by the analysis (`TYPE_EXPR` and `GENERIC_APPLICATION` flags), everything else byte for byte. Each file is analyzed in its program (an analyzer case with `-- file:` sections section by section); without `--write` it lists the files that would change; `--verify` analyzes the migrated files again and prints every diagnostic that differs; `--verbose` lists the calls of capitalized names kept as calls; `--rust` migrates the Fa code of the Rust string literals that parse alone, escapes kept. Run it on a copy until the flag day.
- `cargo fmt --all`: formats all Rust code to project standards (hard tabs).
- `cargo clippy --workspace --all-targets`: lints all Rust code and catches common mistakes.
- `bun fmt`: formats the JavaScript, TypeScript and Svelte code (style in the root `bunfig.toml`); `bun fmt --check` only checks.
- `bun run dev` (from `packages/website`): starts the website, which renders the Markdown pages on each request.
- `bun run build` (same directory): prerenders the whole website into `build/`; it fails on a broken link or anchor. `bun run preview` serves it.
- `bun run check` (same directory): type checks the TypeScript files with `bun check` and the Svelte components with `svelte-check`.
- `bun run check:snippets` (same directory): checks that every Fa snippet of the landing page parses (needs `cargo build -p fa-parser`).
- `bun run check:articles` (same directory): checks that the score tables of the article about the syntax match its code blocks (`scripts/syntaxScore.ts`; `--print` prints the tables).
- `bun check` (from `packages/benchmark-typescript`): type checks the benchmark.
- Async benchmarks (`benchmarks/async/`, see `design/archive/async-spike.md`): `cargo run --release -- [n] [current|multi]` from `benchmarks/async` runs the Tokio side (its own Cargo project, not in the workspace). Go is installed user-locally in `~/.local/go`: download the linux-amd64 tarball of the latest version from go.dev/dl (`curl -s 'https://go.dev/VERSION?m=text'` names it), check its SHA-256 against `https://go.dev/dl/?mode=json`, and extract it with `tar -C ~/.local -xzf go<version>.linux-amd64.tar.gz` (replacing `~/.local/go`). Run `~/.local/go/bin/go` (or add `~/.local/go/bin` to `PATH`) with `GOTOOLCHAIN=local`, e.g. `GOTOOLCHAIN=local ~/.local/go/bin/go -C benchmarks/async/go run . [n]` (`GOMAXPROCS=1` for one thread). `cargo run -p fa-codegen-llvm --release --example coroutines [-- switches]` runs the LLVM coroutine spike (`examples/coroutines/`, tested by `tests/coroutines.rs`).

## Coding Style & Naming Conventions

### Rust Code
- **Edition**: Use Rust 2024 edition.
- **Indentation**: Hard tabs (defined in `.rustfmt.toml`).
- **Files**: snake_case filenames (e.g., `parse_expression.rs`, `tokenize.rs`).
- **Types**: CamelCase for enums, structs, and type aliases (e.g., `Node`, `TokenKind`, `TypedSyntaxTree`).
- **Functions/Methods**: snake_case (e.g., `parse_expression`, `tokenize`, `parse_statement`).
- **Constants**: SCREAMING_SNAKE_CASE (e.g., `MAX_DEPTH`, `DEFAULT_PRIORITY`).
- **Modules**: snake_case matching file/directory names.
- **Macros**: Macro names follow CamelCase convention (e.g., `Prefix!`, `Operation!`).

### Imports
Group imports in this order:
1. Standard library (`std::*`)
2. External crates (lsp-types, tempfile, etc.)
3. Local modules (`crate::*`)

```rust
use std::fs::{self, File};
use std::path::Path;

use tempfile::TempDir;

use crate::context::Context;
use crate::nodes::Node;
```

### Error Handling
- Use `Result<T, E>` for recoverable errors.
- Use `expect()` or `unwrap()` only when failure is truly exceptional or impossible.
- Use `panic!()` for programmer errors (e.g., unreachable states, violated invariants).
- Prefer the `?` operator for propagating errors.

### Diagnostics (LSP)
When emitting diagnostics, use `tower_lsp::lsp_types`:
- `Diagnostic`, `DiagnosticSeverity`, `DiagnosticTag`
- `Range`, `Position`
- `DiagnosticRelatedInformation`, `Location`, `LocationLink`
- `Url`, `PublishDiagnosticsParams`

Simple examples:
```rust
use tower_lsp::lsp_types::{Diagnostic, DiagnosticSeverity, Position, Range};

let range = Range::new(Position::new(0, 4), Position::new(0, 7));
let diagnostic = Diagnostic {
	range,
	severity: Some(DiagnosticSeverity::ERROR),
	message: "Unexpected token".to_string(),
	..Default::default()
};
```

```rust
use tower_lsp::lsp_types::{Diagnostic, DiagnosticSeverity, DiagnosticTag, Position, Range};

let range = Range::new(Position::new(2, 0), Position::new(2, 5));
let diagnostic = Diagnostic {
	range,
	severity: Some(DiagnosticSeverity::HINT),
	tags: Some(vec![DiagnosticTag::UNNECESSARY]),
	message: "Unused value".to_string(),
	..Default::default()
};
```

### Svelte & TypeScript
- **Components**: PascalCase filenames for Svelte component and files that export a single Type (e.g., `Home.svelte`, `FancyButton.svelte`, `SomeType.ts`).
- **Routes**: camelCase for other filenames or folders (e.g., `gettingStarted/introduction/hello.ts`).
- **TypeScript**: strict mode enabled, use explicit types where helpful.
- **Formatting**: `bun fmt` formats `.ts`, `.svelte`, JSON, YAML and CSS files with tabs and a 100-column width, and sorts the imports.
- **Tooling**: Bun runs everything (scripts, Vite, route generation). TypeScript 7 is installed as `@typescript/native`; the `typescript` package is the TypeScript 6 API (`@typescript/typescript6`), which SvelteKit, `svelte-check` and the benchmark still need.

### Code examples
- The code blocks of the documentation, the guides and the articles fit in **80 columns**, a tab counting for 4: a wider line gets a horizontal scroll bar on the website. `bun run check:articles` (`packages/website/scripts/checkLineWidth.ts`) enforces it for the articles and `documentation/guides/`; blocks without a language (compiler output) are exempt.
- Break a long signature after its return type, with its effects on their own indented line, then `=>` at the start of the next line:
  ```fa
  function columnType = (field: SchemaProperty): String
  	throws OrmError
  => when field.definition is {
  ```
  Break the parameters, one per line, when the parameters alone don't fit. Write an object literal that doesn't fit over several lines, one field per line, and give a long `catch` handler a block (`catch error => {` … `}`).
- `fa format` uses 100 columns, and joins these lines again: don't run it on examples.

### Testing
- Unit tests: colocate in `src/` as modules with `#[cfg(test)]`.
- Integration tests: place in crate-level `tests/` directories.
- Test names: descriptive snake_case that mirrors behavior (`function_calls_no_parameters`, `parses_expression_with_operators`).
- Helper functions: prefix with `test_` or `assert_` to indicate test utilities.
- Gate long-running tests with `#[ignore]` (e.g., `#[test] #[ignore] fn integration_test()`).
- Use `setup_test_directory()` pattern for fixtures requiring temp directories.

## Parser Package Notes (`packages/parser`)

### How It Works
- The entry points are `parse(&str)`, `parse_shared(Arc<str>)` (`packages/parser/src/parsing/parse.rs`) and `parse_single_statement(&str)` (`parse_single_statement.rs`), re-exported at the crate root. They never panic: they return a `TypedSyntaxTree` that owns its source (`Arc<str>`), with `diagnostics: Vec<Diagnostic>` (`diagnostic.rs`: severity, actionable message, span). Code that can't be parsed becomes `Node::Invalid`, and the parser recovers at the next line or closing bracket.
- `tokenize` (`packages/parser/src/tokenize.rs`) converts the input into `Token { kind, start, end }` and normalizes newlines into `TokenKind::Stop` (a `<` not followed by a space opens a generic list, `GenericOpen`, and the `>` that closes it is `GenericClose`, from a stack of the open brackets): a line continues after an opening token and before a chainable or closing token (see the sections of `tokens.rs`). It reports invalid characters and unclosed strings or comments as diagnostics. Comments are dropped, but their spans are kept in `tree.comments` (see `TypedSyntaxTree::documentation`).
- `Context` (`context.rs`) holds the tokens, the position and the tree being built. Report problems with `context.error(...)` / `context.error_at_token(...)`; a second error at the same position is dropped.
- `parse_expression` (`packages/parser/src/parsing/parse_expression.rs`) parses a left expression, then repeatedly parses right expressions (operators, calls, assignments) in `parse_expression_right.rs`, based on `Priority` (`priority.rs`, which follows the order of operations of `documentation/operations/arithmetic.md`). It always returns a node, and stops at the tokens of its `stop_at` slice.
- `Node` in `packages/parser/src/nodes.rs` is the syntax tree node enum (64 bytes; keep it small). Children are node indices; `Node::children()` lists them and `Node::kind_name()` names the variant. Names are `Name` spans into the source (`tree.name(name)` gives the text). Blocks are `Block` nodes (the analyzer computes hoisting: `block_declarations` in `packages/analyzer/src/syntax.rs`). `TypedSyntaxTree` stores the nodes by index with a parallel `spans` vector, and implements `Display` (`node_to_string` in `typed_syntax_tree.rs`) to render them for tests.
- `cargo test -p fa-parser --test doc_snippets` (or `scripts/check-doc-snippets.sh`) parses every ```fa block of the documentation and of the README, plus truncated and garbled versions of them. A new example of a syntax error in the documentation must be listed in `EXPECTED_ERRORS` of `packages/parser/tests/doc_snippets.rs`.
- `cargo run --release -p fa-parser --bin benchmark -- [file] [repeat]` measures the throughput (the documentation snippets by default).

### Minimal Examples

```rust
use fa_parser::parse;

let tree = parse("a + b");
assert!(tree.diagnostics.is_empty());
assert_eq!(tree.to_string(), "(a + b);");
```

```rust
use fa_parser::parse_single_statement;

let tree = parse_single_statement("function add = (a, b) => a + b");
assert_eq!(tree.to_string(), "function add = (a, b) => (a + b)");
```

### Adding a New Node / Syntax
- **Token (if new syntax):** add/adjust tokenization in `packages/parser/src/tokenize.rs` and `packages/parser/src/tokens.rs` (and `TokenKind::describe`).
- **Node:** add a variant in `packages/parser/src/nodes.rs`, and its children to `Node::for_each_child` and its name to `Node::kind_name`.
- **Parsing:** wire it in `packages/parser/src/parsing/parse_expression.rs` (prefix) or `parse_expression_right.rs` (infix, postfix) or create a helper module and call it from there. Never `panic!` on user input: report a diagnostic that says how to fix the code, and return a node.
- **Priority:** update `packages/parser/src/priority.rs` if the operator needs a new precedence.
- **Rendering:** implement formatting in `packages/parser/src/typed_syntax_tree.rs`.
- **Tests:** add or extend tests under `packages/parser/src/tests/` with the helpers of `tests/helpers.rs` (`assert_statement`, `assert_module`, `assert_has_error`, `assert_error_message`); the ones in `recovery.rs` check diagnostics.

### Practical Advice
- If you add a prefix keyword (e.g. `foo <expr>`), follow `parse_prefix` in `parse_expression` and choose its `Priority` from the order of operations.
- If you add a binary operator, follow the `List!` (flat chains) or `Binary!` pattern in `parse_expression_right` so precedence and associativity work correctly.
- For new grouped constructs, use `parse_delimited` (`parsing/parse_delimited.rs`), which handles separators, missing closing brackets and recovery.
- Every loop over tokens must move forward even on unexpected input; `tests/doc_snippets.rs` checks that garbled code never panics nor hangs.
- Every recursion of the parser, and every link of a chain like `f()()`, counts in `context.depth` (see `parse_expression` and `parse_pattern`): deeper code is reported with `Context::skip_too_deep_code` instead of overflowing the stack, and the tree stays shallow enough for a recursive walk.

## Before Committing
Always run these commands (an agent with a role runs them before it hands over, as its role file says; its commits in between need the focused tests only):
```bash
cargo fmt --all
cargo clippy --workspace --all-targets
just test    # what `cargo test --workspace` runs, the test binaries concurrently
```
For changes to the JavaScript, TypeScript or Svelte code, also run:
```bash
bun fmt
(cd packages/website && bun run check && bun run check:snippets && bun run check:articles && bun run build)
```
For changes to the JavaScript runtime (`packages/codegen-js/runtime`), also run `bun test packages/codegen-js/runtime`.
For parser changes, ensure existing tests pass and add new tests for new behaviors.

## Required After Changes
Always run `cargo test` after making code changes and fix any errors or failures before proceeding.

## Commit & Pull Request Guidelines
- Follow the existing convention: emoji prefix plus concise, present-tense summary.
  - Examples: `✨ Add tuple pattern support`, `🐛 Fix function parsing edge case`, `📝 Update installation docs`
- Keep subjects under ~72 characters.
- Include body bullets for context when needed.
- Link relevant issues (if any).
- Note manual test commands for visible/CLI changes.
- Include screenshots or terminal logs for UI changes.
- Small, well-scoped PRs review fastest; split parser and frontend updates when practical.

The deterministic reference matrix runs in `cargo test -p fa --test programs generated_reference_matrix`. Its regular tier runs 58 programs: the first 36 rows of a fixed-seed constrained pairwise covering array, plus 22 fixed join/escape and locator ABI regression seeds. `FA_REFERENCE_MATRIX_FULL=1` runs 160 programs (all 138 pairwise rows plus the same seeds), covering every feasible pair across collection kind, obtain form, travel form, intervening operation, referent representation and read/write access. Each row has an independent diagnostic/output oracle; accepted rows run compile-time evaluation plus Bun, Node, web, native, wasm and native-freestanding, with native allocator leak checking. Generated sources remain under `target/tmp/reference-matrix/` for diagnosis.

The call matrix runs in `cargo test -p fa --test programs generated_call_matrix` (`packages/cli/tests/programs/call_matrix.rs`, reusing the reference matrix's pairwise generator and engine runner): callee (declared, local capturing, lambda, generic instance, method) × reach (name, `let`, parameter, adapter, field) × run (plain, `await`, kept `start`, detached `start`, `start do`) × parameter (read, `mutates`, variadic `mutates`, default) × argument (nine kinds). Each row has an oracle derived from the row; `fa check` must refuse the documented refusals and accept the rest, and accepted rows run at compile time (synchronous rows), on Bun, Node, web, native with the leak check, wasm and native-freestanding, in batches of eight (a failing batch runs again row by row). Two pairwise arrays: the rows the rules accept, covering every pair they hold (50 rows; the regular tier the first 24), then the refused rows, checked only, covering the pairs they hold (60 rows, in both tiers); `FA_CALL_MATRIX_FULL=1` runs all 110. The failing (row, engine) pairs of today are the ratchet `packages/cli/tests/call-matrix/expected-failures.txt`, each naming its `design/todo.md` entry: an unlisted failure, a listed success or a stale line fails; `FA_CALL_MATRIX_FULL=1 FA_UPDATE_CALL_MATRIX=1` rewrites it (keeping the entries; review the diff). Generated sources stay under `target/tmp/call-matrix/`.
