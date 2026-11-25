# Audit: three engines lower one tree — keep that contract, or lower once?

Read-only audit of `packages/interpreter`, `packages/analyzer/src/comptime`, `packages/codegen-js` and `packages/codegen-llvm` at `26321ca4` (branch `integrate/b`, 2026-11-25, started 06:48 on the machine's clock, time box 08:28). Nothing was built, no test suite was run. Run: `wc`/`grep`, the scripts saved in `/tmp/audit-engines/` (copied to `reports/repros/audit-engines-contract/`), and `fa run` with the existing binary on three existing repros (Bun) and on three new ten-line probes (Bun, native, compile time; saved in the same folder). Four read-only sub-readings (LLVM core lowering; LLVM collections, runtime glue and facts; JavaScript generator; interpreter and compile-time lowering) wrote their notes to `reports/repros/audit-engines-contract/area-*.md`.

Each claim is marked by how it is known: **measured** (a script or `grep`), **read** (the code was read, here or by a sub-reading), **run** (`fa run` on a probe), **estimated** (a judgment on what was read).

## 1. Verdict

1. **A third of the three engines is the same decisions about the program, written three times.** Of 102,900 lines (compile-time lowering and interpreter 10,900, JavaScript 23,200, LLVM 68,800): 52% is each engine's own business, 6% is native optimizations that recognize a source shape, **35% (34,700 to 38,500 lines) is program decisions that all three must take alike, and 4% (4,200) is re-derivation** of what the analyzer knows.
2. **The disagreements follow the same split**: of 29 real ones (this week's seven, the skip lists, `design/todo.md`, and two found today), 18 are a decision written per engine, 6 a re-derivation, 5 one engine's own gap. Facts cure the 6; they do not reach the 18, which are mostly "a sink, a shape or a method that one engine did not enumerate".
3. **Two new ones, found in minutes by reading the lists of decision sites and run**: natively `items[place()] = value()` evaluates the value before the place, against the specification (`declaring-values.md:106`) and Bun; natively `Map#every` calls its callback on every entry, where Bun and compile time stop at the first deciding one. There are more.
4. **Shared lowering was decided twice and built neither time**: the monomorphic tree with explicit `Copy`, `Move`, `Drop` nodes (`design/compilation-with-llvm.md`), and the `lower/` helpers of the backend review, which JavaScript uses (four) and LLVM almost not (one). Three of this week's defects passed *through* a shared helper. What was missing is a rule that makes adoption mandatory.
5. **Recommendation: option C.** Lower once, into about 50 resolved forms (operands that state their transfer and conversion, resolved calls with a built-in enum, one chain, one iteration, one equality, one place), computed by `fa_analyzer::lower` **over the same nodes**, adopted by the three engines one family at a time, with a ratchet: a checked-in list of what each engine still reads raw, which may only shrink. Its end state is option B's contract; a second tree (B proper) costs three times more, runs two dispatches per engine during the ownership series and contradicts "no copies of trees".
6. **It is not a size project**: the engines lose 8 to 10% and the shared lowering takes a third of it back (3 to 6% net). More than half of the LLVM generator is native business that no contract shortens. It is a correctness and completeness project: one place per decision, one implementation of a new feature's rule, fewer shapes for the native engine to refuse (423 "not supported" exits today).
7. **Cost**: 55 to 80 tasks, 110 to 200 engineer-hours, trunk green at every task. A alone: 40 to 60 hours. B: 320 to 550.
8. **For the analyzer audit's plan**: its recommendation stands and becomes safer (the tables end with one reader instead of 3,400 read sites). V0 (one tree for the engines) and L0 (one place) wait for this; P0 (the prelude in Fa) must define the built-in as an enum the engines match; "facts nothing reads" must not be deleted where an engine derives them again.
9. **The first five tasks are mostly the board's own, re-cut**: a design note; one transfer for every stored value (tasks 10 and 27); M4 with an IR oracle; a pattern compares with `==` (task 16); the optional chain as one form (task 31).
10. **Generated code and compile time**: unchanged by construction, with two oracles (the JavaScript goldens, identical IR on the 26 benchmarks); ±3% on a JavaScript build expected and not measured.

## 2. What was already decided, and what happened to it (read)

Three earlier statements about this contract exist; the code follows none of them fully.

1. `design/compilation-with-llvm.md:93`–104, "Why no middle IR with a control-flow graph": no CFG, and "the **monomorphic tree** (the checked tree after type substitution) is the only IR", with "**explicit places**" and "`Copy`, `Move`, `Drop`, `CheckIndex`, `RelationSet` and the collection calls are nodes of the tree, lowered at the last step". This tree was never built: `codegen-llvm` matches the analyzer's `View` directly (870 sites) and decides copies, moves and drops while it emits instructions.
2. `design/decisions.md:226` and `:297`, "Shared lowering": "logic both backends need (index normalization, which steps of an operator chain need a check, copy decisions, `when` bindings, argument evaluation order) moves into the analyzer's `lower/` helpers as backends are touched, so the two targets can't diverge". `packages/analyzer/src/lower/` exists (900 lines: `when.rs` 407, `copies.rs` 272, `index.rs` 119, `calls.rs` 87). The JavaScript generator uses all four (19 call sites). The LLVM generator uses `when` and one `place_root` (5 sites); it never adopted `copies`, `index` or `calls`. "As backends are touched" did not converge.
3. The interpreter is fed by its own lowering (`analyzer/src/comptime/lower.rs`, 2,734 lines) into its own tree (`interpreter/src/ir.rs`): a third reading of `View`, which uses `lower::when` and none of the other helpers.

## 3. The three maps: what each engine does with the tree

Classes. **(a)** the engine's own business. **(o)** a subclass of (a) that I count apart: a native-only optimization that *recognizes a shape of the source tree* (it is the engine's business, but it walks the tree). **(b)** a decision about the program that every engine must take alike. **(c)** a re-derivation of something the analyzer decided or could decide once. File totals are measured; the split is by function, **estimated** by the sub-readings (±10% on the files read in full, ±30% on the sampled ones). A (b) function is counted whole although most of its lines emit code: (b) is "the lines of functions that take a program decision", not "the lines that would disappear".

What all three read (measured, `counts.sh`):

| | `View::` sites (distinct of 86) | `TypeKind::` sites (distinct of 41) | built-in path literals `"Owner#method"` (distinct) | functions taking a `NodeId` (of all) |
| --- | ---: | ---: | ---: | ---: |
| `analyzer/src/comptime` + `interpreter` | 174 (86) | 104 (28) | 282 (about 180) | 55 (111) in `comptime` |
| `codegen-js` | 542 (73) | 336 (33) | 290 (192) | 346 (685) |
| `codegen-llvm` | 870 (74) | 379 (38) | 317 (168) | 607 (1,671) |

A built-in is `Callee::Builtin(BuiltinId)`; every engine turns the id back into its path string (`builtins::get(id).path`) and matches on the text, with `starts_with` and bare method names (`codegen-llvm/src/lower/tables.rs:2175`). There is no operation enum: an arm missing in one engine compiles and is found when a program runs it.

### 3.1 The JavaScript generator: 23,207 lines

| Responsibility | Files | Lines | (a) | (b) | (c) |
| --- | --- | ---: | ---: | ---: | ---: |
| JavaScript text, names, modules, helper extraction, `.d.ts`, entry points | `lib.rs`, `js.rs`, `names.rs`, `runtime.rs`, `declarations.rs`, `generate/mod.rs`, `modules.rs` | 4,522 | 4,211 | 100 | 211 |
| Expressions, statements, loops, lifting into statements | `expressions.rs`, `statements.rs` | 1,760 | 917 | 795 | 48 |
| Functions, calls, arguments, built-in dispatch | `functions.rs` | 1,779 | 489 | 1,257 | 33 |
| Objects, places, the copy logic, copy and equality functions | `objects.rs` | 2,036 | 1,032 | 881 | 123 |
| References (`use`, `reuse`, `provide`), capture copies | `references.rs`, `reference_variants.rs` | 2,279 | 769 | 1,350 | 160 |
| Numbers: representation, checks, sinks, conversions | `numbers.rs`, `number_api.rs`, `integer_variants.rs` | 2,040 | 496 | 1,420 | 124 |
| Patterns, `when`, optional chains | `patterns.rs`, `when.rs`, `optionals.rs` | 1,086 | 506 | 535 | 45 |
| Strings, collections, typed arrays, fields, constants | `strings.rs`, `collections.rs`, `typed_arrays.rs`, `inline_arrays.rs`, `fields.rs`, `constants.rs` | 2,339 | 956 | 1,187 | 196 |
| Async, workers | `tasks.rs`, `workers.rs` | 1,573 | 423 | 850 | 300 |
| Reactivity, relations, resources, errors | `reactivity.rs`, `relations.rs`, `resources.rs`, `errors.rs` | 2,156 | 470 | 1,563 | 123 |
| Generics (erasure, hidden parameters) | `generics.rs` | 609 | 80 | 500 | 29 |
| System and foreign code | `system.rs`, `foreign.rs` | 1,028 | 643 | 385 | 0 |
| **Total** | | **23,207** | **10,990 (47%)** | **10,820 (47%)** | **1,390 (6%)** |

(b), examples (read):
- the copy of a stored value: `objects.rs:1420` `copy_into` asks `fa_analyzer::lower::copies::copies` (`:1446`); the generator chooses the sinks itself (26 call sites of `copy_into`/`copy_stored`, measured), and two sinks have their own rule: a returned value (`objects.rs:1554`, with `is_owned_local` `:1656`) and a destructuring (`patterns.rs:226`–233);
- evaluation order: `expressions.rs:256` `in_order` (left to right, earlier unstable values into `$tN` when a later operand needs statements), arguments in written order and passed in parameter order (`functions.rs:980`–1061, from `Analysis::calls` and `lower::calls::written_positions`);
- defaults evaluated in the callee (`functions.rs:411`–460); built-ins dispatched on path strings (`functions.rs:1163`–1435);
- integer checks per step from the node flags and `arith` (`numbers.rs:250`–300); the conversion at a sink from `coercion` (`numbers.rs:848`–892);
- `when` from the shared decision list (`when.rs:25`), `is` by the generator's own walk (`when.rs:372`–446); one `=== undefined` guard per optional link (`optionals.rs:248`);
- the `for` of each collection kind (`statements.rs:433`–830); `==` as `===`, a generated per-type function or `faEquals` (`expressions.rs:393`–450);
- a closure that escapes copies its captures (`references.rs:1884`–1946, from `escapes` and `FnInfo::captures`).

(c), examples (read): `mod.rs:598`–667 `find_module_values` (a scan of every node for module values read in functions); `mod.rs:1077` `cannot_fail` (a scan of every node; the flag `CAN_FAIL` is never read); `objects.rs:1471` `replaced_root_read` (a move proved by its own walk); `objects.rs:1614` `reusable_array` and `:1656` `is_owned_local` (ownership from spans; `non_escaping` never read); `references.rs:1764` `referenced_roots`; `reactivity.rs:724` `closure_captures` (by span, not `FnInfo::captures`); `tasks.rs:135`–262 and `:461`–522 (a whole-file plan of async instances); `integer_variants.rs:225` (a fixpoint over `analysis.calls`); `optionals.rs:25` `chain_syntax` (walks down every expression to learn whether it is in a chain). Measured: 13 scans of `0..tree.nodes.len()`.

**What the output keeps of the source's shape** (read on 6 of the 25 golden pairs). Less than the task supposes: Fa `?.` is never JavaScript `?.` (`value === undefined ? undefined : value.trim().toUpperCase()`, `optional-calls.js:8`); a destructuring is one `const` per name, never JavaScript destructuring (`types.js:14`); `+=` survives only without a check (`hot-loops.js:14` against `:19`); comments are dropped. What does depend on the source's structure: `if` as a ternary when both branches are single values; `when` as an if-chain, or a `switch` from 16 dense integer arms (`dense-when.js:4`), which needs the tests as constants and not as opaque conditions; an optional chain as *one* guard around the rest of the chain, which needs the chain as one unit; method chains; template literals; `for … of` against a counted `for`; the names. So the generator needs a **structured, nested** input with resolved operations, and it does not need the source's own node kinds.

**Cost** (measured by others, quoted): `benchmarks/README.md:427` (2026-11-02, 100 files): analysis 2.46 s, generation 1.73 s. After the parallel pipeline, `fa build --target=bun` minus `fa check` is 20 to 33% of the check time (`benchmarks/README.md:448`–455). No newer per-phase figure exists; the instrument does (`packages/cli/src/build.rs:457`).

### 3.2 The LLVM generator: 68,839 lines

| Responsibility | Files | Lines | (a) | (o) | (b) | (c) |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Driver of the lowering, the `View` dispatch, functions, control flow | `lower/mod.rs` | 3,765 | 2,262 | 121 | 1,086 | 298 |
| Copy and drop functions per shape, the cleanup stack, last uses | `lower/ownership.rs` | 2,581 | 1,743 | 0 | 440 | 399 |
| Calls, arguments, built-in dispatch, conversions | `lower/calls.rs`, `numbers.rs`, `compose.rs` | 3,216 | 959 | 69 | 2,007 | 186 |
| Objects, unions, places, optional chain, errors, tuples, fields | `lower/objects.rs`, `tuples.rs`, `fields.rs`, `inline_unions.rs`, `union_fields.rs` | 5,025 | 2,670 | 276 | 1,939 | 145 |
| Arithmetic, big integers | `lower/arith.rs`, `big_integers.rs` | 1,921 | 908 | 144 | 870 | 0 |
| References, closures, generic function values, patterns | `lower/references.rs`, `closures.rs`, `generic_values.rs`, `patterns.rs` | 4,868 | 2,418 | 145 | 1,947 | 361 |
| Representations, constants, files and units of the lowering | `lower/values.rs`, `constants.rs`, `program.rs`, `units.rs` | 4,248 | 3,330 | 0 | 522 | 400 |
| Shape-recognizing optimizations of the core | `lower/copies.rs`, `division.rs`, `destination.rs`, `return_destinations.rs`, `union_inlining.rs`, `aliasing.rs`, `hoisting.rs`, `inlining.rs`, `views.rs`, `edits.rs`, `index_proofs.rs` | 3,355 | 949 | 2,416 | 0 | 0 |
| Arrays, maps and sets, pools, growing and inline arrays, iterators, bytes | `lower/arrays.rs`, `tables.rs`, `pools.rs`, `growing.rs`, `inline_arrays.rs`, `iterators.rs`, `bytes.rs`, `capacity.rs`, `columns.rs` | 9,718 | 4,236 | 240 | 5,001 | 241 |
| Storage and code-shape recognizers of collections and strings | `lower/collection_storage.rs`, `packed.rs`, `appends.rs`, `map_probes.rs`, `map_headers.rs`, `frozen.rs`, `frame_strings.rs`, `growing_loops.rs`, `chunks.rs`, `facts.rs`, `map_facts.rs` | 6,036 | 2,969 | 2,319 | 748 | 0 |
| Strings, JSON, input and output | `lower/text.rs`, `json.rs`, `io.rs`, `decimal.rs` | 4,163 | 2,460 | 0 | 1,623 | 80 |
| Async, workers, parallel loops | `lower/tasks.rs`, `parallel.rs` | 5,914 | 2,606 | 0 | 3,243 | 65 |
| Relations, reactivity | `lower/relations.rs`, `reactivity.rs` | 2,177 | 1,077 | 0 | 1,008 | 92 |
| Recursive values in regions | `lower/trees.rs`, `tree_*.rs` | 2,743 | 2,578 | 139 | 26 | 0 |
| Foreign code, C libraries, tests | `lower/foreign.rs`, `c_library.rs`, `testing.rs` | 1,803 | 1,172 | 0 | 631 | 0 |
| Runtime declarations, units, objects, linking, JIT, options | `runtime.rs`, `units.rs`, `compile.rs`, `link.rs`, `optimize.rs`, `jit.rs`, `split.rs`, `header.rs`, `lib.rs`, … | 7,306 | 7,189 | 0 | 117 | 0 |
| **Total** (rounded) | | **68,839** | **about 39,500 (57%)** | **about 5,900 (9%)** | **about 21,200 (31%)** | **about 2,300 (3%)** |

The second half's (c), 3,176 lines by the sub-reading, is counted here as (o) where it recognizes a shape to choose a storage or a code shape (about 2,700) and as (c) where it derives a language fact again (about 480). In the (b) column, about 3,800 lines are functions that only build instructions and place a check, a drop, a copy or a conversion themselves (1,221 of them in `tasks.rs`, mostly coroutine mechanics): the firm figure for (b) is 17,400, the wide one 21,200. The C runtime (`runtime/fa_runtime.c`, 14,675 lines, 338 functions) is not in the table.

(b), examples (read):
- **the copy-or-move rule is the engine's own mechanism**: `lower/ownership.rs:1629` `take` moves a value registered as a temporary of the statement (`fresh`, `:1571`), moves a local when `movable_local` says so, and copies everything else. It is reached at 68 `take` sites, with 163 `fresh`, 45 `emit_copy`, 135 drop sites and 176 `convert` sites (measured). The JavaScript generator takes the same decision from `lower::copies` (a place root and the mutability of the two sides). Two mechanisms for one rule;
- order: an assignment evaluates the value then the place (`mod.rs:3224`, `:3255`), a compound assignment the place then the value (`arith.rs:816`): **run**, the first is against the specification (§4, row 31); arguments in written order, the receiver first (`calls.rs:276`–303), by sorting source spans, without `lower::calls`;
- built-ins by path string (`calls.rs:726`–977 `builtin_call`, `:1593` `string_method`, `arrays.rs` `array_method`, `tables.rs` `table_method`: about 2,070 lines of dispatchers);
- `Array#some` and `every` stop at the first deciding item (`arrays.rs:1830`–1883) while the `every` and `some` of a map or a set call the callback on every entry (`tables.rs:2312`–2330): **run**: Bun and compile time stop at the first deciding entry, the native engine does not (§4, row 32);
- `Array#sum` traps on overflow according to the engine's option, not a node flag (`arrays.rs:1917`–1970);
- the optional chain (`objects.rs:1961`–2060), `??` (`patterns.rs:154`), `raise` and `catch` (`objects.rs:746`–911), the `for` of each representation (`mod.rs:3428`–3505 and five `for_*` functions, 800 lines), destructuring from `PatternInfo` (`tuples.rs:917`–1040), how a parameter is passed from the signature's effect paths (`mod.rs:1573`–1611).

(c), examples (read):
- the last use: `ownership.rs:2210` `movable_local` takes the `MOVE` flag (`:2252`) **and otherwise still falls back** to `is_returned_local` (`:2267`) or `is_last_use` (`:2352`), with `exclusive`, `reassigned_after`, `referenced_locals`, `uses_of` and `parents`: 369 lines and three caches. The merge of M3 at this commit did not touch the file: this is board task M4;
- captures: `closures.rs:32`–73 `find_captures` walks the body; by reference or by value is `!analysis.escapes.contains(lambda)` and "the syntactic parent is a `Call`" (`mod.rs:1548`); the same capture scan is written twice more (`tasks.rs:1962`, `parallel.rs:615`) although `StartInfo::captures` exists; `FnInfo::captures` is not read;
- places: `references.rs:484` `is_place` from the node's shape (the flag `PLACE` is read once in the crate);
- constants: `mod.rs:2529` `immutable_scalar`, `constants.rs:89` and `:53` follow immutable aliases themselves (the flag `CONST_FOLDED` is never read);
- the type along an optional chain recomputed step by step (`objects.rs:2079`; `optional_results` never read); the receiver found again by walking the callee although `CallInfo` has `Argument::Receiver` (`calls.rs:673`); `x.abs()` recognized by the member's text (`calls.rs:46`; the JavaScript generator does the same at `functions.rs:659`);
- a lambda walked for `try` and `throw` (`arrays.rs:1589`; `CAN_FAIL` and `PASSES_ERRORS` never read); an escape proof of its own (`collection_storage.rs:122`; `non_escaping` read once in the crate).

Never read by `codegen-llvm` (measured): the tables `non_escaping` (but once), `reference_layouts`, `reference_origins`, `reference_sensitive`, `written_types`, `optional_results`, `static_values`, `comptime_locals`, `instantiation_origins`; the flags `CAN_FAIL`, `PASSES_ERRORS`, `UNREACHABLE`, `CONST_FOLDED`, `OVERFLOW_JS`. Never read by `codegen-js`: `loop_results`, `non_escaping`, `reference_origins`, `callback_types`, `written_types`, `instantiation_origins`. The engines derive again what these say.

**What the LLVM generator decides alone, and must keep deciding** (read): the representation of each type per instance (`values.rs:320` `repr_of`, 33 representations); result destinations (caller-owned return slots, strings appended into their destination); how a parameter is passed (borrowed by pointer, written back); stack, heap, frame or constant data; how a move is realized (a zeroed slot, a drop flag); **whether a value is an owned temporary or a borrowed read, known only from the cleanup stack at the moment of the walk**; in-place mutation; the collection layouts (packed, columnar, inline, growing, regions); inlining hints, hoisting, block copies, reserved pushes; the coroutine or blocking instance of a function; units, symbols, linking.

### 3.3 The compile-time engine: 4,169 lines of lowering in the analyzer, 8,142 in the interpreter

| Responsibility | Files | Lines | (a) | (b) | (c) |
| --- | --- | ---: | ---: | ---: | ---: |
| The lowering of the tree into the interpreter's code | `analyzer/src/comptime/lower.rs` | 2,734 | about 400 | about 1,820 | about 510 |
| Driving evaluation, schemas, JSON, host, inputs | `comptime/mod.rs`, `schema.rs`, `json.rs`, `host.rs`, `inputs.rs` | 1,435 | not classified | | |
| The machine, values, memory and step accounting, references | `interpreter/src/machine.rs`, `code.rs`, `ir.rs`, `value.rs`, `memory.rs`, `references.rs`, `lib.rs` (part) | about 3,500 | about 2,600 | about 900 | 0 |
| The rules of operators and built-ins | `eval.rs`, `builtins.rs`, `strings.rs`, `text.rs`, `json*.rs`, `callbacks.rs`, `types.rs` | about 4,600, of which 874 lines of tests | 0 | about 3,750 | 0 |
| **Total of the two classified parts** | | **10,876** | **about 3,000** | **about 6,470** | **about 510** |

**It is the one engine that already runs from a lowered form, and that form is the wrong seed for a shared one** (read in full by the sub-reading). `interpreter/src/ir.rs` is a boxed tree of 53 expression forms (6 leaves, 5 bindings and places, 12 control forms, 3 number forms, 8 tests, 5 calls, 9 constructors, 3 projections, 2 exits), copied one for one into an indexed `Vec<Op>` that the machine walks. It is *explicit* about slots, arguments in parameter order with `Arg::Default`, the number kind per target, `Borrow` and `Dereference`, closure captures with `borrowed = !escapes`. It is *desugared* past what the generators can use: `when` is an `If` chain (`lower.rs:2529`–2627), an optional chain is `Let` + `If` (`:1781`–1816), a destructuring is `Let`/`Field`/`Index`. And it *lacks* what they need: no types of expressions, no names of locals, no spans or node ids, no copies (`View::Copy` is erased, `:786`: values are shared behind `Arc` and copied on write), no moves, no drops, no conversions at sinks, no generic instances, no `try`, no async (refused, `:750`).

It reads the tree without the facts: `lower.rs` matches all 86 `View` variants and reads 24 tables, and not `MOVE`, `coercions`, `arith` nor `reference_layouts` (0 reads, measured). The number kind is rebuilt from the type (`:390`–423); tail positions, places and borrows from syntax (`:1214`–1261, `:1293`–1412, `:1695`–1740); the free variables of a field default by a walk (`:303`–339). It has 47 `unsupported(` exits and 10 `impure(`: the third implementation is the least complete (WP14).

The interpreter's 3,750 lines of rules for 183 built-in paths (`builtins.rs:563`–1043, `strings.rs:108`–335) share no code with the C runtime nor with the JavaScript runtime. `design/decisions.md:818`: "a full runtime would be a third implementation of the semantics after JavaScript and LLVM": for the pure part of the prelude, it already is.

### 3.4 The three maps together

| Engine | Lines | (a) its own business | (o) native shape recognizers | (b) program decisions | (c) re-derivations |
| --- | ---: | ---: | ---: | ---: | ---: |
| Compile time (`comptime/lower.rs` + `interpreter`) | 10,876 | 3,000 | — | 6,470 | 510 |
| JavaScript (`codegen-js/src`) | 23,207 | 10,990 | — | 10,820 | 1,390 |
| LLVM (`codegen-llvm/src`) | 68,839 | 39,500 | 5,900 | 17,400 to 21,200 | 2,300 |
| **Total** | **102,922** | **53,500 (52%)** | **5,900 (6%)** | **34,700 to 38,500 (35%)** | **4,200 (4%)** |

Not in the table: the three runtimes, where the rules of the built-ins live a second and a third time (`fa_runtime.c` 14,675 lines; `codegen-js/runtime/*.js` 6,704 lines without tests).

Four readings.

1. **A third of the engines is the same program decisions written three times**; one line in twenty-five is a re-derivation. The size is in (b), the bugs of this week are in both.
2. **(b) does not disappear when the decision is taken once**: a (b) function keeps the emission of its construct. What disappears is its deciding part: the sub-readings name about 2,100 lines in JavaScript (9%), and in LLVM the 2,300 of (c) plus the dispatchers, the evaluation-order prologues and the choice of forms, which I estimate at 2,600 to 3,500 of the 17,400 (15 to 20%).
3. **Each engine reads a different subset of the facts and derives the rest again.** `loop_results`: compile time and LLVM, not JavaScript. `optional_results`: JavaScript, not LLVM. `FnInfo::captures`: JavaScript, not LLVM. `arith`, `coercions`: both generators, not compile time. `lower::copies`: JavaScript only. `non_escaping`: nobody but one line. No rule says which facts an engine must read.
4. **More than half of the LLVM generator is native business that no contract shortens** (layouts, generated copy and drop functions, coroutines, units, linking), and 5,900 more lines are optimizations that recognize a source shape. A lean LLVM generator is not obtained from the contract with the analyzer.

## 4. Where the engines disagree today, and why

Sources: the seven defects of the task, the five skip lists found (`codegen-llvm/tests/expected-skips/{native,wasm,native-freestanding}.txt`, `cli/tests/expected-skips/{node,web}.txt`; I found no sixth), and the entries of `design/todo.md` and of the board that are one engine giving another answer. Classes: **(b)** a decision about the program written once per engine; **(c)** an engine deriving again what the analyzer knows; **(a)** a gap that belongs to one engine (its representation, its runtime, its platform). Marked *run* where I ran the repro on Bun at `26321ca4`.

| # | Disagreement | Class | Why (file:line) |
| --- | --- | --- | --- |
| 1 | Native moves a value a started task still reads (board M4; `todo.md:53`) | (c) | `codegen-llvm/src/lower/ownership.rs:2210` `movable_local` accepts the analyzer's `MOVE` **or** its own `is_returned_local` (`:2267`) / `is_last_use` (`:2352`, with `exclusive` `:2413`, `reassigned_after` `:2469`): a second liveness, 300 lines, weaker than the analyzer's graph |
| 2 | Native assignment to a moved local cleared storage now owned by the copy (`todo.md:49`) | (c) then (b) | the analyzer had to keep a binding "in use until its replacement" (`check/moves/graph.rs`) to protect the native assignment: a fact bent to fit one engine's lowering |
| 3 | JavaScript stores an imported value without a copy (board 10; `todo.md:117`) | (b), two mechanisms | JavaScript asks `lower::copies::copies`, whose `place_root` (`analyzer/src/lower/copies.rs:26`–39) knows only `Resolution::Local`. Native is right because it does not use that helper at all: it copies whatever is not one of its registered temporaries (`ownership.rs:1629` `take`). One rule, two implementations, one wrong |
| 4 | A `break` value is not copied on JavaScript (board 27; *run*: Bun prints 6) | (b), a sink forgotten | `codegen-js/src/generate/statements.rs:868` sends the value to the loop's destination; the copy is asked where the loop's value is stored, through `lower::copies::result_inputs` (`copies.rs:43`–62), which lists `if`, `when`, `catch`, `??`, blocks and not loops, although the analyzer publishes `Analysis::loop_results` (read by `comptime/lower.rs:1240` and `codegen-llvm/src/lower/references.rs:234`, not by JavaScript nor by the helper) |
| 5 | A static `NaN` pattern: three answers (board 16; *run*: Bun `1 1 1 1`) | (b), shared in form only | all three engines read the same `lower::when::decision_list`, which turns a pattern naming a static into `Test::IsType` of its literal type (`analyzer/src/lower/when.rs:156`–162, read by a sub-reading; that the `NaN` static arrives this way is deduced, not run); each engine then tests "is of this float literal type" in its own way (compile time: any float passes, `comptime/lower.rs:498`), and `Test::Equals(literal)` is likewise written beside each engine's `==` (`codegen-js/src/generate/when.rs:304`, `codegen-llvm/src/lower/patterns.rs:549`, `comptime/lower.rs:2541`) |
| 6 | Compile time loses a write through the iteration variable of `Bytes` (board 23; *run*: `9 9 1 9`) | (b) | how a `for` binds its variable is written per collection kind in each engine; `comptime/lower.rs:1588`–1601 borrows the iterable only for a `TypeKind::Collection`, so `Bytes` is iterated by value and the machine binds a fresh integer per round (`interpreter/src/machine.rs:1339`) |
| 7 | Compile-time widened arithmetic reports `META013` where Bun and native print a value (`todo.md:12`) | (c) | `comptime/lower.rs:1070` `arithmetic` takes the check range from `type_of(n)`; the compute type and interval are in `Analysis::arith`, which the compile-time lowering never reads (measured: 0 reads of `arith`, `coercions`, `MOVE` in `comptime/`) |
| 8 | Native refuses `maybe?.scores.push(2)`, `row?.map(…)` (board 31; `todo.md:118`) | (b) | the optional path is taken only when the callee itself is `?.member` (`codegen-llvm/src/lower/calls.rs:30`); JavaScript normalizes the whole chain (`codegen-js/src/generate/optionals.rs:62`) |
| 9 | `optional-calls.fa` skipped on the three LLVM targets: "requires the full chain normalizer"; whole-program lowering refuses `v?.direct().upper().length` that the per-unit pipeline accepts (`todo.md:177`) | (b) | same cause; the normalizer exists once, in the JavaScript generator |
| 10 | Tuple bindings of `when` arms: accepted by the analyzer, lowered by no engine (`todo.md:153`) | (b) ×3 | three places to write: `comptime/lower.rs` `bind_as`, `codegen-js/src/generate/when.rs`, `codegen-llvm/src/lower/patterns.rs` `bind_arm` |
| 11 | JavaScript object rest without named fields fails (`todo.md:158`) | (c) | `codegen-js/src/generate/patterns.rs:111` decides array or object from the syntax (`elements.iter().all(…)`, true for an empty list) instead of the analyzed `PatternInfo` type |
| 12 | Static `Set`/`Map` with `Float \| String` keys refused natively (board 17; `todo.md:120`) | (c) | `codegen-llvm/src/lower/constants.rs` picks the union member by trying `value_has_type` in order instead of the constant's analyzed type |
| 13 | `do { …; none }` annotated `Integer?` refused natively (skip lists ×3, T-DO-4; probably `for-per-item.fa` ×2) | (c) | the block is lowered at its own type (`Void`), not at the type of its destination, which the analyzer recorded |
| 14 | Rest objects print in name order natively, in declaration order elsewhere (`todo.md:137`, O34c) | (b) | the enumeration order of a structural type's fields is chosen per engine |
| 15 | JavaScript optional wide-integer equality; a wide literal in a generic constructor stored as a Number (`todo.md:20`) | (b), a sink forgotten | the `Integer` ↔ `Int64` conversion is in `Analysis::coercions`; the generator applies it at the sinks it enumerates itself |
| 16 | A `use` of an owned optional or recursive field keeps the old value on JavaScript (`todo.md:121`) | (b) | how a reference to a field is read (through its owner, or a kept child) is the generator's own choice per shape |
| 17 | Namespace with a `mutable` collection: Bun throws at startup, native can't type the read (`todo.md:122`) | (b) JavaScript (initialization order), (c) native (a type recomputed as `Unknown`) | |
| 18 | JavaScript rejects a write of a common union field (`todo.md:143`) | (b) | a place through a union's common field: one more place shape per engine |
| 19 | Native: a `Map` or `Columnar` reference captured by a local function reads a wrong value (board 12) | (b)/(a) | what a closure captures and how; the native environment stores the reference in its own form (see §3.3) |
| 20 | Native local closures not lowered (board 24; skip lists ×3) | (b)/(a) | closure conversion written per engine; the native one covers fewer shapes |
| 21 | JavaScript: a nested function's temporaries shadow the outer ones (board 11) | (a) | naming of JavaScript temporaries: the generator's own business |
| 22 | Native: storing an array into an anonymous union (skip lists ×3) | (a) | representation × conversion matrix of the native engine |
| 23 | Native: `Integer#checkedPow`, a `number-api` name (skip lists ×3 each) | (b), coverage | a built-in is a path string matched per engine (847 string literals of the form `"Owner#method"` in the three engines, measured); a missing arm is found at run time |
| 24 | Native: produced pool references and removal (skip lists ×3) | (a) | native reference representation |
| 25 | Deep recursive copy exhausts the stack natively and on wasm (skip lists) | (a) | runtime |
| 26 | Native conversion between recursive object types overflows the compiler's stack (`todo.md:25`) | (a) | |
| 27 | Read-only table hash parity between compile time and the native runtime (`todo.md:22`) | (b), two engines | the hash of a key written twice |
| 28 | Freestanding: 62 entries "formatting Float needs libc `snprintf`", `std.json` needs libc; wasm: `CONC001`, `CONC010`; Node: `TcpListener.port` | (a), documented target limits | not disagreements |
| 29 | Interpreter coverage (WP14: patterns and rest, `when … then`, conversions, members and receivers, assignments, imported statics): 51 "not supported at compile time" exits in `comptime/lower.rs` (measured) | (b), third implementation incomplete | |
| 30 | Ownership series O10/O11, O12/O13, O22/O23, O34b (`todo.md:69`–94): each feature is cut as one slice "on JS" and one "on native" | (b) ×2 by plan | the cost of the contract, visible in the plan itself |
| 31 | **New, run; against the specification**: `items[place()] = value()` evaluates the place then the value on Bun, the value then the place natively (`repros/audit-engines-contract/order.fa`: Bun prints `place value place value`, native `value place place value`). `documentation/values/declaring-values.md:106`: "the target is evaluated before the value, from left to right, as in JavaScript" | (b) | `codegen-llvm/src/lower/mod.rs:3224`, `:3255` (value first) against `arith.rs:816` (place first for `+=`); found by reading the sub-reading's list of (b) sites, confirmed in one probe |
| 32 | **New, run**: `Map#every` stops at the first deciding entry on Bun and at compile time and calls the callback on every entry natively (`every.fa`, `static.fa`: Bun and `@` give 1 call, native 3) | (b) | `codegen-llvm/src/lower/tables.rs:2312`–2330 against the array version `arrays.rs:1830`–1883; the rule of a built-in is written once per engine |
| 33 | Predicted, not run: at compile time `as { a, b }` pairs names with fields by position (`comptime/lower.rs:2642`–2646) while the shared `arm_bindings` pairs by name (`lower/when.rs:208`); a comparison chain and a compound assignment evaluate their middle operand or their place twice (`comptime/lower.rs:1169`, `:1146`); `Integer.parse`, `Integer.round` and `Float.parse` differ in range, threshold and trimming between `interpreter/src/builtins.rs:529`–551, `fa_runtime.c:8095` and `runtime/integers.js:383` | (b) | each needs a probe before it is filed |

**Count** (rows 1–27 and 31–32, the real disagreements; rows 17, 19, 20 counted in their first class): **18 are (b)**, a program decision written per engine; **6 are (c)**, a re-derivation; **5 are (a)**, one engine's own gap. Of the seven defects of the week: five (b) (one of them partly the native engine's own), one (c), one (a). Rows 31 and 32 were unknown this morning: reading the lists of (b) sites and writing two ten-line probes found them in a few minutes, which says how many more there are.

