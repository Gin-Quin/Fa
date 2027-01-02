# Driver and command line

The driver chains the stages of the [pipeline](compiler-architecture.md#pipeline) for a source string or a project with an entry file. The `fa` command reads its arguments, calls the driver and writes the results. Neither decides anything about the language.

The crates are `fa-driver` (`packages/driver`) and `fa` (`packages/cli`). The command depends on the driver, and on the formatter for `fa format`.

## 1. The driver

```rust
/// One entry compiled for one target.
pub struct Compilation {
	/// The entry file. The source map identifies each file in the compilation.
	pub file: String,
	/// Parser diagnostics and, after a successful parse, checker diagnostics.
	pub diagnostics: Vec<Diagnostic>,
	/// The program, when no diagnostic is an error.
	pub program: Option<fa_ir::Program>,
	pub source_map: SourceMap,
}

pub fn compile(source: &str, file: &str, target: Target) -> Result<Compilation, InternalError>;

pub fn compile_with_overflow_checks(
	source: &str, file: &str, target: Target, overflow_checks: bool,
) -> Result<Compilation, InternalError>;

impl Project {
	pub fn standalone(path: &Path) -> io::Result<Self>;
	pub fn compile(&self, target: Target, overflow_checks: bool) -> Result<Compilation, InternalError>;
	/// Compiles with what the session knows of an earlier revision of the sources.
	pub fn compile_in(&self, session: &mut Session, target: Target, overflow_checks: bool) -> Result<Compilation, InternalError>;
}

impl Session {
	/// Writes the executable of a program compiled for the native target.
	pub fn executable(&mut self, program: &Program, optimize: bool, path: &Path) -> Result<(), NativeFailure>;
}

pub fn packages(start: &Path, selected: Option<&str>, target: Target) -> Result<Option<Vec<Package>>, String>;

impl Package {
	pub fn project(&self, path: &str) -> Result<Project, String>;
}

impl Compilation {
	pub fn has_errors(&self) -> bool;
	/// The diagnostics as the command line writes them.
	pub fn rendered_diagnostics(&self) -> String;
}

/// The same text for any diagnostics, like those of the formatter.
pub fn render_diagnostics(diagnostics: &[Diagnostic], file: &str, source_map: &SourceMap) -> String;

/// The JavaScript module of a program compiled for JavaScript.
pub fn javascript(program: &fa_ir::Program) -> Result<String, InternalError>;

/// Runs a program on the reference interpreter and gives its exit status.
pub fn interpret(program: &fa_ir::Program, output: &mut (dyn Write + Send), errors: &mut (dyn Write + Send)) -> i32;

pub fn interpret_with_arguments(program: &fa_ir::Program, arguments: &[String], output: &mut (dyn Write + Send), errors: &mut (dyn Write + Send)) -> i32;

/// Runs one test by its zero-based position in the IR.
pub fn interpret_test(program: &fa_ir::Program, index: usize, output: &mut (dyn Write + Send), errors: &mut (dyn Write + Send)) -> i32;

/// Bun, found through `PATH`, then in `~/.bun/bin`.
pub fn bun() -> Option<PathBuf>;
```

| Step of `compile` | Stops the chain when |
| --- | --- |
| Parse | A syntax error in the loaded files prevents checking |
| Check | An error prevents lowering. A missing program without an error is a compiler bug and fails the command. |
| Lower | Never |
| Validate | The program breaks a rule of the IR: an internal error |

### Project compilation

`compile` and `compile_with_overflow_checks` take a single source string. The CLI uses [Project](../packages/driver/src/project.rs). For a standalone entry the scanner indexes file paths under the entry directory. This directory remains `root` throughout the program. Each file has its own logical `folder`. Scripts share a table of names under `scripts/`. In both cases the checker requests a source only when lookup reaches its module. A parameter, a local declaration or a field access can share a name with an unrelated program. A package entry includes the modules of its source root and `library/`. A test file enters the compilation only when selected as the entry, but all the entries of a root have the same table of files. Files outside package source roots use standalone discovery.

The codebase parser supplies folder tables, including the contents of parenthesized folders. The parser combines the loaded files into one tree with a source map. The checker resolves names, orders initializers for each entry and supplies a single checked program to lowering. JavaScript generation emits one module per program.

The driver first loads every file that a path names, those that the new files name included, and parses each one once on its own: `named_files` in the [checker](../packages/checker/src/modules.rs) follows the paths from `root`, `std` or another reserved name, and from the aliases of the folders. It also takes the file of each name of the prelude, that of `std.package`, and the JavaScript that stands beside a file for its platform. It skips the code that an `@if` on `std.build.target` drops. Then it parses the whole program and checks it.

A few files still have no name that shows them, such as one under another `@if`. The check asks for each file that it misses, and starts again with it. It stops as soon as the declarations miss one, before it reads a single body. An answer that changes no text of a file keeps the parsed files.

### Sessions

A [`Session`](../packages/driver/src/session.rs) keeps the last compilations of a process. `compile_in` gives the same answer as `compile`, which is `compile_in` with an empty session. The [incremental design](incremental-compilation.md) says what is reused and when.

The project is discovered again before each compilation: a session never watches the disk. `Session::work` counts what the last compilation did: the files parsed, the files whose bodies were checked, the functions lowered and the units of machine code generated.

The command line uses one session for each command. `fa check`, `fa build` and `fa test` check the common modules of their entries once. The driver [written in Fa](../compiler/packages/driver/library/) has no session: it gives the [results of a command to the next ones](incremental-compilation.md#between-commands), and compiles [several programs at the same time](incremental-compilation.md#several-programs-at-the-same-time).

### Configuration and dependencies

[Configuration](../packages/driver/src/configuration.rs) compiles the selected configuration and its helper files with overflow checks enabled. The driver validates the IR for evaluation, runs it on the interpreter and checks the exported value against the [configuration schema](../packages/checker/src/configuration.rs). Configuration files reach adjacent helpers through `folder`. A package configuration can also see workspace helpers through `workspace`. The driver applies workspace settings, package settings, then their respective `overrides` for the target of the command. It uses the package name, entry, build output, overflow policy, test patterns and test timeout. Target lists determine whether a dependency supports the target.

The [interpreter](../packages/interpreter/src/evaluation.rs) exposes the fields supplied by configuration code, including assignments and fields returned by helper functions. It skips settings supplied by built-in defaults. This lets the driver [merge typed and untyped exports alike](../packages/driver/tests/configuration.rs). An explicit value equal to a default overrides an inherited value.

[Local dependencies](../packages/driver/src/dependencies.rs) use relative paths to packages under the same workspace's `packages/` directory. Each path starts beside the manifest that declares it. Local keys override shared keys. Each package has its own aliases and the driver indexes a library once per canonical directory, even when several paths reach it. It rejects invalid sibling paths and libraries that do not support the target. The [explicit paths](../documentation/architecture/modules.md#import-rules) `deps.shared` and `root.shared` can coexist. Each package resolves `deps` through its own direct dependencies, including inherited keys.

The driver also scans dependency libraries for names first. When the checker requests a module, the driver adds it at its stable codebase index and retries parsing and checking. A new file can sort before the entry. Each pass finds the entry among the loaded paths in codebase order. A successful pass includes the diagnostics of the loaded files. The dependency's application, scripts and tests stay outside the consumer's compilation.

### Diagnostics

**An internal error is a bug of the compiler**, never of the program: the lowering gave an invalid program, or the generator refused a program compiled for JavaScript. `InternalError` holds the message, which starts with `internal compiler error:` and names the stage.

**A diagnostic is one line**, then one line per related place:

```
main.fa:3:5: error[E-TYPE-1]: this value is a String, and the declaration expects an Integer
  main.fa:1:1: the declaration is here
main.fa:7:1: warning: this value is never read
```

The line and the column count from 1. The code is absent when the diagnostic has none.

## 2. The command line

The [documentation](../documentation/architecture/overview.md#command-line) specifies the commands. The following forms work at level 2. `run`, `build` and `test` accept `--target=bun`, the default, and `--target=native`. `build` also accepts `--target=web`. The compiler commands accept both too.

| Command | Current behavior |
| --- | --- |
| `fa check [<file.fa> \| <package>]` | Writes diagnostics to standard error. A package check includes all library and application modules, scripts and tests, regardless of `test.include`. An explicit configuration path checks that configuration. A package is checked for each target that it names among `web`, `bun` and `native`: a diagnostic of several targets is written once, and one that does not hold for all is followed by `only for native`. A file without a package is checked for what it needs: `web` when it exports a component, `bun` otherwise. |
| `fa test [<package> \| <file.test.fa>...]` | Discovers package tests or runs the named files. Outside a project the default is the current directory in file name order. |
| `fa run [<package> \| <file.fa>] [args...]` | Runs one selected application, standalone file or script. Options precede the selector. The command drops a single `--` immediately after it and forwards the remaining arguments, decoding invalid UTF-8 lossily. |
| `fa build [<package> \| <file.fa>] [--output=<directory>]` | Writes `bun/main.js` under the configured output for an application or `bun/<name>.js` under `build` beside an explicit file. For the native target, writes the optimized executable `native/<package>` or `native/<name>`. For a page, writes `web/index.html` and `web/index.js`, or `web/<name>.html` and `web/<name>.js`. |
| `fa format [<file or folder>...] [--check]` | Formats the selected sources or the nearest project. With `--check`, lists unformatted files and changes nothing. |
| `fa help`, `fa version` | Lists the commands or prints the crate version. |
| `fa compiler ir <file.fa>` | Writes the text form of the IR on standard output. |
| `fa compiler llvm <file.fa>` | Writes the LLVM IR of the native program on standard output. |
| `fa compiler interpret <file.fa> [args...]` | Runs the program or the selected tests of a test file on the reference interpreter. |

A package selector can be a directory or a workspace member's declared name. Without one, the closest package wins. From the workspace root, commands select members in package name order. `run` requires exactly one package with an application. A workspace build emits applications only. Building a library by itself checks it without writing a module.

A relative `--output` starts in the working directory for a single selection and in each package directory for multiple selections. Before writing modules, the CLI checks for two packages targeting the same file. Formatting uses project markers without evaluating configuration and skips nested projects, dependency directories and symbolic links during discovery.

The [installation guide](../documentation/getting-started/installation.md#commands) introduces the `fa compiler` commands for inspecting the IR and comparing the reference execution with Bun.

| Exit status | When |
| --- | --- |
| 0 | The command succeeded |
| 1 | A failed test, a compile error, a wrong argument, a file that cannot be read or written, a file that `--check` finds unformatted, Bun or a [native tool](native-code.md#2-from-the-ir-to-a-program) not found |
| The status of the program | `fa run` and `fa compiler interpret` return the entry status, 0 for normal completion without a result, 1 for an escaping error or 101 for a stop |
| 70 | An internal compiler error |

Command errors go to standard error with the prefix `fa:`. An internal error is written as the driver gives it, which starts with `internal compiler error:`.

Diagnostics and stops identify the file containing the operation. Package paths can be absolute.

`fa run` writes the module or the executable in a new file of the system's temporary folder and removes it when the program ends. It compiles native code without optimization. A program that a signal ends gives the status 1.

### Test files

Each test file compiles with its visible modules. Package discovery applies `test.include` to paths in `library/` and `application/`. Explicit files bypass that filter. `fa run` and `fa build` refuse test files before reading them. `fa check` checks the whole file, including skipped tests. `fa test` first checks all requested files, so an error in any file prevents the run. An `only` selects focused tests across all these files and follows the [CI and Git rules](../documentation/architecture/testing.md#skipping-and-focusing).

For each file with selected tests, the runner writes one temporary module or executable and starts a fresh process per selected entry, with the position of the test as its first argument. The default limits are 5 seconds per test and 300 seconds per file. `test.timeout` sets the per-test limit in milliseconds. `FA_TEST_TIMEOUT` sets the file limit in seconds. The developer command `fa compiler interpret` runs the same entries directly in the interpreter, without the process limits.

Each result on standard output gives the outcome, declaration location and qualified name, for example `pass math.test.fa:4:2 addition.positive`. An assertion or an escaping error fails one test (entry status 1). A runtime stop (101) or timeout also marks the remaining selected tests of the file `not run`. The next file still runs. The command exits with 1 on any failure. The [driver tests](../packages/driver/tests/tests.rs) compare each entry on the interpreter and both JavaScript styles.

### Arithmetic overflow

`compile` enables overflow checks. `compile_with_overflow_checks` passes the choice to lowering after type checking. Both reject a certain overflow. The checks for division, indexing and conversions are independent of this choice.

| Command | Default for possible integer overflow |
| --- | --- |
| `fa run`, `fa test`, `fa compiler ir`, `fa compiler interpret` | Development, stop at the arithmetic expression |
| `fa build` | Release, wrap within the destination interval or round a JavaScript `Integer` |

The commands in the table accept one `--overflow-checks=true` or `--overflow-checks=false`. It overrides `build.overflowChecks`, which overrides the command default. For `run` and `compiler interpret`, put the option before the program name. `fa check` only produces diagnostics.

The [driver tests](../packages/driver/tests/overflow.rs) run native IR and both JavaScript styles. The [command tests](../packages/cli/tests/command.rs) also run the built module on Bun.

## 3. Not yet

| Missing | Arrives with |
| --- | --- |
| Targets other than `bun`, `web` and `native` | Later engines |
| Remote dependencies, external paths, lockfiles, `fa update` | Dependency resolution |
| `fa new`, `fa develop`, `fa preview`, `fa bind` | Later tooling |
| `fa test --watch`, `--coverage` | Later tooling |
| `fa check --fix`, `--format=json` | The language server |
| The source line under a diagnostic | A later task |

## 4. Tests

| Test | Checks |
| --- | --- |
| Conformance | Every program of `conformance/level-*/`: the diagnostics it announces, or its run for each target: on the interpreter, on Bun (both styles of the generator) and as a native executable (without and with optimization), compared with what it announces |
| Driver | Module projects in `conformance/modules/`, configuration, diagnostics and internal errors |
| Command line | Files, packages and workspaces, including dependency loading, standard output, standard error, exit status and written files |

## 5. Decisions

Decided by Fable on 2026-12-20.

- **A file with a syntax error is not checked.** On a tree the parser repaired, most diagnostics of the checker are consequences of the first error.
- **`fa run` uses Bun, as the documentation says, not the interpreter.** The interpreter is the reference the engines are compared with, and it also runs compile-time code. The command for it is `fa compiler interpret`.
- **Status 70 for an internal error**, the status the interpreter already uses for a broken promise of the checker. A script can tell a bug of the compiler from an error of the program.
- **One line per diagnostic at level 0.** The text form is decided in the driver, the only place that writes diagnostics for a person.
- **No library for the arguments.** The commands of level 0 take one file and one option.
