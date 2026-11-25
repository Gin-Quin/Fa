# Audit: why is the analyzer 80,000 lines, and what would a lean one keep?

Read-only audit of `packages/analyzer/src` at `f753a08b` (2026-11-25, 06:25 to 06:47 on the machine's clock; time box 08:05). Nothing was built. Nothing was run except `wc`/`grep`, the scripts saved in `reports/repros/audit-analyzer-size/`, and `fa check` on two probe files with the existing binary. Four read-only sub-readings (calls and functions; references and effects; types; relations, reactivity and tasks) wrote their notes to `reports/repros/audit-analyzer-size/area-*.md`. Paths below are under `packages/analyzer/src/` unless they start with a package name.

Each claim is marked by how it is known: **measured** (a script or `grep`), **read** (the code was read, here or by a sub-reading), **run** (`fa check` on a probe), **predicted** (a behaviour deduced from the code and not run).

## 1. Verdict

1. **The size is mostly the language, not waste.** Of 82,200 non-test lines, I can show 10,000 to 11,000 that a second mechanism or a leftover accounts for (13%), plus 4,100 that are backend optimizations living in the wrong crate. Functions without a caller are 45 lines, facts that nothing reads 400, copy-paste 330.
2. **Calibration agrees on the shape, not on the last digit.** On the part Goose also has (types, values, calls, references), Fa is 1.44 MB against Goose's 1.15 MB, with more rules. The other 1.1 MB is what Goose doesn't have: a type-level language, relations, reactivity, async, compile-time evaluation, modules and a parallel pipeline. The Goose reading locates the same 10 to 15% as I do, then scales Goose's lines to 45,000–50,000 for Fa (±25%, its types and expressions rows unread); the sub-reading that read Fa's type layer located 5% there. Fa has 151 lines per diagnostic code; Bun's checker is in the same range.
3. **The fat has one shape**: a question answered once per feature. Seven of them carry almost all of it: the prelude described four times, a declaration's facts stored in up to six places, one interprocedural summary per feature, 26 hand-written traversals of a type, seven renderings of a type, a syntax tree decoded at every look, and 163 fields of walk state.
4. **Where two paths disagree there are bugs**: three confirmed by `fa check` (a generic constraint is not checked when the function is passed as a value; a generic union nested in a collection is never substituted, so a correct program is refused; a function that writes a `mutable` of a top-level block is told to add `mutates`, and refused when it does), one confirmed by reading (a flag read before the pass that sets it), about ten predicted.
5. **A lean analyzer for this specification weighs 62,000 to 68,000 non-test lines**, publishing the same facts. I have no evidence for less than 60,000 without removing rules of the language or facts the three engines read.
6. **Recommendation: replace one responsibility at a time, from a written design, behind the same published facts**; not a whole rewrite. A whole rewrite reaches about 5,000 lines fewer for three to four times the hours, and it has to reproduce a contract that 92,000 lines of backends read at 3,400 places.
7. **A rewrite from the specification is right for three parts**, where today's code is a second mechanism rather than a first one: the built-in members and calls (the prelude), the reactivity pass, and the publication of a file's interface.
8. **The check time and the size have two common causes**: the syntax view (9.8% of instructions in one function) and the interface publication (8.7% inclusive). Both are in the first tasks.
9. **The original design was reviewed before code and the size came anyway**: it planned 45 files and one function summary; there are 146 files and no `summary.rs`. What was missing was a budget and a rule that a new feature must reuse a stated mechanism. That is the part of the process to change.

## 2. Measurements

| Measure | Value | How |
| --- | --- | --- |
| Files, lines | 146 files, 92,897 lines, 3.05 MB | `wc` |
| Unit-test lines (`*test*.rs`, `#[cfg(test)] mod`) | 10,856 | `map.py` |
| Non-test lines | 82,187 (2.69 MB), of which about 9,500 comment lines and 3,500 blank: about 69,000 lines of statements | `map.py`, `awk` |
| Functions (non-test) | 2,461, 63,697 lines; 41 over 150 lines (9,983 lines), 7 over 300, 140 over 80 (20,436 lines) | `fns.py` |
| Functions whose name appears nowhere else in the workspace | 7, about 45 lines (`pipeline.rs:266 target_dependent` 27; `types/store.rs:1628`; `symbols.rs:263`; `check/mod.rs:1575`; `flow/facts.rs:205`; `types/mod.rs:203`; `builtins/array.rs:470`) | `unused_fns.sh` |
| `#[allow(dead_code)]`, `#[allow(unused…)]` | 0 | `grep` |
| Exact copied blocks of 8 significant lines or more | 34 blocks, 327 lines in the second copies | `dups.py 8` |
| Mutable state of the walk | 101 fields in `Walker` (`check/mod.rs:345`–599) and 62 in its seven nested state structures: 163 | `grep` |
| Side tables published per file | 62 fields in `Analysis` (`analysis.rs:601`), 23 node flags | `grep` |
| Functions naming six or more `TypeKind` variants | 44 functions, 3,565 lines; 26 of them recurse over a type by hand, 2,241 lines | `walkers.py 6` |
| String comparisons on a built-in name | 293 in `check/`, 394 in the crate; 179 `"Owner#method"` literals outside `builtins/` | `grep` |
| Calls of `syntax::view` outside `syntax.rs` | 862 (406 direct, the others through `self.view` and two wrappers); 136 `matches!(view(…))` and 285 `let View::X = view(…) else` only look at a node's kind | `grep` |
| Diagnostics | 542 codes registered, 470 report sites, 294 of them in three statements | `grep` |
| What the engines read | `codegen-js` and `codegen-llvm` (92,000 lines): 939 `fa_analyzer::` paths, 486 reads of analysis tables, 618 `TypeKind::`, 1,243 `View::`, 92 `NodeFlags::` | `grep` |
| Specification | 71 pages, 19,967 lines | `wc` |
| Fixtures | 1,763 analyzer cases, 286 CLI programs, 257 backend programs, plus the generated corpora | `find` |

**Dead code and copy-paste are not where the size is.** The size is in structure: state fields, rules written once per form, traversals written by hand.

## 3. The map: what the size is made of

Non-test lines and bytes per responsibility (`map.py`, `map_bytes.py`; the file lists are in the script).

| | Responsibility | Lines (tests) | kB | Facts it produces | Who reads them | Required by the specification? |
| --- | --- | ---: | ---: | --- | --- | --- |
| A | Walk infrastructure: ids, interning, symbols, scopes, declarations, dispatch, side tables, diagnostics (20 files) | 6,739 (1,258) | 274 | `Analysis` (types, resolutions, flags per node), `SymbolTable`, diagnostics | every engine, the language server | yes |
| A2 | Syntax view layer (`syntax.rs`) | 1,352 (445) | 36 | `View`, the analyzer's own tree enum | the analyzer (862 calls), both backends (1,243 matches) | no: it exists because the parser's `Node` is not the tree the engines want (decision A5) |
| B | Type store and relations (`types/` without ownership, merge, layers) | 5,198 (1,365) | 166 | `TypeId`, flags, intervals, assignability, joins, substitution | everything | yes |
| C | Type-level language: type expressions and declarations, generics, structural typing, type functions, key sets, `Fields`, schemas (18 files) | 9,931 (969) | 321 | types of declarations, `instantiations`, `written_types`, `key_loop_bodies`, schemas | walk, backends, compile-time evaluation | yes (10 pages of `types/`); the spelling of types and the "written type" records grew beside it |
| D | Values and control flow: numbers, operators, objects, patterns, narrowing, errors, flow facts (19 files) | 12,426 (1,898) | 399 | node types, `arith`, `coercions`, `patterns`, `objects`, check flags, flow facts | backends | yes; the largest part and the one closest to the rules |
| E | Functions and calls (7 files) | 3,787 (616) | 126 | `functions`, `calls`, `Callee`, `Argument`, signatures | backends (280 reads of `functions` in LLVM alone) | yes; the per-built-in call paths are growth |
| F | Collections and the prelude tables (`builtins/`, 9 `check/` files) | 4,739 (770) | 153 | `Resolution::Builtin`, member and method types, built-in effects | walk, backends by path string | the API yes; this form no: decision A12 planned it as Fa sources from M2 |
| G | Effects, references, ownership (14 files) | 7,386 (1,416) | 237 | effect sets, reference states, `reference_layouts`, `escapes`, `MOVE`, `non_escaping` | walk, backends | yes (4 pages of `advanced/`) |
| H | Relations and reactivity (3 files) | 4,093 (0) | 130 | `relations`, `relation_*`, `reactive_*`, `flush_after`, `watches` | backends | the rules yes; the reactivity pass is a second effect analysis |
| I | Async and concurrency (4 files) | 4,213 (160) | 135 | `async_summaries`, `awaits`, `starts`, `parallel_operations` | backends | yes; its fixpoint and call graph are its own |
| J | Compile-time evaluation (6 files) | 4,849 (117) | 150 | `constants`, `static_values`, `comptime_branches`, `unrolled`, the interpreter's code | walk, backends | yes; `comptime/lower.rs` (2,734) is a third lowering of the tree, next to the two backends' |
| K | Modules, packages, sessions, parallel pipeline (16 files) | 10,774 (1,178) | 348 | `Interface`, the module graph, units, the merged type store, configuration | walk of other files, CLI, language server | modules and packages yes (8 pages); the store layers, the merge, the stable names and the three field-by-field functions follow from how the pipeline was built |
| L | Foreign code and C libraries (4 files) | 1,614 (33) | 51 | `externs`, `extern_calls`, `foreign_args`, the C header | backends | yes |
| M | Whole-program proofs for the backends (`proofs.rs`, `regions.rs`, `capacities.rs`, `closed_world.rs`) | 4,123 (334) | 134 | index proofs, written fields, region and capacity claims | `codegen-llvm` (`facts.rs`), `codegen-js`, `cli/src/streaming.rs`; **not `fa check`** | no: optimizations (Goose keeps the equivalent, `bce.h`, 4,654 lines, outside its checker) |
| N | Tooling: editor queries, the generics migration | 963 (297) | 31 | hover, definition, completions | language server, CLI | `migrate.rs` (600) is transition code |
| | **Total** | **82,187 (10,856)** | **2,690** | | | |

Three readings of the table.

- **A, B, D, E, F, G, L together (1.44 MB) are what a checker of a language with reference validity has.** Goose's checker with its resolver, its clone pass and the placement decisions of its code generator is 1.15 MB (`reading-goose-analyzer.md` §2), for nominal types without unions, structural typing, integer ranges, declared effects, moves or errors in signatures.
- **C, H, I, J, K, N (1.11 MB) are features Goose doesn't have at all.**
- **M is not analysis for the programmer.**

## 4. Findings

Two kinds. **S**: several mechanisms answer one question (structural; the lines and the disagreements are there). **M**: mechanical leftovers (small, safe). The order inside each kind is lines × safety. "Guards" names the fixtures that would catch a regression.

### 4.1 Structural findings

#### S1. The prelude is described four times and typed by name

- **What is there (read, measured).** A built-in is a row of a Rust table (`builtins/`, 3,187 lines, 123 rows, 44 static signatures). The table's type language (`builtins/mod.rs:85`–118, `Ty`) has no type variable, so every generic member is typed elsewhere, by name:
  - method types per collection kind: `check/arrays.rs:29`–108 (`"push" => …`, 25 arms), `check/collections.rs:214`–307, `check/pools.rs:100`–180, `check/relations.rs:1919`–1950, `check/iterators.rs:36`–74; the `map` and `reduce` arms are written five times;
  - effects: the table `builtins/array.rs:372`–435, expanded once into signatures (`builtins/array.rs:439`–466) and once into `BuiltinEffect` (`builtins/effects.rs`, 137 lines; `check/effects.rs:2554`–2626); the built-in arm of `apply_call_effects` ignores the signature's effects;
  - member lookup: `check/objects.rs:1174` `find_member` (252 lines) is a cascade over type kinds that ends in 33 `*_member` and `*_method_type` functions (1,354 lines);
  - calls: ten probes at `check/calls.rs:111`–149 lead to hand-written call checkers (`check/math.rs:26`, `check/tasks.rs:1222`, `check/foreign.rs:116`, `check/from.rs:27`, `check/collections.rs:317`, `check/type_ops.rs:372`: 848 lines), each redoing callee recognition, arity, argument checks and `CallInfo`;
  - hooks keyed on path strings: `track_length` (`check/effects.rs:2875`–2913, 13 literals), reference results by method suffix (`check/references.rs:1072`–1160), the async primitives (`check/tasks.rs:151`–176, 14 paths).
- **Size.** Group F (4,739) and about 1,900 lines in `check/objects.rs`, `calls.rs`, `effects.rs`, `references.rs`, `tasks.rs`, `math.rs`: about 6,600 lines carry it.
- **Disagreements (read; consequences predicted).** Arity errors are `E-TYPE-1` in the hand-written paths and `FN024`/`FN025` in the general one. A repeated `capacity =` is `FN022` for `Array.from` and something else for `Set.from`. `builtin_effect` adds `mutates self.length` for `pop`, `delete`, `take`; the signature paths, read by `check/calls.rs:315` and `regions.rs:945`, don't. The suffix match for reference results also covers `String#get`, `Bytes#get`, `Iterator#find`.
- **Replacement.** What decision A12 of `design/analyzer-design.md:20` already says: the prelude as Fa declarations (generic signatures with their effects, `throws`, reference results and `async`), each tagged with its built-in path so that `Resolution::Builtin` and `Callee::Builtin` stay what the backends read. Members are found, calls bound, effects applied by the general path. The intrinsics that need the walk (`Math.max` on intervals, `Array.from` with a capacity) become a hook per path after the general binding, not a call path of their own.
- **Worth.** −3,000 to −3,800 Rust lines, +900 lines of Fa. Risk high, guards strong (594 case files name a collection; `collections/` 45; `effect_tests.rs`, `collection_tests.rs`; every program of every engine). Check time: the prelude must be parsed and checked once per process and shared by the units (Bun parses and binds `lib.*.d.ts` at every run and stays fast, `reading-bun-checker.md` §1); budget 2 ms. Removes every disagreement above.

#### S2. A fact of a declaration lives in up to six places

- **What is there (read, measured).** The same fact is: a table of `Analysis` keyed by node (`analysis.rs:601`); a field of `Interface` (`modules.rs:636`, 33 fields, 11 of them copies of `Analysis` tables: `written_types`, `function_owners`, `externs`, `async_summaries`, `relations`, `reference_layouts`…); a copy made by `publish_interface` (`check/interface.rs:28`, 499 lines, about 22 unrelated table builds, eight loops over `type_decls`); a remap in `merge_interface` (`session.rs:1123`, 334 lines, field by field); a contribution to `Interface::hash` (`modules.rs:820`, 324 lines, field by field); and a reader that looks in the local table, else in the other file's interface (`check/foreign.rs:594`–603; the same origins loop three times in `check/modules.rs:256`, `:296`, `:384`; 44 `.interface(` lookups in `check/`).
- **Size.** 1,157 lines in the three functions, about 500 in the readers and proxies.
- **Disagreements.** Six fields are absent from the hash (measured): `externs`, `export_names`, `declared`, `uses`, `worker_work`, `complete`. `externs` is read by other files (`check/foreign.rs:603` copies the C symbol into their `extern_calls`), and the hash is part of the key of a unit's cached object (`codegen-llvm/src/units.rs:1492`). **Predicted**: change only the symbol of an `@extern("…")` in one file, and a cached object of another unit still calls the old symbol. Same-file and cross-file direct calls take two paths (`check/calls.rs:622`–678, `check/modules.rs:556`–592) with two receiver rules; five functions answer "the generics of this function" with different fallbacks (`check/generics.rs:155`, `170`, `1019`, `1197`, `1377`).
- **Replacement.** One record of a declaration's facts, keyed by `DeclKey`, read the same way for a local and an imported declaration. The remap and the hash are written once per field *type* (`TypeId`, `Sym`, `ListId`, `PathId`, `WrittenType`…), so a new field cannot be forgotten by either.
- **Worth.** −700 to −900 lines. Check time: `publish_interface` is 2.78% of instructions alone and 8.70% with its callees (`benchmarks/results/2026-11-17-check-speed.md`). Risk medium; guards: `tests/pipeline.rs`, the `modules/` cases, `cargo test -p fa --test packages` and `workspaces`.

#### S3. One interprocedural summary per feature

- **What is there (read).** What a call does to its caller is computed by: re-walks of a function body in up to three rounds, written twice (`check/functions.rs:270`–291 for named functions, `:462`–503 for lambdas); a fixpoint over a call graph that async builds for itself (`check/tasks.rs:1371`–1510, `TaskState`, 14 fields); a second pass over every function body for reactivity, with its own summaries, argument substitution and recursion cut (`check/reactivity.rs:351`–1746, 1,300 lines); a loop for implicit writes (`check/structural.rs:234`); `only_called` (`check/callbacks.rs:28`); the module values a callee reads, from a body scan for a same-file callee and from `uses` for another file (`check/effects.rs:2121`–2136, `:2189`–2219). The design planned one: `summary.rs — FnSummary, interface hash` (`design/analyzer-design.md:76`). That file does not exist.
- **Disagreements (predicted).** The reactivity pass caches incomplete summaries at its recursion cut (`check/reactivity.rs:885`–891, `:920`): with `f` writing a reactive value and `f` ↔ `g` mutually recursive, a call of `g` gets no `flush_after` and no `REA003`. It derives implied relation writes again from syntax (`:1088`–1158) where the walk records them from places: `pool.add(Person { side = x })` has them in the walk and not in the pass. A named function is walked up to three times, a lambda up to three.
- **Replacement.** One `FnSummary` per declaration (effects with their reactive places, `throws`, suspension and blocking, reference results, captures), one driver of rounds over strongly connected functions; async and reactivity read fields of it.
- **Worth.** −1,200 to −1,800 lines (reactivity about −900). Risk high; guards: `11-reactivity` 17 cases, `14-async` 35, `14-concurrency-without-async` 21, the async programs of the CLI suite. Fewer walks of a body.

#### S4. A type is traversed by hand in 26 places

- **What is there (measured).** No function gives the components of a type. 26 functions recurse over `TypeKind` themselves, 2,241 lines: `stable_names.rs:65` (153), `types/subst.rs:77` (154) and `:297` (116), `check/references.rs:2248` (95), `check/std_library.rs:382` (71), `regions.rs:301` (60), `:446` (56), `:245` (45), `modules.rs:717` (58), `check/generics.rs:395` (58), `proofs.rs:281` (39), `:1541` (44), `types/store.rs:854` (38), `check/effects.rs:1466`, `check/references.rs:2424`…
- **Disagreements (read).** `proofs.rs:281` `contains`, `regions.rs:245` `contains` and `modules.rs:717` `reachable_params` are the same loop with different arms: the first follows neither iterators nor functions, the second follows iterators, the third follows functions and `Fields`. `is_flat` (`check/references.rs:2424`) treats a union of string literals as flat and a lone string literal as not.
- **Replacement.** `TypeStore::for_each_child(ty, f)` (about 45 lines) and the predicates as folds over it or as flags computed once in `compute_flags` (`types/store.rs:1667`, which exists and is the right place).
- **Worth.** −500 to −700 lines in the analyzer (the types sub-reading counts 433 lines in the eleven pure reachability walkers alone, and four separate collectors of "the type parameters of a type"), and the same function removes about 120 lines of the 16 walkers the two backends wrote for themselves (1,174 lines). Risk medium: the region and proof claims are read by `codegen-llvm` (14 region tests, the LLVM program corpus). Type helpers are 23.8% of the checker's instructions; predicates as flags are array reads, where `holds_move_only` today walks with a linear `Vec` of seen types and no cache. See 4.3 for the predicates.

#### S5. A type is rendered or identified seven ways

- **What is there (read).** For messages: `types/display.rs:80` (288 lines). For `@typeToString`: `check/spelling.rs` (558 lines), which evaluates type expressions a second time from the syntax, with its own bindings of type-function parameters, next to `check/type_expr.rs`. For identity across units: `stable_names.rs` (278) and `types/store.rs:1874` `compute_stable_hash` (142), two canonical forms of the same structure. For structural typing and owner identity: `WrittenType`, `check/structural.rs:433` (124) and five walker fields. For schemas: `comptime/schema.rs:116` (280) and back, `check/schemas.rs:334` (277).
- **Replacement.** The spelling as a result of the one evaluation of a type expression (kept where `written_types` already is); the claims of the proofs keyed by the stable hash, so that one canonical form remains. The schema pair is the specification and stays.
- **Worth.** −400 to −600 lines. Risk medium (`@typeToString` cases, the facts of `codegen-llvm`).

#### S6. The syntax tree is decoded at every look

- **What is there (measured).** `syntax.rs` declares `View` (320 lines) and builds one from a parser node in `view` (`syntax.rs:781`, 453 lines). It is called at 862 places; 421 of them only want the node's kind. `syntax::view` alone is 9.78% of the instructions of `fa check`, the syntax category 14.74%.
- **Replacement.** Two steps. (a) A one-byte kind of a node for the 421 looks: two hours, no line gain, most of the time gain. (b) The parser builds the tree the engines read, as Bun's does ("there is no separate AST to convert", `reading-bun-checker.md` §2): `View`, `view` and their wrappers leave.
- **Worth.** (a) up to 10% of check instructions. (b) −900 lines in the analyzer, a mechanical change at 2,100 places in three crates and in the parser; a decision for the lead (§8).

#### S7. The walk carries 163 fields of state

Not a line item: the reason for S1 to S5. A feature is added as fields of `Walker` and hooks in the handlers of the constructs it touches. `check_for_items` (`check/control.rs:754`, 218 lines) sets a UTF-8 flag, opens a scope, binds four pattern forms, records written origins, marks read-only elements, recognizes `map.keys()` by syntax and handles relation pools. Twelve fields serve references (`reference_results`, `value_origins`, `capture_origins`, `aliases`, `previous_reference`, `module_reference_reads`…), nine serve closures, five the written types. Each is a private mechanism that a general fact of a type, a declaration or a place would replace. A lean design states which of these three a new fact belongs to.

#### S8. Backend proofs in the analyzer crate

`proofs.rs` (2,778), `regions.rs` (1,438), `capacities.rs` (169), `closed_world.rs` (68): 4,123 non-test lines that `fa check` never runs and that produce no diagnostic (measured: their callers are `codegen-llvm/src/facts.rs`, `codegen-js/src/lib.rs`, `cli/src/streaming.rs`). They walk the trees again with their own evaluators (95 calls of `view`, `proofs.rs:671` `holds` 256 lines). Moving them to their own crate removes them from the analyzer at no risk; it is not a reduction of the compiler. They hold three of the 26 traversals of S4. The Goose reading (L3) adds that the index proofs exist twice, in the walk (`check/proofs.rs` 559, `flow/facts.rs` 633) and after it (`proofs.rs`), and puts the duplicate at 1,000 to 1,500 lines; I did not verify that the two prove the same things.

#### S9. Three representations of a place

- **What is there (measured: the three pairs of enumerations exist; the saving is the Goose reading's estimate, L2, not mine).** A place is a root and steps in the flow state (`flow/mod.rs:28` `PlaceRoot`, `:69` `Step`), in the effect paths of signatures (`types/mod.rs:547` `PathRoot`, `:560` `PathStep`), and in reactivity (`analysis.rs:1126` `ReactiveRoot`, `:1148` `ReactiveStep`); the proofs have a fourth, `Claim` (`proofs.rs:38`). `check/effects.rs` translates between the first two (`signature_path`, 254 lines; `substitute_places`, which gets two different things as its receiver: `check/effects.rs:1757`, `:2460` against `check/references.rs:921`, `:943`); the type of a place step is written four times (`check/references.rs:2394`, `check/effects.rs:2918`, two inline walks).
- **Replacement.** A signature path is a flow place rooted at a parameter; substitution at a call renames the root. Goose has one such value (`Roots`) for every rule.
- **Worth.** −800 to −1,500 lines (Goose reading); risk high, in the code the reference matrix guards. Not in the 67,500 of §5.

### 4.2 Mechanical findings

| # | Finding | Where | Lines removed | Risk, guards | Closes a disagreement |
| --- | --- | --- | ---: | --- | --- |
| M1 | A diagnostic takes three statements (`let message`, `let diagnostic = self.diagnostic(…)`, `self.report(diagnostic)`): 294 sites. One call `self.error(&CODE, node, message)` | all of `check/`; helpers at `check/mod.rs:1324`, `:1414` | 450 | nil: no behaviour changes; every case | no |
| M2 | Written, never read, or never built (measured across `packages/`): the type-layer items of 4.3 (150 lines); `Analysis::key_set_instances` (`check/key_sets.rs:688`–712), `Analysis::relation_fields` (`check/relations.rs:928`–949), `NodeFlags::PASSES_ERRORS` (`check/calls.rs:386`), `FnInfo::declared_return` (tests only), `builtins::concurrency::is_async` and `waits` (`builtins/concurrency.rs:273`–298), the seven functions of §2, `StartInfo.captures` and `.scope` (sub-reading), the `u8` of four `BuiltinEffect` variants (always 0), three `unsupported` stubs (`check/functions.rs:1630`–1652) | as listed | 400 | nil; analyzer tests, the JS golden test | no |
| M3 | Parenthesized-generics transition: `check/generics.rs:25`–46, `:1083`–1116, `check/value_params.rs:159`–180, the non-angle branches at `generics.rs:978`, `1006`, `1259`; `migrate.rs` (600); `cli/src/migrate.rs` (677) | as listed | 705 (+677 in the CLI) | low (4 `GN031` cases); needs the flag day closed | no |
| M4 | Copied blocks: the 34 exact ones (`dups.py`; the five largest: `proofs.rs:296`–313 = `:1557`–1574; `regions.rs:269`–284 = `:476`–491; `check/relations.rs:735`–748 = `:1969`–1982; `check/numbers.rs:1558`–1572 = `:1588`–1602; `check/reactivity.rs:1111`–1123 = `:1131`–1143) and the near copies the sub-readings list (the generic-function skeleton four times in `check/functions.rs:88`, `141`, `378`, `423`; `RefState` construction twice; five `AwaitInfo` literals) | as listed | 350 | low | some |
| M5 | Binding type parameters is written eight times with different steps (`check/generics.rs:212`, `769`, `1032`, `1121`, `1246`; `check/calls.rs:969`; `check/compose.rs:157`; `check/objects.rs:340`); `generics.rs:1052`–1077 and `:1284`–1305 are the same 22 lines | as listed | 80–110 | medium; 27 `GN0xx` cases | **yes, run**: see 4.4 |
| M6 | Built-in effects expanded twice (the part of S1 that can be done alone) | `builtins/effects.rs`, `check/effects.rs:2554`–2626, `:1648`–1667, `:1868`–1909 | 150 | medium-high; `REF001` 43 cases, `REF012` 23, `REF013` 19, `EFF007` 9 | yes |
| M7 | Relations paired twice: `finish_relations` and `paired_relations` share five blocks; the second runs at every relation write | `check/relations.rs:735`–914, `:1966`–2062 | 80 | low-medium; `08-relations` 25 cases | yes (it pairs what the first rejects) |
| M8 | "Where is this symbol declared" answered by seven scope walks | `check/effects.rs:435`, `:2260`, `:1219`; `check/references.rs:1668`, `:1690`; `comptime/lower.rs:547` | 35 | low-medium; `REF023` 20, `MEM004` 12, `EFF003` 8 | **yes, run**: see 4.4 |
| M9 | Parameter names read again from the syntax where `FnInfo.params`, `Interface::parameters` and `builtins::Param` have them | `check/type_functions.rs:245`–389 | 100 | low | yes (a function of another file probably gets `TF026`) |
| M10 | Three evaluators of a constant integer | `check/type_expr.rs:566`, `check/value_params.rs:100`–155, `check/comptime.rs:47` | 50 | low | yes (`Matrix<6 / 2>` predicted `GN008`) |
| M11 | Small repeats: "consume this local" six times (35), the closure-body context three times (25), the receiver of a method call five ways (15), the type of a place step four times (30), "the result is inside its owner" three times (20), tree re-scans by name where the walk has symbols (285 lines in five functions, about 150 removable) | `check/tasks.rs`, `reactivity.rs`, `concurrency.rs`, `effects.rs`, `references.rs`, `relations.rs` (locations in the sub-readings' notes) | 275 | low to medium | several |
| M12 | `publish_interface`: eight loops over `type_decls`; the "uses" computed twice (`check/interface.rs:355`–371, `:538`–560) | `check/interface.rs` | 40–60 | low; faster | yes (`worker_work` doesn't follow `instantiated_methods`) |
| | **Total** | | **about 2,750**, of which 705 wait for the flag day; about 200 overlap S1 and S2 | | |

### 4.3 The type layer (sub-reading of `types/` and eight checker files, 16,164 lines)

- **One assignability relation.** `types/relate.rs` is the only one; `merge.rs`, `union.rs` and `check/structural.rs` do other jobs; the local store and its global layer are one mechanism. No forwarding layer of any size. The type layer is the leanest part read.
- **One predicate, up to three answers (read).** 28 boolean predicates of a type have their own `match` (1,043 lines), beside the flags. "Move-only" is a flag (`MOVE_ONLY`: subscriptions, guards and sockets, not the payloads of a named union), a store walk (`holds_move_only`: the reverse) and the new `ownership()` query. Two functions named `is_flat` (`check/references.rs:2424`, `check/reactivity.rs:1663`) disagree on `String` and `BigInt`. About −150 lines once each predicate has one answer; the ownership ones belong to the series being landed.
- **A flag that a traversal contradicts (run).** `HAS_PARAM` is not set on a named union whose arguments hold a type parameter (`types/store.rs:1723`); `substitute` and `free_params` trust the flag, and two workarounds test only the top-level type (`types/subst.rs:65`, `check/generics.rs:397`). See 4.4.
- **Never built, never read, or constant (measured).** `TypeKind::SymInt` (never built; four arms serve it), `TypeKind::Const` (built in a test only), `Mode::Write` (never built; `check/structural.rs:1048` does its job by hand, 79 lines), `FnSig.stored` (always 0), `Spelling`, `SpellingId` and `Symbol.spelling` (always `None`), `intern.rs:50` `SymInterner` (no user), the flags `HAS_VOID` and `JS_BIGINT` (computed, read by tests only), `Reason::Nominal`. About −150 lines.
- **Written types** (`check/structural.rs:397`–952, 555 lines) shadow `TypeId` per expression form, with an older path (`written_decl`, `written_decls`, `receiver_decl`) beside `written_origin`, both filled at `check/objects.rs:851`–852: about −50 by removing the older one.
- **Names of built-in types.** `check/type_expr.rs:982` is the inverse of `CollKind::name`; `type_application` (`:375`) has 11 string arms beside `lookup_builtin`; `is_later_prelude_name` (`:1002`, 38 lines) lists names that are implemented, so a bare `Partial` is reported "not supported yet by the analyzer" (**run**: `repros/audit-analyzer-size/partial.fa`, `AN001`). `Map | GrowingMap` is spelled 58 times and `Set | GrowingSet` 21 times: `CollKind` has no property methods. About −60 lines and 79 shorter patterns.
- **Smaller.** 16 remap functions of one shape in `types/merge.rs:252`–555 (about −60 with one guard helper); `types/layer.rs:211` `Syms` duplicates `SliceLayer<u8>` (`:137`, −55, on the interning path); `check/numbers.rs:1532` `compound_type` re-implements `arithmetic_type` (`:838`) in another order (−40); `check/key_sets.rs:574` clones the whole file analysis once per key (time and memory, not size).

### 4.4 What was run, and what is only predicted

- **Run.** `repros/audit-analyzer-size/constraint.fa`: `function double = <Value: Integer | Float>(value: Value): Value => value + value`, then `["a", "b"].map(double)`. `fa check` accepts it (exit 0). `constraint_direct.fa`, `double("a")`, is refused with `GN010`. Cause: `instantiate_function_value` (`check/generics.rs:1121`) resolves and finishes the bindings and never calls `check_constraints`; four other paths do.
- **Run.** `repros/audit-analyzer-size/nested_generic_union.fa`: `function wrap = <Item>(item: Item): Array<Outcome<Item, String>>`, then `let wrapped: Array<Outcome<Integer, String>> = wrap(1)`. `fa check` refuses the correct program: "an `Array<Outcome<Item, String>>` is not accepted where an `Array<Outcome<Integer, String>>` is expected". The same union at the top level of the return type is accepted (`generic_union_top_level.fa`), and a parameter typed `Array<Outcome<Item, String>>` refuses its argument (`nested_generic_union_2.fa`). Cause: the flag of 4.3.
- **Run.** `repros/audit-analyzer-size/block_mutable.fa`: in a top-level `do` block (or `if` block, `if_block_mutable.fa`), `mutable count = 0`, then `function increment = () => { count += 1 }`. `fa check` reports `EFF003`: "add `mutates count` to the signature of `increment`". With `mutates count` added (`block_mutable_declared.fa`) it reports `EFF008`, "`count` is not a parameter, `self` or a module-level value", and `EFF003` again. The same code inside a function is accepted (`function_mutable.fa`). Cause: `owner_of` (`check/effects.rs:435`) walks up the scopes and answers "module-level" for a local of a top-level block; `signature_path` (`check/effects.rs:1219`–1223) tests the symbol's own scope and answers "not module-level". Two of the seven scope walks of M8. `owner_of` also decides what is captured, which is in the code being landed: for the lead to schedule (§8).
- **Read, not run.** `finish_tasks` (`check/mod.rs:750`) copies `NodeFlags::MOVE` into `StartInfo.copies` (`check/tasks.rs:1452`–1475) before `finish_moves` (`check/mod.rs:759`), the only place that sets the flag (`check/moves.rs:128`): the "moved" booleans of a detached task's copies are always false. (Moves are being landed: for the lead, not for this plan.)
- **Read, not run.** `Analysis::build_inputs` (the files compile-time code reads) is written at `check/comptime.rs:780` and `:795` and read by nothing in the workspace. If no other mechanism covers it, a cached build doesn't see a change of a file read by `@readFile`.
- **Predicted** (deduced from the code, to be tried before they are believed): the stale `@extern` symbol (S2); `effect_types` never cleared, so a later `mutates state` call uses the type of an earlier call's parameter (`check/mod.rs:544`, `check/effects.rs:1786`, `:1915`); the reactivity recursion cut and implied writes (S3); `relation_unlinks` keyed by syntax while the effects of the same call use places, so a delete through a parameter or a `use` alias records no unlink (`check/relations.rs:1761`–1801); a worker reached through a field gets a false `CONC018` (`check/tasks.rs:1865`–1874); a defaulted generic parameter works on a declaration and not on a value (`>` at `check/generics.rs:1053`, `!=` at `:1285`).

## 5. What a lean analyzer for this specification weighs

Part by part, from the findings (the lines that leave are the ones located above; where I have no finding I remove nothing).

| | Responsibility | Today | Lean | What leaves |
| --- | --- | ---: | ---: | --- |
| A | Walk infrastructure | 6,739 | 6,200 | M1 and M2 shares, state fields that S1–S5 make useless |
| A2 | Syntax view | 1,352 | 450 | S6 (b); 1,352 if the tree stays |
| B | Type store and relations | 5,198 | 4,800 | S4 share |
| C | Type-level language | 9,931 | 9,000 | S5, M3, M9, M10 |
| D | Values and control flow | 12,426 | 11,800 | M1 share, the number members of S1, copies |
| E | Functions and calls | 3,787 | 3,300 | S1 call paths, S3 share, M5 |
| F | Collections and prelude | 4,739 | 1,900 | S1 (plus 900 lines of Fa, not counted) |
| G | Effects, references, ownership | 7,386 | 6,900 | M6, M8, M4, S1 hooks |
| H | Relations and reactivity | 4,093 | 3,000 | S3, M7 |
| I | Async and concurrency | 4,213 | 3,700 | S3 share, S1 paths, M2, M11 |
| J | Compile-time evaluation | 4,849 | 4,750 | M8 share |
| K | Modules, sessions, pipeline | 10,774 | 9,800 | S2, M12 |
| L | Foreign code | 1,614 | 1,550 | |
| M | Backend proofs | 4,123 | 0 | S8: 4,000 lines in their own crate |
| N | Tooling | 963 | 360 | M3 |
| | **Total in the analyzer** | **82,187** | **67,500** | |

**67,500 is what I can show**: 82,187, less about 10,600 lines really removed, less 4,123 moved with the proofs. A design that also makes S7 true (a feature is a fact of a type, a declaration or a place, not fields and hooks) would shorten the handlers of D, G, H and I further; I put that at 5 to 8%, without a count to support it: **62,000 to 65,000**. Below 60,000, something else has to go: rules of the language, or facts the engines read.

Three more candidates come from the readings and are not in that table because nobody located their lines in Fa's code: one representation of a place (S9, −800 to −1,500); one shared type store in which a unit's types are born, so that nothing is merged or remapped (`types/layer.rs` 343, `types/global.rs` 544, `types/merge.rs` 874: about −1,000; Bun publishes keys and copies no type, `reading-bun-checker.md` §1; a risk for determinism); the re-check after substitution done by the ordinary walk on the substituted body instead of dedicated code (`check/key_sets.rs` 821, `check/reference_sensitivity.rs` 212: −500 to −1,000). With them the lower number, **62,000 to 65,000**, has candidates behind it.

**The Goose reading gives 45,000 to 50,000 (±25%).** I don't follow it, and say why so that the lead can judge. Its located reductions (its L1 to L6) total 5,000 to 8,000 lines deleted and 4,400 moved, which is my number. Its 45,000 comes from another method: Goose's lines for each feature, times 1.5 for density, times a factor for Fa's wider rule. Two thirds of the difference between its number and mine are in three rows where it says it did not read Fa's code: types (17,500 → 8,000–10,000), modules and pipeline (10,500 → 4,000–5,500), compile-time evaluation (7,400 → 2,000–3,000). The sub-reading that read the type layer in full found one relation, one store, no forwarding layer, and 700 removable lines of 16,164. So I hold 62,000 to 68,000 as what the code supports, and 45,000 to 50,000 as a hypothesis whose test is cheap: write the design of the type layer and of the module layer on paper with a line budget per function, before deciding anything on it.

How I know it is not 40,000:

- **Goose** (`reading-goose-analyzer.md`): by bytes its checker is 2.7 times smaller than Fa's analyzer, and its reader attributes 60 to 70% of that gap to the smaller language. On the comparable core Fa is 1.25 times Goose. Goose spends a fifth of its checker (4,500 lines) on a lifetime rule much narrower than Fa's, stops at the first error of a root, has no fixes, one backend, and checks no uncalled generic code.
- **Bun** (`reading-bun-checker.md` §5): the checker proper is about 270,000 lines; "the size is TypeScript's rules (36,000 lines of error checks alone), not machinery". Fa: 82,187 lines for 542 codes, 151 per code.
- **The sub-readings**: in each area the mechanical removals are 4 to 7%; "most of the rest is rule enumeration with long diagnostic messages" (relations, reactivity and tasks: 400–480 of 9,795 lines; references and effects: 500–550 of 7,690).

## 6. Rewrite or reduce

### 6.1 The rewrite as a real option: what a designed analyzer looks like

**Data model.**

- *One tree.* The parser's nodes are what the engines match on; a node's kind is a byte; lists of children are slices. No view layer.
- *One type store*, hash-consed as today, with one function for the components of a type and every predicate a flag computed when the type is interned.
- *One table of declarations*, keyed by `DeclKey`, the same for a local and an imported declaration: its type, its `FnSummary` (effects with reactive places, `throws`, suspension, reference results, captures), its written type, its generics, its owner. A file's interface is the rows it exports; the hash and the remap are derived per field type.
- *One prelude*, in Fa, checked once, tagged with the built-in paths.
- *One notion of place* (root and steps), used by effects, references, reactivity, relations and length facts; `ReactivePlace` and the claims of the proofs are views of it.
- *Per-node results in dense arrays* where most nodes have one, sparse tables for the rest (today 45 of the tables of `Analysis` are hash maps keyed by node; Bun keeps such results in rows indexed by the node's number).
- *Names as numbers from the parser on* (today a name is a span of the source, hashed as text where it is compared).

**Passes.**

1. Scan and declare: names, scopes, hoisting, the module graph (exists: `scan.rs`, `graph.rs`).
2. Signatures: the declared part of every declaration, without bodies.
3. Bodies: one walk per function for types, resolutions and flow facts (narrowing, intervals, lengths), expected types pushed down. This is groups C, D, E without their hooks.
4. Summaries: one driver of rounds over strongly connected functions; a second walk of each *typed* body computes places, effects, reference validity, moves, async and reactive effects together. This is G, H, I as one client of pass 3's results, with its own small state.
5. Publication: the declaration rows, the per-node tables the engines read.
6. Outside `fa check`: compile-time lowering on demand, the proofs.

Pass 4 as a separate walk is the main structural difference from today's single walk. It costs a second traversal of each body; it removes most of the 163 fields from the typing walk and the re-walks of S3. Goose does all of it in one walk and pays with one large state too; the choice needs a measurement before it is believed (see the risks).

**Facts published.** The same as today: `Analysis` (62 tables, 23 flags), `TypeStore` and `TypeKind`, `Resolution`, `Callee`, `Interface` for the pipeline. They are the contract with 92,000 lines of backends and are not redesigned by the rewrite; five tables and two flags that nothing reads leave (M2).

**Line budget.** The right column of §5: 62,000 to 65,000, with a budget per part written in the design and checked at every task (a task that takes a part over its budget is refused or comes with a deletion).

**Process that keeps it lean.**

- A design per part, reviewed before code, that names for each question the one mechanism that answers it ("the effects of a call: `FnSummary.effects`, applied by `apply_call`; no other function reads a callee's body").
- A size budget and a check-time budget per part, in a file the continuous integration reads; `fns.py`, `walkers.py` and the count of name comparisons as ratchets (no function over 150 lines, no new traversal of `TypeKind`, no new `"Owner#method"` literal outside the prelude).
- Parity by a **differential dump**: a debug command that prints every published table, flag and diagnostic of a file in a stable text form, run on the 2,300 fixtures and the generated corpora with the old and the new code. Every difference is explained in the task (a bug fixed, with a fixture, or a regression). This is stronger than the fixtures' expectations, which state diagnostics and outputs and not the 62 tables.
- The old code stays until the new one passes; then it is deleted in the same task series, never kept as a fallback.

**Order: whole at once, or one responsibility at a time.**

- *Whole at once on a branch.* The typing walk (pass 3) and the summaries (pass 4) cannot be delivered separately on a branch that shares nothing with the trunk, so nothing is known to work on seven engines until both exist: the first full green is late. Meanwhile the trunk moves (the ownership series M1–M12, strings, links), and every change is made twice or the trunk is frozen.
- *One responsibility at a time, in the trunk, behind the same facts.* Possible because three seams already exist: the prelude (identity is the built-in path), the interface (its readers go through `Session::interface`), and the finish passes (`finish_tasks`, `finish_relations`, `finish_reactivity` already run after the walk and write their own tables). Each replacement is delivered green with the differential dump empty or explained. The typing handlers of D are replaced last, or not at all: they are the part closest to the rules and with the least fat.

**Cost, at the pace of this week** (a reviewed task of 300 to 700 lines takes one to three hours).

- Whole rewrite: 63,000 lines are 90 to 210 tasks, 180 to 420 hours to write, 300 as the middle. Parity on 2,300 fixtures, seven engines and the corpora is not in that number: the tables are read at 3,400 places whose expectations are written nowhere but in the old code. I count it at 50 to 100% more: **450 to 600 engineer-hours**, three to five weeks for four engineers and one reviewer, which is the time the first analyzer took.
- One responsibility at a time: about 45 tasks for S1 to S6 and 25 for the mechanical findings, **100 to 200 hours**, trunk green throughout, for the 67,500 of §5.

**What could go wrong with a whole rewrite.**

- *Parity is the long part.* The fixtures cover what was thought of: 34 codes are never emitted and 9 never tested (`design/todo.md` §5). What the old code does and no fixture states is lost silently or found by a backend failing.
- *The contract is wide and unwritten.* 62 tables whose exact content per node is defined by the old handlers. The differential dump makes it visible; it does not make it small.
- *Two analyzers for weeks*, with the ownership work landing in the old one.
- *The second walk may cost time.* Pass 4 is a design bet; today's goal is a check time 25 to 45% lower, not higher.
- *The same growth again.* The first design was reviewed too. Without the ratchets, a rewrite written by many engineers in parallel grows the same way, one feature at a time.

### 6.2 Comparison

| | Reduction in place, small tasks only (M) | One responsibility at a time, from a design (S + M) | Whole rewrite on a branch |
| --- | --- | --- | --- |
| Lines reached in the analyzer | 79,500 (78,800 after the flag day) | 67,500 shown, and 4,000 of proofs in their own crate | 62,000 to 65,000, not shown |
| Engineer-hours | 40 to 60 | 100 to 200 | 450 to 600 |
| Trunk during the work | green, every task | green, every task | frozen, or every change made twice |
| First proof that it works on seven engines | task 1 | task 1 of each part | at the end |
| Disagreements closed | the ones listed in M | all of S and M | all, and unknown ones opened |
| Check time | −3 to −5% (M12) | S6 (a) and S2: −10 to −18% of instructions; S3: fewer walks. The Bun reading's six proposals (compact tree, no second parse, dense tables, names as numbers) are independent of this plan and get 25 to 35% | free to design; unmeasured until the end |
| Main risk | stops at 3% | S1 and S3 are large changes of behaviour-bearing code | parity tail, the contract, two analyzers |
| What it cannot do | change the structure | change the published contract | — |

### 6.3 Recommendation

**The middle column.** It gets nine tenths of what a rewrite gets in lines, for a third of the hours, without a period where nothing is known to work. It uses what the owner's answer allows, a different process: a design per part, budgets, ratchets, the differential dump, the old code as the reference until the new part passes.

The whole rewrite becomes the right choice under one condition, which is a decision and not a finding: **if the contract with the engines is to change** (a mid-level representation that the two backends and the interpreter lower from, instead of the tree and 62 tables each engine reads in its own way). Then the backends change anyway, the parity argument weakens, and the analyzer's passes 3 to 5 should be designed with that representation. The two backends are 92,000 lines and match on `View` at 1,243 places and on `TypeKind` at 618; the question this audit asks of the analyzer applies to them with a larger number.

## 7. The plan

One to two hours each, one engineer, reviewed, green alone. Acceptance always includes `cargo fmt`, `cargo clippy --workspace --all-targets`, `cargo test --workspace` and the lines removed as measured by `git diff --shortstat`. Tasks touching `check/moves*`, the capture paths of `check/effects.rs` or `types/ownership.rs` are excluded.

### The first five, precisely

**T1. Constraints are checked wherever type parameters are bound** (soundness, run; M5).
- *Scope.* One function binds explicit or inferred type arguments, finishes the bindings and checks the constraints. The two copies in `check/generics.rs` (`:1052`–1077 and `:1284`–1305) and `instantiate_function_value` (`:1121`–1155) call it; the member-call path (`check/calls.rs:969`–985) calls `check_constraints` after its `resolve_candidates`. The arity test is the same for a declaration and a value (`>` at `:1053`, `!=` at `:1285` today: the task says which one the specification wants and keeps one).
- *Files.* `check/generics.rs`, `check/calls.rs`; two new cases in `tests/cases/types/`: `repros/audit-analyzer-size/constraint.fa` expecting `GN010` on line 6, and a constrained generic union member (`Box.Full("x")`).
- *Lines.* −40 to −60.
- *Acceptance.* The two new cases; the 27 `GN0xx` cases; `cargo test -p fa --test programs`. A fixture or program that relied on the missing check is listed in the report with the decision asked.
- *Depends on.* Nothing.

**T2. A type that holds a parameter says so, whatever holds it** (correctness, run; 4.3).
- *Scope.* `compute_flags` sets `HAS_PARAM` and `HAS_UNKNOWN` on `NamedUnion` and `Member` from the arguments of their nominal (`types/store.rs:1723`, as the `Object` arm does at `:1842`). Then `has_nominal_params` (`types/subst.rs:65`–75) and the named-union detour of `collect_params` (`check/generics.rs:395`–402) leave. The engineer lists the 38 readers of `HAS_PARAM` and says for each whether its answer changes.
- *Files.* `types/store.rs`, `types/subst.rs`, `check/generics.rs`; three new cases from `repros/audit-analyzer-size/nested_generic_union.fa` (the line-9 error stays, the line-8 error goes), `nested_generic_union_2.fa` and `generic_union_top_level.fa`, with `-- prints:` so that every engine runs them.
- *Lines.* −20.
- *Acceptance.* The three cases on every engine; the `GN0xx` cases; `cargo test -p fa --test programs`; the stable hash of a type must not change (the flags are not hashed: check `compute_stable_hash`), else the object caches are invalidated and the task says so.
- *Depends on.* Nothing. If a generic instance whose payloads are built once (`design/todo.md` §2, "Payloads of generic union instances") gets in the way, stop and report.

**T3. The interface hash covers every field, and the interface is built in one pass** (speed and cache soundness; M12 and the first step of S2).
- *Scope.* Add `externs`, `export_names` and `worker_work` to `Interface::hash` (`modules.rs:820`), or state in a comment on each of the six absent fields why a change of it cannot change another file's analysis or object. A unit test builds two interfaces differing in one field at a time, for every field, and asserts that the hashes differ. In `publish_interface` (`check/interface.rs:28`), the eight loops over `type_decls` become one and "uses" is computed once (`:355`–371 and `:538`–560).
- *Files.* `modules.rs`, `check/interface.rs`.
- *Lines.* −40 to −60.
- *Acceptance.* `cargo test -p fa-analyzer --test pipeline`, `cargo test -p fa --test packages` and `--test workspaces`; the instruction count of `publish_interface` on the 2,000-file workload of `benchmarks/compiler/` before and after (2.78% exclusive, 8.70% inclusive today); a native probe of the `@extern` case if `LLVM_SYS_181_PREFIX` is set.
- *Depends on.* Nothing.

**T4. A node's kind without decoding the node** (speed; S6 a).
- *Scope.* `syntax::kind(tree, n) -> Kind`, a `Copy` enum with the variants of `View` and no payload, read from the parser node's discriminant. The `matches!(view(…), View::X { .. })` sites (136) and the `let View::X = view(…) else` sites that use no field call it. No handler changes.
- *Files.* `syntax.rs`, then `check/` in directory order; one commit per ten files so that the review stays mechanical.
- *Lines.* 0 (about +60, −60). The only one of the five that is not net negative; it is here for the check time.
- *Acceptance.* Diagnostics identical on every case; instructions of `syntax::view` on the 2,000-file workload before and after (9.78% today); wall time by `check_speed.py`.
- *Depends on.* Nothing. It conflicts with any task editing the same lines of `check/`: land it between others.

**T5. A built-in call has one list of effects** (soundness, predicted; M6).
- *Scope.* Write the implied `self.length` / `self.size` entries of `pop`, `delete`, `take` into the table (`builtins/array.rs:372`–435) so that the signature's effect paths say what `builtin_effect` says. The built-in arm of `apply_call_effects` (`check/effects.rs:1648`–1667, `:1868`–1909) applies the signature's paths like any call. `BuiltinEffect`, `effects_of`, `effects_of_kind` (`builtins/effects.rs`) and `builtin_effect` (`check/effects.rs:2554`–2626) leave; `stores_arguments` and `changes_receiver` stay if they still have readers.
- *Files.* `builtins/array.rs`, `builtins/effects.rs`, `check/effects.rs`, `check/collection_tests.rs` (3 assertions).
- *Lines.* −150.
- *Acceptance.* `REF001` (43 cases), `REF012` (23), `REF013` (19), `EFF007` (9) unchanged; `cargo test -p fa --test programs generated_reference_matrix` (regular tier). The engineer first lists the methods where the two expansions differ and attaches the list.
- *Depends on.* Nothing. If it does not fit in two hours, stop once the table agrees with `builtin_effect` (a test asserts the equality for every collection kind and method) and split.

### Then, in order

| # | Task | Lines | Depends on |
| --- | --- | ---: | --- |
| T6 | Facts and functions that nothing reads leave (M2), two tasks. (a) `Analysis::key_set_instances` and its writers (`check/key_sets.rs:688`–712), `Analysis::relation_fields` and its writer (`check/relations.rs:928`–949), `NodeFlags::PASSES_ERRORS` (`check/calls.rs:386`), `builtins::concurrency::is_async` and `waits` (`builtins/concurrency.rs:273`–298), the seven functions of §2, the tail at `check/generics.rs:182`–189. (b) The type-layer items of 4.3. `grep -rw` over `packages/` and `design/` first for each. Not in scope: `Analysis::build_inputs` (§8) and `StartInfo.copies` (moves) | −400 | — |
| T7 | The differential dump: `fa check --dump-analysis` prints every table, flag and diagnostic of a file in a stable form; a script runs it on all fixtures for two binaries and diffs. The oracle of everything after | +250 (tool) | — |
| T8 | `self.error(code, node, message)`: the 294 three-statement sites, in two tasks by directory (M1) | −450 | — |
| T9 | One answer to "where is this symbol declared" (M8; closes the run-confirmed `EFF003`/`EFF008` contradiction; cases from `block_mutable.fa`, `if_block_mutable.fa`, `function_mutable.fa`) | −35 | the capture paths landed; decision 8 of §8 |
| T10 | Relations paired once, by one pure function returning pairs and rejects (M7) | −80 | — |
| T11 | Reactivity reads the implied relation writes the walk recorded (S3, first step; closes the predicted missed `REA003`) | −40 | T7 |
| T12 | `TypeStore::for_each_child`; `proofs.rs:281`, `regions.rs:245` and `:446`, `modules.rs:717` use it; the engineer lists what each one followed and didn't (S4) | −110 | T7 |
| T13 | The other traversals of S4, three tasks by file group; a predicate that is a pure function of the type becomes a flag; `CollKind` gets `is_map`, `is_set`, `is_growing` (79 patterns) | −400 | T12 |
| T14 | Parameter names from `FnInfo`, not from syntax (M9); one constant-integer evaluator (M10) | −150 | — |
| T15 | The small repeats of M11, two tasks | −275 | — |
| T16 | Copied blocks of M4, two tasks | −350 | — |
| T17 | The proofs in their own crate `fa-proofs` (S8): moves only | −4,123 from the analyzer | T12 |
| T18 | After the flag day: the parenthesized-generics code and `migrate.rs` leave (M3) | −705 (−677 CLI) | lead's decision |
| P0 | **Design note: the prelude in Fa** (S1): the declarations, the tag, the hooks, what `Ty` cannot say today, what a Fa declaration cannot say either (a member that exists only for some item types: `sum`, `join`), the cost per process. Reviewed before P1 | — | — |
| P1–P10 | The prelude, one family at a time behind the same `Resolution::Builtin`: strings and bytes; numbers and `Math`; `Array`; `Set` and `Map`; pools and columnars; iterators and ranges; `std.concurrency`; tasks; foreign; then `Ty`, the method tables and the call probes leave | −3,000 to −3,800 | P0, T5, T7 |
| D0 | **Design note: one record of a declaration's facts** (S2), with the derived hash and remap | — | T3 |
| D1–D6 | The record; `publish_interface`, `merge_interface` and `hash` become one description; the `external_*` readers and the two call paths become one | −700 to −900 | D0, T7 |
| F0 | **Design note: `FnSummary` and one driver of rounds** (S3) | — | — |
| F1–F8 | The summary; named functions and lambdas share the rounds; async reads it; the reactivity pass is rewritten from `advanced/reactivity.md` as a reader of it | −1,200 to −1,800 | F0, T7, T11 |
| Y1–Y3 | The spelling from the one evaluation of a type expression; the proofs' claims keyed by the stable hash (S5) | −400 to −600 | T17 |
| V0 | **Decision, then design: the parser builds the tree the engines read** (S6 b), with the compact tree of the Bun reading (its proposals 2 and 3) | −900 | lead's decision |
| L0 | **Design note: one representation of a place** (S9), after F | −800 to −1,500 | F1–F8 |
| K0 | **Decision: types born in one shared store, no merge** | about −1,000 | lead's decision; after D |

After T1–T18: about 78,900 in the analyzer, 74,800 once the proofs have moved (22 tasks, 40 to 60 hours). After P, D, F, Y: about 68,500 (45 tasks, 80 to 130 hours). With V: about 67,500. With L and K, if their designs hold: about 65,000.

## 8. What the lead must decide

1. **The contract.** Is what the engines read (the tree, 62 tables, `TypeKind`) kept as it is? If yes: the middle column of §6.2. If a mid-level representation is wanted, the whole rewrite is a different project and should be costed with the backends.
2. **The prelude in Fa** (P0): decision A12 was taken and not done. It is the largest single reduction and the one that removes the most name comparisons; it needs the owner's agreement that built-in signatures are Fa text.
3. **One tree** (V0): changes the parser and 2,100 match sites for 900 lines and the 14.7% syntax category; T4 gets most of the time without it.
4. **`build_inputs`**: delete the table, or give it its reader (the cache key of a build).
5. **The flag day of the generics** (T17): when `fa migrate-generics` can leave.
6. **The budgets**: per part, the lines of §5's right column as ceilings, and the three ratchets (function length, traversals of `TypeKind`, built-in path literals) in the continuous integration.
7. **The predicted bugs of 4.4**: each needs a probe on the engines before it is filed; I ran only `fa check`.
8. **A `mutable` of a top-level block written by a function declared in that block** (run, 4.4): a captured local, as inside a function (my recommendation: the reference defines a module-level value as "declared at the top of a module, or as a namespace member"), or a module-level value that `mutates` can name? And when T9 may touch `owner_of`, which the capture work also edits.
9. **The Goose reading's 45,000 to 50,000**: before any decision rests on it, a paper design of the type layer and of the module layer with a line budget per function (two tasks of two hours); §5 says why I hold 62,000 to 68,000.

## 9. Method and limits

- The four sub-readings read about 34,000 lines in full (7 to 13 minutes each); I read the rest by sampling (the heads of every file, the 60 longest functions' shapes, the files of groups A, F, K, M in part). Group D (12,426 lines), the largest, has the fewest findings and was the least read: the lean number for it is the least certain.
- The estimates of lines removed are estimates; the only measured ones are the dead items (M2), the copies (M4) and the sizes of the functions named.
- Lines per diagnostic code for Bun is my arithmetic on the reading's figures and on the number of TypeScript's diagnostic messages as I remember it (about 2,000), not a measurement.
- The Goose and Bun readings were read complete at 06:44 (`reading-goose-analyzer.md`, 150 lines; `reading-bun-checker.md`, 135 lines). Where I use a number of theirs I say so; S9 and the three candidates of §5 are theirs, located but not verified by me.