Three readings.

- **A shared helper is not enough when adoption is optional or partial.** Rows 3, 4 and 5 happened *with* a shared helper: one engine did not use it (3), the helper did not know a sink the analyzer publishes (4), the helper shared the list and not the meaning of its leaf (5).
- **Most (b) rows are "a sink or a shape that one engine did not enumerate"** (3, 4, 8, 9, 10, 15, 18, 23): the engines agree on the rule and differ on the list of places where it applies. A table of facts does not cure that: the engine must still remember to read it at every place.
- **The native "not supported yet" exits are the same problem seen from the other side**: 423 `unsupported(` sites in `codegen-llvm/src` (measured), because each source shape meets each native representation in the lowering. Normalizing shapes before the engine (one chain form, one place form, one call form) divides the first factor.

## 5. The options for the contract

### A. Keep the tree and the tables; move decisions into facts one at a time

*Data.* As today: `View` (86 variants), `TypeKind` (41), `Analysis` (72 public fields, 23 flags), plus the helpers of `fa_analyzer::lower`. *Who produces.* The analyzer's walk and finish passes; a new fact is a new table or flag. *Who consumes.* Each engine, where it thinks of it.

What it does well: every (c) row of §4 is closed this way, as the last use is being closed (M3, M4). The candidates, all located by the sub-readings: captures from `FnInfo::captures` and `StartInfo::captures` in the LLVM generator (three scans) and in JavaScript's reactivity; `PLACE`, `CAN_FAIL`, `non_escaping`, `optional_results`, `loop_results` read where they are derived again; the receiver from `CallInfo`; a call entry for `x.abs()`; the type of a block at its destination; the kind of a rest pattern from `PatternInfo`; the plan of async instances; the module values read by functions.

