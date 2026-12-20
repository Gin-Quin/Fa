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

## 2026-12-20 — One system of facts, from ranges to contracts

The owner's [proposal for contracts](contracts.md) and its [page of the documentation](../documentation/functions/contracts.md) ask for one flow of facts that a branch, a call and a return share. The decision is [section 6 of the checker](checker.md#6-facts-and-contracts): a fact is a bound `a − b <= k`, where each side is a place or zero, and four operations use it (learn, prove, forget, join). The range of a type, a test, a loop, an `assert`, a `where` and an `ensures` are uses of these four operations, so a contract needs no machinery of its own. A clause leaves nothing in the [IR](intermediate-representation.md): the facts only decide whether an operation has a check, and the interpreter verifies every operation that has none.

| Landed | What it brings |
| --- | --- |
| Sized and ranged integers | `Int8` to `UInt32` and `Integer<min, max>` in the checker, the lowering and the JavaScript, each reviewed by a model of another family |
| `stop` in the IR | One statement, `stop "reason" at line:column`, in the interpreter and in JavaScript |
| Facts in branches | `facts.rs`: an interval per place, a condition as a tree of bounds, the two outcomes of a test from one visit, early exits |
| Facts in loops | A loop keeps the bounds that hold on the way back; a silent rehearsal of the outermost loop finds them |
| `assert` | The rest of the block learns its condition; a false one stops with `stop: assertion failed` |
| Syntax of contracts | `where`, `ensures` and `predicate` in the parser and the formatter, refused by the checker until their slices |

Three things came out of the work and are now rules:

- **A result that can overflow is known by its type only.** The part of the range that survives a stop proves nothing in a build that wraps.
- **Code that is never reached is checked like any other code**, and its end does not count where the paths join. A condition that the facts decide warns once, with `W-BOOL-1`.
- **A column counts characters.** The place of a stop was counted in bytes after an accented letter.

Next come the bounds between two places (`i < n`), then `where`, `ensures` and `predicate` on the functions of a file.

The workspace passes 683 tests.

## 2026-12-20 — The facts are bounds between values

The bounds between two places (`i < n`, `j == i + 1`) landed first with a closed set: every chain was stored as its last bound was learned. The first measure refused it. A body of 1,000 values, each another one plus a constant and each tested against a limit, took 40 seconds to check.

The [storage that replaces it](checker.md#69-storage-and-cost) is the one the proposal asked for, and it made the rules shorter:

- **A fact is a bound between two values, and a value never changes.** A place names a value plus a constant.
- **A copy and an exact offset state nothing.** `let j = i + 1` makes `j` name the value of `i`, plus 1, and `i += 1` is the same rule.
- **A write forgets nothing.** The place names another value, and what was known of the old one stays true for the places that still name it.
- **A question searches** the chains of the bounds that the code stated. Nothing is stored for a pair that the code does not state.

| Body, checked by a release build | Closed set | Stated bounds |
| --- | --- | --- |
| 1,000 related values, each tested | 39.8 s | 0.05 s |
| 999 `assert a < b` in a chain | 7.8 s | 0.06 s |
| 10,000 literals, each tested | 1.6 s | 3.5 s |

One difference with the closed set is kept on purpose: where two paths meet, a relation that neither path states is not invented. After `if ready { a = 1; b = 1 } else { a = 2; b = 2 }`, nothing says that `a == b`.

A literal condition is now decided by the facts like any other: `assert false` and a `while true` without `break` leave the code after them never reached, with no rule of their own.

The workspace passes 709 tests.
