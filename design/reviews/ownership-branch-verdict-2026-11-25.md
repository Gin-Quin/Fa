# Verdict on `refs/archive/feature/ownership` (`0807b0de`)

Written 2026-11-25, 02:04 → deadline 03:34. Sections 1 to 3 were written before the earlier review was opened. Nothing in the repository was changed; the branch's `fa` was built in the worktree's own `target/` for probes; scratch is under `/tmp/ownership-verdict/`.

## 1. Verdict

**Keep parts, leave the branch.** About 1,200 lines of it are worth porting (a category query, a control-flow liveness, the `MEM004` report with its machine-applicable `copy` fix, `MEM005`, and the tests and migrated fixtures). The other ≈ 23,000 lines are three other projects that neither goal needs: a provenance machine for closures and callables (≈ 5,300 lines in the analyzer), a rewrite of the compile-time interpreter around loans (≈ 5,000 lines), and converting copies on every engine (≈ 2,200 lines).

The reason in one sentence: the branch answers "who may still read this value later" with an interprocedural, per-callable, per-version provenance graph, where one conservative rule (a value read by code that runs later is never moved) gives the same safety in about fifty lines, and the measured result is a checker that is 2× slower on plain code, cubic on call chains, still accepts an aliasing program, and after 118 commits does not yet enforce half of its own specification.

Do not continue the branch, and do not merge it and clean afterwards: there is no point on it that is both complete and small.

### The evidence behind the verdict (probes, both binaries in debug, Bun)

| Probe | Trunk `main` | Branch | Meaning |
| --- | --- | --- | --- |
| `fa check`, 400 plain functions (`bench/plain400.fa`) | 0.21 s | 0.40 s | 2× on code with no closure at all |
| `fa check`, 400 functions each calling the previous one (`bench/chain{100,200,400}.fa`) | 0.07 / 0.14 / 0.29 s | 0.44 / 2.64 / 19.6 s | cubic; not profiled: the candidates are the fixed points over calls (`ownership_reads`, `check/moves/concrete.rs:373-435`, and the readiness and retention propagation); 1,500 functions did not finish in 2 minutes (trunk: 1.9 s) |
| `let (items, count) = pair` then `mutable other = items; other.push(5)`, `pair[0]` read after (`probes/q7.fa`, object form `r2.fa`) | `7` (correct) | **`8`**: accepted, and the pattern binding aliases its owner | the branch removed the copy without checking pattern bindings as stores: a regression of soundness |
| `g2.fa`, a function value in an array reads a moved module value | `4 4` (wrong) | `MEM004` | trunk hole, known |
| escaping lambda reads `items`, then `mutable other = items; other.push(4)` (`probes/q1.fa`) | `4` on Bun, `3` on native | `MEM004` | trunk hole, same family |
| `start do { items.length }`, then the same store (`probes/r1.fa`) | `4` on Bun, `3` on native | `MEM004` | trunk hole, same family |
| function value in an object field at module level (`probes/q4.fa`) | `4 4` on Bun, `3 4` on native | `MEM004` | trunk hole, same family |
| analyzer unit and case tests of the branch | — | all pass | the branch is green on what it tests |

The four trunk holes are one hole: the last-use rule of `packages/analyzer/src/check/moves.rs` (135 lines) does not count a reader that runs later (an escaping function value, a started block, a function reading a module value). Only the JavaScript target shows it, because native copies captures at creation. No part of the branch is needed to close it.

A second fact about the trunk, found while reading: last use is decided **twice** today. The analyzer sets `MOVE` from the walk order; the native lowering has its own syntactic liveness (`packages/codegen-llvm/src/lower/ownership.rs:2204-2581`: `movable_local`, `is_returned_local`, `is_last_use`, `exclusive`, `reassigned_after`, `uses_of`, about 370 lines) that moves values the analyzer did not flag. That breaks "the analyzer computes a fact once and the engines read it", and it is the place the branch's good idea should go.

## 2. What is worth keeping

Lines are the lines on the branch (code / tests where it matters). "Goal": S = soundness of moves on the trunk, C = the explicit-copy discipline (`MEM004`), — = neither.

