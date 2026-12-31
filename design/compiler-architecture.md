# Compiler architecture

The compiler is being rebuilt since 2026-12-20. This page gives the pipeline, the rules of the rebuild, the language levels and where the work stands. The language itself is specified in [`documentation/`](../documentation/README.md).

## Why a rebuild

The previous implementation covered the whole language at once and never converged. Three engines each read the syntax tree and decided the meaning of a program again: the order of evaluation, the copies, the moves, the destructions. A rule of the language was written once per syntactic form and once per engine, so each fix exposed the cases the others had missed.

The rebuild removes the cause. Every question about the meaning of a program has one place that answers it, and the stages after it read the answer.

## Pipeline

```
source ──parse──▶ syntax tree ──check──▶ checked program ──lower──▶ IR ──┬──▶ interpreter
                                                                         ├──▶ JavaScript
                                                                         └──▶ native code
```

| Stage | Reads | Produces | Decides |
| --- | --- | --- | --- |
| Parse | Source text | Syntax tree, syntax errors | The structure of the text |
| Check | Syntax tree | Types, resolved names, diagnostics | Whether the program is valid, and the type of every expression |
| Lower | Checked program | [Intermediate representation](intermediate-representation.md) (IR) | The order of evaluation, every temporary, every conversion and every runtime check |
| Analyze ownership | IR | IR with copies, moves and destructions | Who owns each value, and where it is destroyed on every exit |
| Engines | IR | Output, JavaScript, native code | Only the representation of values and the shape of the generated code |

A stage is a function from its input to its output. It keeps no state between two calls, and it never changes its input.

For [incremental compilation](incremental-compilation.md), a session of the driver gives each stage the result of an earlier call as one more input. The same pipeline runs without it and gives the same answer.

The [contracts design](contracts.md) traces a single proof through the checker and lowering, and shows how proofs cross files and how effects will change them.

## Crates

