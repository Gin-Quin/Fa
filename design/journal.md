# Journal

The lead's log: one entry per large step, newest last. Decisions are in `design/decisions.md`, open work in `design/todo.md`.

## 2026-11-15 — One trunk, a clean repository, the inventory

### The mandate

The user handed the project to the lead (Claude Fable 5.2): architecture, language design and orchestration, every remaining decision recorded in `design/decisions.md`, a report after each large step. Goal of the phase, the base of the language: the native compiler and the JavaScript compiler complete; Fa ahead of Goose (or within 10%) on every Goose benchmark and ahead of Rust; clean and optimized JavaScript output; clear `fa check` errors; standalone file, package and workspace all working. Engineers are GPT 6.1 Sol agents ("high" for short tasks, "xhigh" for longer or harder ones), Claude only where needed.

### What was found

Two lines had diverged since 2026-11-04: `compiler` (515 commits: analyzer rules, AArch64 and wasm libraries, proofs, native layouts, the parallel pipeline) and `perf/native-goose` (41 commits of 11-14/15: string building, `GrowingArray`, capacity, frame and static collections, caller destinations, and the user's decisions on strings and generic angle brackets). A trial merge conflicted in 103 files (about 230 real hunks; the rest in generated IR). Both lines had implemented the angle-bracket generics. About 70 branches, 11 stashes and six worktrees with uncommitted work (the only copy of the explicit `copy`, provenance, unique resources, `with`, shared handles and generic pointer work) surrounded them.

### What was done

- **Trunk** (`integrate/trunk`, merge `109864c2` and eleven follow-ups up to `09db93f0`): `compiler` is the base of the parser, the analyzer, the interpreter, the formatter and the JavaScript backend, with the other line's behaviors and tests ported; the native backend keeps both sets of lowerings (static/frame storage ported onto the compact table layout, result slots and caller buffers through units, compositions, C wrappers and generic instances). Seven contradictions were settled by date, the decisions of 2026-11-15 winning (generic function types only as parameters of `function` declarations: `GN030`; no line break as a separator in a generic list; `reserve` on maps and sets reserves entries and index; capacity hints evaluated on JavaScript). A miscompilation present on both lines was fixed (`pairWith(1)(2)` on a generic function). See "Trunk integration" in `design/decisions.md`.
- **Validation of the trunk**: fmt, clippy (0 warnings), `cargo test --workspace` with LLVM (1,348 passed, 8 ignored as before), 86 IR checks, native programs 789/769/701 passed on native/wasm/freestanding with 0 failed, 300 runtime tests, website checks, ASan/UBSan of the runtime, 29 of 29 benchmark outputs equal to Rust's. No timing yet.
- **Repository**: 70 branches down to the trunk lines plus `pending/*` (validated work to integrate: the native JIT, map probes and frame map headers, split streams and two soundness fixes) and `wip/*` (the six snapshots, committed as found); superseded branches and every stash kept under `refs/archive/*`.
- **Inventory** (static audit): a support matrix per feature and target and fifteen work packages. Main gaps: 19 native expected skips and 5 compile-time cases skipped natively; 116 pending analyzer cases and 38 diagnostic codes without emitter; `with` implemented nowhere; the string redesign (UTF-16 semantics, `Bytes`, no `Character`) documented but not implemented; `std.http` documented only; workspaces and dependencies untested on native and wasm.
- **Assessment of the unfinished ownership work**: no snapshot can be merged wholesale; 35 focused slices; stored or returned generic function values are dropped (`GN030`); the specification was never updated by that work.
- **JavaScript** (two branches ready for the trunk): `js/gaps` (guards of temporaries released on every exit, deep recursive values off the call stack, detached task arguments copied, cancelled worker calls skipped, quadratic list prepend fixed, optional enum comparisons, console spreads, tuple pools) and `js/node-web-harness` (every program runs on Bun, Node and a web sandbox; ratchets: 4 failures on Node, 9 on web).

### Decisions of the lead

Recorded in `design/decisions.md` ("Lead decisions, 2026-11-15"): the trunk and the branch namespaces; the web sandbox; the ten open questions of the ownership work (defaults of a started function evaluated at creation; `throw` inside `do … catch` is caught by it; no implicit copy in a function adapter; conditional effects at specialization; finalizers bind their written owner); engine-independent JSON errors; `Pointer.allocate` refused at build time on Node and web.

### Next

1. Review of the merge by a second engineer; integration of `js/*` and `pending/*`; the trunk becomes `main`.
2. A full baseline against Goose and Rust on the trunk (CPU time and instructions).
3. Language semantics before optimization: strings, then ownership (specification first), each on its integration branch.
4. Completeness (native skips to zero, analyzer pending cases, interpreter), then performance, then `fa check` quality and speed and the three project shapes on every target.

## 2026-11-16 and 17 — Strings land, ownership is specified, the reviews earn their keep

### Landed on `main`

- **The string redesign** (`af334be5`): strings have UTF-16 semantics (lengths, indices, slices and search positions in code units) over UTF-8 storage natively (WTF-8 with a lone surrogate), `Character` is gone, `Bytes` holds binary data with explicit UTF-8 conversions. Five engineers (analyzer, JavaScript, interpreter, native with its C runtime, integration), one review, one fix round. ASCII pays nothing: every benchmark stays within +1% of the trunk's instruction counts. A generated differential corpus now compares every string and `Bytes` operation on seven engines (the compile-time interpreter, Bun, Node, the web sandbox, native, wasm, freestanding) against JavaScript's own answers: a quick tier in the regular suite, the full tier (122 shards) before any change to the string code.
- **`InlineArray<Item, capacity>`** (`caeec90c`): a bounded list stored in its owner, on every target, with a generated matrix of item kinds × positions × operations. Two reviews, two fix rounds: the matrix found 33 failing programs out of 39 at its first run.
- **Native map optimizations** (`71af4fd0`): probe and slot reuse, frame headers of private maps, inline 64-bit slots. `lru` measured at 0.986× Goose with a passing control.
- **The ownership specification and `copy`** (`0505d967`): collections and recursive values are never copied silently (a move at the last use, otherwise `copy`); tasks, resources and built-in lifetime owners are unique; `Mutex`, `Channel` and atomics share; `copy` is a reserved prefix operator. The enforcement is in progress on `feature/ownership`.
- **The measurement driver and the baseline** against Goose and Rust (one driver, generated tables, a same-binary control), the audit of the sixteen Goose ports with the faithful unreserved, direct-output and open-table ports, and the first optimizations of recursive aggregates.

### Validated, waiting to land in order

`links/spec-references` (the specification of links, `REF010` everywhere, reference parameters and results of user functions on every target, a generated matrix of reference programs; two reviews, two fix rounds), then `perf/arrays` (constant remainder, boolean block fills, `GrowingArray` caches, shape and alias facts for `nbody`; one review, one fix round, which also fixed a wrong remainder of narrow unsigned integers that was on the trunk).

### What the days taught

- **Every compiler branch is reviewed before it lands.** Five reviews, five times critical defects in branches whose whole suite passed (a compiler stop on a common async pattern after the trunk merge, memory corruption in generic uses of `InlineArray`, a generic function receiving a map with a layout it didn't expect, references that outlived their collection, a double release of an empty string with reserved capacity).
- **Generated matrices and differential corpora beat hand-written reproductions.** They are kept in the repository as tests.
- **Several Fa ports of Goose's benchmarks were not Goose's programs** (recursive owning values where Goose links the nodes of one pool, three recursive walks where Goose scans the pool). Fa could not express that structure; it now has a decided design for it.

### Decisions of the lead (all in `design/decisions.md`)

Strings: literal replacements in `replace`, thirteen edge cases, well-formed literal types, lossy decoding of external text, `\uXXXX` for lone surrogates in JSON, the native view and compact formats. Ownership: `String` is an ordinary value and `Bytes` a collection; recursive values are structures; partial moves of field paths; common members of unions without narrowing; unique built-in handles; error payloads are data; a closure never consumes what it captures and captures only the paths it uses; one environment per declaration; conversions never convert the inside of a structure; `copy` reaches only its operand; an error never rolls back completed effects, and a failed sort keeps the original order; the enumeration order of fields depends on the static type alone. Planned for the next ownership step: a function takes ownership of a parameter through the `invalidates` effect. Collections: **pool links** (`link` fields into growing pools inside a complete owner, `InlineArray`, an `Index` parameter on the target collection), and the rule that a port of a Goose benchmark uses the corresponding Fa collection and does the same passes. Process: one CPU reserved for measurements, reviews before merges, landings one at a time.

### State against the goals

Goose's suite on the trunk before these optimizations: 8 met, 6 behind, 2 unresolved (`scene` 2.76×, `sexp` 1.46×, `interp` 1.43×, `respond` 1.29×, `records` 1.19×). Since: `lru` met; `scene` near 1.6× with its recursive port. The seven pool-shaped benchmarks wait for links; the string benchmarks can now be optimized on the final representation (`string-building` about 1.55× Goose). Against Rust, `nbody`, `sieve` and `mandelbrot` remain behind by a few percent to 12%. The machine's noise leaves many CPU verdicts unresolved; hardware counters are not available.

### Next

Land links 1a and the array optimizations; finish the ownership enforcement (moves, `MEM004`, partial moves, the repository migration), then its second step (generic conditions, owning parameters, unique resources on both backends, `with`); implement the `link` contract, the compact native pools and the seven pool ports; string construction and comparison on the new representation; the native expected skips and the analyzer's pending cases; `fa check` quality and speed; the three project shapes on every target.

## 2026-11-17, night — Everything reviewed and merged, the ownership branch judged, the handover written

The user asked for a clean stop at 02:00: every engineer finished or parked, every branch reviewed, one trunk that works, a verdict on the long-running ownership branch, and instructions for the next architect.

### Landed on `main` (one integration, one validation)

All five branches were finished by a deadline given at 18:00, each reviewed in a 60-minute time box, fixed, merged into `integrate/night` and validated together once with LLVM: 1,536 tests of the workspace suite, the program corpus on native, wasm and native-freestanding, the full tiers of the string corpus and of the reference matrix, both build configurations, all green at `d48510e6`.

- **`Set` with the standard hashing and equality of its items** (the `key` option is removed; a `Map` is the collection for a separate key). The review found no regression; it found a defect of the trunk (below).
- **Native completeness**: references to lookup results, fields common to the alternatives of an anonymous union, flattened optional lookups, module-level references, enumeration conversions. Ratchets 9 / 14 / 75 → 4 / 8 / 70 on the branch (native, wasm, native-freestanding); 6 / 12 / 72 on the merged trunk, with the entries that the JavaScript and analyzer branches recorded for programs they added. The review found three programs that the branch compiled to wrong or unsafe code; two were fixed in the analyzer (a narrowing enumeration conversion is refused; a write to a common union field is an effect like any field write), the third is recorded.
- **JavaScript follow-ups**: optional started calls (`Task<T>?`), continuations after an optional call, JSON errors identical at compile time and on every engine, the native JSON reader without recursion. The second review found that `Json.parse` had become two to five times slower on JavaScript: fixed.
- **Analyzer pending cases, first lot**: 110 → 70 pending cases; five parser codes and seven analyzer checks. The review found four defects of the new diagnostics (a cascade, a lost narrowing, a wrong replacement of "not declared"): fixed.
- **The measurement of `fa check` against `bun check`**: a matched workload in both languages, one reproducible command, a profile by phase, a ranked plan. The verdict is provisional (1.6 to 2.1 times slower on packages, measured at a machine load of 15 to 38): a quiet rerun is the first item of the to-do list. Peak memory 413 MiB.

### The ownership branch: judged, not merged

`feature/ownership` (36 hours of one engineer, 118 commits, 367 files, 25,000 lines) is **not merged and will not be finished**. The design review (`design/reviews/ownership-enforcement-2026-11-17.md`) found the right core (a control-flow graph per body, a backward liveness) placed next to the mechanisms it should have replaced: four answers to "is this the last use?", two use-after-move passes, 5,500 lines of analyzer code in 19 files where a clean design needs about 1,500 in 5. About a third is worth porting. The enforcement is now a plan of 23 slices of a day or less, the first seven without any new error on existing code; the branch is kept as `refs/archive/feature/ownership` for the code to port by path. The cause was the lead's: one all-or-nothing task.

### Two audits (read-only)

- **Diagnostics** (`design/reviews/diagnostics-2026-11-17.md`): 434 codes, 249 programs with one mistake each. 64 cascades, 6 wrong programs accepted, more than 40 pieces of advice that don't fix the program; the harness checks only the code and the line of a diagnostic. Seven style rules adopted.
- **The command line and the three project shapes** (`design/reviews/tooling-2026-11-17.md`): 34 findings on Bun, Node and web, 11 serious (errors of `workspace.fa` ignored, `fa test <file>` running nothing, `@import` in a standalone file). Native and wasm combinations remain to verify.

Both are cut into small tasks in `design/todo.md`.

### Decisions of the lead (all in `design/decisions.md`)

Ownership: a function takes a parameter through `invalidates <parameter>`; a function value keeps what it reads in use while it is live; the stores of one literal or argument list take effect together; a pattern is a store; a compile-time constant is a fresh value; item types stay invariant; a detached call on a worker queues and releases the handle. Tooling: a mismatching Git tag is skipped with a warning; a declared target is never skipped silently; package cycles are refused. Diagnostics: the seven style rules; an unused `catch` binding doesn't warn; `W-LEX-1` retired. Values: the lengths of nested literals are known; wasm refuses workers until it has threads.

### Known defects of the trunk, found tonight (first items of `design/todo.md`)

- A write through a reference to a lookup result that is absent (`mutable use slot = values.get(7)` then `slot = 5`) is accepted: a crash natively, a write at address 0 on wasm.
- A module-level reference survives a call that grows its owner (a write into freed storage natively).
- The textual last-use rule moves a module-level array that a stored function still reads (`4 4` instead of `3 4` on Bun).
- A float inside a union is compared with IEEE equality natively, even as a set item or a map key.
- A rest object prints its fields in name order natively and in declaration order on Bun.

### What the night taught

- A deadline with "state at the stop" in the report works: every engineer delivered on time, with what remains written down.
- A review in a 60-minute time box is enough to find the defects that matter: each of the four found real ones in a branch whose suite was green.
- Read-only audits by one reviewer each are the cheapest work of the project: an hour, a ranked list.
- The reviewer who found a small defect is the fastest engineer to fix it. It breaks the separation of roles, so the integration validation must follow.
- A merge must be checked in both build configurations: a function duplicated by two branches was invisible with LLVM enabled.
- Eight engineers on six cores did less than four would have: the load made every validation three times longer and every timing meaningless.

### Next

[`design/lead/README.md`](lead/README.md) is the handover to the next architect; `/home/claude-dev/fa-lead/STATE.md` holds the queue. First: the quiet rerun of the checker measurement, the five defects above, then the ownership slices A1 and A2.

## 2026-11-25 — A second architect, a second verdict on the ownership branch, five soundness fixes landed

The owner named a second architect (Claude Fable 5.2) on 2026-11-25, on another machine (8 cores, 30 GB), with new rules: a task is about one hour of one engineer, two at most; Claude Opus 5.5 writes new code, GPT Sol 6.2 reviews it and reviews the fixes of a review too, Neon 4 works on performance; four design rules judge every change (small and fast; smart rather than brutal; 100% safe, no `unsafe` ever; readable, no abbreviations). The rules, the task board and the way engineers are launched are in [`lead/README.md`](lead/README.md) §0 and next to it in the lead's folder.

### The ownership branch: a second, independent verdict

A Fable 5.2 analyst read `refs/archive/feature/ownership` and the pages before opening the review of 2026-11-17, then compared ([`reviews/ownership-branch-verdict-2026-11-25.md`](reviews/ownership-branch-verdict-2026-11-25.md)). **Keep parts, leave the branch**: about 1,200 lines of code are worth porting (the event graph of the liveness, the category query, the `MEM004` report with its fix, `MEM005`); the provenance machine for closures (5,300 lines), the loan-based interpreter (5,000) and the converting copies (2,200) are left. Measured on the branch: `fa check` twice slower on plain code and cubic on a chain of calls (19.6 s against 0.29 s for 400 functions), and one aliasing program accepted. The 23 day-long slices are replaced by twelve tasks of one to two hours (M1 to M12), and the wrong moves of the trunk turned out to be one hole that needs no code of the branch.

### Landed on `main` (one integration, validated once with LLVM: 1,538 tests, 0 failed)

Each branch was reviewed, fixed, and its fixes reviewed again, before one integration (`d8d03f71`).

- **M1 — a value read by code that runs later is never moved**: escaping functions and lambdas, started blocks and calls with their arguments and receivers, `watch` and `derived` bodies, functions that read a module-level value. Sixty-six lines of source. The JavaScript targets printed `4 4` for `3 4` in a family of programs.
- **A write through a reference that may designate nothing is refused** (`REF022`): the fact is part of the reference's state (a lookup that may find nothing, `reuse … = none`, a function returning an optional reference), proven present by the ordinary narrowing, with no run-time check.
- **A module-level reference that can be invalidated is read only by the top-level code of its file** (`REF023`); namespace members and their aliases included. The verdict of a function body no longer depends on whether or where it is called.
- **The captured references of local functions** are invalidated inside the function's body, through recursion (direct, through lambdas and nested functions), and when the function is started; `start do` and `start f()` share one path, and a started block's effects on module-level values are effects of the function that starts it.
- **Floats inside unions as set items and map keys natively** (one comparison with a mode), with the cache of split objects versioned for it.

### What the reviews found

Ten reviews of first submissions, ten verdicts other than "land as is": every one found a critical or major defect in a branch whose suite passed (a fact lost when a reference is bound from another one; a recursive local function whose call to itself applied no effect; namespace members unchecked; a test that passed without the fix it guarded; a cache answering from stale data; a command that could truncate a source file). A read-only audit of 65 programs, done in six minutes before the work started, gave the task list of the reference checker. GPT Sol 6.2 is stopped by its provider's filter on reviews of reference and move safety: those go to Opus 5.5.

### Decisions of the lead (all in `decisions.md`)

Moves: a pinned value is in use until the end of its scope (the conservative form of the liveness rule); a sibling that writes the source is a later use; `copy` never converts item types (`CV005` stays); explicit copies land by severity (hint, migration with `fa check --fix`, error); the kept-parameter fact gets its own task. References: the three rules above; a detached start that captures a reference gets `CONC017` alone. Values: a pattern compares like `==`, so a `NaN` never matches; a `CStruct` cannot declare `destroy`. Process: no cache without a caller's measurement; a file-rewriting command writes in place through one descriptor with a backup.

### Found on the way, not fixed yet (first items of `todo.md`)

The "this function keeps this parameter" fact is declared and never computed (an escaping callback passed to a callee that stores it is accepted). Natively: `?.` through a reference that designates nothing reads through it; a `Map` or `Columnar` reference captured by a local function reads a wrong value; the lowering's own last-use test moves what the analyzer pinned (removed by M4). On JavaScript: a value imported from another file is stored without a copy; a nested function's temporaries shadow the outer ones. At compile time: a write through the iteration variable of `Bytes` is lost. Reactivity does not follow an element reached through an owner field or a `find`.

### Next

Batch B (the category query, the value-semantics corpus, the control-flow liveness, diagnostic fixes with `fa check --fix`), then M4 (the native lowering trusts the flag), `MEM005`, `MEM004` as a hint and the fixture migration; in parallel the defects above, soundness first. The performance track restarts with the installation of Goose and Valgrind on this machine and a quiet rerun of the checker measurement.

## 2026-11-25, morning — Second landing, and the architecture decided on evidence

### Landed on `main` (`26321ca4`, validated once with LLVM: 1,602 tests, 0 failed; website checks)

- **M3 — the last use is a control-flow property**: an event graph per body and one backward pass replace the walk-order rule; every node that can fail has an edge to its `catch`. The IR of the 26 benchmarks is byte-identical. Cost: 3 to 5% of check time on move-dense inputs (a follow-up).
- **M2 — a corpus of value semantics**: 12 owner types × 7 ways of reading the source later, generated, on every engine.
- **M5 — the ownership category of a type** as one query of the type store (no cache; `Unresolved` when a payload can't be trusted).
- **M6 — diagnostics carry fixes**, `fa check --fix` applies them (in place through one descriptor, with a backup), the editor offers them.
- **Natively, `?.` through a reference that designates nothing gives `none`** (the binding of the reference was the cause).

### The question of the size

The owner found the analyzer (93,000 lines) far too large and asked whether to refactor or rewrite. Two audits and two readings answered within three hours (`design/reviews/*-2026-11-25.md`): the size is mostly the language (13% located fat); the engines disagree because 18 decisions are written three times; Bun is fast through its data layout, not its scheduling; Goose is small mostly because its language is. The decisions are in `decisions.md` ("Architecture: designed replacement, resolved forms, and the data layout"): no whole rewrite; parts replaced from written designs behind the same facts; the engines read about fifty resolved forms adopted family by family under a ratchet; the data layout of a fast checker; the prelude in Fa.

### What the reviews keep teaching

Every first submission of the day (15 of 15) came back from review with a critical or major finding; several fix rounds introduced a new one (a crash from a kept bit placed in a type's identity; a file writer that could truncate a source). The reviewer that reruns the program suites with LLVM on an analyzer change finds what the engineer's run without LLVM cannot. Machine: `/tmp` is a 16 GB memory file system that reviewers' scratch builds fill; four building agents is the limit before the 20-second harness timeout fails unrelated programs.

## 2026-11-25, late morning — Third landing; designs before code

Landed on `main` (validated once with LLVM: 1,614 tests, 0 failed, 21 minutes on a quiet machine; website checks): **the compiler knows which parameters a function keeps** (every parameter that may carry a closure, a fact of the declaration; a closure given to a keeper escapes, detached tasks included); **one transfer for every stored value**, decided in `lower/copies.rs` and read by the JavaScript generator (imported values, `break` values, spreads, values read through optional chains); **the value of an assignment must not change or invalidate its target** (`REF013`), with the target's indices evaluated before the value natively and at compile time; **`MEM005`** (an error payload can't own a unique value).

Two working designs were written, reviewed twice each before any code, and adopted with their open points listed: [`resolved-forms.md`](resolved-forms.md) and [`analyzer-data-model.md`](analyzer-data-model.md). The reviews of the designs found three compile-time evaluation defects by running probes written from the notes.

Process changes of the morning: reviews go to GPT Sol 6.1 first (the owner's choice; Opus 5.5 takes over a review the provider's filter stops); each task runs as a chain (engineer, reviewer) and a wave reports once, under a deadline, to spare the lead's quota; no engineer builds while an integration validates.


## 2026-11-25, afternoon — Fourth landing; the instruments of the two designs

Landed on `main` (validated once with LLVM: 1,624 tests, 0 failed, 23 minutes; the boundary test; website checks): **generic constraints are checked wherever parameters are bound** (T1, T2: explicit lists, inference, methods, the written type of a callback's argument; the routes that cannot be checked yet are refused with `GN018`); **a function given as an argument counts for the rule of arguments that alias** (task 41: the module-level values a function uses, transitively, are one fact per function, computed once per file by a worklist and published in the interface; the first attempt walked the callee at each call and was 33 times slower on a call cycle); **the fields and items of a literal are stores the liveness decides** (the first slice of "the native lowering moves only where the analyzer says so", cut again after its first form was refused by review: the analyzer learns each case first, the backend's own rule is deleted last).

The first instruments of the two designs are in: **the boundary between the engines and the raw tree fires** (F1: `#[deprecated]` marks, `#[expect(deprecated, reason = "raw: …")]` on each reader, denied at the root of the three engines, proved by sources that must fail to compile); **the contract list** (F2: `engine-contract.txt`, a test that refuses an unlisted mark, a stale line, a slice adopted by one engine only); **the data model's three measurements** (Neon 4): at 2,000 files 1,710 trees are parsed twice; `value_origins` does 1.34 hash operations per node and becomes the first dense table, the three other walker maps stay hash maps; `Node` is 64 bytes, `View` 112, `Symbol` 60, `TypeEntry` 32; the parser reserves by token count and leaves 30 to 37% of its node vector unused. Two claims of the note did not survive the review and were withdrawn (a dense table is smaller; the unused room comes from doubling).

One number to act on: with five workers at 2,000 files the checker's peak memory is 458 to 507 MB on this machine, above the note's 448 MiB ceiling and at the edge of the 512 MB rule for every tool. It gets its own task (attribute first, then cut).

Skip lists after this landing: native 10, wasm 16, native-freestanding 78 (two programs that build a generic union inside generic code; float printing on freestanding); analyzer cases still pending: 71.

Running: a parameter the callee consumes moves by the analyzer's decision (E3c); the target of an assignment first, with its checks, on every engine (E7b, in two branches that land together); then the IR oracle as a script, the dump renderer and the table primitive.

## 2026-11-25, evening — Fifth landing; the day's lesson on rules written as lists of cases

Landed on `main` (validated once with LLVM: 1,631 tests, 0 failed; the boundary test; website checks): **a parameter its function consumes moves at its last use, by the analyzer's decision** (E3c: it is owned like a `let`, defined at the entry of its body's graph; a bare task moves like any value; a default value may read the parameters before it, not take one; the IR of the 26 benchmarks is byte-identical, since the native lowering still grants these moves itself); **the names the JavaScript generator invents cannot collide with the program's** (task 11: a nested function's temporaries are numbered after the outer ones, and every invented name starts with `$`); **the IR oracle as a script** (F3: `scripts/ir-oracle.sh`, four seconds with a built compiler, `--compare` names the first differing function); **the dump renderer of a `when`'s decision list** (F4).

Not landed, on purpose: the dense table primitive (K1) and its first client (K2). The measurement said no: `value_origins` as a dense table of 96-byte rows saves 2.3 to 3.0% of CPU at 2,000 files and costs 8 MB of peak memory out of 280; the engineer rolled it back by the task's own stop rule and the review confirmed. A count then showed where the cost is (one value is 54% of the entries, 16 to 20% are distinct per walk, 3.3 of 5.2 million lookups clone an 88-byte row): the value is being interned behind a `u32` per node (K3, running).

**Unsound acceptances of the trunk found today by reviews and by the lead's probes** (each has its program and its entry in `todo.md`): a compound assignment or `.=` on a missing map key (`NaN` in a `Map<String, Integer>` on Bun); a step of an assignment's target invalidated by a later step, and an argument passed by reference invalidated by a later argument (`show(rows[0], advance(rows))` reads freed memory natively); a unique owner moved while an alias or a started block still reads it; a destructured parameter the callee consumes; a generic function instantiated with a type that cannot be copied; a store of a branch's result (`let other = if flag { tasks } else { [] }`); a captured `Columnar` loop item bound in the wrong layout natively (fixed, lands next); a Fa function named like a private binding of the JavaScript runtime.

**The lesson.** The rule "the value of an assignment must not change its target" was written as a list of cases, and four review rounds each found a case outside it. It was replaced by one sentence with an oracle: a reference is held from where it is evaluated to where it is used, and an assignment gets the verdict of its twin written with `use` (the reference checker already answers the twins right). When two rounds each find a new case, the rule is the wrong shape: state the mechanism, give it a differential oracle, ask for the design before the code, and give it to the strongest engineer. Also: a chain now waits for an explicit closing line from an agent, because three reviews started on work whose engineer had only gone to wait for a test run; and five agents, reviews included, is this machine's limit.

## 2026-11-26, night — Sixth landing: an assignment computes its target first, and references are held until their use

Landed on `main` (validated once with LLVM on a quiet machine: 1,638 tests, 0 failed, after six fixture expectations written before the final rule were corrected and their four suites run again; the boundary test; website checks):

- **A reference is held from where it is evaluated to where it is used** (the store for the steps of an assignment's target, the call for an argument or a receiver, the template for its parts). It replaces the rule "the value of an assignment must not change its target", which was a list of cases: four review rounds each found one more. A held reference is a row of the table of `use`, created and invalidated by the same code, so `rows[0][advance(rows)] = 7` and `show(rows[0], advance(rows))` (which read freed memory natively) get the verdict of their twins written with `use`. One rule is stricter than the twin: between the evaluation and the use, nothing may assign a place the reference designates or goes through; the moment an engine loads a step's content is then not observable, and no engine has to agree with another on it. The lead first decided the opposite (a held step is a place whose content is loaded at its use), saw it cost a change in each engine within two hours, and reversed it.
- **An assignment evaluates and checks its target before its value on every engine** (E7b): JavaScript, the compile-time evaluator and the native lowering, where `=` and the compound assignments are one path. A step in the middle of a target is a read (a missing key fails as the read does and inserts nothing); natively a map step of a target gives its map stable entries.
- **A store consumes each reachable result of the expression it stores** (E3h: `let other = if flag { tasks } else { [] }` no longer leaves `tasks` usable).
- **The walker's value origins are interned, a `u32` per node** (K3): at 2,000 files with five workers the check is 5.8% faster and peaks at 435 MB instead of 472; the engineer and its reviewer had rolled it back on a gate the lead wrote around the wrong quantity.
- **Natively, a captured reference takes the layout of the place it designates** (task 12), and **the names of the JavaScript runtime cannot be taken by a program** (task 43).

Not landed: the generic-copy rule (E3g: its fact was derived by a second reading of the body and its review found six holes; re-cut so that the fact comes from the copy decisions the compiler already takes), the native top-level loop items (task 44: three findings), the table primitive.

**The machine.** With six agents building, a rebuild after touching one file of the analyzer took eight minutes, and a bench's build directory reached 51 GB (the disk filled once). Three building agents is the limit from now on, and the workspace's own build profile is measured before the next wave (task 46). The owner asked about Blaze (function-level rebuilds of Rust): not for a fleet of worktrees on 30 GB (6 to 8 GB per instance), and its ideas for Fa's own compiler reduce to five measurements (`reviews/reading-blaze-2026-11-26.md`).

## 2026-11-26, early morning — Seventh landing, the build made ten times faster, and a pause

Landed on `main` (validated once with LLVM: 1,640 tests, 0 failed, after the two program suites were run again alone, because the lead had let a copy and a build run beside the validation and 27 programs passed their 20-second limit; two programs of the generic-copy fixtures, right on Bun, join the native skip lists (natively a generic instance over a task crashes: a defect that predates the branch; `todo.md`); the boundary test; website checks):

- **A value that cannot be copied is taken only from a place its taker owns** (E3i): one function decides, from the resolved origins of each result, whether a store takes a fresh value, takes and consumes a whole owned place written as a name or a chain of fields, or is refused with the direct form or the owning removal in its message. The items of a literal are checked in written order; a module-level value is not a place a function owns.
- **A generic body that copies its type parameter refuses the types that cannot be copied** (E3g, second cut): the fact is collected from the copy decisions the compiler already takes, published in the interface, and checked where type parameters are bound; the last use of an owned generic local moves. The first cut derived the fact by reading the body again and its review found six holes.
- **An operand is stored when it is evaluated, or held until its operation runs** (the held references, part 2): the default for a child of an expression is "held", in the walker's `check`; the exceptions are the stores and the control-flow nodes, so a new kind of expression is sound before anyone thinks about it. `rows[0] == [advance(rows) + 1, 2, 3]` (a native crash) and a callee read from a collection that a later argument frees are refused. A type counts as "loaded when evaluated" only with a native run under the leak check that proves it: function values and optionals failed that test.
- **The workspace builds with line tables only** (task 46): a rebuild after an edit takes 2 to 3 seconds instead of 21 to 27.

**How the benches work from now on.** The eight permanent git worktrees are gone. A task gets a folder copied from a template that is kept at `main` and fully built (`/home/castor/benches/fa/template`): the copy has its own git repository and starts warm, because Cargo's fingerprints are relative to the workspace and a copy keeps the sources' dates (measured: 0 crates recompiled after a copy). The engineer commits there; the lead fetches the branch into its repository, merges it, and deletes the folder. The scripts are `bench-refresh.sh`, `bench-new.sh`, `bench-land.sh` and `bench-drop.sh` in the lead's folder. A copy-on-write file system would make the copy instant; on ext4 it takes seconds, and the owner judged that enough.

**The night in numbers.** Seven landings in twenty-four hours. Every first submission came back from review with a finding; the reviews and the lead's probes found more than twenty programs that the trunk accepted before the day began and that read freed memory, destroy a value twice or print differently on two engines; a little over half are closed, the others are tasks with their programs (`todo.md`). Three decisions of the lead were reversed within hours on evidence: a gate written around the wrong quantity (K3), the moment a held step's content is loaded, and what a store may take through a conditional target.

**Paused at the owner's request** after this landing. Nothing is running. What is open, in the order to take it up, is the "Next" section of the lead's board (`/home/castor/fa-lead/TASKS.md`): first the stores the compiler does not see (E3k: spreads, destructuring, built-ins that keep an argument, arguments of a started call), the compound assignment on a missing map key (E7c), the moved owner still read (E3e), the destructured consumed parameter (E3f), the captured reference parameter (45), the fix round of the native top-level loop items (44).

## 2026-12-01, evening — The test suite made faster: parallel harnesses, concurrent binaries, an object cache

The owner found that agents spend far too long running tests. Measured on `a10bc8c6`: `cargo test --workspace` took 1,881 s, because cargo runs the test binaries one after another and five of them made 1,650 s: the LLVM `programs` harness (666 s: 1,204 programs × 3 targets, all at O3, which costs 3.5 times O0), the inline-array matrix and the division boundaries (one compilation at a time), the multi-file cases of the command line (one `fa run` at a time), the command line's programs. Three landings, each reviewed by Sol 6.1 until "land as is":

- **The serial harnesses run a few cases at a time** (lead, `06a02e9e`): one helper shared with `#[path]`, `analyzer/tests/support/workers.rs` (`FA_LLVM_TEST_COMPILATIONS`, 4 by default, one limit per binary, a panicking case is one more failure); multi-file native cases 280 → 63 s, division boundaries 260 → 78 s. **The compile-time interpreter is built with `opt-level = 1`** in the dev profile: `division-boundaries-bigint.fa` analyzes in 0.3 s instead of 3.8 s (optimizing the dependencies alone changed nothing; a rebuild of the interpreter takes 8 s instead of 3).
- **`just test`** (`scripts/test-workspace.sh`, `41d7b7bc`): what `cargo test --workspace` runs, `FA_TEST_JOBS` binaries at once (3 by default, 6 for the lead alone), the longest first; three review rounds closed the ways it could lose a failure (a killed worker, colliding job names) or differ from cargo (selectors, loader paths).
- **An object cache for whole modules** (`65266c96`): the LLVM test harnesses reuse the object of a module whose bitcode, options and backend are unchanged; the backend is identified by a build-time fingerprint of `codegen-llvm/{src,shim,runtime}`, `build.rs` and `Cargo.lock`, which the per-unit and runtime caches now use too. The first review proved that keying by option values alone let a broken optimizer pass on a warm cache.

Together, on the final merge (`FA_TEST_JOBS=6 just test`, a machine loaded 10 to 33 by another project): 1,413 s right after a backend edit (cold cache; one known 20-second timeout of `js-million-copy.fa` on the web target, at load 24), **497 s** for the common case of an analyzer, JavaScript or tool change (warm cache): 1,652 passed, 0 failed, 9 ignored. Benchmarks need no release build to measure the speed of the programs: the debug and release compilers emit byte-identical binaries.

## 2026-12-01, night — Every store is seen (E3k), and a write that reads its entry reads the key (E7c)

The owner lifted the pause of 2026-11-26 and asked the lead to implement E3k, design first, then E7c, itself and without sub-agents, with one GPT Sol 6.1 reviewer for the code. Two branches, three review rounds, landed together (`integrate/h`).

- **E3k: whatever puts a value into a new owner is a store** (`decisions.md`, "E3k"). A spread (in a literal, or into a function's variadic parameter), a built-in that builds a new collection out of the items of its source (`from`, `filter`, `sort`, `reverse`, set algebra, `toArray`), the bindings of a `let` pattern and the rest of any pattern are checked as an explicit `copy` (`MEM003` for a unique value, and the generic fact for a type parameter); `Channel#send` keeps its argument like `push`; a function, a lambda, a started block or a reactive body takes nothing declared outside it; a `when` binding is borrowed. Each was accepted on the trunk and destroyed a resource twice natively or on Bun, awaited a task twice, or read a destroyed value. The oracle of every form is its twin written with `let`, `copy` or `push`.
- **E7c: the last step of `op=` and `.=` on a map reads the key**: `KeyNotFound` before the value is evaluated, the key never added (Bun stored `NaN`, native inserted a zero, `.=` crashed Bun). The engines already read the analyzer's flag; compile time now includes the flagged step in its checking read. A missing `mutates` is reported once, and the message proposes the `getOrInsert` idiom.
- **The reviews.** The first Sol reviewer was stopped twice by its provider's filter before writing its report, but its 21 programs found three accepted double destructions (a variadic spread, a loop pattern's rest, a take from a `when` binding) and two false refusals; one of those (`map(…).toArray()` of made items) turned out to protect a native defect, so the refusal stays. The second reviewer found two more false refusals of object spreads (private fields, an empty projection), fixed by reusing the literal's own `spread_source_fields`; its third round, and E7c, "land as is".
- **Left out, each with its programs in `todo.md`**: a kept task's borrows outliving their block (E3l: `let task = do { let owner = …; start measure(owner) }` is accepted; refusing the borrowed parameter in the callee was tried and dropped, as it contradicts the task-borrow design), a lambda in a later item of a literal (the cause is `snapshot_closure`), the native `map(…).toArray()` copy, a Bun spread temporary never destroyed, a variadic projection.
- **Housekeeping**: three integrated benches dropped (47 GB), merged branches deleted, the parked E3d branch archived (M4 did it), `validate-integration.sh` runs `just test` and the full tiers on request.

Validated once on `integrate/h` with LLVM (`FA_TEST_JOBS=6 just test`, 21 minutes, the machine loaded 12 to 15 by another project): 1,653 passed, 1 failed, 9 ignored; the failure, `test_watch_preserves_the_llvm_target_after_a_change`, is the watcher reading a file the test was still writing (`MOD005` on an empty `library/value.fa`), and passed three times alone; the full reference matrix, the boundary test, the check without LLVM, fmt, clippy (the known `global.rs:138` only) and the website passed. `main` fast-forwarded to `f3a00359`.

## 2026-12-02, morning — Wave I: engineers with their own reviewers; a move invalidates, a captured reference parameter is checked

The owner asked for up to three Opus 5.5 engineers in parallel, each running its own GPT Sol 6.1 reviewer until it passes (bugs, performance degradations, code smells), towards a functional, bug-free language (optimizations later), and for a Fable 5.2 architect on the questions the lead is not sure of. Protocol: `/home/castor/fa-lead/tasks/internal-review.md`.

- **E3e: a move invalidates the references into the value, and a value a later reader still reads can't move** (`decisions.md`, "E3e"). The consumption check now asks what the liveness answers: a read through a `use`, a field of an alias, a `when … as` binding, a reference parameter or a loop item after the move is `REF001`; a started block not yet awaited `REF013`; a live `watch`, `derived` or function reading it `MEM002`. Six review rounds (one false refusal of a sibling field closed in the last).
- **45: a captured reference parameter is checked where its function runs** (`decisions.md`, "Task 45"): one predicate, "does this name designate a reference", asked by the checks that listed symbol kinds; `when … as` bindings of values that aren't copied are references too. Nine rounds (two Sol reviewers stopped by their provider's filter; Opus took rounds 2 and 3).
- **Decided by Fable** (`/home/castor/fa-lead/reports/architect-wave-i.md`): what outlives its creation (an escaping closure, a detached task) holds a copy, never a reference, and writing a captured name is `REF021` (the write half is the next task, E11; `CONC017` already exempts copied values); an escaping closure owns no unique value (`MEM003`, in task 44).
- **The integration found what each branch alone could not**: 45's `when` binding places hid two of E3e's `MEM002` (fixed by `27318beb`, reviewed); the landing validation found a native-only case of 45 (listed with its reason: the native backend's local closures) and a formatter that needs two passes on one fixture line (`todo.md`). Engineers validated without the LLVM programs, as the brief allows; the lead's validation is where those show.

Validated once on `integrate/i` with LLVM (`FA_TEST_JOBS=6 just test`, full reference matrix, boundary, the check without LLVM, the website): 1,650 passed, the 4 failures above fixed and their binaries re-run green (formatter corpus, analyzer cases, the CLI programs of the fixture, the LLVM programs 6/6). `main` = `24ab6343`. Task 44 (native top-level loop items) is still running: its native backend trusts the analyzer's escape fact, which the architect made complete by one rule ("silence inherits", `reports/architect-wave-i-c9.md`).

## 2026-12-02, noon — Template parts and `is in` in written order (E9, E10)

- **E10**: Bun, Node and the web evaluated the collection of `is in` before the value; the generator now binds the value first when the two could affect each other (no golden changed), and compile time lost its own collection-first case for a set of flags.
- **E9**: a template part is converted to its text when it is evaluated, on every engine: the analyzer treats a template as a sequence of stores (`Operation::Stores`), native converts a part as it is evaluated only when a later part can run code (one helper for the three template paths), JavaScript formats earlier parts before a part moved out into statements. The reviews found a pre-existing hole of `+=` on a string writing a call's result straight into its target (a later part could read the half-built target or leave it half-appended after a failure), closed: streaming needs the other parts to run no code, never fail and read no derived value.
- Four Sol 6.1 rounds; IR of the 26 benchmarks identical. Follow-up found by the review: natively, a derived `String` passed to a function crashes (being fixed now).

Validated alone-ish on `integrate/j` (`FA_TEST_JOBS=4`, three engineers building, load 12–15): 1,655 passed, 0 failed; boundary, no-LLVM check, website green. `main` = `8dee1c4a`. Running: the closure-escape rule decided by Fable (task 44's branch, CE1–CE3), E3f's second part (one owner per part of a taken pattern), the native derived `String` and the JIT's awaited sum.

## 2026-12-02, afternoon — A derived value read as an argument, and two awaited tasks summed, natively (task 40)

- **A `derived` value is always read through its observer natively**: the backend treated a `derived` name as a stored variable and read a slot never written (a `String` passed to a function crashed). Arguments, fields, items, callbacks and local functions reading a `derived` of their function, and a kept `start do`, all read the observer now.
- **Task 40 was not the JIT's**: at -O0 the linked executable printed garbage too. A callback's environment reached the awaited function only inside the function value, so LLVM left it on a stack gone when the started tasks read it; its lifetime now ends with the coroutine.
- Four Sol 6.1 rounds (one regression of the branch caught: module-level derived values refused in detached tasks). IR of the 26 benchmarks identical.
- **Decided by the lead**: `use` of a `derived` value is an error (a `derived` value is computed when read, not a place; `language-reference.md`: `use` takes a place or a call that returns a reference); being implemented with the reactive captures task.

Validated on `integrate/k` (`FA_TEST_JOBS=4`, load 20–25 from three engineers): 1,656 passed; three trivial CLI cases hit the 20-second limit under that load and passed alone; boundary, no-LLVM check, website green. `main` = `d2f36fd5`.

## 2026-12-02, afternoon — A destructured parameter the callee consumes (E3f)

- The bindings of a consumed parameter's pattern are owned by the function from its entry and move at their last use; a borrowed parameter's bindings borrow; defaults and rests are checked as copies; a default can't take a binding (`MEM002`); no spurious `W-DECL-2`. `({ tasks }: Holder) => tasks` prints `[2]` on every engine (native printed `[0]`).
- **One owner per part at every failure point**: a taken pattern gives every incoming part its cleanup at its start, and a binding that takes a part takes its cleanup (compile-time bookkeeping only); bindings are made in source order for every pattern. The first cut's two-pass order (blocked after four rounds: failure paths in defaults, and `let` defaults out of source order natively) was replaced by a second engineer; net +71 non-test lines.
- **Decided by the lead** (`decisions.md`, "The lead's answers to E3f"): the destruction order is the reverse order of declaration (bindings, then unbound parts); bindings under a resource borrow; a default may read the bindings written before it in its pattern, as in JavaScript (follow-up). Landed with its last round at `fix` on a pre-existing `E-DECL-1` only, recorded.

Validated on `integrate/l` (`FA_TEST_JOBS=4`, two engineers building): 1,658 passed, 0 failed; boundary, no-LLVM check, website green. `main` = `0c87e6fe`.

## 2026-12-02, evening — Reactive values captured natively; `use` of a `derived` value refused

- **One cell per `state` value of a function, natively**: `{ value, source }`; a callback, a kept `start do` and an observer capture its address, so a write from any of them notifies (`Capture::Source` deleted). Before, a `start do` writing a `state` failed LLVM's verifier, and a callback's write ran no `watch` and left a `derived` stale. Copies (escaping function values, detached tasks) are cells with an empty source.
- **`use`, `mutable use` and `reuse` of a `derived` value are `REF004`** (decided by the lead: a `derived` value is computed when read, not a place); each message proposes a `let` or `mutable` that compiles.
- Review by Opus 5.5 (both Sol 6.1 reviewers stopped by their provider's filter before writing), two rounds. Found on the way and recorded: a write through a `use` alias of a `state` notifies nothing on every engine, `reactivity.fa` fails LLVM's verifier, the JavaScript entry function of a dashed file name, a cascading `REF014` (next task).

Validated on `integrate/m`: 1,658 passed, 0 failed; boundary, no-LLVM check, website green. `main` = `76b0dfac`.

## 2026-12-02, evening — The ownership of a call's arguments

- **One owner given twice to one call is refused**: `both(tasks, tasks)` with consuming parameters (native crashed) is `MEM002`, through fields, aliases and variadic items; copyable values and disjoint fields stay accepted.
- **The callee owns every consumed argument before any default runs**, natively and in JavaScript: a failing default drops each later argument exactly once (Bun never destroyed it, native leaked it).
- **A default reads the bindings written before it in its pattern** (decided by the lead with E3f), and an unused binding of a borrowed parameter's pattern is `W-DECL-2` again.
- Three Sol 6.1 rounds (round 2 found two regressions of round 1's fix: an optional method's receiver consumed, a nested receiver widened). Four pre-existing native defects recorded in `todo.md` (variadic task-holding values, a defaulted resource parameter moved out, an optional resource parameter destroyed late, a `try` in a pattern default).

Validated on `integrate/n` (`FA_TEST_JOBS=4`, load 18–24): 1,657 passed; `js-million-copy.fa` on web hit its 20-second limit and passed alone in 6 s; boundary, no-LLVM check, website green. `main` = `eee12276`.

## 2026-12-02, evening — Reactivity, second round

- **A write through a `use` alias of a `state` value notifies**, on every engine: reads through an alias are tracked; a direct write, a callback, a field of a `state` record, `reuse`, and a callee writing its parameter through an alias (the caller runs the pending `watch` blocks after the call). A reference to an element still notifies nothing, as before (recorded).
- **`reactivity.fa` runs natively** (a string key of a reactive map entry was passed by value to a hash taking a pointer; the program had been kept off the native targets by a `-- pending` inside a comment).
- **The JavaScript entry function of a dashed file name** is an identifier (`$async$tasks`); **a refused reference cascades no more** (`REF014` after `REF004`).
- Two Sol 6.1 rounds (round 1: an element reference notified its whole collection, reverted to the base behavior).

Validated on `integrate/o`: 1,658 passed, 0 failed; boundary, no-LLVM check, website green. `main` = `d08b40e8`. The owner asked for a stop on 2026-12-03 at 10:00, repository clean and resumable.

## 2026-12-02, evening — A kept task's borrows can't outlive their block (E3l)

- **`CONC018`**: a task value can't leave the scope of what it uses: a block's value, a loop's `break` value, a `return`, or a store into something that lives longer (top-level code included). `let task = do { let owner = …; start measure(owner) }` is refused (the resource was destroyed before the task read it).
- **The result of a call borrows what its returned task uses**: one fact per function (`Parameter::borrowed`), published in the interface and covered by its hash, settled as a least fixpoint over recursion; a call holds those arguments as a `start` written there would, so `spawn(scores)` then `scores.push(4)` is `REF013`. Numbers and values sent to a worker are copied at the start and never limit where the task goes.
- Five Sol 6.1 rounds (one design, four implementation). Landed with one open major, a false refusal consistent with `main`'s rule for a function's value (a call's result is assumed to hold every task of its arguments: `replace(start upload(values))` as a block's value), recorded. Size: analyzer net +398, above the task's estimate (review fixes; no existing scope-exit check to reuse): a simplification review is in `todo.md`'s queue.

Validated on `integrate/p`: 1,659 passed, 0 failed; boundary, no-LLVM check, website green. `main` = `df8da87d`.

## 2026-12-02, night — Top-level loop items natively, and a closure borrows only by a proof over closed forms (task 44, CE1–CE4)

- **The task**: a closure created in a top-level block captures that block's names like a function's locals, in the analyzer and natively (a function in a top-level loop body read the item as zeros). Fixed on the way, all pre-existing: nested closures checked for `MEM004`/`REF021`; an escaping closure owns no unique value (`MEM003`, decided by Fable); a copied `Columnar` row read in its layout; a parenthesized lambda called at once borrows; a local function calling a capturing one compiles natively; a copying local function's environment is built once where it is created (the page: captures taken when created) and no longer leaks per call.
- **How a closure decides to borrow** (decided by Fable, `/home/castor/fa-lead/reports/architect-closure-escape.md`): after fifteen review rounds of a provenance that kept missing flows (each a borrowed frame read after it died), the rule was inverted: a closure borrows only when every use is a direct use (the callee of a call, or an argument through parentheses, `try`, a name or a `do` value, bound to a parameter that is only called); everything else copies and is checked where it is created; built-in callbacks are marked where their signature is built (22 of 23; `submit` keeps). Sound by construction: a miss costs a false refusal, never a wrong result. The provenance completions were then deleted (analyzer net −257), after the first-walk ordering they had hidden was fixed.
- Seventeen review rounds over five engineers; two Fable architect decisions. One narrowing accepted at the landing (a renamed function keeping a `derived` value is refused natively; the general fix is queued).

Validated on `integrate/q` (`FA_TEST_JOBS=4`, full reference matrix): 1,661 passed, 0 failed; boundary, no-LLVM check, website green. `main` = `d131acc5`.

## 2026-12-02, night — Tasks and resources in variadics, iterators and generic instances, natively

- **A variadic parameter owns or borrows its items as its parameter does** (the array was dropped by the caller and by the callee: tasks segfaulted, resources were destroyed twice); a later argument that throws no longer leaks the half-built array.
- **`toArray` takes what an iterator's `map` made** instead of copying it; a `for` loop over such a chain no longer prints `drop 0` or destroys twice. Lifting E3k's `MEM003` there was withdrawn: the JavaScript targets never destroy resources made by iterator chains (recorded).
- **A generic instance's drop flags follow the instance's type**, and a caller gives an argument away only when the callee owns the parameter. Six native skip entries pass now and left the lists.
- Three Sol 6.1 rounds. The `Map` literal holding a task already ran natively (stale entry). Recorded: a borrowed resource converted to a union parameter destroyed twice, a callback lent a task dropping it natively (next task, with the lead's decision that a lending built-in gives its callback a borrowed parameter).

Validated on `integrate/r` (`FA_TEST_JOBS=4`, full reference matrix): every failure was a 20-second (or 1-second) limit while the template was rebuilt beside it (load 18); each failed case passed alone; boundary, no-LLVM check, website green. `main` = `dfdd9d9e`.

## 2026-12-03, just after midnight — A task cancelled by code that may run before its `await`

- **A cancel by delayed code makes the `await` fallible**: a `watch` or `derived` body, a lambda, a local function or a started block that cancels a task it doesn't own counts wherever it may run (created, called, given or stored), module-level tasks included; `await task catch _error => -1` prints `-1` on every engine (native segfaulted, the analyzer said the expression couldn't fail). A function named only inside `Type<…>` cancels nothing.
- Item 2 of that task (a `try` in a pattern's default) was reverted after four rounds (moving the pattern after the signature hid its bindings from later annotations) and is being redone with the decided design. Seven Sol 6.1 rounds in all.
- **At the integration**, one shape of the branch's case (a local function capturing a task, stored as a value) had become `MEM003` under task 44's rule; it was dropped from the runnable case (the refusal is covered). The `fa test` 1-second timeout test failed under load and passed alone.

Validated on `integrate/s` (`FA_TEST_JOBS=4`): the failures were that one case on every engine and the load timeout; the affected binaries re-run green (analyzer cases, CLI programs, LLVM programs, testing); boundary, no-LLVM check, website green. `main` = `39b8cdf9`.

## 2026-12-03, night — Borrowed arguments stay borrowed, natively

- **A built-in lends its items to a callback** (decided by the lead): the callback's parameter borrows, so a lent task or resource is no longer dropped natively (a segmentation fault after `tasks.some(…)`, a deadlock in `map(…).filter(…)`); storing, returning or giving away a lent item is `MEM002`, a named function that takes ownership of its parameter there `E-TYPE-1`. No existing program consumed a lent item.
- **A borrowed argument converted to a union is boxed on the caller's stack without a copy** (direct calls, variadics, function values sync and async, callback items), so its owner destroys it once (it was destroyed twice natively). Started calls are excluded and keep a known defect (next task).
- Four rounds over three Sol 6.1 reviewers (the filter stopped two); the last round's only finding was pre-existing (JavaScript `deleteWhere` never destroys removed resources), recorded.

Validated on `integrate/t` (`FA_TEST_JOBS=4`, full reference matrix): every step green. `main` = `5ab58d99`.

## 2026-12-03, night — An iterator never leaves its frame (`CL030`); a `try` in a pattern's default is its function's

- **`CL030` is a fact of the inferred type at every store, capture and generic instantiation**: an iterator (or a value holding one) stored outside the function that made it, captured by an escaping closure, or given to a generic parameter whose body stores or copies it (across files too) is refused; it was accepted when the written type didn't say "iterator", and Bun read a resource after its `drop`. "This type holds an iterator" is one walk and one flag computed once; four constructors it misses (`CArray`, `Task` results, `Pointer`, `CStruct`) are the next task.
- **A `try` in a parameter pattern's default is the function's effect**, with the pattern kept where it was (only its defaults are checked later, names declared after them hidden), as decided after the first attempt was reverted.
- Six Sol 6.1 rounds (performance and coverage findings: quadratic walks, union payloads, spreads in payloads), all fixed or recorded.

Validated on `integrate/u`: 1,660 passed, 0 failed; boundary, no-LLVM check, website green.

## 2026-12-03, night — Writing a captured name is `REF021`; `MEM004` asks the capture question of `CONC017` (E11)

- **Decided by Fable** (2026-12-02): what outlives its creation (an escaping closure, a detached task) holds a copy taken at its creation, never a reference. Inside such code, every write of storage declared outside it is `REF021`: a direct write, through a captured loop item, `use` or reference parameter, through a reference made from one (joined, projected, into module storage; the mark follows the flow: `reuse` replaces it, joins merge it), a mutating call, a local function called from the closure. Before, `start do { value += 100 }` over a loop item was accepted and the write lost on Bun and native.
- **`MEM004` asks `captures_reference`** (reference and not `is_loaded`), as `CONC017` does: an escaping closure capturing an Integer loop item, `use` or reference parameter copies it and is accepted. 24 analyzer cases and 5 repros moved to an `Array<Integer>` element, counts per file unchanged; the reference matrix's oracle was corrected to the decision.
- Six Sol 6.1 rounds, then a merge of `main` whose code conflicts (closure effects: replay of writes beside the cancels of the effects task) were resolved by a second engineer and reviewed.

Validated on `integrate/v` (full reference matrix): 1,661 passed, 0 failed; boundary, no-LLVM check, website green.

## 2026-12-03, night — A started call's union box and `reduce`'s task accumulator, natively

- **A started call lends a union argument as an awaited call does**: before its first pause the task copies the box (never the value inside) into memory it owns and frees it when it ends; the owner still destroys the value once (native read a freed box and destroyed the resource once more). Direct starts and starts through a function value; parameters with a default too.
- **`reduce` hands its accumulator to a callback that owns it** (arrays, sets, maps, iterators), including when the callback fails; a throwing callback no longer destroys an unset result (`drop 0`, pre-existing).
- Three Sol 6.1 rounds. Size 183 net non-test lines, above the estimate (a soundness fix). At the landing, the new fixture was written in the formatter's fixed point (the known two-pass bug). Recorded: a started task reading a variadic argument (being fixed), a task inside a union argument refused natively, JavaScript `reduce` resource cleanup.

Validated on `integrate/w` (full reference matrix): every step green but the formatter corpus (the fixture, fixed) and four CLI programs at their 20-second limit under load (each passed alone).

## 2026-12-03, night — The iterator flag over every type; a missing field's default refused; the formatter's fixed point

- **"This type holds an iterator" reads one list of what a type holds** (`TypeStore::held_parts`): task results, pointer targets and `CArray` items included; a `Task<T>` holds what `T` holds; an iterator is never C-representable, so a `Pointer`, `CArray` or generic `CStruct` holding one is `FFI009` (decided by the lead); a `start do` returning an iterator is `CL030`.
- **A default for a field the parameter's type doesn't have is `E-DST-3`** in a parameter's pattern (decided by the lead: the default would always apply; TypeScript refuses destructuring a missing property): it closes every effect of such a default, not only a `try`. Three fixtures used the form and were corrected to test the same rule.
- **`fa format` reaches its fixed point in one pass** on the long chained calls and record arguments that needed two (the two fixtures written in the fixed point by the lead stay valid).
- Three Sol 6.1 rounds (a started block returning an iterator, generic C types, a 720-pointer chain checked in 15 s, now linear).

Validated on `integrate/x`: 1,662 passed, 0 failed; boundary, no-LLVM check, website green.

## 2026-12-03, early morning — A started task owns its borrowed variadic array, natively

- A task started natively keeps its own copy of a variadic argument it borrows: at its start it copies the array (the items' bits only) and the box block of each union item, and frees both when it ends; the values stay with their owners and are destroyed once (it read the array after the starting statement freed it: a crash natively, garbage on wasm). The previous task's mechanism, extended; a variadic the callee owns, an awaited call and a detached start are unchanged.
- Two Sol 6.1 rounds. Recorded: starting through a function value with a variadic parameter is refused natively; a kept start refuses a spread of a named array (`CONC018`); a detached task given a temporary resource in its variadic is destroyed twice natively.

Validated on `integrate/y` (full reference matrix): 1,663 passed, 0 failed; boundary, no-LLVM check, website green.

## 2026-12-03, morning — A literal or static pattern compares like `==` on every engine (E4); wave I stops

- **One mechanism**: `lower::when::type_literal` gives the value of a literal type, and the shared `decision_list` turns every literal-typed pattern into an `Equals` test with the engine's own `==` (a Float32 literal rounded as `==` rounds it), the same function for `is` and for aliases of literal alternatives. A static `NaN` never matches (`constant-pattern.fa` prints `3 3 2 2` everywhere, at compile time too); a `NaN` pattern covers no value in a `when`'s exhaustiveness. The defect was wider: a static `String`, `Integer` or `Boolean` pattern matched every value of its type at compile time and on Bun, and natively never inside a union.
- Three Sol 6.1 rounds (a JavaScript regression on mixed Number/BigInt unions caught and fixed); the last round's only finding was pre-existing (`0.0` covering `-0.0` in exhaustiveness), recorded.

**Wave I in numbers** (2026-12-02 03:30 → 2026-12-03 06:00, at the owner's request: up to three Opus 5.5 engineers, each with its own GPT Sol 6.1 reviewer until it passes; a Fable 5.2 architect for the questions the lead was not sure of): twenty landings, each validated once; three architect decisions (captured references are copies; an escaping closure owns no unique value; a closure borrows only by a positive proof over closed forms); about 120 review rounds. The final validation of `integrate/z`, alone on the machine with every tier (full reference matrix, full string differential): 1,664 passed, 0 failed; boundary, no-LLVM check, website green. The resume point and the next tasks are at the top of `/home/castor/fa-lead/STATE.md` and `TASKS.md`.

## 2026-12-03, afternoon — Components and renderers: the design record and the specification

- **The design of user interfaces is written down** (`design/components.md`), from two days of discussion with the owner: a component is an instantiable scope without `self`, `property`, `mount`, `- item`; typed primitives implemented in the platform's language by a file next to them; no binding of JavaScript code in the language; the renderers in order (the DOM, the system's webview on the five platforms, then a drawn renderer on SDL3, Impeller, Taffy and AccessKit); what Exact does and what to take from it; the open questions.
- **The specification** is `documentation/advanced/components.md`, with a section of the reference; nothing is implemented, and the page marks what is still open.
- **` ```fa planned `** marks the code of a feature that is specified but not implemented yet (decided by the lead): the tests skip it, the website colors it.
- The fifth base decision of 2026-12-02 (primitives written in Fa, connected with `provide`) is revised; `todo.md` has the new order of the work.

## 2026-12-03, evening — Components: the four open points of the page are specified

- At the owner's request, decided by the lead and written in `documentation/advanced/components.md`: an element is a value (its component's name as its type, `Element` for any), children are an `Array` of elements placed with `- item` and `- ...list`, a `mutable property` writes a place of the parent, and the contract of a primitive is complete (`create`, one function per property, `insert`, `remove`, an optional `destroy`, the types that cross, `wasm` and `native`).
- Two rules came with them, both validated by the owner: `render` holds one expression, and a `for` of a tree follows the identity its collection gives its items (no key in the loop; `keyedBy` gives the `(key, value)` pairs that keep the rows of an `Array` by key, the owner's idea).
- Still open, first: how an application starts (`design/components.md` §8).

## 2026-12-06 — Written fingerprint API (O3)

- Ported the isolated `5259a8b8` fingerprint API: recursive method selections are canonicalized, while written origins retain their positions. Existing stable hashes and cache keys are unchanged; O14/O19 remain the first planned consumers.
- Four unit tests cover permutations, phantom arguments, selected destructors, nested origins and remapping across type stores. The LLVM-enabled workspace suite passes (1,665 tests); all 26 IR oracle outputs are byte-identical to the base.

## 2026-12-06, night — Wave J: the branch triage, then seven landings

- **Every unmerged branch was triaged before new development** (owner, 2026-12-03): eight GPT-6 Astra engineers and one Gemini 4 Neon performance engineer analyzed one branch each against today's `main` (reports in the lead's `reports/triage-*.md`). Decisions: `perf/strings` and `pending/native-split-streams` deleted (their fixes were already on `main`; the split-stream optimization regressed `words` without an SSE2 mask that hid it; three small C idioms noted in `todo.md` §4); `tooling/dev-loop` reduced to the loaded-LLVM identity of B2; O3 of `wip/analyzer-with` landed; the five other WIP snapshots kept as references for their `todo.md` items (O16, O19, O35–O37 added or refined). `origin` now has only `main`; the nine branches are `refs/archive/<name>`, and `my-validation` and `new-documentation` were deleted.
- **Landed on `integrate/j`** (each with its own Sol 6.1 reviewer, all passing in round 1): the written fingerprint API (O3); `MEM003` for `Pointer.read`/`toArray` of a unique value (natively `destroy` ran twice) and for a `WorkerPool` state that can't be copied (`destroy` ran three times for two workers); `MEM004` for a captured reference into a local record's field (JavaScript and native disagreed; option C set aside, its reason in `decisions.md`); compile time takes a copying local function's captures at its declaration, `Map.map` keeps its keys and `Set.map` gives an array; natively a `watch` refers to a unique value instead of copying it, and a detached start takes its variadic and by-value arguments at the call (two double destructions); a callback's arity comes from the analysis in generic instances (wasm -O0 traps).
- The reviews found pre-existing defects, all recorded with programs: a detached start reading freed storage through a defaulted parameter (critical), detached by-pointer and union arguments destroyed twice, a generic `Columnar` reference parameter read as `0` natively, a returned `when`-arm closure losing its capture, the compile-time alias case.

Validated on `integrate/j` with five engineers running (full reference matrix): 1,667 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green.

## 2026-12-06, early morning — Wave J continues: seven more landings (`integrate/k`)

- **Reactivity**: a `state` field written through a `use` notifies its readers on every engine (`declared_chain`), and a `watch` writing a field it reads through a reference is `REA003`; natively a top-level `watch` reading a top-level `use` no longer reads `-0`.
- **Natively, a detached task owns every argument it is given** (defaulted, by-pointer, union and receiver parameters, by one mechanism with the variadic case): a read of freed storage (crash at -O0) and three double destructions gone; 78 leak-checked configurations in review.
- **Effects of function types**: field paths (`mutates out.text`), coverage by prefix, matched by position; a failed fit names the missing effect.
- **JavaScript destroys** what `deleteWhere` removes and each accumulator `reduce` replaces; **`reduce` consumes its initial value** (decided by the lead: a borrowed resource can't be returned as owned). Landed after eight review rounds with one sound false refusal recorded; the general rule (a lambda argument's captures checked after the call's consumed arguments) is its own task.
- **`every` and `some`** of a set or a map stop at the deciding entry natively (`entries_until`; `find` too).
- **The `Compare` form** (resolved forms §7.3, tasks 7–9, slice 9a): a comparison chain evaluates each operand once at compile time; JavaScript and LLVM read the form, IR byte-identical.
- **Documentation**: the five native implementation notes of November are in the `:::implementation` sections, checked against today's code; the archived file is gone.
- Reviews and tasks found more pre-existing defects, all recorded; the task-borrow checker has several critical acceptances with one root (it follows only `Task`-typed values), queued for a design.

Validated on `integrate/k` with five engineers running (full reference matrix): 1,669 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green.

## 2026-12-06, morning — Wave J: four more landings (`integrate/l`) and the task-borrow design

- **False refusals of task borrows**: a spread given to a kept task is judged by its source; a call's result no longer holds every task among its arguments, a `Task` parameter that its function only awaits or cancels ends in the call (`Parameter::ends_in_call`). Four review rounds (two Sol reviewers stopped by the provider's filter, Opus reviewers took over).
- **A stored lambda's effects are checked against its function type** (a parameter that keeps it, a field, a collection, a return): an undeclared mutation is `E-TYPE-1`, and a call through the stored value invalidates references held across it.
- **Natively, a reference captured in a generic instance finds its owner** (`enclosing_function`): a `Columnar` row read as `0` is gone.
- **`FFI015`**: a `CStruct` can't declare `destroy` (C copies it freely); a Fa type owning the C value is the resource.
- **The task-borrow checker gets one design** (decided by Fable, `design/decisions.md`): six critical acceptances and eight more forms share two errors (ends taken from a may-set; sources filtered by the `Task` type); a borrow now belongs to the task and lives as long as the value holding it. Six ordered tasks; the first two run.

Validated on `integrate/l` (full reference matrix): 1,670 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green.

## 2026-12-06, morning — Wave J: `integrate/m` and the first cleanup audit

- **A lambda argument's captures are checked after the call's consumed arguments** (one mechanism for functions, methods, function values, `start` and `reduce`; the `reduce`-specific check is deleted): a lambda reading what another argument took is `MEM002`.
- **JavaScript destroys what iterator chains, `for` loops and a failed `map` leave**, at native's moments; `toArray` of a `map`'s values is no longer refused. Landed after a bounded fifth review round; the classification "new temporary or borrowed" it and js-destroy-replaced do in the generator is queued as an analyzer fact.
- **Natively, a named local generic function keeps the bindings of the instance around it** (bound and keyed as lambdas are): wrong rows and refusals gone, IR byte-identical.
- **The first cleanup audit** (Fable): 15 stale todo entries removed after running their programs, living records pointed at today's paths, base builds and review outputs moved from `/tmp` to the disk. Its measurements: the disk is the bottleneck (a bench copy took 13–22 minutes), the LLVM programs binary is 60–70% of a validation because any backend edit empties the object cache, and most validation failures of the night were constant time limits under load. Proposals D1–D3 are running as tasks; D0 (one copy at a time, test scratch dropped from the template) is in the lead's scripts.

Validated on `integrate/m` (full reference matrix): 1,670 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green.

## 2026-12-06, morning — Wave J ends: `integrate/n` (six landings)

- **Task borrows, three of the six tasks of Fable's design**: `await` and `cancel()` end only the tasks their operand certainly gives (`may_carry_task`, `certain_tasks`; a task held in a `Mutex` counted); a borrow has a holder and ends with the scope of what holds it (a task stored outside its block keeps its borrows); a detached `start` moves each argument by the store's rule (a unique field moves out of its owner, a later read is `MEM002`). Next: every-holder, call-outputs, module-effects.
- **A borrowed lambda's effects on its own parameters become effects of the call** (decided by the lead from "Functions as parameters"), on every argument the parameter could designate, structurally: a reference held across the call is invalidated.
- **The development loop** (cleanup audit D1–D3): the whole-module object cache is keyed by the emission code and by the LLVM library actually loaded (B2 closed): after a `lower/` edit the LLVM programs binary took 233 s instead of 1,500 s; the harnesses' time limits follow the load (the CLI programs passed at load 52), and `-p <crate>` builds share the workspace's features (a focused build compiles nothing after a workspace build).
- **Wave J in numbers** (2026-12-03 22:30 → 2026-12-06 09:45): nine branches triaged (one kept as O3, the rest archived under `refs/archive/`), 28 landings in five validated integrations (`j` 7, `k` 7, `l` 4, `m` 4, `n` 6), three architects' rounds (task borrows; the first cleanup audit), one owner's decision per question asked. The reviews and tasks found and recorded dozens of pre-existing defects; the unsound acceptances left are at the head of `design/todo.md` §0.

Validated on `integrate/n` alone on the machine (full reference matrix): 1,673 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green; 13 minutes (41–44 before the object-cache key).

## 2026-12-09, afternoon — Wave K: `integrate/o` (seven landings)

- The owner allowed up to nine agents at once, Opus and Fable in fast mode, for fourteen hours (a `claudefast` Paseo provider); Codex at 79% of its quota, so this wave's reviewers are Fable 5.2. Eight engineers started at 10:05 in disjoint areas, a ninth at 10:35, each finished bench reused for the next task.
- **Task borrows, every holder** (Fable's design, task 3 of 6): every value whose type may carry a task holds its borrows; a task returned in a collection over a parameter, a block's value holding a task over a dying local, a `Mutex<Task>` result are refused; `storedInBlock` accepted.
- **Effects** reach every value given to a variadic parameter, and a borrowed lambda's undeclared effects reach the module values its callee uses; on the way, `module_values_used` no longer misses the functions checked after its first use (a call at the top of a file could hide `REF013`). Its recursion holes and cost went to an architect (final sets per recursion group, obligations, one new rule), running as module-values-final.
- **Native**: `find` takes the value it found (destroyed once; JavaScript destroys the refused ones at their round; `find` over an array of resources is `MEM003`); a `derived` in a kept started block verifies; a `CArray` of owning items is dropped once and its loops run over its storage; a capturing local generic function used as a value carries its environment.
- **JavaScript** destroys what a detached task took when the task ends, once.
- **Tooling**: the diagnostic registry is the Rust tables (the script read archived briefs; a test checks every documented code), `just test -p` selects, zero clippy warnings (validations now deny them), the dependency tests clean their folders.
- **Lessons**: a test binary built in the template kept the template's `CARGO_MANIFEST_DIR` (fixtures read from the template; `bench-new.sh` now touches those files); the owner's rule that review rounds must not grow a branch (three landings were 2–3× their limit) is in `AGENTS.md` and the role files.

Validated on `integrate/o` in a spare bench while merges continued (full reference matrix): 1,672 passed, 2 failed under load 46 and passed alone (`async-tasks.fa` timer order on web; `capture_graphs` 1.08 s against a constant 1 s), 9 ignored; boundary, no-LLVM check, website green.

## 2026-12-09, afternoon — Wave K: `integrate/p` (five landings)

- **Reactivity (X1, decision C of the architect)**: a `watch` or `derived` body starts with the facts of the values it copies only, and a flush point (a statement writing a reactive place or declaring a `watch`, an `await`) drops the facts of reactive places in any code: an index accepted from a stale fact read a cleared slot natively. F1 (an `await` flushes at any depth, a task's end flushes) went through four review rounds, each finding a new interaction of a block running inside a task (a block cancelling its own task crashes natively): parked, architect asked.
- **References**: a change of an owner invalidates the references below a narrowed optional field, and a parameter typed by a union member no longer hides its fields; the owner's new rule on review size took the branch from +44/−19 back to +4/−1.
- **Native**: a narrowed optional local moved out is destroyed once; the engines agree on iterators (`firstValues(0)` reads nothing, a second use of an iterator local is `MEM002`, `find` over optional made values runs).
- **C never sees a `CArray` whose items own storage** (`FFI009`, decided by the lead).
- Three architects' answers recorded: module values read only when final (obligations per recursion group, rule `EFF021`), a flush point as a call of the file's `watch` blocks for references (conditional `REF001` at the end of the walk), and the F1 question.

Validated on `integrate/p` in the spare bench (full reference matrix): 1,672 passed, 2 failed under load 54 and passed alone on CPU 7 (`capture_graphs` 1.08 s against a constant 1 s; `both_levels` wasm, a "task kept the thread" warning), 9 ignored; boundary, no-LLVM check, website green.

## 2026-12-09, late afternoon — Wave K: `integrate/q` (six landings)

- **JavaScript reads one analyzer fact for temporaries** (net −8 lines): whether an operand is a temporary of its statement is published once; the generator's syntactic lists are gone and Bun destroys temporaries at native's moments (`?.` bases, `when` subjects, `reduce`, a `map` of every collection).
- **Task borrows, call outputs** (Fable's task 4): a task given to a call goes where the call's outputs go (function values, callbacks that start tasks, iterators, captures leaving a function are `CONC018`).
- **Module values read only when final** (the architect's design): a recursion group gets one set when every function it reaches is analyzed; a call into the caller's own unfinished group is checked at the end of the walk; a lambda with undeclared effects inside a recursion group that uses a module value is `EFF021`. Sent back once under the size rule: net +194 → +91, and faster than before on large files.
- **References**: a generic callee's change invalidates a reference below a field typed by a type parameter (the sound default).
- **Native**: a generic function value given as a generic type of another class gets adapters; a started block carries what its local functions capture; the program's end no longer disposes `watch` blocks it already freed (`subscriptions[0].stop()` crashed).
- Lead: todo entries are merged as lists against their base (`merge-list.py`), after a "HEAD plus branch" resolution brought back two fixed entries.

Validated on `integrate/q` in the spare bench (full reference matrix): 1,674 passed, 1 failed under load and passed alone (`async-tasks.fa` timer order on Bun, the third time today), 9 ignored; boundary, no-LLVM check, website green.

## 2026-12-09, evening — Wave K: `integrate/r` (six landings and the second cleanup audit)

- **Slimming after the owner's rule** (review rounds must not grow a branch): reactive-observer-facts rewritten from +167 to +100 net lines (one classification of places, one drop, one nesting test; byte-identical verdicts over 3,727 files) and js-detached-arguments from +187 to +119 (one take per argument, one parameter lookup; the generated JavaScript of 2,649 programs identical).
- **Native**: a moved union member or recursive edge is destroyed once; changing values through a variadic parameter is refused natively (the checker rule that only the items' contents may change is decided and queued); a function value given as a function type of another representation goes through one adapter lowered as an ordinary function (net +33; the hand-written adapter deleted).
- **Task borrows, module effects** (the last of Fable's six tasks): a returned task changes its factory's module values; a `for` variable holds only its iterable's tasks.
- **The second cleanup audit** (Fable, records and two dead files): the engineers' gate leaves the LLVM programs to the batch's validation above four agents (G1, adopted); a new bench compiles nothing and the last load-dependent tests got load-proof limits (G2, G3, landed on `integrate/s`); the disk is the bottleneck (G4, for the owner).

Validated on `integrate/r` in the spare bench (full reference matrix): 1,674 passed, 1 failed under load and passed alone twice (`test_watch_runs_the_tests_again_after_a_change`), 9 ignored; boundary, no-LLVM check, website green.

## 2026-12-09, evening — Wave K: `integrate/s` (seven landings)

- **Tasks natively**: a task cancelled or dropped while it runs is marked and destroyed by the scheduler when its resume returns, as JavaScript does (the self-cancel crash on `main`); a task that cancels its lender is the next task (Fable: lender links and borrower lists in the runtime).
- **References and reactivity**: a reference across a flush point is checked against the effects of the file's `watch` blocks, read when final (a conditional `REF001`), so the documented relation and alias idioms stay valid; a loop over a `derived` value refuses a change of what the value reads (`REF012`); another file's `mutates self` method and a widened type argument map onto the call.
- **JavaScript**: a nested `start` no longer stops `faDetach`; a detached start destroys what it took when a later argument throws; a field receiver is copied with its own type.
- **Development loop** (cleanup audit G2, G3): a new bench compiles nothing (the test modules naming `CARGO_MANIFEST_DIR` moved out of library sources); `capture_graphs`, the long-turn warning filter, `fa develop` and `async-tasks.fa` hold under load — the first validation of the day with no failure.

Validated on `integrate/s` in the spare bench (full reference matrix): 1,675 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green.

## 2026-12-09, night — Wave K: `integrate/t` (six landings)

- **Native tasks**: a lender dropped while a task it lent to runs is destroyed at the end of the turn (the runtime keeps lender links and borrower lists, decided by Fable; `deep.fa` +27% time and +16% memory accepted for soundness, recorded in §4); an adapter of an async function value has an asynchronous entry (a deadlock gone).
- **Native values**: a test file's values are initialized once per test natively; an optional union narrowed to an optional member and moved no longer crashes; a narrowed `derived` read is narrowed like every name read (a compiler panic gone).
- **Task borrows, kept**: a task stored through a guard or a shared handle is held outside the function; a callee keeping a task in a module value leaves a pending task in its caller.
- **Effects**: a `mutates self` method called through `?.` applies its effects (one helper reads the receiver of both views); a widened type argument inside a generic body is `STR004`.

Validated on `integrate/t` in the spare bench (full reference matrix): 1,676 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green.

## 2026-12-09, night — Wave K: `integrate/u` (five landings)

- **Native `is`**: `value is A | B` on a union of more members tests each alternative (it tested the value against `Boolean`: a wrong branch read an integer as a `Point`); on JavaScript and at compile time `is` tells apart the members of an anonymous union by a distinguishing field or a discriminant (`types-at-runtime.md`); a union of objects told apart only by optional fields is `TY040`, as the unions page says.
- **Flush points**: a call of a function that may declare a `watch` block flushes its caller (not for a call into an unfinished recursion unless a `watch` is written inside a function: tree recursion in reactive files stays accepted); an iteration across a flushing `await` gets a conditional `REF012`.
- **`REF013` covers `state` values, and `derived` values through what they read.**
- **Natively, a task started through a function value** borrows each argument's own place and copies what it reads from an owned environment (the copy's cost when a closure outlives many tasks is recorded; the lead kept the copy over a new refusal).
- The validation found the G1 risk once: two JavaScript fixtures the native backend refuses were not in the native skip lists (one commit of test data).

Validated on `integrate/u` in the spare bench (full reference matrix): 1,673 passed, 3 failed (the two fixtures above on native, wasm and native-freestanding), then the LLVM programs binary passed with the skip lists fixed (6/6); boundary, no-LLVM check, website green.

## 2026-12-09, night — Wave K: `integrate/v` (thirteen landings) and the end of the wave

- **Reactivity, F1′**: pending `watch` blocks run before each wait of an async instance and when a task ends, on both engines (an awaited call is not a flush point; the parked F1 reduced as Fable decided). A call through a function value may flush in a file that writes a `watch` block inside a function; a loop over a `derived` value across a flush point that changes what it reads is refused. `state` and `derived` values can't be declared in an exported namespace (`REA005`); a local `derived` argument aliases the local `state` values it reads.
- **Tasks**: an `await` of a task a `cancel()` may have reached through a place may throw `Cancelled`; natively a cancelled task stops at the `await` of a done task as on Bun, and a task that cancelled its lender lets its awaiter run only after the lender is destroyed; a `while let` name owns a popped task (a crash of `while let task = tasks.pop()` / `await task`).
- **Native values**: a `when` over an optional union takes the right arm, a narrowed optional-union local is passed and changed in place, a mutating `?.` call through a longer chain changes the value, a started task given a converted place reads its own view.
- **`EFF016`**: changing the array of a `mutates` variadic parameter itself is refused; the native write-back is kept on `fix/variadic-items-only` with its stale-copy hole.
- **Parked**: P (the lender answers for the `watch` blocks), on a language question for the owner (`fix/lender-watch-rule`).
- The final validation found three interactions inside the batch, all test data: a fixture the new `Cancelled` rule refuses (a `catch` that returns, same output on the seven engines), the known back-edge `REF012` in a new case, and the `await` golden IR composing three branches' changes.

Validated on `integrate/v` in the spare bench, alone on the machine (full reference matrix): 1,668 passed, 8 failed (the three interactions above), then the four failing binaries passed with the fixes; boundary, no-LLVM check, website green.

**Wave K in numbers** (2026-12-09 10:05 → 22:35, the owner's fourteen-hour window, up to nine agents, Opus and Fable in fast mode): 57 landings in eight validated integrations (`o` to `v`), one cleanup audit, seven architects' decisions (reactivity gaps, `module_values_used`, watch write sets, the await flush, the lender cancel, `Cancelled` outside the flow), three slimming passes after the owner's rule on review size (36–53% less code, verdicts unchanged), two branches parked with their reasons. The open language questions and the decided next tasks head `design/todo.md` §0.

## 2026-12-10, morning — Wave L: `integrate/w` (five landings)

Wave L runs under the owner's answers of 2026-12-10: at most four agents, no fast mode, the next decisions to a Fable 5.2 architect, Opus 5.5 reviewers.

- **Reactivity, the owner's refusals**: a `derived` value over a unique `mutable` local is refused (Q2); a `watch` block reading an element reference made outside it is refused, pool elements included (Q3); a `state` value is refused in every namespace.
- **Reactivity, per turn (Q1, decided by Fable: like Svelte and Vue)**: `watch` blocks run before a wait and when the code ends, no longer at statement ends, on every engine and the page (T1); the compiler's half (T2) follows.
- **Tasks**: an `await` is free of `Cancelled` only for a task proven fresh; a module-level value that can change (`mutable`, `state`) isn't lent to code that waits (`REF013`; P, decided by Fable), except copies, shared handles and the top level's own value.
- **Cleanup audit of 2026-12-10**: records, a fixture the formatter corpus refused on `main` (unseen because the benches' corpus test read the template's files: `bench-new.sh` now touches the test roots using `#[path]`), stale skips.

Validated on `integrate/w` in the spare bench: 1,674 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (13 minutes).

## 2026-12-10, morning — Wave L: `integrate/x` (three landings and two decisions)

- **Reactivity, per turn in the compiler (T2)**: the compiler forgets what it knows about reactive values only at an `await`; a function has the effects of the `watch` blocks it declares (decided by Fable: declaring a block is a call of its body, so a block-bodied `function` writes `mutates` for the module-level values its blocks change); the statement-end, call and declaration flush points are deleted (non-test sources +32 −105); a `derived` value declaring a block is `REA002`.
- **Native tasks**: every started task given a converted place reads its own view (adapters, async lambdas, optional unions, generic instances, started blocks); an async function value gives a `mutates` parameter its own slot (a segmentation fault at 0x0 natively).
- **Decided by Fable**: a call's changed places are reachable only through the parameter (`REF013` extended to the functions a call runs; closes the stale copy of written-back arguments; tasks exclusive-call-functions, then the variadic write-back, then exclusive-unknown-functions).
- The merge brought one interaction: five fixtures of native-started-views-leftovers, written before the fresh-task rule, await tasks taken from an array (`E-ERR-3`): a `catch` added, the same output on Bun, native and wasm.

Validated on `integrate/x` (at the native-state-through-value landing) in the spare bench: 1,675 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green.

## 2026-12-10, late morning — Wave L: `integrate/y` (four landings and a decision)

- **Effects**: a function's inferred effects reach its callers in both orders of a recursion cycle (the re-walk of `check_named_function` covers a cycle, three walks at most; a bounded fifth review round); the functions a call runs don't use what it changes by another name (`REF013` over every function given, `module_values_used` counting captured locals; decided by Fable; net −15 lines).
- **JavaScript**: a detached block's local functions read its copies (Bun `t5`, every engine now `t1`); an array's `clear()` and `delete(index)` drop what they remove (tasks cancelled, `destroy` run), and a task started by a task already cancelled is cancelled.
- **Decided by Fable**: a started local function copies its captures where it is declared, as every engine already did (three sentences of the pages fixed, no code).

Validated on `integrate/y` in the spare bench: 1,675 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (10 minutes).

## 2026-12-10, noon — Wave L: `integrate/z` (four landings and a decision)

- **Native function values and tasks**: a capturing local function given as a value (generic ones too) goes through the declaration's thunks; a temporary function value given to a started call, optional or not, is copied by the task before its first turn; a detached call owns every argument passed by pointer, an array or map it changes included.
- **Variadic write-back**: a `mutates` variadic parameter's items change the caller's values natively (the reviewed branch of 2026-12-09, held for its stale copy, which exclusive-call-functions now refuses); a changed copy other than object-to-object is refused natively instead of losing its changes.
- **JavaScript**: an escaping function's copies reach the local functions it calls (declared again at the top of its body, as for a started block).
- **Decided by Fable**: a function read from storage is unknown code in the existing set (no new flag: a value whose type holds a function overlaps every place not proved local; a `let` stands for its initializer); two tasks follow, the first running.

Validated on `integrate/z` in the spare bench: 1,675 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (8 minutes).

## 2026-12-10, early afternoon — Wave L: `integrate/aa` (six landings and a decision)

- **Native function values**: a call through a function value gives a wider object to a `mutates` parameter as a view, as the direct call does (a `let`-bound function crashed); an adapter and a generic instance used as a value keep the parameter's change (`place_view` split out of `argument_place`).
- **Unknown code, task 1 (decided by Fable)**: a function value is checked by what its expression names (a `let` stands for its initializer; `check_external_read_aliasing` deleted; net −4 lines, no program newly refused outside its fixture).
- **JavaScript drops**: a map's `clear()` and `delete(key)`, a discarded `pop()`/`take`/`receive`/`await`, and an assignment drop what they remove (tasks cancelled, resources destroyed); an awaited value and `tryReceive()` are temporaries for the analyzer (the JavaScript stopgap deleted).
- **Decided by Fable**: a detached task owns values, never the starter's places (`CONC017` for a reference parameter, `REF021` for a copied place the function changes); two analyzer tasks follow.
- The validation failed twice on the load, not on the code: `fa develop`'s test read a watched file while `fs::write` had truncated it (the tests now write through a rename), and a fixture's 20 ms margin against a 2 ms sender (200 ms now); both binaries then passed.

Validated on `integrate/aa` in the spare bench: 1,673 passed, 2 failed (the two above), then `workspaces` 22/22 and `programs` 15/15 with the fixes; boundary, no-LLVM check, website green.

## 2026-12-10, afternoon — Wave L: `integrate/ab` (the cleanup audit 2026-12-10b and two landings)

- **Cleanup audit 2026-12-10b** (records; report `fa-lead/reports/cleanup-2026-12-10b.md`): the formatter's corpus test read the template's files in every bench (`#[path]` roots now touched); the validation script ignored a failed step (G8: it now fails, and builds `fa-parser` before the website); proposals A7 (a matrix of calls and started tasks), A8, A5, R7, G7 queued. Its G4 (untrimmed drives) was closed by the owner: the drives are trimmed.
- **Native detached starts**: a `String` reference given to a detached call is destroyed once; a started local function's environment is released by its starter.
- **Unknown code, task 2 (decided by Fable)**: a value whose type holds a function is unknown code to a call that changes a place not proved local (`holds_function`, `proved_local`, `runs_given` in `check/effects.rs`); 10 programs newly refused (3 true positives, 7 fixtures rewritten), above its size limit (+50 for +30) with the reviewer's agreement.
- A fixture's millisecond timers (`detached-block-calls-local-function.fa`) given a margin for a loaded machine.

Validated on `integrate/ab` in the spare bench: 1,675 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (13 minutes), the first validation with the script that fails on a failed step.

## 2026-12-10, afternoon — Wave L: `integrate/ac` (two landings; the push and the machine's lock)

- **Map values** (map-value-drops): an assignment to a key the map doesn't have drops nothing natively; an overwritten value is destroyed (or its task cancelled) on JavaScript as natively; the value `getOrInsert` doesn't keep is dropped on every engine.
- **Detached starts, task 1 of Fable's rule** (detached-reference-parameters): a detached `start` giving an argument to a reference parameter (`x: T in owner`) is `CONC017`, variadic and function-value calls included; the native referent copy of native-detached-leftovers is deleted (a panic in its place never fired); no other tracked program refused.
- **The owner, 2026-12-10**: `main` is pushed to GitHub after each landing (`design/agents/orchestrator.md`); one complete suite runs on the machine at a time (`flock fa-lead/tmp/gate.lock`, the engineers' gate and the validation), a drive having overheated under the processor load.

Validated on `integrate/ac` in the spare bench under the lock: 1,675 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (11 minutes).

## 2026-12-10, late afternoon — Wave L: `integrate/ad` (three landings; Fable's answers on test timing and the recursive starter)

- **The calls matrix** (call-matrix, A7 of the cleanup audit): a generated, pairwise matrix of calls and started tasks beside the reference matrix (callee, how it is reached, how it runs, the parameter, the argument): 110 rows, every engine with the leak check, a ratchet of the failing rows each naming its `design/todo.md` entry.
- **A8** (start-reached-functions): the walk that finds the local functions a detached block or an escaping function reaches moved unchanged from the JavaScript generator into the analysis, as a query (a list filled for every file made `fa check` about five times slower on a long call chain); goldens byte-identical.
- **A function type's `mutates` names its variadic parameter** (variadic-function-type-mutates): read through its spread; six rows of the matrix pass, six wait for `REF021`; natively still refused (an existing entry); compile-time evaluation loses a variadic change (new entry).
- **Decided by Fable**: a fixture's printed order follows from events, never from a timer's margin, checked by a run under CPU stalls (no lint, no virtual clock); a detached block calling the function around it is declared again once in JavaScript (no refusal, no per-call copies).
- **The gate lock** is taken with `flock -o`: a `fa develop` a test left running had inherited it and held it for 75 minutes.

Validated on `integrate/ad` in the spare bench under the lock: 1,676 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (7 minutes).

## 2026-12-10, evening — Wave L: `integrate/ae` (three landings)

- **Fixtures ordered by events** (stall-fixtures, G7 task 1): `scripts/stall-fixtures.sh` runs each single-file fixture that calls `sleep` on Bun under a 1 % CPU quota and lists those whose output changes; the rule is in the engineer's and reviewer's roles (a line that must never print is proven by awaiting the cancelled task: the lead's amendment); four fixtures rewritten with channels and awaits.
- **JavaScript: the function around a detached block** (js-recursive-starter, decided by Fable): declared again once in the task, keeping its own locals; `Analysis::functions_reading` takes the functions being declared again; six programs print native's lines on the three JavaScript engines.
- **Detached starts, task 2 of Fable's rule** (detached-lost-changes): a detached `start` giving a place of the starter to a parameter its function changes is `REF021` (the receiver of a `mutates self` method and a value at its last use included; `copy`, a call's result, a moved unique value, a `Mutex` or a `Channel` accepted); `CONC017` alone for a reference parameter; one fixture took `copy`; 22 rows of the call matrix pass.

Validated on `integrate/ae` in the spare bench under the lock: 1,676 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (9 minutes).

## 2026-12-10, evening — Wave L: `integrate/af` (three landings)

- **`check/tasks.rs` in modules** (split-check-tasks, A5): the borrows of tasks to `check/tasks/borrows.rs`, the conditional diagnostics to `check/conditional.rs`; code motion (the same 5,423 diagnostics over every tracked `.fa`, the IR oracle identical).
- **Nine more fixtures ordered by events** (stall-fixtures-rest, G7 task 2): channels and awaits in place of margins; each still fails on the parent commit of the fix it guards.
- **A named function hands its captures to the function around it** (named-function-captures), as a lambda does: JavaScript reads its copies as natively; a returned named function reading an invalidated reference is now `REF001`, as its lambda form.

Validated on `integrate/af` in the spare bench under the lock: 1,676 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (10 minutes).

## 2026-12-10, evening — Wave L: `integrate/ag` (two landings)

- **Variadic `mutates` changes never lost** (variadic-mutates-leftovers): compile-time evaluation writes the items back after the call (a spread, a callee that throws, `?.` and a borrowed result included; about +100 lines in `comptime/lower.rs`, above its estimate, flagged for the next cleanup audit); a temporary given to a variadic `mutates` parameter is `EF012`.
- **Natively, a `start do` block doesn't read its starter's parameter sources** (native-start-do-state-value): the block is a function of its own; LLVM's verifier refused a block calling a function value given a changed `state` value. Its review found three writes through a parameter given a `state` value that run no `watch` block (one task running).

Validated on `integrate/ag` in the spare bench under the lock: 1,676 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (10 minutes).

## 2026-12-10, evening — Wave L: `integrate/ah` (nine landings)

- **The reproductions the records cite are in the repository and checked** (cited-reproductions, R7 task 1): the programs `design/todo.md` cites moved under `design/reviews/repros/`; `cargo test -p fa --test cited_reproductions` checks each with `fa check`, a program refused on purpose saying `-- refused: <code>` on its first line.
- **The last fixtures ordered by events** (stall-fixtures-last, G7 task 3): every single-file fixture that calls `sleep` passes the stall script at 1 % on Bun and natively (`FA_STALL_TARGET=native`); the ones it can't run are listed in §1.
- **Natively, calls through a function value with a variadic parameter** (native-variadic-value-calls): the variadic argument collected as for a direct call, its item write-backs included; eight rows of the call matrix's ratchet removed.
- **Writes through a parameter given a `state` value notify** (reactive-parameter-writes): a field write, after an `await`, in a started block; a native `start do` block reads its starter's parameter sources.
- **Every literal given to a `mutates` parameter is `EF012`** (literal-temporaries-ef012): arrays, sets and maps too.
- **The native started variadic write-back deferred** (a sound refusal; its design recorded in §1).
- **The cleanup audit 2026-12-10c** (records): the mirror runs on one drive (told to the owner), the gate lock saturated; G10, G11, G12 and D5 adopted.
- **A structural type that requires a method** (structural-method-conversion): blocked on a language question, its reproduction landed; decided by Fable since (a constraint only, `GN019`; a task running).
- **The gate through `fa-lead/bin/gate.sh`**: the lock names its holder and stops a suite after 25 minutes; the validation takes it for its test steps only and prints its step times (G11, G12).

Validated on `integrate/ah` (`f8db4261`) in the spare bench, the test steps under the lock: 1,677 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (fmt 19:06 to website 19:35, including 13 minutes queued for the lock behind an engineer's suite).

## 2026-12-10, evening — Wave L: `integrate/ai` (five landings, two decisions)

- **The reproductions cited in the shorter forms** (cited-reproductions-rest, R7 task 2): the 110 citations moved under `design/reviews/repros/` and checked (73 marked `-- refused`, 16 repaired); `cited_reproductions` checks 481 programs; a `pkg/` reproduction the root `.gitignore` kept out is tracked.
- **`just test --light`** (light-gate, G10): the suite without the binaries recorded above 60 seconds, named after its summary; the engineer's gate is by engine since (`engineer.md`: the light suite without the lock, then the heavy binaries of the engine changed under it; the batch's validation runs everything).
- **Writes through a parameter given a `state` value notify** from a `mutates self` method on JavaScript and from a local function (reactive-parameter-writes-2); the `derived` case went to an architect.
- **A type that requires a method is a constraint only** (decided by Fable; structural-methods): `GN019` at any other written type and at a read of a required method outside a type parameter.
- **One test executable for the light tests of `fa-codegen-llvm`** (llvm-test-executable, D5 part 1): 2.2 GB written per relink after a backend edit becomes 0.8 GB, 18 s becomes 7 to 10 s; `split-debuginfo` measured and not adopted.
- **Decided by Fable**: an observer copies a `mutates` parameter given a plain value (`1 1`), and tracks it given a reactive place (a task running).

Validated on `integrate/ai` (`5accebee`) in the spare bench, the test steps under the lock: 1,677 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (19:51 to 20:01).

## 2026-12-10, night — Wave L: `integrate/aj` (five landings)

- **Natively, a reference parameter to an optional item keeps the stored layout** (pool-optional-reference): `item: T? in values` over a collection of optional items read the tag and value as a plain `T` (`stop: out of memory`, wrong values); a narrowed reference given to such a parameter now passes the stored place too (narrowed-optional-reference: the first fix had turned that case's native refusal into a wrong result; also generic callees and parenthesized arguments).
- **`REF022` for a reference that may designate nothing given to a `mutates` reference parameter** (absent-reference-argument): `replace(counts, counts.get(5), 7)` was accepted and wrote through nothing; `points.get(3) .= …` too.
- **Natively, a started call that lends a changed view of a wider object is refused** (native-started-wider-object): it read freed fields; the design that would accept it (a started task writes its views back when it ends or is cancelled) is kept, shared with the started variadic write-back.
- **One test executable for the light tests of the analyzer, the JavaScript generator and the language server** (test-executables-rest, D5 part 2): a workspace relink after an analyzer edit writes 3.3 GB instead of 4.4.

Validated on `integrate/aj` (`13e7b4c5`) in the spare bench, the test steps under the lock: 1,677 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (20:44 to 21:17, 21 minutes of it queued for the lock behind the engineers' runs: the validation has priority since).

## 2026-12-10, night — Wave L: `integrate/ak` (four landings, three decisions)

- **An observer copies a `mutates` parameter given a plain value** (decided by Fable; observer-parameter-copy): a `derived` value or a `watch` block over such a parameter tracks it when given a reactive place and copies it at its declaration otherwise, on every engine (they referred to the plain place without tracking it); a unique one is `REA002` in a `derived` value.
- **A wait inside an open loop over a module-level value is `REF012`** (module-loop-wait): another task could change the collection during the wait (Bun stopped early, native read cleared items).
- **Natively, a started call changing a union argument** (native-started-union-argument): the task copied the starter's union box into the starter's own place and freed it at its end; it now copies only the boxes it is lent (4 lines).
- **A `while let` whose head is a place binds as `let` does** (while-let-place): refused where `let` refuses (`MEM002`), else the name owns a copy; natively it shared the place's value (a crash, freed storage).
- **Decided by Fable**: a loop over a shared module-level value keeps the thread (the engines yield only at the back-edges the analyzer flags; a task running); a callee of another file given a reactive place learns it from a program fact natively and an exported instance in JavaScript (tasks running).
- **The batch's validation takes the machine's lock before the engineers** (`GATE_PRIORITY` in `gate.sh`).

Validated on `integrate/ak` (`d59529fa`) in the spare bench, the test steps under the lock: 1,677 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (21:26 to 21:47).

## 2026-12-10, night — Wave L: `integrate/al` (three landings)

- **Natively, a `Fields` value in an anonymous union is recognized by `is`** (native-fields-union-is): a `Fields` type gets the box id of its integer storage, so every boxing path and every test agree (+9 lines).
- **On JavaScript, `is` tells an object from a collection or `Bytes`** (js-union-is-collections): a set, map or pool tests `instanceof` the class its literal builds, any JavaScript array `Array.isArray`, and the object test excludes the union's other object-like members.
- **A loop over a shared module-level value keeps the thread** (loop-keeps-thread, decided by Fable): the analyzer flags the loops whose back-edge may yield (`NodeFlags::YIELDS`), and both backends check the budget only there; a loop over a place other tasks may change runs to its end, so the facts the loop knows hold (Bun cleared the array mid-loop, native read freed items).

Validated on `integrate/al` (`5855b35d`) in the spare bench, the test steps under the lock: 1,677 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (21:59 to 22:20).

## 2026-12-10, night — Wave L: `integrate/am` (three landings)

- **Natively, a callee takes its argument sources and clears them** (native-argument-sources-taken): `fa_argument_source_get` clears the slot it returns and a caller sets only the slots that have a place, so no call reads the sources an earlier call left (a stale source made a later call notify the wrong observers); the first step of the other-file callee's design.
- **On JavaScript, a pool or a columnar of objects is an `FaPool`** (js-union-set-pool): an empty subclass of `Set`, so `is` tells it from a `Set` in a union (the type test compares the exact class); net −10 lines.
- **Natively, integer members of two runtime kinds make a box** (native-integer-kinds-union): `repr_of` merged every integer member of a union into one integer, so `is Integer` against `is Large` (or `Int64 | String`) had nothing to compare; members of one kind still merge, and an `Int64` keeps its own box id (+39/−12: its review fixed a wrong answer the first form gave to `Int32 | Int64 | none`).

Validated on `integrate/am` (`5e13595a`) in the spare bench, the test steps under the lock: 1,677 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (22:29 to 23:06; the boundary step still asked for the lock and waited 12 minutes: it doesn't since G13).

## 2026-12-10, night — Wave L: `integrate/an` (the cleanup audit 2026-12-10d, three landings, the gate)

- **The cleanup audit 2026-12-10d** (records): D5 paid (a backend edit relinks the LLVM tests in 6.8 s instead of 157 s); the lock is saturated (a holder at each of 66 samples); the validation lost the lock between its steps; the reactive parameter grows by cases (A11). The lead did G13 (the validation's boundary step without the lock), G14 (one locked request for the heavy binaries, `engineer.md`) and G15 (`gate.sh` keeps a history in `fa-lead/logs/gate.log`).
- **Natively, the temporaries of a `while let` head are dropped when the loop ends at `none`** (while-let-head-temporaries, +8 −1).
- **A callee of another file given a reactive place notifies its observers** (reactive-other-file-callee, decided by Fable): the analyzer records the places of another file's callee's arguments, JavaScript exports the callee's reactive instance when the program has `state`, natively a program fact names the callees that take sources (+203 −76, above its +80 limit, accepted for three engines). It left a native cost in programs with `state` (a hot same-file call passing a parameter takes sources): the next design (A11, decided by Fable) removes it.
- **The light suite leaves out the five heavy binaries by name** (light-suite-named, G16), and a complete run records the times of the binaries that ran only.
- The IR oracle's manifest check no longer fails at random (a pipe under `pipefail`).

Validated on `integrate/an` (`e63b7cb5`) in the spare bench, the test steps under the lock: 1,677 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (23:32 to 23:43: the test step 9 minutes, the boundary step 1 minute without the lock).

## 2026-12-11, night — Wave L: `integrate/ao` (two landings)

- **The fixed cost of one native program** (native-program-fixed-cost, the cleanup audit's D6, performance engineer): measured first (76–80% of an empty program's backend time was parsing the 2.1 MB textual runtime, linking it in, verifying and serializing it), then `build.rs` pre-links the runtime IR to bitcode with `llvm-link` and the compiler loads it lazily, materializing only what a program reaches: an empty program's native build 119 → 44 ms at `-O0` (176 → 55 ms at `-O3`; wasm and native-freestanding alike), the LLVM programs binary 73.5 s warm; the IR oracle byte-identical (+116 non-test lines, above its estimate, accepted for the gain).
- **An optional compared with a literal is narrowed to it** (literal-comparison-reference): `maybe == 42` narrows the optional local where the test holds, as `conditionals.md` says (it was implemented for `is` only), so a reference so narrowed designates an item (`REF022` no longer refuses `if slot == 41`); a sized optional (`Int32? == 7`) narrows to its payload for now (the native lowering has no conversion; `design/todo.md` §1).

Validated on `integrate/ao` (`6c6a0cc3`) in the spare bench, the test steps under the lock: 1,677 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (23:45 to 00:06).

## 2026-12-11, night — Wave L: `integrate/ap` (three landings)

- **A local a value was moved out of can be assigned again** (assign-after-move): the assignment's target was checked as a read, and only an iterator local's move was reset; the assignment destroys no moved value on any engine (natively a move zeroes the slot; on JavaScript a task moved out of a `mutable` local now leaves it `undefined`, where Bun cancelled the moved task).
- **At compile time, `is` tells a pool, a columnar and a `Fields` value apart** (comptime-is-kinds): the interpreter tested a pool or a columnar as an array and accepted every value for a `Fields` type.
- **On JavaScript, a collection crossing a worker keeps its class** (js-worker-collections): `faShare` sends an `FaSet`, `FaHashMap`, `FaValuePool` or `FaPool` (and a `Map` that may hold one) as its tag and its items, and `faRevive` rebuilds it, as it did for atomics and mutexes (a `Set<Point>` arrived empty, an `FaHashMap` could not be sent). Every message is now walked (1M integers received in about 36 ms instead of 17): js-worker-message-walk running.

Validated on `integrate/ap` (`bb949464`) in the spare bench, the test steps under the lock: 1,677 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (00:11 to 00:21).

## 2026-12-11, night — Wave L: `integrate/aq` (three landings, two decisions)

- **A parameter knows its function** (param-knows-function, the cleanup audit's A10): each parameter is recorded with its function where `FnInfo::params` is filled, read by `Analysis::param_function`; the four derivations of it are that read (net −37 lines). The review found that the base took a curried function's inner parameter for the outer one and dropped an index check, a native out-of-bounds read: fixed and tested on every engine.
- **Decided by Fable**: the receivers of a parameter's sources are a fixpoint over the calls' edges, published by the analyzer (A11; tasks reactive-receivers, then one per engine); only data has a text (a `Task`, a function and the built-in owners and handles are refused printed alone, and print as `<Task>`… inside a printed value); a list literal where a union is expected builds its array member, else its only collection, else `CL026`.
- **On JavaScript, a consumed task parameter is cancelled when the function returns** (js-consumed-task-parameter), unless the function moved it on, as natively.
- **A list literal where a union is expected builds its array member** (list-literal-union): `[1, 2, 2]` given to `Array<Integer> | Set<Integer>` built a `Set` and lost an item.

Validated on `integrate/aq` (`4ed7d4cd`) in the spare bench, the test steps under the lock: 1,678 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (00:39 to 00:51).

## 2026-12-11, night — Wave L: `integrate/ar` (two landings)

- **On JavaScript, a worker's messages are walked only when their types need it** (js-worker-message-walk): one type query in the generator (a set, a map, a pool, a type parameter, `Error`, a shared atomic, mutex or channel) sets a flag per worker state and per call, and the runtime walks a message only then: 20 answers of 1M integers 1,225 → 930 ms on Bun, the structured clone's time (+76 −25 lines; the review found two critical misses, a generic set of primitive items and a thrown `Error`).
- **Printing a value that is not data by itself is `E-STR-12`** (print-not-data-check, the first task of "Only data has a text"): a task, a function, a channel, a mutex, a guard, an atomic or a subscription printed alone, or a union with one, is refused, and the message says to `await` the task or to narrow the union first (Bun hung on a printed task).

Validated on `integrate/ar` (`e5338106`) in the spare bench, the test steps under the lock: 1,680 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (00:51 to 01:11).

## 2026-12-11, night — Wave L: `integrate/as` (two landings)

- **A value that is not data prints as a marker inside a printed value, on every engine** (print-not-data-engines, the second task of "Only data has a text"): `<function>`, `<Task>`, `<Channel>`, `<Mutex>`, `<AtomicInteger>`…: on JavaScript the runtime classes carry their name under `Symbol.for("fa.handle")`, natively one constant arm replaces four `unsupported("printing …")` (Bun hung on a task and dumped a channel's fields; native refused to build). A resource prints its fields only: `destroy` is a method.
- **Natively, an optional holding a task moves into the function it is given to** (native-optional-task-moves): `borrows_parameter` passed such an optional by pointer, so the caller kept it: an optional task local given to a consuming function ran on, and a narrowed optional task returned was cancelled by the caller (a deadlock); +7 −1.

Validated on `integrate/as` (`efb2d484`) in the spare bench, the test steps under the lock: 1,680 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (01:29 to 01:38).

## 2026-12-11, night — Wave L: `integrate/at` (three landings)

- **The analyzer publishes the receivers of a parameter's sources** (reactive-receivers, the first task of A11, decided by Fable): one edge per reactive argument (`Analysis::reactive_passes`), the receivers reached from the `state` values and the functions other files may call (`Analysis::reactive_receivers`), and `reactive_args` pruned to what can hold; the engines unchanged, so a chain rooted at no reactive place passes nothing (the one-file hot program natively 0.415 → 0.142 s). The review found that a method of another file changing only `self` stopped notifying after its own round-1 suggestion: fixed and tested (+121 −18).
- **A number literal adapts through an optional or a union** (number-literal-union): its own type if the union accepts it, else the one member it adapts to (`let f: Float? = 3`); a literal pattern or `is` against a union keeps the base's behaviour (the native lowering builds those constants from the text).
- **Natively, an object read from a union box prints its fields in declaration order** (native-boxed-object-print): the box holds the member's shared type, which `printed_fields` did not match with its declaration.

Validated on `integrate/at` (`63beb7fb`) in the spare bench, the test steps under the lock: 1,683 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (01:47 to 02:00).

## 2026-12-11, night — Wave L: `integrate/au` (two landings)

- **Natively, only the analyzer's receivers take argument sources** (native-reactive-receivers, the second native task of A11, decided by Fable): the program fact closes the analyzer's edges across units, and a caller sets the sources that exist; a same-file chain that reaches no reactive place no longer reads sources (300 M calls of `hot-state/`: 1.79 → 0.34 s).
- **Natively, a kept started task given a value copies it before its first turn** (native-returned-tasks): a literal lent from the starter's `argument` slot is no longer read after the starter returned; the case of a callee that may hand back a task is left to the architect (decided since: a constant lives in the program, `design/decisions.md`).

Validated on `integrate/au` (`b67fd2e2`) in the spare bench, the test steps under the lock: 1,683 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (02:15 to 02:27).

## 2026-12-11, night — Wave L: `integrate/av` (two landings, the cleanup audit 2026-12-11a)

- **On JavaScript, the moved task locals are computed once per module** (js-holds-task-once): `holds_task` was quadratic in the module's size; 3,000 functions with a `Task` parameter build in 1.6 s instead of 19 s, the output byte-identical.
- **Natively, a constant lent to a kept started call lives in the program** (native-static-arguments, decided by Fable): a literal given to a started call is a private constant global, no copy; a computed value given to a started call of a function that may hand back a task is refused natively (it was read from a dead frame, or shared by every task started from the frame).
- **The cleanup audit 2026-12-11a** (records; merge counter reset): a cold object cache made the native gates 3.5 times longer after a landing that changed every module; since then one object cache serves every bench (G17, the lead's half), the machine's lock is served in asking order (G18), and the drive's temperature is noted with each timing.

Validated on `integrate/av` (`f0a55221`) in the spare bench, the test steps under the lock: 1,684 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (02:52 to 02:59; a first run was stopped at 02:51, an engineer having checked out its branch in the bench).

## 2026-12-11, night — Wave L: `integrate/aw` (two landings)

- **On JavaScript, a function gets a reactive instance only if the analyzer's receivers hold it** (js-reactive-receivers, A11 task 2a, decided by Fable): the generator's own search for the instances and their calls is gone (net −53 lines); the generated code differs only by instances no call names.
- **The cached test programs name their files from the package's folder** (shared-cache-paths, G17's second half): no compiled module names its bench any more, so the object cache every bench shares serves them all (the LLVM programs binary in a second bench: 363 → 110 s, no object compiled).
- Decided by Fable (A13): natively, a value enters a union as the member the analyzer sank it into (`design/decisions.md`); its first task is running.

Validated on `integrate/aw` (`8de7e894`) in the spare bench, the test steps under the lock: 1,684 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (03:07 to 03:14, the test step 5 min 26).

## 2026-12-11, night — Wave L: `integrate/ax` (two landings, two decisions by Fable)

- **On JavaScript, a variadic function gets a reactive instance** (js-variadic-reactive-instance, A11 task 3): an instance takes the sources before the parameters; the analyzer no longer excludes a variadic callee across files; an `async` function's omitted default no longer reads `none` on Bun. A11 is complete.
- **A reactive element read depends on its element only; the write that creates an element notifies it** (failed-read-tracked, then created-element-notifies, decided by Fable): a `derived` value whose read failed (`names[0] catch …`) is computed again when `push`, an ordered columnar's `add` or `getOrInsert` creates the element, through a lookup that never creates a source; an in-bounds read is not run again by a `push` (51 runs → 1 for 50 pushes, against the branch's first form); a `watch` reading an element and pushing to the same array is `REA003`.
- Decided by Fable: natively, a union holds a value as the member the analyzer sank it into (A13); the source of a variadic parameter is a list source the caller builds.

Validated on `integrate/ax` (`62c7a6cd`) in the spare bench, the test steps under the lock: 1,684 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (03:42 to 03:55; the runtime changed, so every native module compiled again).

## 2026-12-11, night — Wave L: `integrate/ay` (two landings)

- **On JavaScript, an enumeration member printed through a union prints its name** (js-union-enum-print): Bun printed its index (`2` for `Color.blue`); alone, in an interpolation, in a record field or an array of the union.
- **Natively, a value enters a union as the member the analyzer sank it into** (native-union-member, A13 task 1, decided by Fable): `sink` records the member (`Analysis::union_member`), the backend converts the value to that member's representation and tags it with that member's tag, or refuses; `is` tests the tag, then the payload for a narrower member. The 21 skip lines "storing this value in a union" are gone (collections, enumeration members), and three wrong results of the trunk are fixed (a `Float32` returned as `Float | String` failing `is Float`, a literal boxed with two tags by two paths, `is Color.blue`).

Validated on `integrate/ay` (`6f030ec9`) in the spare bench, the test steps under the lock: 1,684 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (04:08 to 04:20).

## 2026-12-11, night — Wave L: `integrate/az` (two landings, one decision by Fable)

- **Natively, a started task copies the parameters its handed-back task doesn't use** (native-per-parameter-copy, step 1 after native-static-arguments): the analyzer's per-parameter fact (`result_borrows`, published for other units too) decides both the callee's copy and the call site's refusal; a computed argument given to a parameter the handed-back task doesn't read runs natively again (`awaited-task-parameter.fa`, `started-computed-argument-optional.fa`).
- **A `watch` block reading a loop variable made outside it is `REF023`**, as a `use` (watch-reads-loop-variable, the owner's Q3): it was accepted and never ran again.
- Decided by Fable: a reference to an element holds its own source, as a parameter does (the loop element sources; two tasks after the variadic list source).

Validated on `integrate/az` (`62c63f44`) in the spare bench, the test steps under the lock: 1,684 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (04:33 to 04:41).

## 2026-12-11, night — Wave L: `integrate/ba` (two landings, one decision by Fable)

- **On JavaScript, a loop variable reads its element again when the body may replace it** (js-loop-variable-reference): it was a copy taken before the body (destructured loop variables are still copies: §1).
- **Natively, a task in an anonymous union is given to the callee that owns it** (native-union-task, A13 task 2): the caller gives up the box it made for an argument its callee owns; a dropped union cancels its task. A resource in such a union was found destroyed twice on every engine: decided by Fable afterwards (an argument is stored into a parameter its callee owns).

Validated on `integrate/ba` (`b67f68ef`) in the spare bench, the test steps under the lock: 1,684 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (04:54 to 05:03). A first run failed on the lead's mistake (an empty `build.rs` created by a `touch` in the spare bench), not on the batch.

## 2026-12-11, night — Wave L: `integrate/bb` (two landings, one decision by Fable)

- **Natively, a `watch` block or a derived value captures a `for`'s index and a `catch` binding** (native-watch-loop-index): the observer read a slot never written (`-0`, a large number, or a crash for the `catch` binding); `observer_captures` now counts a declaration that starts outside the block, as `find_captures` does.
- **On JavaScript, a task in a union is told apart from an object member and cancelled when the union is dropped** (js-union-task-member): `typeof … === "object"` took it for the resource member. A task held beside a resource (an array member, a field) is still never cancelled on JavaScript: §1, running.
- Decided by Fable: an argument is stored into a parameter its callee owns (a resource given to `Task<T> | Resource` moves in; it was destroyed twice on every engine). A13 task 3 stopped at its count (seven kinds of stores without a record) and was cut in three (§1).

Validated on `integrate/bb` (`ce347c7a`) in the spare bench, the test steps under the lock: 1,684 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (05:20 to 05:27).

## 2026-12-11, night — Wave L: `integrate/bc` (two landings)

- **A computed value given to a kept started call whose handed-back task may use it is `CONC018` on every engine** (started-temporary-conc018, step 2 of "A value lent to a kept started call"): three fixtures became an analyzer case, nine skip lines gone; natively two false refusals remain (§1).
- **An argument given to a parameter its callee owns moves into it, on every engine** (union-parameter-owns-argument, decided by Fable): a resource given to `Task<T> | Resource` was destroyed twice; a later use is `MEM002`. `async-union-task-resource.foreign.fa` now runs on Bun, Node and web too. Accepted regression, being fixed: on JavaScript a resource given through a generic function value whose type owns leaked, as natively.

Validated on `integrate/bc` (`8b920093`) in the spare bench, the test steps under the lock: 1,684 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (05:33 to 05:52).

## 2026-12-11, night — Wave L: `integrate/bd` (three landings, two decisions by Fable)

- **The source of a variadic parameter is a list source the caller builds, on every engine** (variadic-list-source and native-variadic-list-source, landed together): a `state` value given among the values of a variadic `mutates` parameter is notified, and reading the list whole tracks each value; natively `fa_source_adopt`. Cost recorded in §4: a native reactive source lives until the program ends (a million reactive variadic calls hold 252 MB).
- **On JavaScript, a handle's printed name is a static of its class** (js-handle-names, A12 of the cleanup audit 2026-12-11a; net −28).
- Decided by Fable: a task-carrying parameter is a task source of its function, and one whose tasks leave where its caller can't see is kept (`Parameter::keeps_task`; an unsound acceptance, natively a use after free); a function given as a value keeps who owns each argument, both ways (replaces `consumes_lent`). Both being implemented.

Validated on `integrate/bd` (`b483f177`) in the spare bench, the test steps under the lock: 1,685 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (05:52 to 06:03).

## 2026-12-11, morning — Wave L: `integrate/be` (three landings)

- **On JavaScript, dropping a value that holds a resource also cancels the tasks it holds** (js-task-beside-resource): each part gets its own drop function, or `faDropTasks`; an array member of a union is told apart in the drop.
- **A function given as a value keeps who owns each argument, both ways** (function-value-owned-argument, decided by Fable): `E-TYPE-1` with a hint, replacing `consumes_lent`; only the four cited programs newly refused.
- **A parameter whose tasks leave where its caller can't see is kept** (task-kept-parameter, decided by Fable): `Parameter::keeps_task`; a task given to it over a local is `CONC018` (an unsound acceptance; natively a use after free).

Validated on `integrate/be` (`551a1f1f`) in the spare bench, the test steps under the lock: 1,685 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (06:37 to 06:46).

## 2026-12-11, morning — Wave L: `integrate/bf` (four landings, one decision by Fable, the cleanup audit 2026-12-11b)

- **An argument is moved only into a parameter that owns it** (owned-argument-borrowed-parameter): the analyzer's surviving disjunct went and JavaScript's `moved_locals` reads the analyzer's moves; an owned value lent to a borrowing parameter is destroyed by its owner on Bun too.
- **On JavaScript, a task moved on some paths only is cancelled on the others** (js-task-one-path-move), with the drop flag resources already had (+65 −65).
- **A loop variable over a reactive array holds its element's source, on every engine** (loop-element-source and native-loop-element-source, landed together; decided by Fable): a write through it notifies its element; the child source is made at the write.
- The cleanup audit 2026-12-11b (records; proposals A15, A14, T1, A16, P1, A17 in §0; G19 and R2 done by the lead). Decided by Fable (A15): the function type says who owns a parameter, the call records it per argument (`CallInfo::owned`).

Validated on `integrate/bf` (`1ba66ad1`) in the spare bench, the test steps under the lock: 1,686 passed, 1 failed, 9 ignored (07:03 to 07:15): `cancel-outside-flow.fa` on Node printed `1` for `-1`, a section ordered by a timer margin (a task's `sleep(1)` against the top level's `sleep(10)`) under load; it passed three runs of three alone, and goes to flaky-timer-tests. Boundary, no-LLVM check, website green.

## 2026-12-11, morning — Wave L: `integrate/bg` (three landings, one decision by Fable)

- **The tests ordered by a timer wait on events** (flaky-timer-tests, T1 of the cleanup audit 2026-12-11b): `detached-block-calls-function-around.fa`, `cancel-outside-flow.fa` and the `fa develop` restart test; tests only.
- **A reactive read or write through a negative array index uses one `end` source, on every engine** (index-from-end-source): a write of an element or of the length notifies the end, a write of the end every element; a negative literal index counts as any element for `REA003`.
- **On JavaScript, a union's drop asks the narrowing's type test which member a value is** (js-union-member-test, A14): one list of kinds, −76 lines; a `Bytes` value in `Resource | Bytes` is no longer destroyed as the resource, and the type test of an object member reads a field by its JavaScript property.
- Decided by Fable (A16, A17): a reactive source is owned by the place it instruments; natively a scope frees what it made, a detached `start` gives no source, a `state` field's source lives in its object. The JavaScript generator's time in resource locals measured again (P1: still super-linear; 5,000 overflow the compiler's stack). Valgrind installed without root (`c_library` runs under it).

Validated on `integrate/bg` (`75eabb93`) in the spare bench, the test steps under the lock: 1,687 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (07:41 to 07:50).

## 2026-12-11, morning — Wave L: `integrate/bh` (two landings of A15)

- **A type argument never changes who owns a parameter** (generic-instance-borrows): `TypeStore::substitute` keeps a parameter borrowed when its declared type doesn't consume; natively `give_task` lends what its callee doesn't own; on JavaScript a generic `reduce` destroys its replaced accumulators. An owning step given for a generic function's callback is now `E-TYPE-1` (the rule supersedes js-destroy-replaced's sentence).
- **A method's `self` borrows however the method is called** (declared-signature-borrows, A15 task 1; +5 −1): `Holder.show(first)` lends `first`; `Holder.show` given where the parameter owns is `E-TYPE-1`.

Validated on `integrate/bh` (`23aa0b11`) in the spare bench, the test steps under the lock: 1,687 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (08:08 to 08:17).

## 2026-12-11, morning — Wave L: `integrate/bi` (three landings)

- **On JavaScript, the generator's time is linear in a function's resource locals** (js-resource-locals-linear, P1 of the cleanup audit 2026-12-11b; net −6): one loop closes each scope's `try`, the moved locals are found once, the indentation is capped; 5,000 resource locals no longer overflow the compiler's stack. Left in §4: the analyzer's time on moved locals, Bun's limit of about 4,000 nested `try` blocks.
- **A started call's borrow check reads whether the parameter owns the argument** (conc018-owned-temporary): two false `CONC018` gone (a fresh task or a temporary given to a union parameter that owns it, directly, through a function value or a method). Its engineer ended blocked because, without generic-instance-borrows, a generic function of another file was accepted; on the merge it is `CONC018` again.
- **On JavaScript, a conditional given as an argument and a parameter's default value are copies of a copied type, as natively** (js-argument-copies): Bun no longer stops with a `TypeError` when the place they came from changes.

Validated on `integrate/bi` (`8d9ca8d4`) in the spare bench, the test steps under the lock: 1,684 passed, 3 failed, 9 ignored (08:36 to 08:45): the three LLVM program runners failed on one program, `unique-conditional-argument.foreign.fa`, which js-argument-copies meant for JavaScript only (natively a unique value given through a conditional is still copied: §1) without a `skip-target` line. The line added (`669b28d3`); the program then passes on its targets (`fa-codegen-llvm` and `fa` programs filtered to it). Boundary, no-LLVM check, website green.

## 2026-12-11, morning — Wave L: `integrate/bj` (one landing, three decisions by Fable)

- **Natively, a scope frees the reactive values it made** (native-scope-frees-reactive, A16 task 1; decided by Fable, "A reactive source is owned by the place it instruments"): one `fa_reactive_drop` for a `state` local, a `derived` value and a statement `watch`; a block the runtime still uses is freed when it lets go; a call's list source is freed after the call; a detached `start` gives no source on either engine; the values are released after the event loop. A million calls with a `state` local, a `derived` value or a `watch` block: 80, 433 and 52 MB before, 2 MB after. Valgrind on 128 reactive programs: clean but one pre-existing crash (recorded). +191 −40 (41 comment lines).
- Decided by Fable: a conditional argument is the call's own value, never a place (`EF012` under a mutated parameter, `MEM003` for a unique place result under a borrowing one); the printed order of an object's fields is a fact of the type store (`field_order` beside `TypeStore::names`). Three more questions answered by the specification (Bun's task owner, JavaScript's double copy, `is` with a literal): tasks.

Validated on `integrate/bj` (`e8b25cac`) in the spare bench, the test steps under the lock: 1,687 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (08:58 to 09:07).

## 2026-12-11, morning — Wave L: `integrate/bk` (A15 task 2)

- **The call records who owns each argument; the three engines read the record** (argument-owner-record, A15 task 2; decided by Fable, "Who owns an argument"): `CallInfo::owned` written by `check_call`'s binder (the parameter type an argument is checked against, `stores_arguments` for a built-in, never a receiver); `Analysis::owns_argument(call, position)` reads it; JavaScript's surviving `consumes_parameter(type_of(argument))` disjunct and native's `callee_owns_parameter` deleted; a call through a function value reads its own function type. Two JavaScript defects closed besides (a statement temporary holding a task given to a borrowing parameter is cancelled; a detached method start's local receiver is destroyed). +89 −65 after the lead asked to drop a threading of the record through two native functions (−20 lines, two `#[allow]`); the code conflicts with conc018-owned-temporary resolved by the lead.

Validated on `integrate/bk` (`fa123fe2`) in the spare bench, the test steps under the lock: 1,687 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (09:07 to 09:18).

## 2026-12-11, morning — Wave L: `integrate/bl` (two landings)

- **On JavaScript, a started task is owned by the value holding it, not by its starter** (js-task-holder-owner; `concurrency.md` decides, native was right): a task stored in a module array, returned, moved or sent through a `Channel` keeps running when its starter is cancelled or ends; the starter owns it only when it is awaited at once or initializes a local never moved out. The accepted risk (a task in a local collection of a cancelled starter is cancelled when the starter unwinds) is recorded.
- **A conditional argument is the call's own value** (conditional-argument-value; decided by Fable): `EF012` under a parameter the callee changes, with no effect on the caller's places; `MEM003` for a unique place result under a borrowing parameter; JavaScript no longer lends a unique value through a conditional. +99 −23.

Validated on `integrate/bl` (`d6333873`) in the spare bench, the test steps under the lock: 1,687 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (09:24 to 09:33).

## 2026-12-11, morning — Wave L: `integrate/bm` (one landing)

- **On JavaScript, a narrowing copy is the copy** (js-narrowing-copy-once; `type-conversion.md` decides, native was right): a wider object stored as a narrower type, or as a narrower union member, keeps only that type's fields; JavaScript no longer copies it again with the source's type (`y = none` printed through a union). +28 −17.

Validated on `integrate/bm` (`6e4877ef`) in the spare bench, the test steps under the lock: 1,687 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (09:33 to 09:41).

## 2026-12-11, morning — Wave L: `integrate/bn` (one landing)

- **`is` with a literal is checked as a `when` literal pattern** (is-literal-pattern; `conditionals.md` decides: `is` accepts every pattern of `when`): `value is "south"` on a `"north" | "south" | Integer` is accepted instead of `E-CMP-1`, a literal no member can hold is `E-WHEN-3`, and `value == "south"` agrees with `is`. +8 −6.

Validated on `integrate/bn` (`52fc6306`) in the spare bench, the test steps under the lock: 1,686 passed, 1 failed, 9 ignored; boundary, no-LLVM check, website green (09:41 to 10:07). The failure, `the_dependencies_of_a_package_are_resolved_like_fa_check` (`fa-language-server`'s `dependencies`), is its 30-second wait missed at a load of 29 (the test step took 23 minutes instead of 8): it passed twice alone, in 0.3 s; recorded with the harnesses' other constant waits in `design/todo.md`.

## 2026-12-11, morning — Wave L: `integrate/bo` (two landings, one taken back, the cleanup audit 2026-12-11c)

- **A conditional's receiver, built-in argument or member target is the call's own value** (conditional-value-everywhere; the decision "A conditional argument is the call's own value, never a place", decided by Fable): `(if flag { local } else { other }).push("c")` is `EF012`; a unique place chosen by a conditional as a built-in's argument, a method's receiver or a member's target is `MEM003`. +63 −35 (about 30 moved).
- **Natively, three more kinds of stores into an anonymous union box the analyzer's member** (native-union-one-path-3a, A13 task 3a): the sides of a `catch` and of `??` are recorded by the analyzer; a map key and an argument through a function value are boxed with their own record. A `Float` key into a `Map<Float | String, …>` read into a union failed to compile natively (`union-member-at-key.fa`). +62 −19.
- **Taken back: state-field-source-in-object** (A17 step 1, landed on `integrate/bn` after its validation). The cleanup audit found, natively, freed memory read at a synchronous program's end (a module `destroy` reading a `state` field, or declaring a `state` local: the release came before the module's drops, and a flag made later drops do nothing) and a source kept per view of an object until the end (260 MB for a million calls, 1.5 MB before). The batch's suite had passed without seeing either. Reverted before it reached `main` (`eb5669c2`); state-field-source-release lands it again with both fixes.
- **The cleanup audit 2026-12-11c** (`fa-lead/reports/cleanup-2026-12-11c.md`; records only): five fixed `design/todo.md` entries removed, two reactive differences natively since native-scope-frees-reactive recorded, the Valgrind recipe corrected (a freed read shows only in a leak-check build), what a reviewer writes for a branch that lifts a refusal or changes what is freed. It also found an unsound acceptance on `main` since conc018-owned-temporary (a temporary task given to an owning parameter no longer carries its borrows: owned-temporary-borrows). The lead did G20 to G22 (one heavy run per runtime branch, the task's area quoted to the reviewer, `overlap.py` before each launch and after each landing) and T2 (`scripts/test-workspace.sh` keeps a failed binary's output in `target/test-failures/`).

Validated on `integrate/bo` (`127a9dfd`) in the spare bench, the test steps under the lock: 1,687 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (10:43 to 10:52).

## 2026-12-11, late morning — Wave L: `integrate/bp` (two landings)

- **A conditional of unique places is the expression's own value in every use** (conditional-remaining-forms): as an index's target, a `for` iterable, a `?.` target or an interpolation it is `MEM003` (natively the chosen place was destroyed two or three times); under a parameter the callee changes, through a member, an item or a branch returning a reference, `EF012` (the engines disagreed: Bun changed the place, native a copy). The cleanup audit's root-of-chain form was tried: `EF012` already asks at the root; the `MEM003` sinks are per context. +20 −10.
- **The declared field order of an object type is a fact of the type store** (field-order-fact, task 1 of 2; decided by Fable, "The printed order of an object's fields is a fact of the type store"): recorded at the declaration, published at the merge, kept through substitution; native printing reads it (a type declared in another file, a generic instance, a type of its own file print in declared order). Its review found the native unit cache keyed without the interfaces a unit reads (a cached reader printed a string's pointer as an integer after a callee's return type changed): the key now hashes the interfaces and field orders of every module a unit reads. +124 −39, about 50 of them a unit test.

Validated on `integrate/bp` (`03521266`) in the spare bench, the test steps under the lock: 1,690 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (11:04 to 11:35).

## 2026-12-11, late morning — Wave L: `integrate/bq` (one landing, an unsound acceptance closed)

- **A task started in an argument that a started call owns carries its borrows to the call's task** (owned-temporary-borrows): `let outer = start relay(start upload(local))`, `outer` returned from `local`'s function, is `CONC018` again. conc018-owned-temporary had stopped lending the owned temporary (right: it moves into the task) and dropped its own borrows with it; Bun read the resource after its `destroy` and native read freed memory (found by the cleanup audit 2026-12-11c). Its review found the same through a detached start, pre-existing (detached-owned-task-borrows). The architect's decisions on reactive locals, `Unknown` and the conditional fact were recorded on this branch too (`design/decisions.md`). +16 −4.

Validated on `integrate/bq` (`f3c456de`) in the spare bench, the test steps under the lock: 1,690 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (11:42 to 11:49).

## 2026-12-11, midday — Wave L: `integrate/br` (two landings; A17 step 1 lands again)

- **The checker, compile time, JavaScript and the native JSON writer read a declared type's field order from the type store** (field-order-readers, task 2 of 2 of "The printed order of an object's fields is a fact of the type store", decided by Fable): construction, `Keys`, `Pick` and `Omit` follow a declaration of another file; the five searches by type identity are gone; a declaration's order replaces a session's earlier one and an exported type's order enters its file's interface hash, so `fa develop` and the language server see a reordered declaration. Same-shape types stay O34c's. +39 −68.
- **Natively, a `state` field's source lives in a hidden slot of its object** (state-field-source-release: A17 step 1, taken back on `integrate/bo`, landed again with its fixes): a copy resets the slot, a move carries it, the drop frees it, and a field's source is a child of the object's; a synchronous program, a build per unit and an asynchronous program release their reactive values after the module's drops (a `destroy` reading or declaring reactive values no longer reads freed memory, nor leaks); no object source is made outside an observer, but for a parameter the callee mutates (a million views of an object: 1.4 MB, not 260 MB). With it rule A2 of the decision of the morning: the end of a reactive place keeps a change its reader has not seen (`callee-state-local.fa` and a `state` field of a local object stop after 100 rounds on every engine). Valgrind clean on 188 reactive programs at -O0 and -O3. +202 −64 with step 1.

Validated on `integrate/br` (`66929136`) in the spare bench, the test steps under the lock: 1,693 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (12:11 to 12:20).

## 2026-12-11, early afternoon — Wave L: `integrate/bs` (two landings: a compiler crash, an unsound acceptance)

- **Natively, a key loop in a file that names a sibling file no longer panics** (native-key-loop-sibling): `forget_body_slots` indexed this file's tree by the declaration node of every symbol, and a name of another file has a synthetic one; it now skips the nodes not in the tree. Its review found two more, pre-existing: a value parameter named like a `static` of another file's namespace panics the same way (value-parameter-sibling-static), and a name of another file inside a key loop's body doesn't run on Bun or natively (key-loop-foreign-names). +4 −1.
- **A detached start that owns a task borrowing a local is `CONC017`** (detached-owned-task-borrows): `start relay(start upload(local))` as a statement, and its spelled-out form, were accepted and read `local` after its `destroy`; the borrows of the tasks a callee owns are collected once, before the kept and detached paths split. Two more detached forms, pre-existing, found on the way (a function's own requirement, a forwarded task parameter: detached-requirement-and-parameter). +34 −22, 14 of them moved.

Validated on `integrate/bs` (`0f0c3b5f`) in the spare bench, the test steps under the lock: 1,693 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (12:31 to 12:41).

## 2026-12-11, afternoon — Wave L: `integrate/bt` (two landings: a conditional typed by its sides, a compiler crash)

- **A conditional given to an `Unknown` parameter is typed by its sides** (conditional-typed-by-its-sides: A13 kinds 1b and 1c, decided by Fable): an expected `Unknown` is no expectation, so `console.log(if … else …)`, a `catch` given to `console.log`, the sides of a `when` and a `loop`'s `break` values carry the analyzer's union record, and natively each side is boxed as recorded. Two architect programs are now refused (`E-IF-2`). +28 −59.
- **Natively, a value parameter named like a `static` of another file's namespace no longer panics** (value-parameter-sibling-static): its symbol is found among this tree's nodes by one function the backend now calls too (its copy deleted). +10 −38.

Validated on `integrate/bt` (`17fd9388`) in the spare bench, the test steps under the lock: 1,693 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (12:49 to 13:07).

## 2026-12-11, afternoon — Wave L: `integrate/bu` (three landings: a reactive regression, a key loop across files, two unsound acceptances)

- **An observer that reads a `derived` value its own run declared reads what that value read** (reactive-locals-read-through: rule A1, decided by Fable): natively and on JavaScript the value's reads are recorded at the versions it saw, once per computation, and the hand-over of a dropped value's reads goes; a `watch` block no longer runs again for a local `derived` value that didn't change, nor misses a run (the regression since native-scope-frees-reactive). Six fixtures on every engine, Valgrind clean. +56 −15 (round 1: a quadratic follow fixed).
- **A name of another file inside a key loop's body runs on every engine** (key-loop-foreign-names): `finish_modules` resolves the per-key copies of the analysis too (Bun and Node failed with `ReferenceError`, native refused). +23 −18.
- **A detached start owning a task that uses its function's own requirement is `CONC017`, and a task parameter moved into one is kept (`CONC018` at the caller)** (detached-requirement-and-parameter): both were accepted and read a destroyed value natively; a task using a requirement given to a parameter that keeps it anywhere is refused too (review 1). +29 −7.

Validated on `integrate/bu` (`c14d9a09`) in the spare bench, the test steps under the lock: 1,693 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (13:20 to 13:30).

## 2026-12-11, afternoon — Wave L: `integrate/bv` (three landings and a decision: the union boxing's second cut, the conditional forms read from one fact, the relation sides' sources)

- **Natively, a value stored into a union where the backend knows the member is boxed as it through one entry point** (native-union-one-path-3b: A13 kinds 4 and 6): `box_as` serves `box_value`, `lend_box` and `inject`, which takes the member of an adapter's parameter or result, of `Task.settled`'s outcome, of a field read through a union of objects, of a constant; `inject`'s search by representation goes. An `Int64` given through an adapter, returned through one or read beside an `Integer` field was boxed as an `Integer` and took the wrong `when` arm (`union-member-known.fa`). +96 −79.
- **The analyzer and JavaScript share one `is_value_form`, and native's four lists of the conditional forms read `result_inputs`** (native-reads-result-inputs: A18's engine half, decided by Fable): `catch` sides are now covered natively where a struct is returned in the caller's slot or a collection built in its buffer, leak check and Valgrind clean; the IR of the 26 benchmarks byte-identical. +45 −71.
- **Natively, a relation side's source is a child of its object's source** (relation-side-source-in-object: A17 step 2): the relation entry points find it through the object's slot; the global table `field_sources`, its two scans and `FA_SIDE_KEY` go; the slot only in a program with reactivity (a related element costs nothing otherwise), and a unit's cached object is keyed by that fact (review 2: a stale object kept a layout without the slot). Valgrind clean on 132 reactive and relation programs. +126 −130.
- **Decided by Fable (A19)**: a built-in owns an argument it stores, returns or writes; one table fills the call's record (`design/decisions.md`; task builtin-owns-argument).

Validated on `integrate/bv` (`3fbb1336`) in the spare bench, the test steps under the lock: 1,694 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (13:57 to 14:06).

## 2026-12-11, afternoon — Wave L: `integrate/bw` (three landings: tests on events, a built-in's arguments as one fact, the union comparison)

- **The two `fa develop` restart tests wait on events** (develop-tests-wait-on-events: T3 of the cleanup audit 2026-12-11c): the capture appends whole lines, so a line of the program can't cut the restart message; the first program ends when the test edits it (or after two minutes, so a failed test leaves nothing running longer). Each passed 40 times beside a workspace build. Tests only.
- **A built-in's ownership of its arguments is one table read from the call's record** (builtin-owns-argument: A19, decided by Fable): `builtins::effects::owns_argument` (stored, `reduce`'s initial value, `Pointer#write`) fills `CallInfo::owned`, and the analyzer moves a built-in's arguments by one loop over it; three lists go, and the receiver filter of `owned_arguments` (dead). Four `MEM003` disappear over 4,252 files (a conditional given as `reduce`'s initial value or to `Pointer#write`), no new refusal. +31 −42.
- **Natively, a plain value compared with a union is boxed as the member the analyzer recorded** (native-union-one-path-3c: A13 kind 3): `==`, `!=`, `assert`, `is` and `when` literal alternatives; `includes`/`indexOf` box the searched value once (a leak per item gone); an integer literal given to a union of two integer types carries its record. An `Int64` compared unequal to itself, a plain `Int64` on the left of `==` panicked, and a `Float32` member compared unequal to itself: fixed. +48 −39.

Validated on `integrate/bw` (`2c159e98`) in the spare bench, the test steps under the lock: 1,695 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (14:17 to 14:38).

## 2026-12-11, afternoon — Wave L: `integrate/bx` (three landings, a regression taken back, the cleanup audit 2026-12-11d; the owner's stop)

- **Natively, tracking a read costs no scan of the observer's whole reads** (track-linear: A17 step 3): `subscribe` tests the shorter of the observer's reads and the source's observers, then appends to both; a `watch` reading 80,000 objects' `state` fields takes 1.9 times its time at 40,000 (4.1 before). Many observers of one source stay quadratic at their rerun and drop (§1). +9 −8.
- **On JavaScript, an object member's test of a union rules out its error members** (js-settled-when-arms): `when`, `is` and the drops over `Task.settled`'s outcomes print as natively (an error took the `Point` arm, and a `destroy` ran on it). +6 −2.
- **A linked `fa run` builds and runs in a folder of its own program and process** (linked-run-cache-folder): every package run as `.` shared one folder, so two runs at once ran each other's executable (the flaky `jit` test of the day, found by the cleanup audit). +10 −13.
- **Taken back by the lead**: natively a unique value returned through a `catch` was destroyed before its use and again (new since native-reads-result-inputs, found by the cleanup audit); the caller's slot and buffer are no longer offered through a `catch` (fixture `catch-returns-unique-local.foreign.fa`); the one rule that would let them (A21) and the pre-existing `if` form are in §1.
- **The cleanup audit 2026-12-11d** (`fa-lead/reports/cleanup-2026-12-11d.md`): records only; proposals A21, A22, P2, A20.

Validated on `integrate/bx` (`cd1d2da2`) in the spare bench, the test steps under the lock: 1,695 passed, 0 failed, 9 ignored; boundary, no-LLVM check, website green (14:53 to 15:00); `main` moved to the audit's landing above it (records and programs only, cited reproductions and the formatter corpus run on that tree). The owner ordered a stop at 14:44 (usage limit): the agents running finish, nothing new starts.

## 2026-12-11, afternoon — Wave L stops (the owner's order): G23 landed, A13 task 3d held

- **`scripts/valgrind-fixtures.sh`** (valgrind-fixtures-script: G23 of the cleanup audit 2026-12-11c): every single-file fixture with `-- prints:` (1,537) natively under Valgrind on a leak-check build, with each fixture's build options, in about nine and a half minutes with three jobs; the orchestrator's validation runs it when a batch changes the C runtime. Its first run found a pre-existing freed read: a result `in` a parameter that took its default argument is read after the default is freed (§1; listed as expected in the script). Script only; checked by its own runs, the formatter corpus and the cited reproductions (no compiler code).
- **Held, not landed: native-union-one-path-3d** (`fix/native-union-one-path-3d`, `5f5b9fd3`, kept in the repository): net +24 against a net negative task, and its last review round found a new refusal (an optional argument given to a callback's optional-union parameter, which the base ran). For the resume, with the audit's A20 (one door into a union box).

The owner stopped the wave at 14:44 for the usage limit; every agent finished and is archived; the resume point is the orchestrator's `STATE.md`.

## 2026-12-12 — Native ownership, integer narrowing, watch dependencies and union boxing

- A21 (`cf24deb54`). A local can use the caller's slot or collection buffer only when every successful exit returns that local. Fresh collections can again use the buffer through `catch`.
- Default owners (`bbd62da57`). A native reference result keeps its omitted argument alive in the caller until the end of the statement. The Valgrind suite now runs `review-links-engines.fa`.
- Integer narrowing (`b977a59b6` through `31cb33288`). Testing `Integer | String | Int64` against `Int64` leaves both other members on the false branch. Wider integer patterns retain the storage of each matching payload. The existing `Task.settled` type checks remain valid.
- A22 (`38028179d`, `87371ea19`). A JavaScript watch that reads a local `derived` through a retained closure renews its subscriptions on each run.
- A13 task 3d and A20 (`5b18af3bd`, `f10e924ce`). The replacement for the held patch uses the declared member when boxing arguments and results. Optional callbacks, accumulators, task results and projected fields pass the present member through the same path. The earlier native restriction on mutating a narrower place through a wider union parameter remains.

At `f10e924ce`, the LLVM-enabled workspace suite passed 1,695 tests with 9 ignored. The analyzer boundary test, 351 JavaScript runtime tests and website checks passed. Nine native regression programs passed Valgrind with leak checking at both optimization levels (`-O0` and `-O3`). The release IR oracle produced byte-identical output for all 26 benchmarks across the A20 cleanup, with the same four expected refusals.

## 2026-12-12 — Mutating through wider union parameters

Native calls now lend a selected member to a mutable union or optional parameter, including through a function value, adapter or variadic argument, and write its changed fields back on success or error. The three LLVM targets run `changed-member-of-wider-type.fa`. The follow-up review covered narrowed absence, resources in wider objects and a task that could outlive the view. See [the decision](decisions.md#mutating-a-member-through-a-wider-union-parameter-2026-12-12).

## 2026-12-13 — Writable views kept by tasks

Native tasks now keep borrowed views of wider objects, columnar rows and union or optional arguments until completion, error or cancellation. A task may pass the view to the task it returns. See [the order of writes](async.md#32-task-representation) and the regression programs `started-wider-object.fa` and `started-writable-views.fa`.

A follow-up distinguishes a returned reader from a writer. With a reader, the caller can see the call's changes immediately. Without a function summary, the task can make the changes declared by the function type. Catching an error from a named task ends the same borrows as a successful await.

## 2026-12-13 — Started variadic writes and shared task results

Native calls can now start a function that changes variadic items. A returned group of tasks can keep the same writable view until the last possible borrower ends. See [task representation](async.md#32-task-representation) and the [variadic](../packages/cli/tests/programs/started-variadic-writes.fa) and [shared view](../packages/cli/tests/programs/started-shared-views.fa) tests.

## 2026-12-13 — Compiler distribution decision

Recorded the [single-compiler distribution](decisions.md#compiler-distribution). The [migration](todo.md#compiler-distribution) remains open. The CLI is unchanged.

## 2026-12-13 — Keep the private LLVM helper

The owner revised the [distribution decision](decisions.md#compiler-distribution). Keep `fa-native` and expose only `fa`. The [remaining work](todo.md#compiler-distribution) concerns packaging and tool lookup.

## 2026-12-13 — Organize implementation decisions by topic

The [decision register](decisions.md) now records lasting choices and their reasons. The [archive](archive/decisions-2026-12-13.md) preserves the old headings and task names cited by earlier entries and code comments. Engineers and the orchestrator use the same selection rule.

## 2026-12-13 — Refresh the compiler designs and open work

The [queue](todo.md#0-next-in-order) now points to the remaining priorities. The [compiler issues](todo.md#1-trunk-follow-ups) are indexed by topic. The [December archive](archive/2026-12-13/) preserves the previous queue, component designs and parser plan. The [benchmark guide](../benchmarks/README.md) keeps the generated baseline alongside the running instructions and links to the [earlier measurements](../benchmarks/HISTORY.md).

## 2026-12-13 — Check validation coverage and release test resources on failure

The [full string differential](../packages/cli/tests/strings-differential/README.md) checks its prerequisites and completed shards. The [Valgrind sweep](../scripts/valgrind-fixtures.sh) checks each verdict against its manifest and distinguishes compiler refusals from failures. Run [its regression tests](../scripts/tests/valgrind-fixtures.sh) without LLVM or Valgrind.

The CLI and LLVM program suites [release permits on unwind](../packages/analyzer/tests/support/limiter.rs). [Workspace tests](../packages/cli/tests/workspaces.rs) stop Unix process groups on timeout or panic and wait for the direct child.

## 2026-12-13 — Reduce the LLVM IR of native builds

[Native strings](compilation-with-llvm.md#collections-and-text) share operations for decimal interpolation, comparisons, copying and cleanup. Flat arrays skip a duplicate storage check. The [per-unit pipeline](compilation-with-llvm.md#units-proofs-and-caching) keeps repeated bodies shared, prepares the runtime alongside application units and partitions native code generation within the LTO memory budget.

The [measurements](../benchmarks/results/2026-12-13-llvm-ir.md) compare LLVM instructions, compilation and execution on the original string workload and record the smaller case that remains above Rust.

## 2026-12-13 — Measure a separate LLVM runtime after an edit

Keep whole-module compilation for the fixtures. The [experiment](../benchmarks/results/2026-12-13-llvm-runtime.md) found that only 68 of 4,783 compilation attempts in the LLVM programs suite used `-O0`. The prototype also failed to link a valid freestanding program.

## 2026-12-13 — Release shared subscriptions without scanning every observer

[Reactive tracking](../documentation/advanced/reactivity.md) maintains the position of each subscription in both directions. The [shared-source program](reviews/repros/track-linear/many-observers.py) with 8,000 observers took 4.14 ms instead of 20.22 ms at `-O0` (median of nine). Live allocation for the graph rose from 2.56 to 2.88 MB. Tests cover [order across batches](../packages/cli/tests/programs/reactivity-batch-order.fa) and [variadic arguments counted from the end](../packages/cli/tests/programs/variadic-from-end.fa), including wide indices.

## 2026-12-13 — Release JavaScript providers and discarded joins

JavaScript now cleans up [owned providers](../packages/cli/tests/programs/provided-resource.foreign.fa) at scope exit and [discarded joins](../packages/cli/tests/programs/discarded-joins.fa) at statement end. Borrowed fields keep their owners. A [conditional provider](../packages/analyzer/tests/cases/references/conditional-provider.foreign.fa) that would copy a unique value now reports `MEM003`.

## 2026-12-13 — Preserve error identity and track returned tasks

[Object and error unions](../packages/cli/tests/programs/union-object-or-error.foreign.fa) can be written explicitly, including alternatives with matching fields. A structural projection onto the ordinary object selects that member on all engines. Inferred function results follow the [error return rule](../documentation/values/errors.md).

[Returned tasks](../packages/cli/tests/programs/returned-task-requirements.fa) carry their borrowed requirements through calls and module interfaces. A [recursive call](reviews/repros/alpha-types/recursive-requirement.fa) whose summary is still unknown conservatively retains every requirement. A conditional `when` subject that would copy a unique place now reports `MEM003`.

## 2026-12-13 — Project union members and wait before module cleanup

LLVM now [projects retained fields](../packages/cli/tests/programs/union-object-projection.fa) when converting between anonymous unions. [Borrowed unique fields](../packages/cli/tests/programs/union-object-projection-resource.foreign.fa) stay with their owner. The backend refuses a projection requiring an independent copy of a unique value. Optional recursive links retain their existing copy path.

The [async root](async.md) waits for detached work before releasing [module values](../packages/cli/tests/programs/detached-module-values.fa). The [remaining shutdown issues](todo.md#references-held-across-operations) include a detached task launched from a destructor.

## 2026-12-13 — Validate the ten alpha tasks together

At `8a41ffa00`, the workspace passed 1,708 tests with nine ignored. The full reference matrix, full string differential, analyzer boundary, check without LLVM and website passed. The [Valgrind sweep](../scripts/valgrind-fixtures.sh) at `-O0` reported 1,490 clean runs, 19 expected exclusions and 61 annotated build refusals. The two million-node list fixtures that timed out during review now produce the same native and wasm IR as the base at both optimization levels.

Median wall times in milliseconds against `d0903037d`, release compiler on logical CPU 7, one warmup followed by 21 alternating pairs without other builds running. Check and build use [1,000 observers](reviews/repros/track-linear/many-observers.py) in a standalone file. Execution uses [50,000 tasks](../benchmarks/async/fa/spawn.fa) and verifies the checksum.

| Operation | Base | Integrated |
| --- | ---: | ---: |
| Check | 7.99 | 8.03 |
| Build for Bun | 17.89 | 17.90 |
| Build for native at `-O0` | 318.06 | 319.69 |
| Run native at `-O0` | 8.84 | 8.77 |

## 2026-12-13 — Finish detached work before module cleanup

[Module values](../documentation/advanced/concurrency.md) stay available through the last detached task on JavaScript, including work started by another task. The [entry point](../packages/cli/tests/programs/detached-module-drop.foreign.fa) destroys them in reverse order. Once cleanup starts, all engines [stop a detached start](../packages/cli/tests/programs/shutdown-indirect.foreign.fa) before evaluating its inputs. A [local destructor](../packages/cli/tests/programs/shutdown-local.foreign.fa) can still start work earlier.

## 2026-12-13 — Keep owners alive for providers and running watches

A [temporary array](../packages/cli/tests/programs/provider-temporary-array.foreign.fa) owns its provided item through the block, including nested lookups. A [structural view](../packages/cli/tests/programs/provider-structural.foreign.fa) borrows from the original temporary. The [conditional case](todo.md#detached-calls-and-argument-lifetime) still needs each branch to preserve its owner.

On LLVM a [watch cancelling its own task](../packages/analyzer/tests/cases/advanced/11-reactivity/watch-cancels-own-task.fa) retains the frame through the callback and its cleanup. See [task cancellation](async.md).

## 2026-12-13 — Project union members through calls and moves

LLVM now reads the selected member of a [narrowed argument](../packages/cli/tests/programs/union-object-projection.fa), including [optional and nested views](../packages/cli/tests/programs/union-object-projection-views.fa). A [move between unions](../packages/cli/tests/programs/union-object-projection-resource.foreign.fa) transfers retained fields and destroys omitted fields. A [writable view](../packages/cli/tests/programs/union-object-projection-write.fa) writes changes back to the original member.

When a task could keep a temporary nested view past the call, the native backend refuses the conversion. Bind the converted record before passing it. See [remaining ownership cases](todo.md#writable-views-and-variadics).

## 2026-12-13 — Validate the ten ownership and shutdown fixes

At `4d32507a6` the workspace passed 1,709 tests with nine ignored. The full reference matrix, full string differential, analyzer boundary, 351 JavaScript runtime tests, build checks without LLVM and website passed. The [Valgrind sweep](../scripts/valgrind-fixtures.sh) at `-O0` reported 1,499 clean runs, 19 expected exclusions and 61 annotated build refusals.

Median wall times in milliseconds against `5d22ef8cb`, release compilers on logical CPU 7. Each operation had one warmup and 21 alternating pairs without concurrent builds. Check and compilation used [1,000 observers](reviews/repros/track-linear/many-observers.py). Execution checked the sums of [50,000 joined tasks](../benchmarks/async/fa/spawn.fa) and 20,000 detached tasks that each yield once and add their index to a module counter. The last two runs also checked when a module resource was destroyed. On Bun the base dropped it before the sum and the integrated version dropped it afterwards.

| Operation | Base | Integrated |
| --- | ---: | ---: |
| Check | 7.98 | 7.93 |
| Build for Bun | 18.12 | 17.91 |
| Build for native at `-O0` | 319.88 | 318.77 |
| Joined tasks on Bun | 52.39 | 52.28 |
| Joined tasks on native at `-O0` | 8.90 | 8.88 |
| Detached tasks on Bun | 27.92 | 27.98 |
| Detached tasks on native at `-O0` | 3.68 | 3.70 |
| Detached tasks and a module resource on Bun | 28.88 | 27.94 |
| Detached tasks and a module resource on native at `-O0` | 3.66 | 3.64 |

## 2026-12-13 — Keep the right owner through structural conversions

A [guarded move](../packages/cli/tests/programs/union-guarded-move.foreign.fa) transfers retained fields once. A [resource projected to plain data](../packages/cli/tests/programs/union-resource-owner.foreign.fa) keeps the original fields for its own destructor. These cases include optional records, short function returns and `try` expressions.

A [conditional provider](../packages/cli/tests/programs/provider-conditional.foreign.fa) retains the selected owner through the block, including [nested union fields](../packages/cli/tests/programs/provider-nested-view.foreign.fa). The checker rejects an attempt to take a borrowed unique element from a temporary collection. Use [an owning removal](../packages/cli/tests/programs/temporary-index-unique.foreign.fa) to transfer the element.

## 2026-12-13 — Check borrowed reactive values against writes

A [binding from a derived value](../packages/analyzer/tests/cases/advanced/11-reactivity/state-read-aliasing-binding-errors.fa) depends on the state read to compute it. The checker now accounts for those reads in calls, iterators and loops that can suspend. [Local functions and callbacks](../packages/analyzer/tests/cases/advanced/11-reactivity/state-read-aliasing-callback.fa) account for writes to captured values. Unrelated fields and [snapshots of ordinary locals](../packages/analyzer/tests/cases/advanced/11-reactivity/state-read-aliasing-snapshot.fa) remain usable.

At `06c682cbd`, the workspace passed 1,709 tests with nine ignored. The full reference and string suites, analyzer boundary, check without LLVM, 351 JavaScript runtime tests and website passed. The [same paired measurements](#2026-12-13--validate-the-ten-ownership-and-shutdown-fixes) against `511fc8173` gave 8.06 → 7.89 ms for check, 18.05 → 17.71 ms for Bun compilation, 319.94 → 319.35 ms for native compilation and 8.74 → 8.73 ms for 50,000 joined tasks natively. All three task workloads produced identical JavaScript between revisions, including the detached workload whose run median varied from 28.31 to 29.72 ms.

## 2026-12-13 — Keep task arguments alive and cancel individual tasks

A [returned task](../packages/cli/tests/programs/returned-task-place.fa) retains computed and [conditional arguments](../packages/cli/tests/programs/returned-task-conditional.fa). A call can also borrow [a reference into a task holder](../packages/cli/tests/programs/reference-parameter-shelf.fa). The checker accounts for destruction order, captures inside nested callbacks and writes by tasks a callee stores in its caller.

[Cancelling a field](../packages/cli/tests/programs/cancel-task-field.fa) selects the complete receiver and preserves [other tasks’ borrows](../packages/analyzer/tests/cases/advanced/14-async/task-sibling-cancel-errors.fa). The native executor removes a [cancelled lender](../packages/cli/tests/programs/task-cancels-lender-at-await.fa) from its wait immediately and keeps its frame alive for the borrower.

[Joins](../packages/analyzer/tests/cases/advanced/14-async/cancel-join.fa) account for cancellation unless the checker proves the inputs fresh. A cancelled member can fail `Task.all` or win `Task.any`. `Task.settled` reports the cancellation in that member’s outcome.

At `baa38c1a9`, 1,709 workspace tests passed with nine ignored. The full reference and string suites, analyzer boundary, check without LLVM, 351 JavaScript runtime tests and website passed. Valgrind at `-O0` reported 1,523 clean programs, 19 expected cases and 61 excluded from the build. The [paired measurements](#2026-12-13--validate-the-ten-ownership-and-shutdown-fixes) against `1f2cd2852` gave 8.15 → 7.99 ms for check, 18.42 → 18.24 ms for Bun compilation, 319.33 → 319.82 ms for native compilation and 8.97 → 8.92 ms for 50,000 joined tasks natively. All three JavaScript programs were byte-identical. The module resource case went from 28.80 → 30.40 ms to 29.14 → 29.28 ms on a 51-pair repeat.

## 2026-12-14 — Preserve field aliases, callback borrows and record owners

The checker accounts for [unnamed operands held across suspension](../packages/analyzer/tests/cases/references/callback-watch-held.fa), named captures, private module values and [methods passed through generic constraints](../packages/analyzer/tests/cases/references/callback-generic-method.fa). Two callbacks can still share a conservative summary of the values lent to them.

An [alias of an owned field](../packages/analyzer/tests/cases/references/owned-field-alias.fa) follows replacement of that field. Explicit references to a narrowed payload expire on replacement. Changing a reference between incompatible optional layouts now gets a diagnostic. Optional string calls check [unproven indices](../packages/analyzer/tests/cases/values/07-strings-and-characters/utf16-optional-receiver.fa), and native conversion reads the stored integer width before widening.

[Recursive record conversions](../packages/cli/tests/programs/record-conversion-recursive.foreign.fa) preserve retained fields and release omitted ones. The selected owner survives a [synchronous conditional borrow](../packages/cli/tests/programs/record-conversion-conditional.foreign.fa). The checker or native backend diagnoses unsupported combinations of resource layouts. See the [remaining cases](todo.md#writable-views-and-variadics).

Three older reports already passed at `311521799`. The [started local function](reviews/repros/closure-escape-1/engineer/started-copied-function.fa) freed all nine allocations under Valgrind at both optimization levels. Reading `first(items).resources[0].value` through a returned reference printed the same value as the direct read on Bun, Node and native. Cancelling a task suspended in a three-second sleep after ten milliseconds let Bun and Node exit in under 50 ms.

Integration review found that a [callback capturing a narrowed field](../packages/cli/tests/programs/captured-reference-narrowed-field.fa) could read its presence bit as the first integer after replacement. The capture and initializer now share the layout decision. The independent review repeated 38 native Valgrind runs over 19 programs at both optimization levels. Four ordinary capture controls retained identical LLVM IR and executables.

At `bf1ac324d`, the workspace passed 1,710 tests with nine ignored. The full reference and string suites, analyzer boundary, check without LLVM, 351 JavaScript runtime tests and website passed. The [paired measurements](#2026-12-13--validate-the-ten-ownership-and-shutdown-fixes) against `311521799` gave 8.08 → 7.93 ms for check, 18.13 → 17.75 ms for Bun compilation, 320.53 → 318.90 ms for native compilation and 8.81 → 8.96 ms for 50,000 joined tasks natively. All three task workloads produced identical JavaScript between revisions.

## 2026-12-14 — Schedule indirect tasks and preserve their inputs and results

A [detached call through a function value](../packages/cli/tests/programs/indirect-detached.foreign.fa) schedules its body after evaluating its arguments. The LLVM adapter keeps consumed inputs until the call takes them. [Short callbacks](../packages/cli/tests/programs/indirect-short-lambda.fa) accept their full declared signature on WebAssembly.

JavaScript releases [unclaimed results](../packages/cli/tests/programs/task-outcome-unclaimed.foreign.fa), including those discarded by a join. It also cleans up [inputs of a task cancelled before its first turn](../packages/cli/tests/programs/task-input-before-body.foreign.fa) and unbound parts of [parameter patterns](../packages/cli/tests/programs/task-input-pattern.fa). A cancelled task no longer resumes its body after [yielding](../packages/cli/tests/programs/task-outcome-yield.fa).

An [uncaught entry error](../packages/cli/tests/programs/entry-uncaught.foreign.fa) waits for detached work and runs the module destructors before reporting the error. A [fatal stop](../packages/cli/tests/programs/entry-uncaught-stop.foreign.fa) ends the asynchronous program immediately. A caught error leaves other tasks runnable.

[Observers calling local functions](../packages/cli/tests/programs/observer-local-functions.foreign.fa) preserve access to the borrowed environment. Ordinary locals read directly retain their snapshot semantics. A [unique watch capture](../packages/cli/tests/programs/observer-unique-live.foreign.fa) sees the current owner. The checker applies [generic copy conditions](../packages/cli/tests/programs/observer-generic.foreign.fa) to mutable dependencies of derived values.

Validation at `1a23d29fd` passed formatting, clippy, the workspace (1,711 passed, 9 ignored), both full reference and string suites, the analyzer boundary, the build without LLVM, the site checks and build, and all 355 JavaScript runtime tests. The six native exit checks at both optimization levels showed no invalid accesses or definite leaks. Some runtime storage remained reachable at process exit.

Paired release medians against `3f7d7f96b`, in milliseconds, were 8.10 → 7.97 for checking, 18.28 → 18.10 for a Bun build and 320.08 → 319.07 for a native build. Joining 50,000 tasks took 8.83 → 8.90 on native and 53.33 → 53.55 on Bun. A separate 41-pair Bun run of 100,000 calls took 61.61 → 63.58 with ordinary inputs and 101.41 → 107.79 with transferred inputs. Capturing inputs directly in the cleanup callback removed two arrays and recovered 1–2% against the first fix in two 81-pair runs. Cancellation still has a cost.

Checking 3,200 derived declarations took 30.81 → 31.45 ms. Compiling 120 mixed observer captures at native `-O0` took 55.95 → 69.61 ms. Those observers now return 12 instead of 3. The plain capture control took 54.97 → 54.35 ms.

## 2026-12-14 — Keep temporary owners through their last borrowed use

[Optional method calls](../packages/cli/tests/programs/optional-evaluated-place.foreign.fa) evaluate their receiver once and update the selected place. [A function value](../packages/cli/tests/programs/optional-union-lending.foreign.fa) borrows an optional argument through the same conversion as a direct call. JavaScript preserves a [reference returned by an awaited optional call](../packages/cli/tests/programs/optional-await-reference.foreign.fa). LLVM still lacks that call form.

A [fresh optional record](../packages/cli/tests/programs/optional-field-move.foreign.fa) transfers its selected field to the new owner and releases its siblings. A resource with its own destructor must stay whole. Parentheses preserve the transfer through a chain.

A [provided reference](../packages/cli/tests/programs/provider-reference-owner.foreign.fa) keeps the temporary array containing its item through the providing block. Ordinary [default arguments](../packages/cli/tests/programs/provider-default-owner.fa) can supply that storage. Pass a unique owner explicitly when borrowing from it through a return value. Omitting it now gets `REF004` because JavaScript releases the default at function exit.

Native calls release a [writable temporary](../packages/cli/tests/programs/temporary-failing-argument.foreign.fa) if evaluating the next argument fails. The writable slot also serves optional receivers. JavaScript releases [borrowed collection temporaries](../packages/cli/tests/programs/borrowed-collection-temporaries.foreign.fa) at statement end.

The cleanup audit compared 524 cited programs. The generic local task in [captures.fa](reviews/repros/js-task-one-path-move/captures.fa) is now cancelled on Bun and Node as on native. The audit also isolated a [generic join](reviews/repros/cleanup-2026-12-14/settled-result.foreign.fa) that loses the destructor of a successful result.

A [common field of a temporary union](../packages/cli/tests/programs/optional-union-field-move.foreign.fa) moves from the active member even if the field offsets differ. [Optional calls on collection lookups](../packages/cli/tests/programs/optional-lookup-place.foreign.fa) borrow the original item and skip the call if the lookup misses.
JavaScript keeps a [fresh collection](../packages/cli/tests/programs/optional-fresh-lookup.foreign.fa) alive until the call finishes, including when a lookup misses.

[Consecutive optional lookups](../packages/cli/tests/programs/optional-nested-lookup.foreign.fa) preserve the address of the selected element. Mutations reach the collection and a borrowed item is released only with its owner.
[Moving a unique element out of that lookup](../packages/analyzer/tests/cases/value-semantics/optional-borrowed-lookup.foreign.fa) gets `MEM002`. That rule already applied to a direct lookup. A user method that returns an owned value remains valid.

The checker rejects [conditional write targets](../packages/analyzer/tests/cases/references/conditional-write-errors.fa). [Borrowed aliases of inline fields](../packages/analyzer/tests/cases/references/optional-ownership.fa) stay valid when the enclosing object changes the field in place. Replacing the enclosing optional or removing a borrowed element still invalidates its reference.

[Lazy callbacks](../packages/analyzer/tests/cases/collections/lazy-effects.fa) can invalidate a borrowed value when the iterator runs. A [callback reading a captured array](../packages/cli/tests/programs/lazy-capture-facts.fa) can test its current length before indexing it. An earlier length check may no longer hold when the callback runs.

[Iterator reductions](../packages/cli/tests/programs/reduce-iterator-owners.foreign.fa) release the previous accumulator when a borrowing step replaces it. If reading the next element fails, the reduction releases the pending value. Native [callback adapters](../packages/cli/tests/programs/reduce-generic-projection.foreign.fa) transfer the selected resource out of a returned record, including an optional payload.

[Indirect calls on writable temporaries](../packages/cli/tests/programs/indirect-mutable-temporary.foreign.fa) release the modified value on both return and failure. This uses the same slot as direct calls.

[Generic settled results](../packages/cli/tests/programs/task-settled-generic.foreign.fa) on JavaScript keep the destructor of a successful value. Cancelled and failed inputs skip it. The generated cleanup checks for a no-op destructor before traversing a generic result array. Concrete primitive output stayed byte-identical.

Validation at `5074af3ad` passed formatting, clippy, the workspace (1,711 passed, 9 ignored), the full reference and string suites, the analyzer boundary, the build without LLVM, the site checks and build, and all 356 JavaScript runtime tests. The 18 new programs supported by LLVM produced matching output at `-O0` and `-O3` in 36 clean Valgrind runs with leak checks.

Paired release medians against `662f06065`, in milliseconds, were 8.10 → 7.97 for checking, 18.38 → 18.06 for a Bun build and 320.74 → 318.97 for a native build. Joining 50,000 tasks took 8.74 → 8.76 on native and 53.30 → 53.56 on Bun. A focused check of 130 iterator chains took 73.7 → 76.0 ms after accounting for delayed callback effects. The generated JavaScript for that control stayed byte-identical.

## 2026-12-14 — Organize open work as Obsidian notes

The [task index](todo.md) links to one note per action. [Obsidian Bases](tasks.base) reads status, area, queue rank and earlier identifiers from those notes. The [reproduction test](../packages/cli/tests/cited_reproductions.rs) reads the index and the notes together. It checked the same 433 programs before and after the migration.

## 2026-12-14 — Retire the manual task index

The [task notes](tasks/) now supply the queue, the [Obsidian views](tasks.base), the [task CLI](../AGENTS.md#task-cli) and the [reproduction test](../packages/cli/tests/cited_reproductions.rs). Earlier journal entries refer to the [last manual index](https://github.com/Gin-Quin/Fa/blob/bea1ca31864e81642583f9dec28d55d6fd7c67f3/design/todo.md).

## 2026-12-14 — Track alpha prerequisites and verify shared payloads

The [task CLI](../AGENTS.md#task-cli) and [Obsidian views](tasks.base) now include milestones. The consolidated queue at `1a904fba1` contains 147 open alpha tasks, including 126 in the backlog. All 108 dependency links across milestones resolve without cycles. The workspace passed 1,711 tests with 9 ignored, along with the task CLI tests and the site checks and build.

[Global synchronization payloads](tasks/Remap%20global%20Sync%20payloads.md) already survive publication and substitution. The original regressions passed, including the cross-file generic factory on Bun and native.

The task-borrow regressions for [function values](tasks/Track%20task%20facts%20through%20function%20values.md), [captured locals](tasks/Track%20tasks%20borrowing%20captured%20locals.md) and [returned holders](tasks/Track%20tasks%20inside%20returned%20holders.md) also passed on `1a904fba1`. The analyzer rejected all four scope escapes with `CONC018`. Both positive fixtures printed the expected values on Bun and native.

## 2026-12-15 — Native scheduling, worker messages and the static helper

A native executor [checks completed worker calls](tasks/Investigate%20intermittent%20native%20worker%20deadlocks.md) before declaring a deadlock. A producer publishes a complete wake. The destination [withdraws it once](tasks/Unlink%20a%20cancelled%20native%20wake%20exactly%20once.md) so cancelling one task preserves its neighbors.

[JavaScript worker messages](tasks/Preserve%20deeply%20nested%20JavaScript%20worker%20values.md) preserve shared handles and deeply nested values on the way to a worker and back. Ordinary record fields can share names with the transport's metadata.

The [static helper](tasks/Link%20the%20native%20helper%20with%20static%20LLVM.md) links the ORC JIT. [Separating the public command](tasks/Keep%20LLVM%20out%20of%20the%20public%20command.md) and [finding installed tools](tasks/Resolve%20bundled%20tools%20relative%20to%20the%20installation.md) remain open.

The [backtrace measurements](tasks/Preserve%20file%20and%20line%20information%20in%20backtraces.md) support keeping line tables. The existing [native error printer](tasks/Print%20native%20errors%20with%20Mutex%20payloads.md) prints an opaque mutex in both constructed and caught errors.

In ten alternating runs at `-O3`, one million consecutive yields took a median 82.0 ms at `890b04cb9` and 87.4 ms at `800260f04`. Draining an empty queue now performs an atomic exchange.

Validation of `5fff5e1ba` passed 1,711 workspace tests with nine ignored, the full reference and string suites, the analyzer boundary, 367 JavaScript runtime tests, the website checks and the build without LLVM. Valgrind at `-O0` reported 1,588 clean programs, 19 expected results and 62 annotated build exclusions. The four changed worker programs passed native leak and Valgrind checks at both optimization levels. The executor passed ASan and UBSan. Three worker programs produced the expected results in 72,000 runs across one and four cores. The static pair passed version, check and native JIT in an isolated Linux environment without installed LLVM or Bun.

## 2026-12-15 — Compiler distribution and native task ownership

The [public command](tasks/Keep%20LLVM%20out%20of%20the%20public%20command.md) uses the private helper for operations that need LLVM. The shared request types live in the native API package. The public command can check a project without loading the backend.

A native [pool submission](tasks/Evaluate%20worker%20pool%20submissions%20before%20reserving%20room.md) evaluates the receiver and work in call order before reserving queue capacity. A suspended argument leaves the slot available. A prepared closure remains owned until transfer, including when its submitter waits for space.

The [reproduction checks](tasks/Check%20reproductions%20linked%20from%20task%20notes.md) follow relative links in task notes. A package and its member files count as one program. A refusal marker must match the reported diagnostic.

Native locking keeps the [selected mutex](tasks/Keep%20the%20selected%20native%20mutex%20alive%20across%20a%20reactive%20flush.md) alive until the lock attempt has taken responsibility for it. A watch can replace the original binding during that attempt. The guard still refers to the original mutex, including across suspension and cancellation.

Both commands [identify the same installation](tasks/Resolve%20bundled%20tools%20relative%20to%20the%20installation.md) from its public and private entries. Private tools follow the moved tree, including sibling directory links and versioned executables. Hosted builds keep using the chosen linker with spaces or colons in the path. Explicit runtime settings and developer lookup still work.

Validation of `e01187949` passed 1,727 workspace tests with nine ignored, the full reference and string suites, the analyzer boundary, 367 JavaScript runtime tests and the website checks. Without LLVM, Cargo checks passed with unused dependency warnings for `inkwell` and `tempfile`. Both new pool and both lock programs passed native leak and Valgrind checks at O0 and O3. Seven programs produced their expected outputs in 168,000 runs on one and four cores. The public release binary contains no LLVM code symbols. The staged Linux x86-64 layout passed 56 command checks and eight C consumer runs after relocation in an isolated host with GCC, without preinstalled LLVM or Bun.

## 2026-12-15 — Linux installation and compiler checks

The [Linux x86-64 package](tasks/Automate%20compiler%20packaging%20and%20installation.md) installs a complete directory under a new local name. The [build instructions](../scripts/packaging.md) specify the pinned tools, notices and host requirements. The public command is the only entry on the search path. The same check verifies the loaded libraries and their required versions before packaging and before moving the installation into place.

The [clean host test](../scripts/tests/clean-host.sh) exercises default commands, native and WebAssembly builds, a live edit and C clients after moving the installation. It verifies the relocated linker and LLVM library in the same process for the executable and both shared builds.

The [installation guide](../documentation/getting-started/installation.md) covers the archive, source builds and checks for each local target. It explains how to activate a moved installation and use the public command when the directory name contains a colon.

JavaScript tasks [check cancellation before registering a wait](tasks/Check%20cancellation%20before%20registering%20JavaScript%20waits.md). A cancelled waiter releases a consumed child once. Ready operations still complete, including a receive that becomes ready during a reactive flush.

Validation of `0d4542476` passed 1,727 workspace tests with nine ignored, full reference and string suites, analyzer boundary checks, 372 JavaScript runtime tests and the website checks. The check without LLVM passed with two unused dependency warnings. The two admission programs matched their expected output under native leak checks and Valgrind at O0 and O3. The public executable had no LLVM code symbols. The fresh Linux archive passed the clean host test, 56 relocated command checks, eight C client runs and four path checks. No release was published.

## 2026-12-13 — Compare compiler performance across languages

The [compiler benchmark](../benchmarks/README.md#cross-language-compilation) now runs Hello world and generated projects through five native toolchains and compares the Fa and TypeScript web workflows on Bun. The original Fa suite remains the default.

## 2026-12-15 — Task results and ownership checks

A [completed native task](tasks/Drop%20only%20the%20active%20outcome%20of%20a%20failed%20native%20task.md) releases only its actual outcome. An unclaimed failure drops the error without running a destructor for a success value. This also applies when a pool job loses its caller.

[JavaScript record constants](tasks/Escape%20JavaScript%20fields%20consistently%20in%20compile-time%20records.md) use the same property names as ordinary records. Reads, copies and discriminant tests now find fields such as `constructor` and `toString`, including in nested values.

A [JavaScript mutex wait](tasks/Stop%20cancelled%20JavaScript%20tasks%20at%20the%20wait%20boundary.md) holds its grant until the caller takes it. Cancellation releases an unclaimed grant to the next waiter. [Sharing a mutex with a worker](tasks/Keep%20local%20waiters%20when%20a%20JavaScript%20handle%20becomes%20shared.md) preserves local waiters and the yield budget for ready operations. Other waits and channel promotion remain open.

[Imported generic owners](tasks/Retain%20generic%20owner%20parameters%20in%20imported%20copy%20checks.md) retain the copy requirements of parameters that do not appear in their fields. Publication follows direct public declarations and nested names. Paths through an alias still need [the exact declaration supplying the child](tasks/Retain%20the%20declaration%20that%20supplies%20nested%20type%20names.md).

At `e4f44c5b2`, the workspace passed 1,732 tests with nine ignored. The full reference and string comparisons, analyzer boundary, check without LLVM, 387 JavaScript runtime tests and website checks passed. The build without LLVM retains two unused dependency warnings. Changed native examples matched their output under leak checks and Valgrind at O0 and O3. Additional checks covered 42 mutex handoff packages, 45 promotion cases, 16 worker controls and 40 owner cases. Both analysis paths agreed on 88 further packages, including the outstanding default argument, nested name and re-export cases.

## 2026-12-16 — Worker pool admission and compiler checks

A [JavaScript worker pool](tasks/Pass%20available%20JavaScript%20pool%20capacity%20to%20the%20next%20live%20submitter.md) now reserves a free queue position for the next live submitter. A cancelled submitter returns the position even after selection, and a cancelled queued job leaves the queue. New arrivals can no longer displace the selected caller.

The formatter keeps an [expression body](tasks/Make%20formatting%20expression%20bodies%20idempotent.md) at the same indentation on successive passes. It measures the lines joined around [wrapped arguments](tasks/Keep%20call%20arguments%20split%20around%20wrapped%20arguments.md), [multiline operands](tasks/Keep%20operation%20breaks%20around%20multiline%20operands.md) and [call chains](tasks/Stabilize%20call%20chains%20around%20multiline%20links.md). A selected argument whose prefix now wraps keeps the opening split.

The analyzer [indexes enclosing type names](tasks/Index%20enclosing%20type%20declarations%20during%20key%20construction.md) as it builds declaration keys. Each lookup resumes at the first unexamined symbol in its lexical parent. The index preserves the first declaration and sees later additions after a miss.

At `15715765f`, the workspace passed 1,755 tests with nine ignored. The full reference and string comparisons, analyzer boundary, check without LLVM, 395 JavaScript runtime tests and website checks passed. The integrated compiler passed 120 pool runs across 30 builds, 201 formatting passes and 200 checks on 67 inputs, and 162 declaration checks on 54 sources. For 32, 64, 128 and 256 lookups, the analyzer decoded each enclosing type name once. All 24 native runs of the legal loop controls matched their expected output under Valgrind.

## 2026-12-16 — Loop reference origins

A loop now follows [reference origins](tasks/Close%20loop%20reference%20origins%20before%20accepting%20writes.md) until the existing places settle. The cutoff applies only while a pass still creates a place, advances the time or lengthens a closure path. A write through a chain of mutable references is refused however long the chain. A loop that keeps creating origins still stops at the cutoff, which [a summary at the loop head](tasks/Summarize%20growing%20reference%20origins%20at%20loop%20heads.md) must replace. A chain of 64 links takes 327 ms instead of 90 ms. Short loops cost the same.

Whole-file rounds cannot settle an import cycle. Reproductions show a requirement lost beyond four files, a valid program refused for a copy seen in an early round, and interfaces that alternate or grow without end. The notes on [copy checks](tasks/Propagate%20generic%20copy%20checks%20through%20import%20cycles.md) and [blocking requirements](tasks/Propagate%20blocking%20requirements%20through%20import%20cycles.md) now ask for a fixed point over the facts of the cycle. A cycle whose interfaces [never settle](tasks/Refuse%20cyclic%20interfaces%20that%20never%20settle.md) needs a refusal.

A first fix for [an edit inside a cycle](tasks/Settle%20an%20edited%20file%20with%20its%20import%20cycle.md) failed its review and stays off the trunk. The note records the nine findings with two reproductions and waits for the copy fixed point.

At `e907345fb`, the workspace passed 1,759 tests with nine ignored. The analyzer boundary, check without LLVM and website checks passed.

## 2026-12-16 — Implicit destructors in module initialization

A declaration that produces a resource now [uses what its destructor reads](tasks/Initialize%20module%20values%20used%20by%20implicit%20destructors.md). The module values behind an implicit `destroy` are initialized before the entry, in order, with the helpers the destructor calls. The rule covers a local resource, a module resource, an array, a named-union payload and a destructor declared in another module. A resource type that nothing produces initializes nothing. A cycle through a destructor is `MOD007`. Analysis of 1,000 imported resources costs about 3.5% more.

Four cases stay open, each with its reproductions. A resource whose type is [a generic instance that no code spells](tasks/Resolve%20the%20methods%20of%20a%20generic%20instance%20that%20no%20code%20spells.md), or a type declared in a namespace, can still be missed: a first repair of the lookup introduced regressions and was reverted. A construction that [omits a field](tasks/Include%20omitted%20field%20defaults%20in%20module%20initialization.md) does not yet use what the default reads. Code that [cannot run](tasks/Count%20only%20the%20code%20a%20declaration%20can%20run%20in%20module%20initialization.md) still counts as a use. A call through [an unchanged forwarder](tasks/Recheck%20calls%20through%20unchanged%20forwarders%20after%20a%20method%20edit.md) keeps a stale answer after a method edit.

The checks of [recursive type arguments](tasks/Reject%20recursive%20type%20applications%20that%20change%20their%20own%20arguments.md) failed their reviews and stay off the trunk. The note records the cases found.

At `49cd58f2d`, the workspace passed 1,763 tests with nine ignored. The analyzer boundary, check without LLVM and website checks passed. The reviews ran 153 programs on Bun and native in both analysis modes, 46 generic examples, 18 Valgrind checks and edits with undo in reused analyses.

## 2026-12-16 — Omitted field defaults in module initialization

A construction that omits a field now [counts as a read of what the default reads](tasks/Include%20omitted%20field%20defaults%20in%20module%20initialization.md), at that construction. The module values behind the default are initialized before the entry and take part in `MOD007` cycles, through calls, nested defaults and implicit destruction. A construction that gives the field keeps no such read.

The rule covers the defaults defined in the constructing file. A folded default of another file still [loses its destructor reads](tasks/Carry%20the%20destructor%20reads%20of%20a%20folded%20field%20default%20across%20files.md). Constructions in code that never runs still count, with false `MOD007` errors, until [only evaluated code counts](tasks/Count%20only%20the%20code%20a%20declaration%20can%20run%20in%20module%20initialization.md). The reviews also recorded five defects of the trunk: [opaque defaults filled with `none`](tasks/Diagnose%20opaque%20defaults%20before%20filling%20optional%20fields%20with%20none.md), [standalone bindings on JavaScript](tasks/Keep%20standalone%20bindings%20visible%20to%20field%20defaults%20on%20JavaScript.md), [defaults through `Partial`](tasks/Preserve%20field%20defaults%20through%20Partial.md), [functions re-exported through namespace aliases](tasks/Resolve%20functions%20re-exported%20through%20namespace%20aliases.md) and [native storage of generic specializations](tasks/Share%20native%20module%20storage%20with%20generic%20specializations.md).

The landing took five review rounds. The last three were about cost: shared, nested and repeated selections now hand each declaration its keys once, and 42 paired timings stay under 5%.

At `51204c2a9`, the workspace passed 1,766 tests with nine ignored. The analyzer boundary, check without LLVM and website checks passed. The reviews ran 31 programs on Bun and native in both analysis modes, 20 Valgrind checks and 32,495 generated dependency graphs.