| Path on the branch | Lines | What it gives | Quality as it is | Porting onto today's `main` | Goal |
| --- | --- | --- | --- | --- | --- |
| `packages/analyzer/src/check/moves/graph.rs` | 478 | An event graph per body built after the walk (source order, branches, loop back edges, failure edges to the `catch`, `return`/`break`/`continue`), and `later_uses`: the liveness the specification asks for ("a control-flow property, not the last textual occurrence") | Good: one mechanism, readable, no table per construct beyond the control-flow forms. Weak points: one backward traversal per stored owner (quadratic in a long body), `tree.clone()` per node, reads supplied by the huge `ownership_reads` | **Reduce to about 350 lines**: keep the builder, replace the per-owner traversal by one backward pass over bit sets, feed it the reads the walker already records plus the pin rule of task 1. It then replaces both the walk-order rule of `moves.rs` and the 370 lines of native liveness | S (precision, one fact for all engines), C (the "used again on line N" witness) |
| `packages/analyzer/src/types/ownership.rs` (+ `ownership/tests.rs`) | 286 / 652 | `TypeStore::ownership(type)`: ordinary, structure, unique, shared handle, dependent, unresolved; iterative, cycle-safe; `is_structure`, `is_unique` | Clean. Not memoized (a walk per query), `takes_task_parameter` duplicates main's `consumes_parameter`/`owns_unique` | **As is**, then make main's `owns_unique` and `consumes_parameter` call it, and memoize per type once payloads are final | C (S does not need categories: the move fact is the same for every type) |
| `packages/analyzer/src/check/moves/copies.rs`: `report_structure_copy`, `explicit_copy_edits`, `explicit_copy_edit`, `copy_reads_place`, the loop of `finish_copy_checks` without its module-owner, pending-task, projection and default branches | ≈ 200 of 570 / 544 | `MEM004` at a store of a structure read from a place that is not its last use, with the later use as a note and `copy` as a machine-applicable fix | Acceptable once the four special branches are gone (each exists for a mechanism to leave) | **Reduce to about 150 lines** | C |
| `Fix` and `TextEdit` on `Diagnostic` (`packages/analyzer/src/diagnostics/mod.rs` +28, `packages/language-server/src` +180, `packages/cli/src/report.rs` +56) | ≈ 260 | Machine-applicable corrections: the code action in the editor and what makes the fixture migration mechanical | Acceptable, self-contained | **As is**, under its own name ("diagnostic fixes"), before `MEM004` | C |
| `packages/analyzer/src/lower/copies.rs`: `result_inputs`; `check/moves.rs`: `record_copy_sources` | 20 + 12 | A store through `if`/`when`/`catch`/`??`/block is a store of each branch's result: lets both exclusive branches move | Clean | **As is** | S, C |
| `packages/analyzer/src/check/errors.rs` (+22), `check/error_payload_tests.rs` (80), `MEM005` in `diagnostics/codes/advanced.rs`, the paragraph of `documentation/values/errors.md` | ≈ 130 | An error payload cannot own a unique value | Clean, complete, has no `.fa` fixture | **As is** plus one fixture, under its own name | — (a unique-value rule) |
| Liveness unit tests of `check/moves/concrete.rs:686-1049` (about 15 of 33: branches, back edges, return before a later read, failure edges, replacement, alias and local-call reads) and of `copies.rs:576-760` | ≈ 350 | The acceptance cases of the two goals, already written | Good | **As is** with each task | S, C |
| The fixture migration: 109 existing `.fa` files with ≈ 219 `copy` inserted (96% for `MEM004` only), the inline sources of `packages/codegen-llvm/tests/*.rs` | — | The migration `MEM004` needs, already done by hand once | Good; five forms cover almost all of it | **Re-derive with the fix** (`fa check` + apply `copy`), then compare with the branch's text form by form; do not cherry-pick blindly, main has 99 new fixtures | C |
| `packages/codegen-js/runtime/copy.js`: the work stack of `faCopy` | ≈ 60 | A recursive copy that does not grow the JavaScript stack (an obligation of the page) | Clean, but interleaved with `faCopyAs` | **Reduce to about 40 lines** (without the conversion plans), own name | — |
| Documentation: the category clarifications of `documentation/advanced/memory-management.md` (`InlineArray`/`CArray`, composites of handles are ordinary, the open `Error` is a structure, `MEM005`) | ≈ 15 | Rules that the category query implements | Fine | **As is** with the category query | C |

Total to port: about 1,200 lines of code and about 1,000 lines of tests, in six small pieces, none of which touches the interpreter and only one of which touches the native lowering (to delete code).

## 3. What to leave

Each with its reason.

**The provenance machine for closures and callables** (analyzer, ≈ 5,300 lines with tests, 11 new tables in `Analysis`, 16 new fields in the walker, two new components in every flow state):

- `check/moves/readiness.rs`, `readiness_calls.rs`, `readiness_sources.rs` (1,172): whether execution has reached a local function's declaration, per borrowed and owned entry, propagated through calls. It serves a rule the branch added to the language (one environment per declaration, no function value before it). Published as `named_function_readiness`, which no engine reads.
- `check/callable_values.rs` (829), `check/retention.rs` (657), `check/capture_handles.rs` (378): which function a slot holds at each read, whether a callee keeps a callable parameter, handles of local callees. Three interprocedural summaries with `Pending` states (167 occurrences of "pending" in this group) to decide precisely when a captured value is still read.
- `check/moves/source_facts.rs` (418), `origins.rs` (148), `versions.rs` (142), `borrowed_calls.rs` (180), `flow/ownership.rs` (452): the same question asked four more ways (stable owner identities across analysis clones, storage origins of aliases, owner versions after a replacement, witnesses for borrowed calls). `ownership_sources` and `capture_types` are read by no backend.
- `check/moves/captures.rs`, `capture_fixes.rs` (809), `globals.rs` (129), the pending-task tracking in `check/tasks.rs` (+200) and `check/provenance.rs` (+142): move a structure into an escaping closure at its last use, keep module owners and owners borrowed by pending tasks live, per version. The conservative rule (pinned by any later reader) replaces all of it; the precision can come back later, one case at a time, if real code asks for it.
- `ownership_reads` and its helpers in `check/moves/concrete.rs` (≈ 480 of 679 lines): a fixed point over every call, the first suspect for the cubic check time.