What it does not do: it leaves the 18 (b) rows where they are. A fact is an answer an engine may ask for; (b) is the list of places where it must ask, and that list stays written three times. The project has run this experiment: the decision of the backend review created `lower/` "so the two targets can't diverge", adoption was left to "as backends are touched", and today one engine uses four helpers, one uses one, one uses one, and three of this week's defects passed through a helper (§4, rows 3 to 5).

### B. One lowered, structured representation, produced once

*Data.* Per function body, an arena of typed, resolved nodes: about **55 forms** (below), each carrying its type, its source node (for spans, names and diagnostics), and operands that state their transfer. *Who produces.* One lowering (a module of the analyzer crate or a crate `fa-lower` beside it) from the tree and the `Analysis`, on demand per body, after analysis; it is the only reader of `View` and of the per-node tables outside the analyzer. *Who consumes.* The three engines, which no longer see `View`, `NodeFlags` nor the per-node tables; they still see `TypeStore`/`TypeKind`, symbols and declarations.

The node set I would aim for (a count to hold, not a design):

| Group | Forms | Count | What it replaces |
| --- | --- | ---: | --- |
| Operand (an edge, not a node) | the value node, its **transfer** (`Fresh`, `Move`, `Copy`, `Share`), its **conversion** at the sink (union injection, `Integer` ↔ `Int64`, `Float32` → `Float`, range check) | — | `MOVE`, `PLACE`, `moved_reads`, `lower::copies`, `coercions`, `SINK_CHECK`, each engine's list of sinks |
| Values | `Constant` (literals and every compile-time value), `Local`, `Global` (module-level, imported or not), `FunctionValue` (with its instance), `Closure` (function, captures with their mode), `Member` | 6 | 8 literal views, `Name`, `ImplicitMember`, `Lambda`, `constants`, `module_constants`, `escapes`, `FnInfo::captures`, the three capture scans |
| Constructors | `Object` (fields in declaration order, defaults resolved), `Tuple`, `Collection` (kind, items, spreads), `Template`, `Range`, `Variant` | 6 | `Object`, `TypedObject`, `Array`, `Tuple`, `Spread`, `objects`, `inline_field_orders`, `field_constants` |
| Places and reads | `Field`, `Index` (with `Checked`, `FromEnd`, `Direct`), `Chain` (receiver, links, the extent each guard covers), `Fallback`, `Dereference` | 5 | `Access`, `OptionalAccess`, `Index`, `lower::index`, `optional_receivers`, `optional_results`, `key_reads`, `NARROWED` |
| Operators | `Arithmetic` (operator, compute type, which check), `Compare`, `Equal` (the one equality, also used by patterns), `Logic`, `Not`, `Is`, `IsIn`, `Convert` | 8 | 7 views, `arith`, 8 check flags |
| Calls | `Call` (callee: function with instance, value, **built-in as an enum**, foreign; arguments in parameter order each with its evaluation rank, defaults and requirement arguments resolved), `Compose` | 2 | `Call`, `PartialApplication`, `calls`, `lower::calls`, `requirement_args`, `instantiations`, `instantiated_methods`, `foreign_args`, the path strings |
| Control | `Block`, `If`, `When` (tests as `Equal`/`Is`/range, bindings by field), `Loop`, `While`, `For` (an **iteration kind**: range, items, entries, code units, code points, bytes, slots, iterator chain; the variable designates or copies), `Break`, `Continue`, `Return`, `Throw`, `Catch`, `Try`, `Await`, `Start`, `Assert` | 15 | 16 views, `lower::when`, `loop_results`, `UTF8_ITERATION`, `awaits`, `starts`, `comptime_branches`, `unrolled` |
| Statements | `Let` (with its kind), `Borrow` (`use`, `reuse`, `provide`, with the reference layout), `Bind` (destructuring, resolved per name), `Assign` (place, operand, **the order**), `Update` (compound, place once), `UpdateFields`, `Watch`, `Reactive` | 8 | 9 views, `patterns`, `reference_layouts`, `watches`, `reactive_*`, `relation_writes` |
| Declarations (per file, not per body) | function, type, namespace, export, test | 5 | the corresponding views and `functions`, `type_decls` |
| Side enumerations | place step (4), iteration kind (8), transfer (4), check (6), built-in (one variant per prelude path, generated) | | |
| **Total** | | **50 forms in a body, 55 with the declarations** | 86 views, 23 flags and about 45 per-node tables |

