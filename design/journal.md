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

## 2026-12-20 — A contract is a condition over values

The owner's report on contracts ([the language](../documentation/functions/contracts.md), [the proposal](contracts.md)) asked for "the most unified, simple and elegant system possible. Above all simple." The [design](checker.md#67-contracts) adds no kind of fact. A clause is a condition like the one of an `if`, written over the parameters and `result`, and it goes through the same four operations of the facts.

| Slice | What it is | Section |
| --- | --- | --- |
| `where` | Read like an `assert` in a body that holds the parameters. The body of the function starts from a copy of it. A call proves each clause with the sides of its arguments in place of the parameters. | [5.6](checker.md#56-where) |
| `ensures` | The same clauses, with one more name, `result`. Each value that the function returns proves them. A call learns them about a new value. | [5.7](checker.md#57-ensures) |
| `predicate` | A function whose signature keeps the condition of its body. A call gives that condition, in code and in a clause. | [5.8](checker.md#58-predicate) |
| Remembered tests | A Boolean value and the condition that it is 1 exactly when holds. A saved test narrows where it is tested, and an `or` is kept as written for a callee that asks the same. | [5.9](checker.md#59-a-test-that-the-facts-remember) |

Nothing of a contract reaches the checked program, the IR or an engine: a clause is never run, and a predicate is a function like another. The interpreter still verifies every promise that the checker makes from a clause.

What the slices taught:

- **A rehearsal of a loop and its last walk take the same path.** The first `where` skipped its proof while rehearsing, and the last walk then failed where the rehearsal had passed. Nothing is done differently in a rehearsal, except staying silent.
- **A predicate is a condition copied at each call, so it has a size.** 18 predicates that each call the one before twice took all the memory of the checker. A call now counts one level of nesting for each part of its condition, and the limit of the nesting is the limit of what a call copies.
- **A test needs no invalidation.** The documentation drops a saved test at the first write to one of its places. Here a test speaks of values, which never change: the written place names another value and does not get the narrowing, and a copy made before the write keeps it. This is more precise than the documentation and as safe.
- **A remembered test is a value, so it takes a number.** The values of a signature are its parameters, then `result`, and a call substitutes its arguments by that number. The value of `result` is now drawn before the clauses are read.

Three engineers wrote the slices in turn, and two independent reviews read them: one of the storage, one of the contracts. Neither found a program accepted with a false promise. They found a cost (a join that stated a bound for every pair of places, fixed), and a hole in the language: `where positive(a) == false` was accepted and no call could prove it. A Boolean compared with `true` or `false` now says what the other side tests.

Still out, each at its level: `old`, `new` and `mutates`, clauses on a lambda and on a function type, exported and generic predicates, and what a condition reads besides integers and Booleans (a field, `length`, `is none`).

The workspace passes 727 tests.

## 2026-12-20 — `for` counts through a range

`for i in low..high`, `low..=high` and `low..` run on the interpreter and on JavaScript. The counter is an immutable `Integer`, and the facts know it between the bounds read on entry: a `for i in 0..length` proves the `where 0 <= i and i < length` of a callee without a test. The IR gained nothing: a `for` is the `loop` of a `while` on its counter.

What the slice taught:

- **A `for` is checked as the loop it is.** `while`, `loop` and `for` share one walk: each says how a round starts (its test) and how it goes back (the counter advances), and the facts of loops do the rest. Nothing of the rehearsals is new.
- **The last included value leaves before the addition.** In `low..=high` the round of `high` leaves the loop instead of adding one, so neither bounded form can overflow, even at the largest integer, and the addition has no check. An open range has the ordinary overflow stop.
- **A `continue` advances the counter where it stands.** The first lowering wrapped every body in a second loop that ran once, so that a `continue` could jump forward to one increment. The IR was right and the JavaScript read `while (true) { …; break }` around every body. The increment is now written at the end of the body and before each `continue`: a `for` costs what the `while` written by hand costs, and the checker tells the lowering one thing, whether the body completes.

Known limit, the same as for `while`: an end of an interval that a round moves takes the bound of its type. After `for i in 0..10 { last = i }`, `last` is known to be at least 0, not at most 9.

The workspace passes 728 tests.

## 2026-12-20 — Division with a proof, and blocks that give a value

Two slices were written side by side, each in its own worktree, and landed one after the other.

**Integer `//`, `%%` and `**`.** The divisor must be proved different from zero, and the exponent at least zero. Nothing was added to the facts: the proof is the one of a `where` at a call, so a literal, a ranged type, a test, an `assert`, a clause of the function and a saved test all work with no rule of their own. A divisor that is always zero is `E-NUM-12`. One that is not proved is `E-ERR-3`, the code that the documentation gives to an error that nothing handles: it is the final diagnostic, and handling arrives with errors.

**`do` blocks, `loop` as a value, `break` with a value.** A `do` is an expression that holds a block. A `loop` has one representation, statement or value, and the values of its `break`s are joined by the code that joins the branches of an `if`. Code after a statement that never completes now warns (`W-DO-2`).

What the slices taught:

- **A proof follows the order of evaluation.** In `10 // d // check(d)`, a guarantee of `check` cannot prove the first division, which runs before the call. Each operation of a chain is now proved before the next operand is read.
- **An exact interval can cost too much.** The remainder of a constant by a wide range of divisors has one quotient per divisor: 9·10^7 of them for a prime near 2^53, and 3.5 s. The interval follows the first 64 quotients exactly, then says what is always true of the rest: a remainder is below its divisor.
- **JavaScript is exact where it is proved to be.** `Math.floor(a / b)` is the exact quotient of two safe integers: a quotient that is not whole is at least `1/|b|` away from a whole number, and the rounding error is smaller. The remainder adds the divisor only when the signs differ, since `((a % b) + b) % b` can pass 2^53. A power is computed by multiplications, since `**` on numbers is not required to be exact. Both operations give `-0` where Fa says `0`.
- **Two representations of one construct are one too many.** The loop statement and the loop value would have been two; the engineer removed the statement, as `if` already had none.

Known limits: `if d < 0 or d > 0` does not prove `d != 0` (a remembered condition is matched as written); a `loop` value without `break`, a call that never returns and a jump used as an operand wait for `Never` (slice 5b).

The workspace passes 734 tests.

## 2026-12-20 — Floats in the engines, and `Never`

Two more slices were written side by side and landed one after the other.

**`Float64` in the IR, the interpreter and JavaScript.** One float type, the same on every target. A constant keeps its bits. Arithmetic and comparisons are the existing operations, typed by their operands, and only `divide` and `to_float` are new. A float prints as JavaScript's `String(value)`, which the interpreter reproduces.

**`Never`.** It is the result type of a function that never returns. A call of such a function ends its path, in the checker as in the IR: the code after it never runs, and a branch that ends with it adds nothing to the value of its `if`.

What the slices taught:

- **Two shortest forms of a float can differ.** The shortest digits that read back as the same value are not always unique: `1125899906842624.25` is as close to `…624.2` as to `…624.3`. Rust takes the upper one, JavaScript the even one. The interpreter prints at the same precision with explicit rounding and keeps that text when it reads back as the value. A comparison of 69,000 values with Bun (halfway cases, the powers of two and of ten, subnormals) finds no difference.
- **A decision that the documentation does not ask for is paid in code.** The task said to infer `Never` for a block without a written type. The documentation says that such a block returns nothing. The inference needed a third state for a result, the bodies of blocks checked on demand, and one more error for a cycle of calls. It was removed at the review: `Never` is written, or given by a body that is an expression, which was inferred already.
- **A check that the validator makes is not a promise.** The interpreter verifies what only the checker can prove: a range, a divisor. Whether a function of type `Never` can complete is read from the shape of its body, so the validator settles it and the interpreter has nothing to verify.

Known limits: a block without a written type that never completes is `Void` for its callers; a call of type `Never` and a jump are still refused as operands.

The workspace passes 735 tests.

## 2026-12-20 — Floats in the checker, optionals in the engines

Two more slices were written side by side: the second half of floats, and the first half of optionals.

**`Float` in the checker and the lowering.** A float literal, the four operations, the six comparisons, `Float(value)`, and `/` on two integers reach both engines. An integer and a float never mix without a conversion. A comparison of floats gives no fact: with `NaN`, the `else` of `a < b` does not say `a >= b`.

**Optionals in the IR, the interpreter and JavaScript.** `None` and `T?` join the types, with the constant `none`. An optional is its value or `none` in every engine: `undefined` in JavaScript, with no box.

What the slices taught:

- **A literal adapts after it is checked, not before.** In `2 * ratio` the literal `2` is a float, but nothing says so until `ratio` is read. The first version checked the operand after a leading literal first, to know the kind in time. In a chain of comparisons this meant saving the facts and putting them back around each operand read early. Now every operand is checked in order, as an integer when it is an integer literal, and one function turns the literal into a float when its neighbour is one. The cost is a known limit: beside a float, a literal beyond the integers of the target is refused as an integer, and is written with `.0`.
- **A chain of comparisons stops early.** In `a < b < c`, `c` is not read when `a < b` is false. The facts after the chain must join the facts of each point where it can stop, as an `and` does. Integers hid the fault, because each link had a condition that the branch learned. A link between floats has none, and the check of the last operand was taken as always run.
- **Going into an optional is a store.** The IR has no operation that wraps a value in an optional or takes it out. The rule that already let a proven integer enter a narrower type at a store, an argument and a result now lets a `T` enter a `T?`, and a `T?` proven present enter a `T`. The interpreter verifies both at the same place, so a wrong proof of the checker is an internal error on the reference engine before it is an `undefined` in an addition.
- **A type that holds a type is a tree in the IR.** A table of types with identifiers was the other choice. It would make a type print only with its program and give the text form an order to keep. The IR compares few types and prints many, so it keeps the tree. The checker compares many and will keep each type once in a store.
- **`??` beside `||` is a syntax error in JavaScript.** The printer ranks `??` below `||`, so each one stands in parentheses inside the other, whatever tree the translator builds.

The workspace passes 736 tests.

## 2026-12-20 — Optionals narrow, records reach the engines

Four slices landed: narrowing of optionals with `??`, records in the IR and the two engines, their equality and printing, and the sharing of records in JavaScript.

**Narrowing.** After `if value is none { return }`, `value + 1` is accepted. A test, an assignment, an early exit, an `assert` and the condition of a `while` all say whether an optional holds a value. `left ?? right` evaluates its right side only when the left side is `none`.

**Records.** `Type::Record` holds named fields in order, `record(a, b)` builds one, and a place, a local with a path of fields, is read and assigned. A record is a value: a copy never sees a later change. Two records compare field by field and print as `{ x = 1, y = 2 }`.

What the slices taught:

- **The presence of an optional is a value the facts already know how to follow.** It is a number between 0 and 1, like a Boolean. Giving an optional that interval was enough for the declarations, the joins, the loops, the tests and the saved tests: `facts.rs` did not change. A read whose presence is proved has the inner type, and every rule about it follows from that type.
- **A proof is only as good as the place where it is verified.** A `T?` goes where a `T` is expected on the word of the checker, and the interpreter verifies it at the store. The first design of places stopped a path at an optional, so a field of a narrowed optional needed a copy into a local of the inner type: a second name in JavaScript for a read, a copy in and a copy back for an assignment. A field step expects a record, so it now follows the rule of optionals, and the interpreter verifies the presence at the step.
- **JavaScript copies a record only where a change could be seen.** Copying at every store was correct and wrote `{...point}` where no developer would. Two properties of each local, read from the whole function, decide: whether one of its fields is assigned, and whether a `return` gives it. The rule is sound because of two rules of the IR that came before it: a function never assigns a field through a parameter, and a call never copies its arguments.
- **A fold must know what it removes.** The presentation folded a temporary into the copy that read it and dropped the copy, which was right while every initializer was a new value. Once an initializer can share, the copy must stay around a place. The review of the first slice saw it before the second slice could break it.
- **An operand that is a constant or a place can be written twice.** The equality of two records is written in place, `a.x === b.x && a.y === b.y`, with no helper, because reading a field again evaluates nothing. Only the quoting of a string inside a printed record needs one.
- **A refusal is a special case too.** The validator refused a record without `none` beside `none`, while it let an integer through. Letting any value compare with `none` removed a branch from the validator and a sentence from the design.
- **The next engineer reads the last slice.** Two faults of the optionals in the checker were found by the engineer of narrowing, reading the code: integer arithmetic written into an optional local, and the arguments of a call matched with the parameters of a clause by the types of the arguments.

The workspace passes 739 tests.

## 2026-12-20 — `when`, objects and tuples reach the language

Seven slices landed: `when` on values and on optionals, object types with their literals, fields, equality and printing, the presence of an optional in contracts, and tuples in the IR and the two engines.

**`when`.** `when status is { "ready" => …, "done" | "failed" => …, else => … }` matches literals, ranges, alternatives and `none`. A missing value is an error that names it (`` `5` is not handled ``), and a branch that adds nothing is a warning.

**Objects.** `type Point = { x: Integer, y: Integer }`, `Point { x = 3, y = 4 }`, `point.x`, `line.start.x += 1` on a `mutable`, `{ name, age }` for `{ name = name, age = age }`. An object is a value: a changed copy leaves the original. Two objects compare deeply and print as `{ x = 3, y = 4 }`.

**Contracts.** `where value is not none` and `ensures result is not none` are proved and learned like the other clauses.

**Tuples.** The IR and both engines run `(Int53, String)`, `pair[0]` and `(1, "one")`. JavaScript writes arrays.

What the slices taught:

- **A new construct that is an old one written differently needs nothing below the checker.** A `when` is an `if` chain: its literal is `subject == literal`, its range two comparisons joined by `and`, its alternatives an `or`. The facts, the joins, the lowering, the IR and the engines did not change, and a branch narrows exactly as the `if` written by hand does. The only new knowledge is coverage: a set of integers that each pattern takes from.
- **A new kind of value should take the path of the others, and the review should count the lines where it does not.** Objects in the checker go through the rule of an argument for a field of a literal, the rule of a declaration for a field without a type, the refusal of an optional operand for a field read. Equality and printing then needed no code: the checker lifted two refusals, and the files that held them are shorter than before.
- **Naming is enough to make a second type out of the first.** A tuple is a record whose fields are named `0`, `1`, …. Places, value semantics, equality, the promises that the interpreter verifies and the sharing rule of JavaScript apply as they are. Only the written forms differ, each at the one place where the form of a record is written: the type, a step of a path, the printed value, the array of JavaScript.
- **The presence of an optional reached the contracts with the rule of an `if`.** A clause tests an optional parameter against `none` by the same condition. An argument contributes its presence, so a plain value proves `where value is not none` and `none` refutes it.
- **Only a read of a place narrows, and that leaves two gaps.** With `ensures result is not none`, `find(1) + 1` is still refused, where `let found = find(1)` then `found + 1` is accepted. A field of an optional field is not narrowed either: only a local has a place in the facts. Both wait for a general rule rather than a patch.
- **An engineer who stops is worth more than one who works around.** The engineer of structural records was told to stop if a shared object could be seen. It stopped on the first program, with five lines of IR: the presented JavaScript folded a temporary literal into its copy and dropped the copy, though the literal still held a record shared with another local. The defect was on `main` since the sharing rule, with identical types too, and no test showed it. The copy of a literal now goes to each record that it holds.
- **A large file is split when nobody is in it.** `expressions.rs` had grown to 2,055 lines. It was cut into six modules by theme in one move, in the minutes when no task touched the checker, and checked by a diff that shows moved lines only.

The workspace passes 746 tests.

## 2026-12-20 — Objects become structural, and an optional becomes a union

Six slices landed: structural records in the IR, then structural objects in the checker, default values and `readonly` fields, tuples in the checker, every pattern after `is`, and unions in the IR and the two engines.

**Structural objects.** `let human: Human = hero` copies the fields of `Human` and drops the others; `logName(hero)` passes the hero as it is. Two objects compare when one type accepts the other. A literal still gives exactly the fields of its type.

**Defaults and `readonly`.** `type Settings = { host: String = "localhost", readonly id: Integer }`: a literal may leave out a field that has a default, and a `readonly` field is never assigned.

**Tuples.** `Tuple<Integer, String>`, `(1, "one")`, `pair[0]` and `pair[0] = 2` on a `mutable`.

**`is`.** `score is 0..60`, `answer is "yes" | "no"`, `found is not 1 | none`: the patterns of `when`, as a test.

**Unions in the IR.** `Int53 | String | None` holds the value of one alternative, and `is(value, String)` tests which. `Int53?` is the union of `Int53` and `None`.

What the slices taught:

- **One rule says what goes where, and three callers ask it.** `Checker::accepts` compares an expected type with a given one: each expected field found by its name, at every depth. A store asks it once, equality and the type of two ways ask it in both directions. The function that compared "the same values" disappeared, and the IR states the same rule in the same shape, which the interpreter verifies.
- **A default is a second reading of the same expression.** It is checked once where it is written, to report its errors, and again at each literal that uses it, silently and blind to the names around the literal. The second reading reuses what a loop already had: a pass that does everything and says nothing. A function is now read when it is first needed, so a default may call a function declared below it.
- **Tuples needed no line of lowering because the IR was done first.** The tuple of the checker is the object type whose fields are named `0`, `1`, …, as the tuple of the IR is such a record. Compatibility, joins, narrowing, equality, printing and copies were not touched. What is written differently has its own file.
- **`when` and `is` were two readers of one test.** The test of a pattern is built by one function; a branch adds what it covers, `is` adds the negation and the verdict when the type decides. The code of `is none` went into it. A subject that is not a local is held once in an unnamed local, which later served as the way to evaluate anything once.
- **An optional was a union all along.** In the IR the optional type was removed and every program still read and ran: its helpers (`has_none`, the present type) were already questions about alternatives. A union value is the value itself, as an optional was: no tag, no wrapping, a store that trusts the checker and an interpreter that verifies. The only new operation tests a kind.
- **A value that knows its own shape made the interpreter shorter.** A record now keeps its layout. Equality and printing stopped asking for the type of their operand, and the projection of a store lost its two modes.
- **Landing in the order of arrival, one validation each.** Four engineers at a time worked side by side on the checker and the engines. Each branch was replayed on `main` and validated whole before the next; the conflicts were small because each task had been given the names of the others' files, and one line of lowering had to follow a change of the IR that landed between.

The workspace passes 753 tests.

## 2026-12-20 — Unions get names, and errors and arrays reach the engines

Ten slices landed: the safe access `?.`, object spreads and `.=`, enumerations in the checker, unions by kind in the checker, named unions in the IR and then in the checker, errors in the IR and the engines, arrays in the IR and the engines, string literal types, and `//`, `%%` and `**` on floats.

**Unions.** `String | Integer`, `"north" | "south"`, `type Shape = Union { Circle = { radius: Float }, Labelled = String, Point }`: written or inferred, narrowed by `is`, `==` and `when`, exhaustive without `else`.

**Enumerations.** `type Color = Enum { red, green, blue }`, `.red` where the type is known, `Integer(color)`.

**Objects.** `{ ...base, name = "Ada" }`, `point .= { x = 1, y = 2 }`, `user?.home?.city`.

**Floats.** `7.5 // 2.0` is `3`, `7.5 %% 2.0` is `1.5`, `2.0 ** 10.0` is `1024`.

**In the IR only, for now.** `throws`, `throw` and `do … catch`; `Array<Int53>`, `array(1, 2)`, `length(items)` and `items[index]`.

What the slices taught:

- **A named union is a union of members, so it had almost nothing of its own.** Each member is a type with its own kind, and the declaration names their union. Narrowing, coverage, joins and stores are those that `String | Integer` already had. What the slice wrote is what only a name brings: the declaration, the construction forms and the binding with `as`.
- **An alternative with one value is one idea.** `none`, a string literal and a member without data are told apart by their value and tested by their position. The rule was written for `none`, generalized by the literal types, and the named unions joined it when the two branches were merged.
- **An enumeration is an integer for the facts.** A member is an integer constant of the type of its enumeration. A `when` covers an enumeration as it covers a range of integers, with the set of values that existed.
- **`?.` and `.=` gave the checked program nothing new.** A safe access is an `if` on `left == none`, with the test that `??` uses. An update is a `do` block of unnamed locals followed by assignments. The lowering did not change for either.
- **Errors are three additions to the IR and no mark on a call.** A function has an error type, `throw` fails, `do … catch` handles the failures of its first block. A failure goes to the innermost handler or leaves the function, so `try` is what the checker asks of a call and the IR has no notion of it.
- **An array is a record without fixed fields.** It took the constructors, the rule of stores, the sharing and the printing of records. Its own part is the item type, the length and the index step, which holds an operand and is always proven: an index that the checker cannot prove will be a test written by the lowering.
- **The float quotient comes from the remainder.** `1.0 / 0.1` rounds up to `10`, while `0.1` goes 9 times into `1.0`. Computing `//` and `%%` together from the exact remainder, as for integers, keeps `(a // b) * b + a %% b` equal to `a` within rounding. A float power is the first result that two engines may round differently, because JavaScript engines do not agree with each other on it: the conformance programs use exact powers.
- **Generated JavaScript runs under two engines before it lands.** A class declared after its first use passed under Bun and failed under Node. The failure constructor became a function declaration, which is hoisted, and every landing now runs its probes under Node too.
- **A merge with many conflicts goes back to its engineer.** Two squashes met 12 and 7 files. The engineer who wrote the branch merged `main` into it, and made one design of the two works where a mechanical resolution would have kept two paths side by side.
- **An engineer who checks the prompt against the documentation is right to stop.** One decision of a prompt contradicted the documentation of unions. The engineer said so with the line that contradicted it, and the prompt was wrong.

The workspace passes 772 tests.