**The compile-time interpreter rewrite** (`packages/interpreter/src` +3,896 −1,123, `packages/analyzer/src/comptime` ≈ +1,130): references become out-of-band loans, every operand becomes `Value | Loan`, callbacks run on original storage. In a copy-on-write interpreter a move changes no result: the whole ownership part is one nine-line instruction. The rest is a new reference model with three parallel projection walks, callbacks dispatched on builtin path strings, a publication check that exists only because of the loans, a revision counter because the interpreter runs before its facts exist, and a change of semantics hidden inside (effects before an error are kept). Another project; as written, tangled.

**Converting copies** (`types/ownership/conversions.rs` 286, `projection.rs` 178, `codegen-llvm/src/lower/converting_copies.rs` 855, `codegen-js/src/generate/converting_copies.rs` 205, `comptime/copy_plans.rs` 199, `interpreter/src/copies.rs` 244, `Analysis::copy_inputs`): the rule "the item type of a structure is invariant; changing it needs `copy`" and its implementation on four engines. It is a language rule the branch added (sections "Structural projections" and "Converting structures"), not a consequence of moves or of `MEM004`; natively it is a third structural walker beside the copy and conversion ones and recurses on the native stack. To decide and land under its own name, or not at all.

**Default arguments that borrow** (`codegen-llvm/src/lower/defaults.rs` 257, hooks in `expr`, `own`, `owned_as`, JavaScript `resources.rs`, `functions.rs`): a run-time "owned" flag and a selection counter for a corner (a default that names an existing value); a possible leak. Leave.

**Native decisions the branch added in the backend** (`ownership.rs:2289-2354` `closed_module_transfers`, `binding_may_move`, the `BORROWED_OWNER` veto): ownership decided by a whitelist in a backend, the opposite of the rule.

**The language rules the branch wrote into the documentation on the way** (field-path captures, one environment per declaration and the error on a function value before it, pending tasks and module owners as borrows with versions, `copy` not reaching inner stores): each is plausible, none is needed for the two goals, and each brought one of the mechanisms above. Do not port the text with the code.

**Good, but another project** (to land under their own name, each small, or not at all):

| Piece | Lines | Why it is not ownership | Worth it? |
| --- | --- | --- | --- |
| Shared immutable function environments (`codegen-llvm/src/lower/environments.rs` 174, `closures.rs` +246 −241, `compose.rs` +23 −91, `generic_values.rs`) | ≈ 600 changed, about 230 deleted | A function handle retains a counted environment instead of deep-copying its captures: closure representation and speed | Yes, later, as a performance task with a benchmark; it removes three near-duplicate generators. It has a stale-slot hazard to fix (`lower/mod.rs:2051`) |
| Sorting (`codegen-llvm/src/lower/sorting.rs` 353, 63% moved from `arrays.rs`; `collections.js`) | ≈ 130 new | Sort a permutation when the comparator can throw | Only with a decision on failure atomicity |
| Written argument order in the interpreter (`interpreter/src/ir.rs:185-201`, `machine.rs:671-696`, `analyzer/src/lower/calls.rs` +31) | ≈ 120 | Evaluation order at compile time | Yes if a fixture shows the trunk evaluates in another order |
| `find` yielding the item address natively (`arrays.rs` `array_find_pointer`, 60) | 60 | A reference fix | Check against main, which changed `arrays.rs` since |
| Comparisons that inspect without converting (`objects.rs`, `tables.rs` pair comparators) | ≈ 200 | Equality across layouts | Only with converting copies |
| "Effects before an error are kept" (`documentation/values/errors.md`, the `deleteWhere` pages, five `ownership-callback-failure-*` fixtures) | — | A semantic decision about failures | A language question, section 6 |

## 4. Against the earlier review

Read after sections 1 to 3 were written: `design/reviews/ownership-enforcement-2026-11-17.md`, its decisions in `design/decisions.md` (2026-11-17), the last journal entries.

**Agreements.**

1. The branch is neither merged nor finished; its kernel is the graph of `graph.rs`, the category query, the `MEM004` report with its fix and `MEM005`; the closure and callable machinery, the loans of the interpreter and the default-argument binding go.
2. One fact (`MOVE` on a read), computed once in the analyzer for every type that owns storage; the category only decides what an unmoved store means; the native backend stops deciding moves (its 370 lines of textual liveness are deleted).
3. Code that reads later is handled by one conservative liveness rule, not by an interprocedural analysis (decision 4); the interpreter keeps the trunk's place model; the migration is derived again, not landed from the branch.

**Disagreements.**

