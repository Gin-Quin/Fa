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

The [documentation](../documentation/architecture/overview.md#command-line) defines the commands. Level 0 has the part that one standalone file needs.

| Command | Level 0 |
| --- | --- |
| `fa check <file.fa>` | Writes the diagnostics on standard error. Nothing on standard output. |
| `fa run <file.fa>` | Compiles the file for `bun`, writes the module in a temporary file and runs it with Bun. The command ends with the exit status of the program. |
| `fa build <file.fa> [--output=<directory>]` | Writes `<directory>/bun/<name>.js`. The directory is `build` beside the file by default. |
| `fa format <file.fa>... [--check]` | Rewrites each file in the canonical layout. With `--check`, writes the name of each file that is not formatted and changes nothing. |
| `fa help`, `fa version` | The commands; the version of the crate. |
| `fa compiler ir <file.fa>` | Writes the text form of the IR on standard output. |
| `fa compiler interpret <file.fa>` | Runs the program on the reference interpreter. |

The two `fa compiler` commands are tools for the people who work on the compiler. The documentation of the language does not list them.

| Exit status | When |
| --- | --- |
| 0 | The command succeeded |
| 1 | A compile error, a wrong argument, a file that cannot be read or written, a file that `--check` finds unformatted, Bun not found |
| The status of the program | `fa run` and `fa compiler interpret`, once the program runs: 0, or 101 for a stop |
| 70 | An internal compiler error |

Every message of the command itself goes to standard error, starts with `fa:` and is one line. An internal error is written as the driver gives it, which starts with `internal compiler error:`.

The file name in a diagnostic and in a stop is the path as the person typed it.

`fa run` writes the module in a new file of the system's temporary folder and removes it when Bun ends. A program that a signal ends gives the status 1.

## 3. Not yet

| Missing | Arrives with |
| --- | --- |
| `--target`, and every target but `bun` | The native engine (level 4) |
| The arguments of the program | `arguments` (level 2) |
| Packages, workspaces, `fa test`, `fa new`, `fa develop`, `fa preview`, `fa update`, `fa bind` | Their levels |
| `fa check --fix`, `--format=json` | The language server |
| A build without overflow checks: `fa build` keeps the checks of `fa run` | `or wrap` in the IR (level 1) |
| The source line under a diagnostic | A later task |

## 4. Tests

| Test | Checks |
| --- | --- |
| Conformance | Every program of `conformance/level-0/`: the diagnostics it announces, or its run on the interpreter and on Bun (both styles of the generator), compared with what it announces |
| Driver | The text of the diagnostics, the internal errors |
| Command line | Each command on small files: standard output, standard error, exit status, written files |

## 5. Decisions

Decided by Fable on 2026-12-20.

- **A file with a syntax error is not checked.** On a tree the parser repaired, most diagnostics of the checker are consequences of the first error.
- **`fa run` uses Bun, as the documentation says, not the interpreter.** The interpreter is the reference the engines are compared with, and it runs compile-time code later. The command for it is `fa compiler interpret`.
- **Status 70 for an internal error**, the status the interpreter already uses for a broken promise of the checker. A script can tell a bug of the compiler from an error of the program.
- **One line per diagnostic at level 0.** The text form is decided in the driver, the only place that writes diagnostics for a person.
- **No library for the arguments.** The commands of level 0 take one file and one option.
