# Journal

One entry per landing, the newest last.

## 2026-12-20 — A clean base

The compiler restarts from a clean base. The analyzer, the compile-time interpreter, both code generators, the command line and the language server left the trunk, with the benchmarks, the records of the previous implementation and its task notes. They stay in the history up to commit `bdd0f5c22`.

The parser, the formatter, the codebase scanner, the native options, the website and the documentation stay as they were. The test programs moved to [`conformance/legacy/`](../conformance/README.md), where each level will admit its own. The [decisions](decisions.md) keep what concerns the language.

The [compiler architecture](compiler-architecture.md) gives the new pipeline, its rules and the levels. The workspace passes 489 tests, and the website checks and build pass.

## 2026-12-20 — Level 0 runs on two engines

A program of [level 0](compiler-architecture.md#language-levels) now goes through the whole [pipeline](compiler-architecture.md#pipeline): it is parsed, checked, lowered to the intermediate representation, then run by the reference interpreter or written as JavaScript and run by Bun. `fa run`, `fa check`, `fa build` and `fa format` work on one standalone file.

| Crate | Lines | Tests |
| --- | --- | --- |
| `fa-ir` | 1,980 | Valid programs, one folder of broken programs per validity rule, syntax errors, the round trip through the text form |
| `fa-checker` | 3,440 | 206 case files, the conformance programs, deep code, every graph of calls between three functions, 5,400 legacy files without a panic |
| `fa-lowering` | 570 | 31 programs beside their expected IR; every accepted program lowers to valid IR, the deepest code included |
| `fa-interpreter` | 310 | The 66 shared IR programs, the integer types, the depth limit |
| `fa-codegen-js` | 1,720 | 22 programs beside their expected JavaScript; the shared IR programs on Bun in both styles |
| `fa-driver`, `fa` | 450 | The 68 conformance programs on both engines; each command through the built binary |

Each crate was written around a contract fixed first: the [IR](intermediate-representation.md), the [checked program](checker.md), the [lowering](lowering.md), the [JavaScript output](javascript-output.md), the [driver](driver.md). Each one was then reviewed by a model of another family than its author's, which had to prove every finding with a program.

What the reviews found, all fixed with a test:

- **IR.** Integers wider than 64 bits overflowed the arithmetic of the engines; a promise of the checker (`add` without `or stop`) was never verified, and the interpreter now verifies it.
- **Checker.** Four rounds. Recursion without a written result, prelude names taken by declarations, a `break` that is never reached, diagnostics that followed from an earlier one, and stack overflows on deep code, now refused with `E-LIMIT-1`. The second round found that the graph of calls, built from the names written, saw cycles that did not exist: a result is now inferred where a call first needs it, and the cycles are those of the calls really resolved. The third found that a procedure could not call itself without a written `Void`, which the documentation never writes on a declaration: only a result inferred from an expression body must be written.
- **Parser.** An `else if` chain of several thousand links exhausted the stack: its links are read in a loop.
- **Lowering.** No defect: 4,000 generated programs give the same result lowered as evaluated directly from the checked program.
- **JavaScript.** A fold that moved a call before another one, integer constants a number cannot hold, console arguments that Bun drops after the 255th, and expressions folded without a bound on their depth.
- **Interpreter.** No wrong behavior. A stop keeps its status when its message cannot be written.

Left open as tasks: the [stop on a call stack overflow](tasks/Stop%20on%20a%20call%20stack%20overflow%20on%20every%20engine.md) and the [stop when memory runs out](tasks/Stop%20when%20memory%20runs%20out%20on%20every%20engine.md), which the JavaScript does not give yet.

A generated program that doubles a string 27 times exhausted the memory of the machine through the interpreter, twice: a generated program now runs alone in a process under a memory limit, and the stop when memory runs out moves up to `P2`.

The workspace passes 641 tests.