1. **Soundness of the trunk must not wait for the liveness slice.** The review ties the `g2` fix to slice A2 (the graph, liveness for every type, borrowers: "about 1,300 lines with tests"), and the handover puts A1 and A2 first. Eight days later `main` has neither (`packages/analyzer/src/types/ownership.rs` and `check/moves/` do not exist on `main`) and `g2` still prints `4 4`. The hole does not need the graph: it is that `finish_moves` (`check/moves.rs:97-116` on `main`) ignores readers that run later. My probes show the hole is a family, wider than `g2`: an escaping lambda (`probes/q1.fa`), a started block (`r1.fa`), a function value in an object field (`q4.fa`), all wrong on Bun and right on native. One task of about forty lines closes it (task 1 below).

2. **The branch is not correct on every local probe.** The review says the graph "gives correct answers on every local-variable probe I ran" and describes the destructuring gap (`h9`) as "accepted silently (a copy on every engine)". With an immutable pattern it is an alias: `let (items, count) = pair`, `mutable other = items`, `other.push(5)`, then `pair[0].length + count` prints `8` on the branch and `7` on the trunk (`probes/q7.fa`; object pattern `r2.fa`). The branch removed a copy the trunk makes and did not make the pattern a store. This matters for the plan: a ported liveness must not move a pattern binding before patterns are stores (acceptance of task 3).

3. **The cost was not measured, and it is disqualifying by itself.** The review notes "none of this was measured". Measured (debug builds of both): 2× on 400 plain functions, and cubic growth on a chain of calls (0.44 s, 2.64 s, 19.6 s for 100, 200, 400 functions against 0.07, 0.14, 0.29 s), from one of its fixed points over calls (not profiled). It turns "do not finish it" from a judgment of taste into a fact, and it gives the new liveness an acceptance criterion the review's slices lack: check time within 3% on the checker benchmark and linear on the chain input.

4. **"Port a third as is" is too much: about 1,200 lines, not 4,300.** The review ports as is, inside this plan: `conversions.rs` and `projection.rs` (C1), the converting copies on four engines (C1, C2: about 800 lines after reduction), `validity.rs` (A4), `retention.rs` (E1, 350 lines), the closure environments (E2, 580 lines), comparisons (C3), the failure semantics with `sorting.rs` (F5, about 750 lines of interpreter callbacks). None of these serves either goal:
   - *Converting copies*: on the trunk today `let wide: Array<Integer> = copy small` (an `Array<Int8>`) is refused with `CV005` on Bun and native (`probes/v1.fa`): a conversion of the inside of a structure is already never silent. `copy` as a converting operator is a new feature with four engines of cost, not a consequence of decision 6.
   - *`validity.rs` and slice A4* (one use-after-move pass replacing `FlowState::consumed` in `reactivity.rs`, `foreign.rs`, `tasks.rs`, `concurrency.rs`, "about 900 lines", "same messages as today"): a structure moves only at a proven last use, so a structure is never used after a move by construction; `MEM002` concerns unique values, and the trunk's forward flow state handles those, partial unique fields included. A4 rewrites a working mechanism across four files for no visible change. Liveness is a backward fact and "may be moved" a forward one: two passes are not a duplication. When path moves of structures come, extend the forward state that exists.
   - *`retention.rs`*: an interprocedural summary with its own version counter (`retention_version`, `check/mod.rs`) that invalidates compile-time code (`check/retention.rs:207`); it only refines `escapes`. It is the first stone of the machine the review drops.
   - *Closure environments, sorting, failure semantics*: good or plausible, but other projects (section 3); inside the ownership plan they are a third of its 23 slices.

5. **The `Form` switch is a table per case.** Eleven forms (`LocalOwner`, `BorrowedSource`, `Field`, `Element`, `Pattern`, `Capture`, `ModuleOwner`, `Default`, `BuiltinStore`, `Conversion`, `Generic`), each turned on by its own branch, means that for weeks the rule "a structure is never copied silently" holds for some spellings of a store and not for others, and that the emitter knows eleven syntactic cases. Two stages are enough, and they follow what the liveness knows, not the syntax: stores whose source is a whole binding (the liveness has an answer), then stores whose source is a path (when path liveness and field moves exist). Inside a stage, staging is by **severity**: `MEM004` lands as a hint (the case harness ignores hints: `packages/analyzer/tests/cases.rs:25-26`), the fixtures are migrated with the fix while everything stays green (`copy` is valid on `main` today), then the hint becomes an error.

6. **The slices are four to eight times the size the owner now asks.** "A day at most, about 1,500 lines" against "one hour, two at most". A2 alone is four of my tasks (1, 3, 4 and the later borrower refinement). The plan below has 12 tasks to the point where whole-binding copies are explicit; the review needs A1, A2, A3, A4, B1, B2 (six days) for the same point, plus slices that do not serve it.

7. **Borrowers (decision 4) are a refinement, not a foundation.** The review builds "a borrower's places are read wherever the borrower is read, and at the end of its own life" into A2 with a table `borrows: local → places`. I keep decision 4 as the language rule and implement its stricter, trivially sound form first: a pinned value is in use to the end of its scope. It differs only for a function value or a task whose last use precedes a store of what it reads. Whether that case deserves the table is decided with counts from the migration (task 9 to 11 report every `MEM004` caused by a pin).