For calibration (from memory, not checked here): Rust's typed tree between type checking and its control-flow form has about 45 expression kinds and plays exactly this role; Nim inserts copies, moves and destructor calls in the structured tree its C backend then walks, and its JavaScript backend walks the same tree without them. The count is close to the number of views: **the reduction is not in the number of node kinds, it is in what must be consulted beside a node** (nothing, against a different subset of 45 tables per engine).

*What the JavaScript generator would lose in readability, and how to keep it.* Nothing, if three things hold, and each is cheap because the output is already less source-shaped than one would think (§3.1). (1) The tree stays nested: expressions in expressions, no flattening into temporaries; the generator keeps deciding when a temporary is needed (`in_order`) from the evaluation rank, which the form states. (2) `Chain` keeps its links and the extent of each guard as one node, so that `value === undefined ? undefined : value.trim().toUpperCase()` stays one expression (`optional-calls.js:8`). (3) `When` keeps its tests as constants, types and ranges, so that the `switch` from 16 dense integer arms survives (`dense-when.js:4`). Destructuring can arrive resolved per name: the output is already one `const` per name. Names come from symbols, unchanged. The 25 golden pairs are the oracle: byte-identical or explained.

*What the interpreter becomes.* The reference implementation of the forms: `comptime/lower.rs` (2,734 lines) becomes a translation of the forms into `ir.rs` (which stays the machine's own, more desugared code) and loses its 510 lines of re-derivation and its own reading of patterns, chains, calls and borrows; it gains the facts it ignores today (`arith`, `coercions`). Its 47 refusals become refusals of *forms*, countable.

*What the LLVM generator still decides alone.* Everything of the last paragraph of §3.2. In particular `Copy` on an operand means "the destination needs its own value and the source stays valid"; the engine still moves instead when the value it holds is one of its temporaries, which only it knows. `Share` means "no program can tell an alias from a copy" (two immutable sides): JavaScript aliases, the native engine copies or borrows. Drops of memory stay lexical and native; the *destroy* of a resource is observable and belongs to the forms.

*What the analyzer gains.* Its tables have one reader of a few thousand lines instead of 3,400 read sites in 92,000 lines. That is what the analyzer audit could not have: its parts can then change their tables as they are replaced.

*Its costs.* It must be complete before the first engine can run a whole body from it, so each engine carries two dispatches until the lowering covers every construct; the ownership series lands in the old one meanwhile. It copies every body into a second tree, against the recorded requirement "no copies of trees" (`design/compiler-architecture.md`, performance principles, 2026-11-02). And the engines' 1,008 functions that take a `NodeId` change their signature.

### C. The forms of B, delivered as A is: over the same nodes, one family at a time, with a ratchet (recommended)

*Data.* The same forms as B, but a form is **a resolved view of a node of the existing tree**: `fa_analyzer::lower::form(tree, analysis, node) -> Form`, whose children are the source's node ids wrapped in operands. `lower/when.rs` (`DecisionList`), `lower/index.rs` (`IndexAccess`) and `lower/calls.rs` are already three of them; `lower/copies.rs` is the operand's transfer. No second tree, no new identity: every per-node table and every engine function keeps working during the migration. *Who produces.* `fa_analyzer::lower`, a pure function of the tree and the analysis (cached per body in a dense array if a measurement asks for it). *Who consumes.* The three engines, **family by family**: when a family's form exists, each engine replaces its `View` arm for that family by the form's, in one task per engine, and deletes its own decision.

What makes it different from A is the **ratchet**: a test lists, per engine, the `View` variants, flags and tables it still names (`counts.sh` does it today); the list is a checked-in file that may only shrink, and a family is done when its entries are gone from the three engines. Adoption is no longer "as backends are touched": a (b) fix is accepted only as a change of `lower/` adopted by all three.

The end state is B's contract (the engines see forms, not views). Whether the forms are then stored in an arena of their own is a change of container, to decide on a measurement when the last `View` has left the engines.

The families, in the order of §4's damage: (1) operands: transfer and conversion at every sink; (2) patterns and `when`: one equality; (3) optional chains; (4) iteration kinds and loop results; (5) calls: evaluation order, defaults, receiver, and the built-in enum; (6) assignment and compound assignment: places and the order; (7) closures and captures; (8) constants and compile-time branches; (9) arithmetic and comparison: compute type and checks; (10) objects, collections and field order; (11) errors and async; (12) reactivity and relations (already driven by tables).

## 6. What each option weighs and costs

All figures of this table are **estimated** from the maps of §3; the hours use this week's pace (a reviewed task of 300 to 700 lines takes one to three hours).

| | A. Facts one at a time | B. A lowered tree of its own | C. The forms over the same nodes, by family, with a ratchet |
| --- | --- | --- | --- |
| The shared lowering (`analyzer/src/lower`, 900 lines today) | 900 to 1,500 | 6,000 to 8,000 (the forms, their construction, a printer) | 4,000 to 5,000 |
| Compile-time lowering (2,734) | 2,500 | 1,500 to 1,900 | 1,600 to 1,900 |
| JavaScript generator (23,207) | 22,300 (−900: the scans of (c)) | 20,000 to 21,000 | 20,400 to 21,100 (−2,100 named by the sub-reading, up to −2,800) |
| LLVM generator (68,839) | 67,000 (−1,800: last use, captures, places, the other (c)) | 62,500 to 64,000 | 63,000 to 63,900 (−2,300 of (c), −2,600 to −3,500 of dispatch and deciding code) |
| Analyzer, outside `lower/` | +600 to +1,000 (new facts) | 0 to +300 | +300 to +600 (the facts of A that C also needs) |
| **Net lines** | −1,500 to −2,500 | −500 to −5,500 | −3,000 to −6,000 |
| Tasks | 20 to 25 | 110 to 170, and a tail of parity | 55 to 80 |
| Engineer-hours | 40 to 60 | 320 to 550 | 110 to 200 |
| Trunk during the work | green, every task | green only with two dispatches per engine until the lowering is complete; every landing of the ownership series (M4 to M12) made in the old one, or twice | green, every task: a family's form, then one task per engine that deletes that engine's own decision |
| First proof on seven engines | task 1 | when the lowering covers the first whole bodies | task 2 (the first family) |
| Disagreements of §4 closed | the 6 (c) | the 6 (c) and the 18 (b), structurally | the same as B, family by family |
| A new language feature costs | a fact and three decisions | a form and three emissions | a form and three emissions |
| Oracle | the suite | the suite; the goldens; identical IR on the 26 benchmarks; a text dump of the lowered tree | the same, and the ratchet file |
| What it cannot do | make an engine ask | be delivered small | normalize harder than a view of the source nodes allows (it does not unroll an `@for` nor create a generic instance's body); B can |

**The size is not the reason to choose.** With B or C the three engines lose 8 to 10% of their lines and the shared lowering takes 3,000 to 4,000 back: 3 to 6% net of 104,000. (b) keeps its emissions, and more than half of the LLVM generator is native business. A "lean" set of engines by this route weighs about 20,500 (JavaScript), 63,500 (LLVM) and 1,700 plus the interpreter (compile time). What the contract changes is how many places must agree: about 1,400 `View` sites and 847 built-in string literals today, one module of 4,000 to 5,000 lines after.

Where weight could leave beyond that, outside this audit's question (each needs its own study): the 5,900 lines of native shape recognizers, each of which should name the benchmark it wins (the analyzer audit says the same of its group M, the proofs); the 423 `unsupported(` exits; the two native pipelines (whole program and per unit: `lower/program.rs`, `lower/units.rs`, `units.rs`, 4,641 lines), which accept different programs today (§4, row 9); and the rules of the built-ins written three times in three runtimes, which a prelude with bodies in Fa would write once for the two engines that have no native equivalent to prefer.

**Run-time performance of the generated code.** Unchanged by construction for B and C: the same facts feed the same emissions, and the two oracles say so (byte-identical JavaScript goldens; byte-identical IR on the 26 benchmarks, or each difference explained). Three places where it can move, each to be measured in its task: (1) M4: the native engine moves today where its own test says so and the analyzer's flag does not; trusting the flag may lose moves (the IR oracle lists them; each is either unsound today or a move the liveness should grant); (2) `Share` against `Copy`: the native engine copies some immutable-to-immutable stores that it could borrow; stating the transfer makes that optimization expressible, it does not perform it; (3) the fixes themselves cost what correctness costs (a `Map#every` that stops early is faster; a copy of a `break` value is a copy).

**Compile time.** `fa check` and the language server are not touched: forms are built for the engines only, per body, on demand, as the compile-time lowering is today. For a build: JavaScript generation is 20 to 33% of the check time (§3.1), and it holds 13 scans of every node that the forms' facts replace (the parallel-pipeline design already forbids them, `design/parallel-pipeline.md:297`); against that, a form is one more decoding of a node on top of `syntax::view`, which is already 9.8% of the analyzer's instructions. I expect ±3% on `fa build --target=bun`, and I have not measured it: the first family's task measures with `timings::phase("generation")` (`packages/cli/src/build.rs:457`), and a dense per-body cache of forms is the remedy if it costs. B pays one allocation pass per body and reads dense rows after it: probably the fastest generation of the three, and the largest peak memory.

**What could go wrong with C.**
- *The form enum becomes the 62 tables again*, one field per feature. Remedy: the budget in the design note (50 forms in a body; a field is read by at least two engines; native hints stay in the proofs' tables, outside the forms).
- *A family stalls after one engine*, which is how `lower/` stalled. Remedy: the ratchet counts per engine, and a family's three adoption tasks are cut together and landed in one batch.
- *The ownership series edits the same lines* (`ownership.rs`, `objects.rs` of JavaScript). Remedy: the operand family starts with M4 itself, and the lead sequences it with M5 to M12 as one series.
- *The LLVM generator's dynamic knowledge* (is this value a temporary?) does not fit a static transfer. It need not: the form states what the program requires, the engine keeps its elision (§5, B).
- *Generic instances*: a form is computed on the generic body; what depends on the instance stays a query with the instance, as today. C does not improve this; B could.

## 7. Recommendation

**Lower once, in forms, over the same nodes: option C.** Keep the tree; stop letting the engines read it raw.

The reasons, in order of weight.

1. **The disagreements are (b) by three to one** (18 against 6), and facts do not reach (b). An engine that forgets a sink, a shape or a link of a chain does not ask for the fact that would have saved it. Two probes written from the lists of (b) sites found two new disagreements in minutes (§4, rows 31 and 32).
2. **The project already chose shared lowering twice and built it neither time**: the monomorphic tree with `Copy`, `Move`, `Drop` and `CheckIndex` nodes of `design/compilation-with-llvm.md`, and the `lower/` helpers of the backend review. Both failed for the same reason: nothing made them mandatory. The ratchet is the missing part, more than any design of nodes.
3. **C costs a third of B and is green at every task**, and its end state is B's contract. The one thing B has and C lacks, a second tree that can be normalized further, is also what the owner's recorded requirement excludes ("no copies of trees"), and it can be decided later on a measurement.
4. **It is what makes the analyzer audit's plan safe**: each family that leaves the engines removes read sites of the tables (3,400 today). At the end the per-node tables have one reader, and replacing a part of the analyzer "behind the same published facts" means "behind the same forms", checked by one text dump instead of deduced from seven engines.
5. **It follows the owner's rules**: one general mechanism (a form per construct, a transfer per operand) instead of one per engine and per sink; smaller, a little; safe, because the copy that value semantics needs can no longer be forgotten by one engine; readable, because a reviewer reads a decision once.

What I do **not** recommend: B now (the hours, two dispatches per engine during the ownership series, a second tree); the interpreter's `ir.rs` as the shared form (untyped, nameless, without spans, desugared past what JavaScript needs); B for the interpreter and LLVM with JavaScript left on the tree (JavaScript has three of this week's seven defects and is already the closest to the forms: leaving it out keeps two contracts).

### What it changes in the analyzer audit's plan

- **Its recommendation stands** (replace one responsibility at a time, behind the same published facts; not a whole rewrite). Its decision 1 of §8, "is the contract kept?", gets this answer: the tables stay, their readers shrink to one module. The question of the whole rewrite can be asked again when that is done; the parity argument against it will then be much weaker.
- **Independent, start now**: T1, T2 (the two run-confirmed bugs), T3 (interface hash), T5 (built-in effects), T6 (dead facts: but do not delete `loop_results`, `non_escaping`, `optional_results`, `CAN_FAIL`, `PLACE` for lack of readers: §3 shows the engines derive them again; they are facts waiting for their readers), T8 to T10, T14 to T16, the series D (one record per declaration) and F (`FnSummary`), which are inside the analyzer.
- **T7, the differential dump**: do it as planned, and give it a second section that prints the forms of each body (`lower::form` per node, in a stable text). That second section is the oracle of this plan and becomes the contract's written form.
- **T17 (the proofs in their own crate)**: agrees with this audit; the proofs are native hints and stay side tables, never fields of a form. `codegen-llvm/src/facts.rs` and `map_facts.rs` (1,541 lines, two map facts collected by the engine from the tree) belong to the same crate.
- **Wait for this decision**:
  - **V0, one tree built by the parser for the engines** ("2,100 match sites"): under C the engines' 1,400 `View` sites go to zero anyway, so V0 afterwards concerns the analyzer's 862 calls and `lower/` only. Its cost falls by more than half and its design is no longer driven by what three engines match. Do T4 (the kind without decoding) now; decide V0 after the families.
  - **P0, the prelude in Fa**: its design must define the identity of a built-in as a **Rust enum generated from the prelude**, read by the three engines in place of 847 string literals, so that a built-in missing in one engine is a compile error or an explicit refusal in a list. Write P0 with the design note of task 1 below. P1 to P10 then proceed as planned.
  - **L0, one representation of a place** (S9): the same type must serve the forms (`Field`, `Index`, `Chain`, `Assign`, `Borrow`). Design L0 with family 6, not after F.
- **Group J of its map** (compile-time evaluation, "a third lowering of the tree"): `comptime/lower.rs` becomes the first client of each family, not a part to reduce by itself.

## 8. The first five tasks

One to two hours each, one engineer, reviewed, green alone. Acceptance always includes `cargo fmt`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`, the 25 JavaScript goldens unchanged or each difference listed, and the lines added and removed. Four of the five are tasks already on the board (10 and 27, M4, 16, 31), cut along the forms instead of fixed in one engine.

**E1. Design note: the forms and the ratchet** (`design/resolved-forms.md`; Fable 5.2 or the lead; two hours; no code).
- *Content.* The list of forms of §5 made exact: for each, its fields, the `View` variants, flags and tables it replaces, and the function that handles it today in each engine (the sub-readings' notes give most of them: `reports/repros/audit-engines-contract/area-*.md`). The operand: `Transfer { Fresh, Move, Copy, Share }` and the conversion. The twelve families and their order. The ratchet: a test in `packages/analyzer/tests/` that runs the count of `counts.sh` per engine and compares it with a checked-in list that may only shrink. The text dump of the forms (joined to the analyzer audit's T7). The budget: 50 forms in a body, 5,000 lines for `lower/`, no field read by fewer than two engines. The questions it must settle: a function per node or a dense cache per body; what depends on a generic instance; the built-in enum (with P0).
- *Acceptance.* Every one of the 86 views appears in one form's "replaces" column or is marked "declaration" or "analyzer only". Reviewed before E2's follow-ups; E2 to E5 below do not wait for it.

**E2. One transfer for every stored value** (closes board tasks 10 and 27; family 1, first step).
- *Scope.* In `analyzer/src/lower/copies.rs`: `place_root` (`:26`) also returns a root for a module-level value of another file (`Resolution::External` of a value declaration; the function then returns a small enum, local symbol or declaration key, in place of `Option<SymbolId>`); `result_inputs` (`:43`) includes a loop, through `Analysis::loop_results`; a new `pub enum Transfer { Fresh, Move, Copy, Share }` and `pub fn transfer(tree, analysis, value, destination_mutable) -> Transfer`, of which `copies` (`:169`) becomes `transfer(…) == Copy && owns_memory`. In `codegen-js`: the 26 call sites keep calling `copy_into`; the returned value (`generate/objects.rs:1554`) and the destructuring (`generate/patterns.rs:226`) call `transfer` instead of their own rule if the goldens stay identical, else they are listed for a follow-up.
- *Files.* `analyzer/src/lower/copies.rs`, `codegen-js/src/generate/objects.rs`, `patterns.rs`; three new analyzer cases with `-- prints:` from `design/reviews/repros/moves-pin-later-readers/r30-files`, `r31-files` (as `-- file:` cases) and `moves-liveness-graph/break-value-not-copied.fa` (must print 5).
- *Lines.* +120, −60.
- *Acceptance.* The three cases on every target; `cargo test -p fa --test programs generated_reference_matrix` (regular tier); `cargo test -p fa-codegen-js --test golden`.
- *Depends on.* Nothing. Does not touch `check/moves*`.

**E3. M4, as planned, with two additions from this audit** (family 1, the native side).
- *Scope.* `codegen-llvm/src/lower/ownership.rs`: `movable_local` (`:2210`) returns the slot only on `NodeFlags::MOVE` (`:2252`); `is_returned_local` (`:2267`), `is_last_use` (`:2352`), `exclusive` (`:2413`), `reassigned_after` (`:2469`) and their caches leave (369 lines with `uses_of` and `parents` if no other reader remains: `map_probes.rs`, `map_headers.rs`, `growing_loops.rs`, `division.rs`, `views.rs` read them, so those two stay). Addition 1: `lower/collection_storage.rs:332`–333 calls both tests directly and is a second caller to convert. Addition 2: the oracle. Build the 26 benchmarks before and after and diff the IR; every lost move is listed in the report as "unsound before" or "a move the analyzer's liveness should grant" (a returned local is the expected kind), and the second list goes to the owner of `check/moves/graph.rs`.
- *Acceptance.* The board's (the skip of `read-later-started-places.fa` removed, M3's temporary rule removed); the IR diff attached; the run time of the 26 benchmarks within noise or explained.
- *Depends on.* M3 landed (it is, in `integrate/b`).

**E4. A pattern compares with the engine's `==`** (closes board task 16; family 2).
- *Scope.* In `analyzer/src/lower/when.rs` (`add_tests`, `:141`–193): a pattern that names a static value (`Analysis::constant` gives its value) becomes `Test::Equals` of that value before the `TYPE_EXPR` branch (`:156`) can turn it into a type test; the module's documentation states that `Equals` is the `==` of the language (IEEE for floats: a `NaN` never matches, decision "Union float keys"). Each engine sends `Test::Equals` through the function that lowers `==`: `codegen-js/src/generate/expressions.rs:393` `equality` from `generate/when.rs:304` (the `switch` of dense integer arms keeps its constants: `case` compares with `===`); `codegen-llvm/src/lower/arith.rs:1326` `equality` from `lower/patterns.rs:549`; `Expr::Equals` in `comptime/lower.rs:2541`. The `is` of JavaScript (`generate/when.rs:372`–446, its own walk) takes its tests from the same list.
- *Files.* The four above; `design/reviews/repros/union-float-keys/constant-pattern.fa` as a case with `-- prints: 3 3 2 2`.
- *Lines.* −40 to −80.
- *Acceptance.* The case on seven engines; the `T-WHEN-*` cases; `dense-when.js` unchanged.
- *Depends on.* Nothing. If the static's pattern does not arrive as `TYPE_EXPR` (deduced, not run), the engineer says where it does and stops.

**E5. The optional chain as one form, adopted by JavaScript** (family 3, first step; prepares board task 31).
- *Scope.* A new `analyzer/src/lower/chain.rs`: `chain(tree, analysis, node) -> Option<Chain>`, where a `Chain` is the receiver, the links in order (member, index, call with its arguments) and, for each optional link, the type of its receiver on the present path and the extent of the continuation it guards (`Analysis::optional_receivers`, `optional_results`). It is the logic of `codegen-js/src/generate/optionals.rs:25`–62 (`chain_syntax`, `chain_candidate`, `optional_chain`) moved; the generator keeps the writing of the guard (`:248`).
- *Files.* `analyzer/src/lower/chain.rs`, `lower/mod.rs`, `codegen-js/src/generate/optionals.rs`, `expressions.rs`, `statements.rs` (the callers of `chain_syntax`).
- *Lines.* +150, −100.
- *Acceptance.* The goldens byte-identical (`optional-calls.js` first); unit tests of `chain` on the shapes of `cli/tests/programs/optional-calls.fa`.
- *Then* (E5b, two hours, LLVM): `lower/objects.rs:1951` `optional_access`, `:2003` `optional_call` and `lower/calls.rs:30` take the `Chain`; `maybe?.scores.push(2)` and `row?.map(…)` run; `optional-calls.fa` leaves the three skip lists if it passes; `objects.rs:2079` `without_none` leaves. (E5c: `comptime/lower.rs:1751`–1816.)

### Then, in order

| # | Task | Closes | Depends on |
| --- | --- | --- | --- |
| E6 | Iteration kinds: `lower/iteration.rs` (`Iteration { kind, variable: designates or copies, index }` from the iterable's type, `UTF8_ITERATION`, `SymbolKind::LoopVariable`, `unrolled`); the compile-time lowering adopts it (`comptime/lower.rs:1562`–1646), then JavaScript (`statements.rs:433`–830), then LLVM (`mod.rs:3428`–3505 and the five `for_*`) | board 23 (`Bytes`) | E1 |
| E7 | Assignment: the place before the value, as `documentation/values/declaring-values.md:106` says and as the compound assignment already does natively (`lower/mod.rs:3224`–3287); `order.fa` as a case on every target; then the order stated by the `Assign` form | row 31 (a bug today: do the native fix now) | — |
| E8 | Built-ins that take a callback: one statement of "stops at the first deciding item" per method, in the prelude's table; the three engines read it | row 32 | P0's design |
| E9 | Captures: the LLVM generator reads `FnInfo::captures` and `StartInfo::captures` (`closures.rs:32`, `tasks.rs:1962`, `parallel.rs:615` leave); by reference or by value from one function of `lower/` | board 12 and 24, in part | E1 |
| E10 | The built-in enum, generated from the prelude; one engine per task (interpreter, JavaScript, LLVM): 847 literals | row 23 | P0 |
| E11 | The conversions at sinks as part of the operand; the compile-time lowering reads `arith` and `coercions` | rows 7, 15 | E2 |
| E12 | The ratchet test, with today's counts as its first list | — | E1 |
| E13 to about E60 | The other families, three engines each, in the order of §5 C | | |

## 9. What the lead must decide

1. **The contract.** A, B or C. My recommendation is C: the forms of §5 in `fa_analyzer::lower`, over the same nodes, family by family, with the ratchet. If A is preferred, E2 to E5 are still the right first tasks and E1 is not needed; if B, E1 becomes the design of the tree and nothing else of §8 changes before it is reviewed.
2. **The rule that makes it hold**: a fix of a disagreement of class (b) lands as a change of `lower/` adopted by the three engines in the same batch, or it is not accepted; the ratchet file may only shrink. Without this rule C is A.
3. **The board, re-cut**: tasks 10 and 27 become E2; M4 becomes E3 (two additions); 16 becomes E4; 31 becomes E5 and E5b; 23 becomes E6; 12 and 24 wait for E9's design of captures or are fixed natively now if they are urgent (they are wrong values, so I would not wait: fix them, and let E9 delete the scans later). Task 11 (JavaScript temporaries) is the generator's own and stays as cut.
4. **Row 31 is a bug, not a decision**: `documentation/values/declaring-values.md:106` says "the target is evaluated before the value, from left to right, as in JavaScript: in `items[next()] = compute()`, `next` is called before `compute`"; the native engine does the opposite (run). A task for the board, soundness list: `repros/audit-engines-contract/order.fa` as a case with `-- prints:` on every target. Check wasm, native-freestanding and compile time with the same case.
5. **Row 32 needs a decision**: the specification does not say whether `every` and `some` of a map or a set stop at the first deciding entry (`documentation/collections/maps.md:120` only gives the callback's parameters). Recommended: they stop, as for arrays, as JavaScript does and as the compile-time engine does; the native engine changes; one sentence in `maps.md` and `sets.md`. Then a pass over every built-in that takes a callback, with a probe per method that counts the calls on each engine.
6. **`Share`**: state once, in the memory page, that a store between two places neither of which can change may alias or copy at the engine's choice because no program can tell. It is what JavaScript does today and what makes the transfer one rule for two memory models. To be read again when M12 has landed (`MEM004` removes most implicit copies of structures).
7. **Facts without readers are not dead** (the analyzer audit's T6): `loop_results`, `non_escaping`, `optional_results`, `reference_origins`, `CAN_FAIL`, `PLACE`, `CONST_FOLDED` are read by one engine or none while the others derive them again. Keep them until their family is done; delete then what the forms do not use.
8. **The analyzer plan**: V0 and L0 wait; P0 is written with E1 and defines the built-in enum; T7's dump prints the forms; the rest proceeds (§7).
9. **The budgets, in the continuous integration**: 50 forms in a body, 5,000 lines for `lower/`, the ratchet file, and no new pass over all nodes in an engine (`design/parallel-pipeline.md:297` says it already; 13 exist in JavaScript).
10. **Later, each on its own study**: the forms in an arena of their own (B's container), on a measurement of generation time; the 5,900 lines of native shape recognizers, each against its benchmark; one native pipeline instead of two; the bodies of the pure built-ins written once in Fa for the two engines that implement them by hand.
11. **Row 33**: five predicted disagreements of the compile-time engine, each a ten-line probe before it is filed.

## 10. Method and limits

- The four sub-readings read about 14,000 lines in full (the interpreter's core and `comptime/lower.rs` entirely; most of `lower/mod.rs`; half of `ownership.rs`, `calls.rs`, `patterns.rs`, `references.rs`; `arrays.rs`, `tables.rs`, `facts.rs` in part; six JavaScript files entirely) and classified the rest from function lists, heads and samples. Their notes, scripts and per-function tables are in `reports/repros/audit-engines-contract/` and `/tmp/audit-engines/`. I read `analyzer/src/lower/`, the two expression dispatchers, the copy and move entry points of both generators, and the design records.
- **The class of a function is a judgment.** Totals are ±15% for the LLVM core, ±10 to 30% for JavaScript by file, softer for the LLVM collections half (its (b) has a wide and a firm figure) and for the interpreter's split. The lines "that would disappear" are estimates on top of estimates: the only measured ones are the 369 lines of the native last-use group and the function sizes named.
- The hours of §6 are arithmetic on those estimates at this week's pace; B's are the least certain, because nothing like it was tried here.
- Run: three existing repros on Bun, and three new probes (`order.fa` on Bun and native; `every.fa` on Bun and native; `static.fa` at compile time and on Bun). Not run: wasm, native-freestanding, Node, web; every row of §4 marked predicted or deduced.
- I found five skip lists, not six.
- The comparison with Rust's and Nim's trees is from memory.
- Not studied: the three runtimes line by line; `comptime/mod.rs`, `schema.rs`, `json.rs`, `host.rs`; the language server (which reads `Analysis` and is not concerned); the cost of forms in memory.