| Crate | Path | Role | State |
| --- | --- | --- | --- |
| `fa-parser` | `packages/parser` | Tokenizer, parser, syntax tree, syntax errors | Kept |
| `fa-formatter` | `packages/formatter` | `fa format` | Kept |
| `fa-codebase-parser` | `packages/codebase-parser` | The files and folders of a package or a workspace | Kept |
| `fa-native-runtime` | `packages/native-runtime` | The runtime linked into each [native program](native-code.md#7-the-runtime) | Level 6 |
| `fa-operations` | `packages/operations` | The algorithms that the interpreter and the native runtime share, without the standard library | Level 6 |
| `fa-parallel` | `packages/parallel` | Shares the inputs of a stage between the cores and keeps their order | After level 4 |
| `fa-std` | `packages/std` | The part of the standard library that is [written in Fa](components.md#315-the-base-components-are-a-package-in-fa), as files that the driver adds to each codebase | Level 6 |
| `fa-ir` | `packages/ir` | IR types, text format and validation | Level 6 |
| `fa-checker` | `packages/checker` | Names, types, diagnostics | Level 6 |
| `fa-lowering` | `packages/lowering` | Checked program to IR | Level 6 |
| `fa-interpreter` | `packages/interpreter` | Reference execution of the IR, also for [compile-time evaluation](compile-time.md) | Level 6 |
| `fa-codegen-js` | `packages/codegen-js` | IR to JavaScript | Level 6 |
| `fa-codegen-native` | `packages/codegen-native` | IR to [native code](native-code.md) through LLVM | Level 6 |
| `fa-driver` | `packages/driver` | Loads reachable files, chains the stages and runs the conformance programs | Level 6 |
| `fa-conformance` | `packages/conformance` | Discovers single-file and multi-file cases and compares runs with their expectations | Level 6 |
| `fa` | `packages/cli` | The `fa` command, workspace selection, build output and test discovery | Level 6 |
| `website` | `packages/website` | The documentation site | Kept |

An engine depends on `fa-ir`, on helpers that know nothing of the language, and on nothing else of the compiler. It cannot read the syntax tree, so it cannot decide the meaning of a program again. The dependencies between crates enforce it.

## The compiler in Fa

[`compiler/`](../compiler/README.md) holds the same compiler written in Fa, package by package: the same names, the same stages and the same answers. The Rust compiler stays the model. It builds the first generation, and each part of the Fa compiler is compared with it. Only the native runtime stays in Rust, and [LLVM](native-code.md) is the same.

Fa asks for a few other choices:

- **A table instead of a tree.** The nodes of a syntax tree, the types, the expressions and the statements of a checked program live in one table each, and a node names another one by its position. A copy is a number, and nothing is recursive.
- **The state is a parameter.** A function of the checker receives `Checker` and `Body`, and says which one it changes: `mutates checker.state, body`. The Rust one has methods on `&mut self`.
- **An interface is a value.** What a Rust trait gives a stage is an object of functions, like the host that runs a program for the compile time.
- **No session yet.** The driver of Fa compiles a whole program each time. The [incremental builds](incremental-compilation.md) and the build in parts are only in Rust.

A change of the language goes in both compilers, and the comparison tools show what is missing. See [how to build the compiler with itself](../compiler/README.md#building-the-compiler-with-itself).

## Rules of the rebuild

1. **One decision, one place.** The table of the pipeline says which stage decides what. A later stage that needs an answer reads it; it never computes it again.
2. **Engines read only the IR.** What an engine needs and does not find in the IR is added to the IR, for every engine.
3. **A test before the code.** A rule of the language enters with the programs that show it, and they fail first. Every crate has its own tests, and a [conformance program](../conformance/README.md) runs on every engine.
4. **One level at a time.** A level opens when every test of the previous one passes on every active engine.
5. **Nothing outside the level passes silently.** A construct of a later level gets the diagnostic `E-LEVEL-1`, which names it. No stage guesses.
6. **No optimization before the native engine covers levels 1 to 3.** The structures stay compatible with it (identifiers instead of pointers, one table per file), but nothing is built for speed.
7. **Nothing returns unread.** The previous implementation stays in the history (commit `bdd0f5c22`). A file comes back only after it is read and simplified.
8. **Small crates, small functions, whole words.** A name is not abbreviated. A function that needs a comment to say what a block does is split.

## Language levels

| Level | Content | Progress |
| --- | --- | --- |
| 0 | Integers, booleans, strings and templates, `let`, `mutable`, assignment, functions and calls, `if`, `while`, `loop`, `break`, `continue`, `return`, `console.log` | [Runs on every engine](tasks/Run%20the%20conformance%20programs%20of%20level%200%20on%20every%20engine.md) |
| 1 | Numbers, ranges, objects, tuples, unions, enumerations, `Fields`, `when`, optionals, errors, contracts, arrays, strings, bytes, `for`, tests | [Runs on every engine](tasks/Implement%20language%20level%201.md) |
| 2 | Generics, methods, destructuring, maps and sets, function values, modules of several files | [Runs on every engine](tasks/Implement%20language%20level%202.md) |
| Before 3 | [Incremental compilation](incremental-compilation.md) · Stable identities, module interfaces and invalidation rules | [Design complete](tasks/Define%20incremental%20compilation%20boundaries.md) |
| Before 3 | [Explicit module paths](../documentation/architecture/modules.md#import-rules) · Resolve each name in its selected namespace | [Migration complete](tasks/Require%20explicit%20module%20paths.md) |
| 3 | Ownership, references, destructors and effects across module boundaries | [Runs on every engine](tasks/Implement%20language%20level%203.md) |
| 4 | Native engine for levels 1 to 3 with independently generated units | [Complete](tasks/Implement%20language%20level%204.md) |
| After 4 | [Incremental builds](incremental-compilation.md) in one process, checked against clean builds | [Complete](tasks/Reuse%20compilation%20results%20across%20edits.md) |
| 5 | Tasks and cancellation | [Runs on every engine](tasks/Implement%20language%20level%205.md) |
| 6 | Reactivity | [Runs on every engine](tasks/Implement%20language%20level%206.md) |
| 6 | Components | [Runs on every engine](tasks/Implement%20components.md), and in a page |
| 7 | Iterators | [Runs on every engine](tasks/Read%20collections%20with%20iterators.md) |
| 7 | [Compile-time evaluation](compile-time.md) | [Runs on every engine](tasks/Evaluate%20code%20at%20compile%20time.md) |
| 7 | [JSON](derived-code.md) | [Runs on every engine](tasks/Read%20and%20write%20JSON.md) |
| 7 | [Foreign code](foreign-code.md) | [Runs on Bun and native](tasks/Call%20C%20functions.md) |
| 7 | [Files and HTTP](platform.md) | [Runs on Bun and native](tasks/Read%20files%20and%20use%20the%20network.md) |
| 7 | [Pools](pools.md), [relations](relations.md) | [Runs on every engine](tasks/Store%20objects%20in%20pools.md) |
| 7 | [Channels, locks and atomics](threads.md) between tasks | [Runs on every engine](tasks/Run%20code%20on%20several%20threads.md) |
| 7 | [Parallel loops](threads.md#the-rounds-of-a-loop) | [Runs on native](tasks/Run%20code%20on%20several%20threads.md) |
| 7 | [Workers](threads.md#workers) | [Runs on every engine](tasks/Run%20code%20on%20several%20threads.md) |
| 7 | [Columnars](native-code.md#columnars) | [Runs on every engine](tasks/Store%20objects%20by%20column.md) |
| After 4 | [Clean builds on every core](incremental-compilation.md#a-clean-build-in-parts) | Complete |
| After 7 | Peak memory, throughput and generated code optimizations | Planned |

The [journal](journal.md) records integrated work and dated checks. The [task views](tasks.base) track individual changes and their prerequisites.

The [level 1 review](tasks/Review%20the%20level%201%20implementation%20notes.md) covers single-file programs. The [level 2 review](tasks/Review%20level%202%20diagnostics%20and%20implementation%20notes.md) covers modules, generics, function values, patterns, collections and project commands. The [level 3 review](tasks/Review%20level%203%20diagnostics%20and%20implementation%20notes.md) covers ownership, references, effects and destruction. The [review of the native engine](tasks/Review%20the%20native%20engine.md) closes level 4. The notes about [tasks](../documentation/advanced/concurrency.md#implementation-details) and [reactivity](../documentation/advanced/reactivity.md) were rewritten with levels 5 and 6. [Later implementation notes](tasks/Revise%20the%20implementation%20notes%20of%20the%20documentation.md) are reviewed as each level opens.

## Requirements kept for later

The owner set these requirements in November 2026. They still hold. Rule 6 delays the work on them, and the design must not close the way to them.

- **Fast on big projects, on every core.** Files are parsed, checked and generated in parallel. [Clean builds](incremental-compilation.md#a-clean-build-in-parts) and [optimized native builds](native-code.md#8-units) do it.
- **Memory independent of the project size.** Checking stays under 512 MB whatever the project. On 27 December 2026, 159,000 lines of ordinary code take 1 GB, because each core holds its own types.
- **Minimal output.** A value is never bigger, and an operation never costs more, than what a C programmer would write with the same type information.
- **Readable JavaScript.** The generated code must not surprise a JavaScript developer.

## Tests by component

Run these from the repository root.

| What changed | Check |
| --- | --- |
| Syntax or recovery | `cargo test -p fa-parser` (see the [parser guide](../packages/parser/README.md#tests)) |
| Formatting | `cargo test -p fa-formatter --test corpus -- --nocapture` checks tree preservation, idempotence and comments on every `.fa` file of the repository. |
| The IR, its text form or its validator | `cargo test -p fa-ir`. A valid program is a file of `packages/ir/tests/programs/`, a broken rule a file of `packages/ir/tests/invalid/<Rule>/`, a syntax error a file of `packages/ir/tests/parse_errors/`. |
| The rules of the checker | `cargo test -p fa-checker`. A rule is a case file of `packages/checker/tests/cases/<area>/`, with the diagnostics it expects in trailing comments. The conformance programs of every admitted level are checked the same way. |
| The lowering | `cargo test -p fa-lowering`. An example is a program of `packages/lowering/tests/programs/` beside the IR text expected for it (`UPDATE_GOLDEN=1` rewrites the texts: read every change). Every program the checker accepts must also lower to valid IR. |
| The interpreter | `cargo test -p fa-interpreter` runs every program of `conformance/ir/level-*/` and compares its output, its exit status and its standard error with what the program announces. |
| A shared operation | `cargo test -p fa-operations -p fa-interpreter -p fa-codegen-native -p fa-native-runtime` |
| The JavaScript generator | `cargo test -p fa-codegen-js` needs Bun. An example is an IR program of `packages/codegen-js/tests/programs/` beside the JavaScript expected for it (`UPDATE_GOLDEN=1` rewrites the files: read every change). Every program of `conformance/ir/level-*/` is also generated in both styles and run. |
| The native generator or its runtime | `cargo test -p fa-codegen-native -p fa-native-runtime` needs the LLVM tools of `rustc` (`rustup component add llvm-tools`) and `cc`. An example is an IR program of `packages/codegen-native/tests/programs/` beside its LLVM IR (`UPDATE_GOLDEN=1`). Every program of `conformance/ir/level-*/` runs without and with optimization, the first time with a runtime that finds leaks. |
| The driver, or any stage of the chain | `cargo test -p fa-driver` needs Bun and the native tools. It checks [single-file programs](../conformance/level-3/) and [projects](../conformance/modules/level-3/), including the source file of each project diagnostic. Each accepted case runs on the interpreter, on Bun in both JavaScript styles, and in native code without and with optimization. |
| The command line | `cargo test -p fa` needs Bun. Each test runs the built `fa` on files, packages or workspaces and compares its output, exit status and written files. The [guides](../packages/cli/tests/command/guides.rs) supply two of the test projects. |
| The conformance programs or their expectations | `cargo test -p fa-conformance` verifies that every case in `conformance/level-*/` and `conformance/modules/level-*/` parses and [announces its expectations](../conformance/README.md#expectations). |
| The compiler in Fa | See [its guide](../compiler/README.md#working-on-the-compiler). `just bootstrap` builds it with itself and compares the last two generations. |
| Anything | `just test` runs every test of the workspace. |

A crate adds its row here when it lands.