## 5. The plan I recommend

Rules for every task: one engineer, one hour, two at most; a branch from `main`; green on every target by itself (`cargo fmt`, `clippy`, `cargo test --workspace`, the LLVM suites with `LLVM_SYS_181_PREFIX`); reviewed before it lands; if it is not green after two hours it is parked with a note and cut again, never extended. "Port" means: read the file on `refs/archive/feature/ownership` by path and keep what the task needs; no cherry-pick.

`main` is better after **every** task. Three named stopping points:

- **After task 2**: moves are sound on the trunk for the known family, and a corpus guards every owning type on every target.
- **After task 4**: last use is the control-flow property of the specification, computed once; the native backend lost 370 lines and its private liveness.
- **After task 12**: a structure held in a binding is never copied silently (61% of the `MEM004` of the branch's migration); the remaining stages are separate decisions.

### Which goal needs which piece of the branch

- **Soundness** needs no code of the branch: only the repro programs and four probes as fixtures (tasks 1, 2). The graph (tasks 3, 4) is not needed for soundness; it gives precision and the single authority.
- **Explicit copies** need: the graph (`check/moves/graph.rs`, reduced), `result_inputs`, the category query (`types/ownership.rs` as is), the report and its fix (`check/moves/copies.rs`, about 150 lines), the fix plumbing (`diagnostics/mod.rs`, language server, `cli/src/report.rs`), and the branch's migrated fixtures as a text to compare with.

### Task 1 — `moves/pin-later-readers` (soundness; first)

- **Scope.** In `finish_moves`, a binding read by code that runs later is never given `MOVE`. "Code that runs later" is: a function or lambda that escapes (`Analysis::escapes`), a local function read as a value (exists: `pinned_captures`), a started block (`StartInfo::captures`), a watch body, and, for a module-level binding, any function body that reads it (module-level values are not in `FnInfo::captures`, so record the read where `note_use` sees a use at a deeper function depth than the declaration). A lambda that does not escape (a callback run during the call) and a direct call of a local function keep today's behaviour. No new diagnostic; a pinned store stays the copy it is today.
- **Files.** `packages/analyzer/src/check/moves.rs` (about +40 lines), `packages/analyzer/src/check/mod.rs` (one field if needed), one new analyzer case file with `-- prints:` so that every target runs it (Bun, Node, web, native, wasm, compile time).
- **Ports.** Nothing. First step: rebuild `fa` on today's `main` and confirm the four wrong outputs (my trunk binary dates from 2026-11-21).
- **Acceptance.** These four programs print the same on every target:
  - `design/reviews/repros/ownership-enforcement/g2.fa` → `3 4`;
  - `function run = (): Integer => { let items = [1, 2, 3]; mutable readers: GrowingArray<() => Integer> = []; readers.push(() => items.length); mutable other = items; other.push(4); readers[0]() }` → `3`;
  - `async function run = (): Integer => { let items = [1, 2, 3]; let task = start do { items.length }; mutable other = items; other.push(4); await task }` → `3`;
  - `type Counter = { read: () => Integer }`, `let original = [1, 2, 3]`, `function total = (): Integer => original.length`, `let counter = Counter { read = total }`, `mutable target = original`, `target.push(4)`, `console.log(counter.read(), target.length)` → `3 4`.
  And one flag test (the style of `check/effect_tests.rs:236`): in `design/reviews/repros/ownership-enforcement/c5.fa` (a callback that does not escape, then `let moved = items`) the store keeps its `MOVE`.
- **Depends on** nothing. **Parallel** with tasks 5, 6, 7.

### Task 2 — `moves/soundness-corpus` (soundness)

- **Scope.** Turn the 40 programs of `design/reviews/repros/ownership-enforcement/` that the trunk accepts into runnable cases with their value-semantics output (a store is a copy unless nothing can observe the difference), and add one table of owner types: for each of `Array`, `GrowingArray`, `Map`, `Set`, `Bytes`, an object with an array field, a tuple with an array, an optional array, a union with an array member, a recursive list and a long `String` field of a record: store it into a `mutable`, change the copy, read the source afterwards (a) directly, (b) through an escaping function, (c) through a pattern binding (`let (items, count) = pair`). Every program prints the same on every target. A program that differs is not fixed here: it gets `-- pending:` with one line in `design/todo.md` and becomes its own task.
- **Files.** New cases only, under `packages/analyzer/tests/cases/` (one folder), `design/todo.md` for findings.
- **Ports.** `packages/analyzer/tests/cases/**/ownership-*.fa` of the branch that test whole-value moves and print (about 10 of the 66; not the closure-environment, default, callback-failure and compile-time-loan ones).
- **Acceptance.** The suite itself; the report lists each program and each target that differs.
- **Depends on** task 1 (else four known failures). **Parallel** with task 3.

### Task 3 — `moves/liveness-graph` (one authority, analyzer side)

- **Scope.** `MOVE` for a store of a whole `let`/`mutable` binding is set from a control-flow liveness instead of the walk order: per body, the event graph (sequence, `if`/`when` branches, `&&`/`||`/`??`, loop back edges, `break`/`continue`/`return`, failure edges to the lexical `catch`), one backward pass, and the pins of task 1 unchanged. It applies to every type the current `owns_memory` accepts (no category test). The walk-order loop goes (`LastUse`, `last_uses`, `declaration_depths`, the loop of `finish_moves`). A store through `if`/`when`/`catch`/`??`/a block is a store of each branch's result. A pattern binding, a parameter, a loop variable, a `use` alias and a field are not sources of a move (unchanged from the trunk). Two hours; if the port does not fit, park it: do not land the graph unused.
- **Files.** New `packages/analyzer/src/check/moves/graph.rs` (at most 400 lines), `packages/analyzer/src/check/moves.rs`, `packages/analyzer/src/check/mod.rs` (per-node reads, store commits), `packages/analyzer/src/lower/copies.rs` (`result_inputs`, 20 lines).
- **Ports.** `check/moves/graph.rs` (whole, then: reads come from what `note_use` records per node, `record_move_read` of the branch's `moves.rs:44-49`; drop the module-export event of `Graph::build` lines 62-72 and `before_definition`/`definition_reached`; replace `later_uses` per symbol by one backward pass over bit sets, or keep it and prove it linear on the input below); `record_copy_sources` (`moves.rs:89-99`); the liveness loop of `concrete.rs:44-93` without its task, module-loan, projection and unique branches; the tests `concrete.rs:931-1049` that are about locals (`both_exclusive_branch_results_transfer_the_owner`, `a_loop_back_edge_keeps_an_outer_owner_alive`, `a_return_can_move_before_a_textually_later_read`, `a_reference_and_a_later_local_call_keep_the_owner_alive`, `earlier_arguments_borrow_until_the_call_finishes`, `an_alias_argument_borrows_the_owner_through_later_arguments`, `later_failure_edges_keep_the_original_owner_live`, `a_replacement_ends_the_previous_value_before_the_back_edge`). **Not** `ownership_reads` nor anything it calls.
- **Acceptance.** Those eight tests; the corpus of task 2 unchanged; `function choose = (flag: Boolean): Array<Integer> => { let values = [1]; if flag { values } else { values } }` has `MOVE` on both reads; `mutable items = [1, 2, 3]`, `let holder = { kept = items, last = items.pop() }`, `holder.kept.length` still prints `3` on every target (a sibling that writes the source is a later use); `probes/q7.fa` prints `7`; no existing fixture changes; `fa check` on a file of 400 functions that each call the previous one grows linearly from 100 to 400 (generator in `/tmp/ownership-verdict/bench`, to copy into the task) and the checker benchmark of `benchmarks/compiler/README.md` stays within 3%.
- **Depends on** task 1. **Parallel** with task 2.

### Task 4 — `moves/native-trusts-the-flag` (one authority, native side)

- **Scope.** The native lowering moves a local only where the analyzer says so: `movable_local` returns the slot when the read has `MOVE` and `None` otherwise; `is_returned_local`, `is_last_use`, `exclusive`, `reassigned_after` are deleted, and `uses_of`, `referenced_locals`, `parents` with them if nothing else calls them. Where a benchmark or an IR check loses a move, the liveness of task 3 is taught the case (in its own follow-up task), never the backend.
- **Files.** `packages/codegen-llvm/src/lower/ownership.rs` (lines 2204-2581 on `main`: about −300), `packages/codegen-llvm/src/lower/collection_storage.rs` (the call near line 330), IR expectations in `packages/codegen-llvm/tests/checks.rs` if a move disappears for a good reason.
- **Ports.** Nothing (the branch kept these functions and added a veto flag).
- **Acceptance.** The LLVM suites with leak checks on native, wasm and freestanding; `cargo run -p fa-codegen-llvm --release --example report` within noise for sizes and timings; the list of every local that lost a move, with the reason, in the report (expected: none after task 3; each real one becomes a liveness task).
- **Depends on** task 3. **Not parallel** with it.

### Tasks 5 to 7 — independent foundations (parallel with 1 to 4, each one hour)

5. **`ownership/categories`**: port `types/ownership.rs` and `types/ownership/tests.rs` without `mod conversions; mod projection;`; the trunk's `owns_unique`, `consumes_parameter` and the `owns_memory` of `moves.rs` are expressed with it where they mean the same; memoize once payloads are final. The category clarifications of `memory-management.md`. No behaviour change: every fixture unchanged.
6. **`diagnostics/fixes`**: port `Fix`/`TextEdit` (`analyzer/src/diagnostics/mod.rs`), the edits in `fa check --format=json` (`cli/src/report.rs`), the code action (`language-server/src/features/diagnostics.rs`, `server.rs`), and add `fa check --fix` (apply the edits of the fixes, files rewritten in place). Prove it on one existing diagnostic whose fix is a pure insertion or replacement. Acceptance: a fix-then-check test.
7. **`errors/unique-payloads`**: `MEM005`, port `check/errors.rs` (+22), `check/error_payload_tests.rs`, the paragraph of `documentation/values/errors.md`, one `.fa` case. Needs task 5.

### Tasks 8 to 12 — explicit copies for whole bindings

8. **`ownership/silent-copy-hint`** (needs 3, 5, 6): at a store of a structure (category of the stored type) whose source is a whole local or module binding without `MOVE`, report `MEM004` as a **hint** with the later use as a note (the witness of the liveness, or "still read by `reader`, declared on line N" for a pin) and `copy` as the fix. Port `report_structure_copy`, `explicit_copy_edits`, `explicit_copy_edit`, `copy_reads_place` restricted to names, their tests of `copies.rs:576-760`. No store that has a type error gets it. No fixture changes (hints are ignored by the harness); unit tests check the hint. The old meaning of `MEM004` in `check/references.rs` gets another code in the same task (one code, one meaning).
9. **`ownership/migrate-analyzer-cases`**, 10. **`ownership/migrate-cli-and-js`**, 11. **`ownership/migrate-llvm-and-benchmarks`** (need 8; parallel with each other): `fa check --fix` over the area, then read the diff against the branch's version of each file; expected outputs unchanged; each `copy` in a benchmark and each `MEM004` caused by a pin is listed in the report. A `copy` that would change a complexity (a loop walking a recursive value) is not written: the site is listed instead.
12. **`ownership/enforce-whole-bindings`** (needs 9, 10, 11): the hint becomes an error; negative `.fa` cases on every target, generated from the type table of task 2 (`let duplicate = source` then a read of `source`, for each owner type); the `MEM004` example of `memory-management.md` and the sentence "Enforcement is a later implementation slice" are updated.

### After task 12 (not cut yet; each needs its decision first)

In this order, each as tasks of one to two hours when its turn comes: stores of borrowed sources (needs `invalidates <parameter>`, decision 1, implemented first); path liveness and field moves (the general move of the user's requirement of 2026-11-17: analyzer facts, native field transfer, then patterns, fields and elements as enforced stores); the creation of an escaping function as a store of its captures (`MEM004` with the snapshot fix of `capture_fixes.rs`, `MEM003` for a unique capture); the borrower refinement of decision 4 if the migration counts ask for it; generic conditions; builtin constructions. The other projects of section 3 are queued under their own names, outside this plan.

## 6. Language questions

**Still open.**

1. **How long does a later reader keep a value in use: to the end of the value's scope (pin), or to the reader's own last use (decision 4)?**
   - (a) Pin: one rule, forty lines, the diagnostic names the reader. Refuses `apply(reader)` followed by `let moved = items` although `reader` is not used again.
   - (b) Borrower liveness: accepts that case; needs a table of borrowers and their flow through locals.
   - **Recommendation: (a) now, as the conservative implementation of decision 4; decide (b) with the counts of tasks 9 to 11.** A program accepted under (a) stays accepted under (b).
2. **A sibling that writes the source after a sibling store** (a precision missing from decision 3). `{ kept = items, last = items.pop() }` prints `3` on the trunk on Bun and native (`probes/v3.fa`): `kept` is the array before the `pop`. If the stores of a literal take effect when the whole construction is evaluated, `kept` would hold two items.
   - (a) Decision 3 covers sibling reads only; a sibling that writes or invalidates the source is a later use (the store is then a copy today, `MEM004` under enforcement).
   - (b) Evaluate every operand into a temporary first.
   - **Recommendation: (a)**: no run-time cost, no change of today's results; write it in decision 3.
3. **Is `copy` also the conversion operator between item types?** The branch says yes (`let wide: Array<Integer> = copy small`), with a converting copier on four engines; the trunk refuses the store with `CV005` and suggests a conversion.
   - **Recommendation: no, not now.** Decision 6 (invariance) is already enforced by `CV005`; keep `CV005` as the one code for it. Decision 8 (key collisions after a converting copy) has no object until this is reopened.
4. **Do completed effects stay when a callback fails** (`deleteWhere`, `forEach`, in-place sort)? The branch changed the pages and the three engines to "kept". The trunk's interpreter says the receiver is unchanged.
   - **Recommendation: decide it alone, with one fixture per collection on every target showing today's behaviour first.** It is not an ownership question.
5. **The closure rules the branch wrote** (one environment per declaration created when execution reaches it; a function value before its declaration is an error; captures by field path): the task file says the lead decided them on 2026-11-16.
   - **Recommendation: keep them decided but unscheduled.** With pins they are not needed for soundness or for whole-binding copies; they return with "the creation of an escaping function is a store".
6. **A started block and the values it reads.** With the pin, a value read by `start do { … }` is in use to the end of its scope, even after `await task`.
   - **Recommendation: accept this for now** (same reasoning as question 1); the branch's task identities through moves (its last commit, unfinished) are what the precise rule costs.

**On the recorded decisions Q1 to Q8**: none looks wrong. Two remarks. Q3 needs the precision of question 2. Q1 (`invalidates <parameter>`) is the largest item left and gates a third of the discipline (34% of the branch's `MEM004` were "the source is borrowed"); the plan deliberately stops before it, and stores of borrowed parameters stay silent copies until it exists: say so in the page when task 12 lands.

## 7. Risks

| What could derail the plan as the branch did | The early signal | What to do |
| --- | --- | --- |
| Task 3 grows: "one more helper of `concrete.rs`" to make a test pass, then `ownership_reads` | The diff passes 600 lines or five files, a new table appears in `Analysis`, or the word `pending` appears in the code | Park at two hours; cut the missing case into its own task |
| Precision by increments: each false `MEM004` of the migration answered by a new case in the liveness, then a summary across calls | A task adds a fixed point over calls, a per-function summary, or a state named pending or unknown | Precision requests are listed with their count of sites and decided by the lead, never fixed inside a migration task |
| The checker slows down unnoticed | Task 3's gate (3%, linear on the chain input) fails or is skipped | The gate is part of the acceptance of every task that touches `check/moves*` |
| The native deletion loses moves | The report example or a "no copier" IR check changes | Teach the liveness; never restore a backend rule |
| A `copy` of the migration hides a quadratic loop (the branch's `cursor = copy cursor.tail` timed out) | A fixture more than 10% slower, or any `copy` inside a loop over a recursive value or in `benchmarks/` | Do not write it; list the site; it waits for path moves |
| The engines disagree on an unmoved store (JavaScript skips a copy from an immutable source into an immutable destination; `packages/analyzer/src/lower/copies.rs`) | A program of the corpus of task 2 prints differently on Bun and native | Its own task; the corpus is the guard |
| Pages run ahead of the code again (the branch documented rules it did not enforce) | A documentation diff without a fixture that turns on in the same task | A rule enters a page with the task that implements it |
| My sizes are from reading, not from doing | Task 1 takes more than two hours | Stop and cut again before starting task 3; my model of `moves.rs` is then wrong |
| The plan is re-inflated by the "other projects" (environments, sorting, converting copies, loans) | One of them is scheduled before task 12 "because the code exists" | They wait under their own names; the archive ref keeps the code |

Limits of this report: the interpreter, native and JavaScript areas and the fixtures were read by three sub-agents and only their headline claims were checked by me (the native liveness on `main`, the facts no backend reads, the migration counts are theirs); the probes ran on debug builds, the trunk binary being from 2026-11-21; no complete suite was run on the branch beyond the analyzer tests (all passing); nothing here was reviewed by a second reader.

## Appendix: the probes named above

The files are under `/tmp/ownership-verdict/` (scratch, may be gone); the ones the plan relies on are reproduced here.

`probes/q7.fa` (trunk `7`, branch `8`; `r2.fa` is the same with `{ items, count }` over an object):

```fa
function run = (): Integer => {
	let pair = ([1, 2, 3], 4)
	let (items, count) = pair
	mutable other = items
	other.push(5)
	pair[0].length + count
}
console.log(run())
```

`probes/v3.fa` (trunk `3 3` on Bun and native; the branch refuses both stores with `MEM004`):

```fa
function run = (): Integer => {
	mutable items = [1, 2, 3]
	let holder = { kept = items, last = items.pop() }
	holder.kept.length
}
function pair = (): Integer => {
	mutable items = [1, 2, 3]
	let both = (items, items.pop())
	both[0].length
}
console.log(run(), pair())
```

`probes/v1.fa`, line 2 (`CV005` on the trunk, on Bun and native): `let small: Array<Int8> = [1, 2]` then `let wide: Array<Integer> = copy small`.

The chain input of the check-time gate (`bench/chain<n>.fa`; `plain<n>.fa` is the same without the local function and without the call of the previous function), for `n` functions:

```fa
function work0 = (flag: Boolean, input: Array<Integer>): Integer => {
	let values = [1, 2, 3]
	mutable total = 0
	for value in values { if flag { total += value } else { total -= value } }
	let moved = values
	let holder = { items = moved, count = total }
	function local = (): Integer => holder.count + input.length
	total + local() + holder.items.length
}
-- work1 … work<n-1>: the same body, its last line ending with `+ work<i-1>(flag, input)`
console.log(work<n-1>(true, [1]))
```

Timings of `fa check` (debug builds, one run each, seconds):

| Input | Trunk | Branch |
| --- | --- | --- |
| `plain100` / `plain200` / `plain400` | 0.05 / 0.10 / 0.21 | 0.10 / 0.22 / 0.40 |
| `flat100` / `flat200` / `flat400` (local function, no chain) | 0.07 / 0.13 / 0.28 | 0.16 / 0.32 / 0.66 |
| `chain100` / `chain200` / `chain400` | 0.07 / 0.14 / 0.29 | 0.44 / 2.64 / 19.60 |
| 1,500 chained functions | 1.87 | stopped after 2 minutes |

The native callers of the trunk's private liveness, for task 4: `packages/codegen-llvm/src/lower/ownership.rs:2255-2256`, `collection_storage.rs:330-331`; `movable_local` is also called from `arrays.rs:520`, `bytes.rs:21`, `ownership.rs:1645` and `1669`.
