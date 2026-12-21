# Driver and command line

The driver chains the stages of the [pipeline](compiler-architecture.md#pipeline) for one source file. The `fa` command reads its arguments, calls the driver and writes the results. Neither decides anything about the language.

The crates are `fa-driver` (`packages/driver`) and `fa` (`packages/cli`). The command depends on the driver, and on the formatter for `fa format`: it never calls a stage itself.

## 1. The driver

```rust
/// One source file compiled for one target.
pub struct Compilation {
	/// The name of the file, as the diagnostics and the stops write it.
	pub file: String,
	/// The diagnostics of the parser, or those of the checker when the syntax is right.
	pub diagnostics: Vec<Diagnostic>,
	/// The program, when no diagnostic is an error.
	pub program: Option<fa_ir::Program>,
	pub source_map: SourceMap,
}

pub fn compile(source: &str, file: &str, target: Target) -> Result<Compilation, InternalError>;

pub fn compile_with_overflow_checks(
	source: &str, file: &str, target: Target, overflow_checks: bool,
) -> Result<Compilation, InternalError>;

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

/// Runs one test by its zero-based position in the IR.
pub fn interpret_test(program: &fa_ir::Program, index: usize, output: &mut (dyn Write + Send), errors: &mut (dyn Write + Send)) -> i32;

/// Bun, found through `PATH`, then in `~/.bun/bin`.
pub fn bun() -> Option<PathBuf>;
```

| Step of `compile` | Stops the chain when |
| --- | --- |
| Parse | A diagnostic is an error: the file is not checked |
| Check | A diagnostic is an error: no program |
| Lower | Never |
| Validate | The program breaks a rule of the IR: an internal error |

**An internal error is a bug of the compiler**, never of the program: the lowering gave an invalid program, or the generator refused a program compiled for JavaScript. `InternalError` holds the message, which starts with `internal compiler error:` and names the stage.

**A diagnostic is one line**, then one line per related place:

```
main.fa:3:5: error[E-TYPE-1]: this value is a String, and the declaration expects an Integer
  main.fa:1:1: the declaration is here
main.fa:7:1: warning: this value is never read
```

The line and the column count from 1. The code is absent when the diagnostic has none.

## 2. The command line

The [documentation](../documentation/architecture/overview.md#command-line) defines the commands. Levels 0 and 1 work with standalone files.

| Command | Standalone files |
| --- | --- |
| `fa check <file.fa>` | Writes the diagnostics on standard error. Nothing on standard output. |
| `fa test [<file.test.fa>...]` | Checks the test files and runs the selected tests with Bun. With no arguments, finds the `*.test.fa` files in the current directory in file name order. |
| `fa run <file.fa>` | Compiles the file for `bun`, writes the module in a temporary file and runs it with Bun. The command ends with the exit status of the program. |
| `fa build <file.fa> [--output=<directory>]` | Writes `<directory>/bun/<name>.js`. The directory is `build` beside the file by default. |
| `fa format <file.fa>... [--check]` | Rewrites each file in the canonical layout. With `--check`, writes the name of each file that is not formatted and changes nothing. |
| `fa help`, `fa version` | The commands; the version of the crate. |
| `fa compiler ir <file.fa>` | Writes the text form of the IR on standard output. |
| `fa compiler interpret <file.fa>` | Runs the program or the selected tests of a test file on the reference interpreter. |

The two `fa compiler` commands are tools for the people who work on the compiler. The documentation of the language does not list them.

| Exit status | When |
| --- | --- |
| 0 | The command succeeded |
| 1 | A failed test, a compile error, a wrong argument, a file that cannot be read or written, a file that `--check` finds unformatted, Bun not found |
| The status of the program | `fa run` and `fa compiler interpret`, once the program runs: 0, or 101 for a stop |
| 70 | An internal compiler error |

Every message of the command itself goes to standard error, starts with `fa:` and is one line. An internal error is written as the driver gives it, which starts with `internal compiler error:`.

The file name in a diagnostic and in a stop is the path as the person typed it.

`fa run` writes the module in a new file of the system's temporary folder and removes it when Bun ends. A program that a signal ends gives the status 1.

### Test files

Each file compiles independently. `fa run` and `fa build` refuse test files before reading them. `fa check` checks the whole file, including skipped tests. `fa test` first checks all requested files, so an error in any file prevents the run. An `only` selects focused tests across all these files and follows the [CI and Git rules](../documentation/architecture/testing.md#skipping-and-focusing).

For each file with selected tests, the runner writes one temporary module and starts a fresh Bun process per selected entry. The default limits are 5 seconds per test and 300 seconds per file. `FA_TEST_TIMEOUT` sets the file limit in seconds. The developer command `fa compiler interpret` runs the same entries directly in the interpreter, without the Bun process limits.

Each result on standard output gives the outcome, declaration location and qualified name, for example `pass math.test.fa:4:2 addition.positive`. An assertion or an escaping error fails one test (entry status 1). A runtime stop (101) or timeout also marks the remaining selected tests of the file `not run`. The next file still runs. The command exits with 1 on any failure. The [driver tests](../packages/driver/tests/tests.rs) compare each entry on the interpreter and both JavaScript styles.

### Arithmetic overflow

`compile` enables overflow checks. `compile_with_overflow_checks` passes the choice to lowering after type checking. Both reject a certain overflow. The checks for division, indexing and conversions are independent of this choice.

| Command | Default for possible integer overflow |
| --- | --- |
| `fa run`, `fa test`, `fa compiler ir`, `fa compiler interpret` | Development, stop at the arithmetic expression |
| `fa build` | Release, wrap within the destination interval or round a JavaScript `Integer` |

These commands accept one `--overflow-checks=true` or `--overflow-checks=false` before or after their files. `fa check` only produces diagnostics. Standalone files have no project configuration. Reading the build option `overflowChecks` belongs with package configuration.

The [driver tests](../packages/driver/tests/overflow.rs) run native IR and both JavaScript styles. The [command tests](../packages/cli/tests/command.rs) also run the built module on Bun.

## 3. Not yet

| Missing | Arrives with |
| --- | --- |
| `--target`, and every target but `bun` | The native engine (level 4) |
| The arguments of the program | `arguments` (level 2) |
| Packages, workspaces, `fa new`, `fa develop`, `fa preview`, `fa update`, `fa bind` | Their levels |
| Package test discovery, workspace selection, neighboring modules, test configuration | Level 2 |
| `fa test --watch`, `--coverage` | Later tooling |
| `fa check --fix`, `--format=json` | The language server |
| Project defaults for `overflowChecks` | Package configuration (level 2) |
| The source line under a diagnostic | A later task |

## 4. Tests

| Test | Checks |
| --- | --- |
| Conformance | Every program of `conformance/level-*/`: the diagnostics it announces, or its run on the interpreter and on Bun (both styles of the generator), compared with what it announces |
| Driver | The text of the diagnostics, the internal errors |
| Command line | Each command on small files: standard output, standard error, exit status, written files |

## 5. Decisions

Decided by Fable on 2026-12-20.

- **A file with a syntax error is not checked.** On a tree the parser repaired, most diagnostics of the checker are consequences of the first error.
- **`fa run` uses Bun, as the documentation says, not the interpreter.** The interpreter is the reference the engines are compared with, and it runs compile-time code later. The command for it is `fa compiler interpret`.
- **Status 70 for an internal error**, the status the interpreter already uses for a broken promise of the checker. A script can tell a bug of the compiler from an error of the program.
- **One line per diagnostic at level 0.** The text form is decided in the driver, the only place that writes diagnostics for a person.
- **No library for the arguments.** The commands of level 0 take one file and one option.
