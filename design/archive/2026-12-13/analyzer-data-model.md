# Design note: the analyzer's data model

Flat tree, atoms, dense tables, one type store, per-thread memory. Written 2026-11-25, 07:09 to 07:29 on the machine's clock (time box 08:49), and revised the same day after its review, by reading only: nothing was built, nothing was run except `wc`, `grep` and three counting scripts (`/tmp/dadm/fields.py`, `methods.py`, `accessors.py`, outside the repository). Read at `26321ca4`. One read-only helper read `types/`, `session.rs` and `pipeline.rs`; I checked its citations where the design leans on them. Paths are under `packages/analyzer/src/` unless they start with a package name.

Each claim is marked by how it is known: **measured** (a count by script or `grep`), **read** (the code), **computed** (arithmetic on measured figures), **hypothesis** (an expectation, to be measured before it is believed). No gain below is a fact. Hardware counters and Valgrind are not available today, so every step names a counter or a timing that can be read with the tools present.

## Summary

Status: a working design, closed by the lead on 2026-11-25 after two reviews (`review-design-analyzer-data-model.md`). What is decided is in §2 to §7; what is not is in §8, "Open", and nothing of §8 may become a task before its own design note.

1. **Decided: the order.** Measurement first; then what is private to the analyzer (the table type, one walker table); atoms staged with the generated prelude enum; the shared type store and the flat tree last.
2. **Decided: dense tables.** One type with a fixed key domain (a key outside it fails at once), iteration in key order, no freezing. The two maps of the symbol table stay hash maps: every imports scope is keyed by `NodeId(u32::MAX)`. Every field of `Analysis` stays as it is until a measured task names it.
3. **Decided: the second parse has a number.** Target: no module of the 2,004 parsed again at a process peak of at most 448 MiB, once the flat tree exists; until then the accepted number is what an honestly counted cache gives, and task M1 measures today's. No scan over tokens: one grammar, one resolver.
4. **Decided: atoms** are owned by the program and piloted on the existing sharded table, with no reserved ranges and no per-thread cache; well-known names come from the generated prelude enum.
5. **Decided: one memory budget** for the process, 448 MiB of peak RSS, with a ceiling per owner.
6. **Decided about the flat tree, and no more**: it comes last, its builder is linear, and its design (V0) must contain a per-kind inventory. Its layout and its reading interface are open.
7. **Open: one shared type store.** Its design is not ready (a cycle between building a recursive target and its final flags; an identity for a result before it is published). The merger and its guard stay.
8. **Five tasks are cut** (§6): three measurements, the table primitive, one walker table. None needs Valgrind or hardware counters; every claim in points of instructions does, and waits for them.
9. The expected whole is unchanged and unproven: 20 to 30% of instructions when every phase is done (hypothesis), necessary and not sufficient for 2.35 → 1.2.

## 1. Today, measured by reading

### 1.1 The tree

- **Record (measured, M3 `12f0f46a`).** `fa_parser::Node` (`packages/parser/src/nodes.rs:217`) is an enum of 100 variants, **64 bytes** exact (`size_of::<Node>() == 64`, `packages/parser/src/tests/tree_api.rs`). Children are `usize` (8 bytes). 35 fields of the enum are `Vec<usize>` and the lambda's signature holds five more (`nodes.rs:203`–215; `FunctionSignature` is 160 bytes); 6 more are `Vec` of something else (`hoisted_symbols` twice, 16 B each; `StringPart` 24 B; `WhenBranch` 40 B; `ComparisonOperator`; `PatternField` 56 B), `ArrowFunction` holds a `Box<FunctionSignature>`, `StringLiteral` holds a `String`, a parallel `For` a `Box<[usize]>`.
- **Container (measured, M3 `12f0f46a`).** `TypedSyntaxTree` (`packages/parser/src/typed_syntax_tree.rs:11`, 144 bytes): `nodes: Vec<Node>`, `spans: Vec<SourceSpan>` (two `usize`, **16 bytes** exact), `source: Arc<str>`, `source_map` (`Vec<usize>`, one entry per line), `diagnostics`, `comments`. All fields are public; a `span(index)` accessor exists (`typed_syntax_tree.rs:52`).
- **Size (measured, M1 `4779a843`, M3 `12f0f46a`).** 80 bytes per node in the two vectors (`Node` 64 + `SourceSpan` 16), plus the heap lists, which `tree_bytes` (`session.rs:1467`) does not count; it counts capacities, not lengths. At 2,000 files (2,004 modules), M1 measures **294 trees cached (134.1 MB counted) and 1,710 real reparses** with one worker, and **293 trees cached (134.2 MB counted) and 1,711 real reparses** with five workers (zero failed reads; five-worker cache count varies slightly with scheduling); mean counted bytes per kept tree is **456–458 kB** (451 kB on 100 files, where all 104 trees fit in 46.9 MB). M3 measures 3,665 nodes / capacity 5,359 (**31.6% of allocated entries unused**) on `m0001.fa` and 3,945 nodes / capacity 5,638 (**30.0% unused**) on `m1000.fa` (36.7% unused on `chain400.fa` and `plain400.fa`); in all four files `capacity == tokens.len()` from the parser's upfront token-count reservation (`packages/parser/src/context.rs:41`–43), not vector doubling. Heap list bytes await the accounting task after M1.
- **Who allocates (read).** The parser, one `Vec` per list node, grown by `push`: an operator chain is extended in place through `at_mutable` (`packages/parser/src/parsing/parse_expression_right.rs:73`, `:184`, `:768`), `parse_delimited` returns a fresh `Vec` per bracket pair. 81 `insert(` sites build nodes; `at_mutable` is called at six places.
- **Who reads `Node` (measured).** In the analyzer, `syntax.rs` only (109 matches), as decision A5 says. Outside: the formatter (178 matches, `packages/formatter/src/printer.rs`), the language server (74, four files of `features/`), the parser's own `node_to_string` (102 matches, 750 lines, the dump format of its tests) and its tests (about 35). The two generators and the interpreter: none.
- **The view (measured, M3 `12f0f46a`).** `syntax::view` (`syntax.rs:781`, 453 lines) builds a `View` (86 variants; **112 bytes** exact, consistent with and 2.3× the earlier 48-byte lower bound; optimized copy cost remains a hypothesis pending call/code measurements) from a `Node` at each call: 895 calls in the analyzer, 238 in `codegen-js`, 419 in `codegen-llvm`, 5 in the CLI. `View::` is named 1,842 times in the analyzer (71 files), 475 in `codegen-js`, 767 in `codegen-llvm`. `NodeList<'t>` wraps `&'t [usize]` and converts each element with `u32::try_from(...).expect` (`syntax::id`, 0.99% of instructions). `syntax::children` collects into a six-element inline `SmallVec` per call (no heap allocation up to six children). There is no `kind` function: the audit's T4 has not landed.
- **Direct reads of the container (measured).** `.nodes.len()`: 64 in the analyzer, 15 in `codegen-js`, 19 in `codegen-llvm`, 5 in the CLI. `.spans[`: 16, 21, 40, 2. Other reads of `.nodes`: 18 in the analyzer, 44 in `codegen-llvm` (38 of them `tree.nodes[n].for_each_child`, the parser's own walk of a node's children), 18 in the language server. `tree.text(`: 162 in the analyzer. The CLI's dependency parse (`cli/src/dependencies.rs:1118`) and the formatter's comments pass (`formatter/src/comments.rs:20`) read the container too, without matching a variant.
- **Lifetime (measured, M1 `4779a843`).** The scan parses every module (`pipeline.rs:593`), keeps a tree while the budget holds (`:616`–621; the counter is never given back when a unit takes its tree), and a unit parses again what was not kept (`pipeline.rs:1205`). Measured by M1 (`4779a843`): **1,710 of 2,004 modules** parsed again with one worker and **1,711 of 2,004** with five (zero failed reads; `parsed_again` now increments only after `resolver.source` succeeds and `parse_module` runs). Other second parses exist and are outside this note: retarget and incremental runs reuse a scan without a tree, key-loop units are analyzed again, the LLVM build analyzes again every unit without a cached object.

### 1.2 The names

- **In the tree (read).** `Name { start: u32, end: u32 }` (`packages/parser/src/nodes.rs:7`), a span of the source; `tree.name(name)` slices the source (`typed_syntax_tree.rs:63`, 0.88% of instructions).
- **In the analyzer (read).** `Sym(u32)`, interned per unit by `Syms::intern` (`types/layer.rs:243`, 1.20%): hash the text, look in the unit's table, then in the global `GlobalSlices<u8>`, memoize. Bit 31 says whether a `Sym` is local to the unit (`types/global.rs:25`). A local `Sym` gets a global number when a `Merger` copies it (`types/merge.rs:254`).
- **Sites (measured).** `tree.name(` on a tree: 231 in the analyzer, 2 in `codegen-js`, 4 in `codegen-llvm`, 2 in the language server. `syms.intern(`: 118 in the analyzer, of which 33 intern a name of the tree directly and 17 a string literal. `syms.resolve(`: 174 in the analyzer, 105 in the two generators. 55 comparisons of a resolved name with a string literal by one pattern alone; the audit counts 394 comparisons on built-in names.
- **Text hashed more than once (read).** `check_name` (`check/expr.rs:60`) clones the tree's `Arc`, slices the text, hashes it for `@` names, hashes it in `intern`, and hashes it again in `lookup_builtin` when no symbol is found. `scan` (`scan.rs:124`) inserts the text of every name node of every file (in resolving mode) into an `FxHashSet<&str>` and keeps `FxHashMap<&str, Vec<Vec<&str>>>`: the second candidate, with `modules_read`, for the 2.50% of `HashMap<&str, ()>::insert`.

### 1.3 The symbols

- **Record (measured, M3 `12f0f46a`).** `Symbol` (`symbols.rs:86`): `name: Sym`, `kind`, `decl_node`, `name_span` (the analyzer's own span, two `u32`, 8 bytes, `diagnostics/mod.rs:65`), `scope`, `ty`, three `Option` of an id (8 bytes each), `state`: **60 bytes** exact (`size_of::<Symbol>() == 60`). `Scope` (**72 bytes**): a `Vec<SymbolId>` and, above 16 symbols, an `FxHashMap<Sym, SymbolId>`.
- **Container (read).** `SymbolTable { symbols: Vec<Symbol>, scopes: Vec<Scope>, by_decl: FxHashMap<NodeId, SymbolId>, by_owner: FxHashMap<NodeId, ScopeId> }`, one per file, private fields, read through methods (`lookup`, `symbol`, `symbol_of_decl`, `scope_of_owner`). **Not every key is a node of the tree**: the imports scope of every file is owned by `NodeId(u32::MAX)`, other proxy namespaces count down from it, and a proxy symbol is declared at its scope's synthetic owner (`check/modules.rs:101`, `:145`–152, `:365`, `:845`–863). `by_decl` keeps the first symbol declared at a node (`entry(…).or_insert(…)`, `symbols.rs:236`).
- **Resolution (measured, M3 `12f0f46a`).** `Resolution` (`symbols.rs:166`), **12 bytes** exact, one per node in a dense vector.

### 1.4 The per-node results

- **`Analysis`** (`analysis.rs:601`) has 73 fields (measured; the audits counted 62 and 72 at earlier commits). By storage:

| Storage | Fields | Which |
| --- | ---: | --- |
| Dense `Vec` indexed by node | 3 | `types` (4 bytes), `resolutions` (12), `flags` (4, 23 of 32 bits used): 20 bytes per node |
| `FxHashMap<NodeId, _>` | 43 | `arith`, `coercions`, `intervals`, `calls`, `functions`, `constants`, `objects`, `patterns`… |
| `FxHashSet<NodeId>` | 6 | `escapes`, `moved_reads`, `key_loops`, `key_reads`, `fields_patterns`, `relation_notifies` |
| Hash map or set keyed by `SymbolId` | 3 | `non_escaping`, `static_values`, `module_constants` |
| Hash map keyed by a type, a parameter or a pair | 7 | `json_defaults`, `inline_field_orders`, `relation_sides`, `relation_fields`, `key_set_params`, `key_set_instances`, `derived_params` |
| Other vectors, an interner, scalars | 10 | `diagnostics`, `relations`, `field_constants`, `interval_values`, `symbols`… |

- **Elsewhere in the analyzer (measured).** 139 declarations of a map or set keyed by `NodeId` outside tests (52 in `analysis.rs`, 25 in `check/mod.rs`, 20 in `modules.rs`, 9 in `check/interface.rs`, 9 in `check/tasks.rs`), 41 keyed by `SymbolId`, 25 keyed by a `TypeId`. The walker (`check/mod.rs:345`) holds about 40 of them as private state: `value_origins`, `reference_results`, `move_reads`, `closure_effects`, `only_called`… `record_value_origins` is 1.61% of instructions exclusive and 8.80% inclusive.
- **Who allocates (read).** `Analysis::new(file, nodes)` allocates the three dense vectors; each map allocates when it first grows; many values own vectors (`loop_results: Vec<NodeId>`, `FnInfo`, `CallInfo`, `ValueOrigins` with two vectors). `Analysis` derives `Clone`, and `check/key_sets.rs:574` clones the whole of it once per key.
- **How the rest of the code reaches it (measured).** Through 28 methods of `Analysis`: 1,744 calls (780 in the analyzer, 322 in `codegen-js`, 635 in `codegen-llvm`), led by `type_of` 534, `resolution` 381, `function` 342, `call` 125. Directly through a field, for the 50 maps and sets keyed by node: about 720 sites, by method used (a count by field name, so a few belong to other structures with a field of the same name):

| Method on the field | Sites | Of which in the two generators |
| --- | ---: | ---: |
| `get` | 241 | 99 |
| `insert` | 115 | 7 |
| `values`, `iter`, `keys` | 120 | 61 |
| `remove` | 42 | 0 |
| `contains_key`, `contains` | 58 | 37 |
| `is_empty`, `len` | 50 | 20 |
| index `[…]` | 26 | 17 |
| `get_mut`, `values_mut`, `entry`, `retain` | 21 | 5 |
| passed whole, assigned, cloned | 43 | 11 |

  These are counts by the field's spelling, so they show where the sites are and do not prove that a replacement compiles: whole-container moves, tests and structures with a field of the same name are in them. A typed inventory per table precedes its conversion (§2.1).

### 1.5 The types

- **Ids (read).** Every store id is a `u32` newtype (`ids.rs:9`); bit 31 marks an id local to one view (`types/global.rs:25`). `TypeId(0)` is unset, 1 to 26 are predefined.
- **Record (measured, M3 `12f0f46a`).** `TypeEntry { kind: TypeKind, flags: TypeFlags, stable: u128 }` (`types/store.rs:78`): `TypeKind` is **12 bytes** exact (`size_of::<TypeKind>() == 12`) and `TypeEntry` is **32 bytes** exact (`size_of::<TypeEntry>() == 32`, zero wasted alignment padding). Equality and hash use `kind` only.
- **The shared store (read).** `GlobalStore` (`types/store.rs:142`): 20 hash-consed tables (`GlobalValues<T>` or `GlobalSlices<T>`: a segmented `AppendVec` of 32 buckets read without a lock, pushed under one mutex per table; an index of 32 shards of atomic open addressing, lookups without a lock, inserts under the shard's mutex, `types/global.rs:46`–336), two identity tables of write-once records (`params`, `recs`), and 16 `RwLock` shards of seven late-bound maps (payloads, names, applications, generic nominals, three for recursive references).
- **The view (read).** `TypeStore` (`types/store.rs:258`), one per unit: a local layer per table (`types/layer.rs`: a `Vec` and a `hashbrown::HashTable<u32>`), which answers from its own index, then from the global one, and pushes a miss locally with bit 31 set. Local maps for the late-bound data. Per-view caches: `assign_cache`, scratch. `TypeStore::intern` always goes through the view. The plan's "Direct" mode (`design/parallel-pipeline.md`, P1) does not exist in the code: the language server and the tests intern locally too.
- **The merge (read).** A type gets a global id only when a `Merger` (`types/merge.rs`, 874 lines, 14 memo maps) copies it, children first, at the end of its unit (`Session::publish_unit`, `session.rs:266`, on the worker, without a global lock). `merge_interface` (`session.rs:1123`–1456, 334 lines) then remaps the interface field by field: `TypeId`, `DeclKey`, `ListId`, `Sym`, `ParamId`, `PathId`, `ConstId`, `ModuleId`. A parameter gets a new global slot per merger. A recursive reference reserves a shell that a concurrent merger waits on. `codegen-llvm` calls `.merger(` at 18 places (a plain search; the analyzer has more, some in inline tests). The local layer stores a list as a run; the global `ListId` selects a boxed slice, one allocation per list (`types/global.rs:418`–437).
- **Identity across units (read).** Ids depend on thread timing (P3). Outputs are meant not to (the last tie-break of the union order is still the raw id): unions are ordered by `canonical_order` (`types/union.rs:20`: predefined ids, literals by value, the stable hash, the id as a last tie-break), `Interface::hash` hashes stable hashes (which are not purely structural: `SymInt` hashes its raw id, `types/store.rs:1892`), the facts of the proofs are keyed by stable names (`stable_names.rs`, 278 lines; readers in `proofs.rs`, `regions.rs`, `codegen-llvm/src/facts.rs`, `codegen-js/src/generate/fields.rs`).
- **The language server (read).** One `Session` owns the global store for the life of a package. Nothing is ever removed from it: an edited module is analyzed in a new unit and merged again. A reset reloads the package when the store holds four times its first size and at least a minimum count (`packages/language-server/src/analyzer_backend.rs:431`–435). Clean units reuse the previous run's `Arc<Interface>`, which requires global ids to stay valid across runs.

### 1.6 Per unit and per thread

- **Per unit (read).** `Runner::analyze_unit` (`pipeline.rs:1154`) builds a `Session`, a `TypeStore` view with 20 empty layers, a compile-time state; per file a tree (taken or parsed again), an `Analysis`, an `Interface`; per walk a `Walker` of 101 fields. The session is given to the sink (`pipeline.rs:1169`, `:1186`); the default sink drops it, the editor's keeps the whole unit of an open file. `modules_read` (`session.rs:539`) walks the transitive closure of the unit's dependencies again for each unit.
- **Per thread (read).** Nothing is kept from one unit to the next on a worker. The allocator is mimalloc for the whole process. Two thread-local values exist (`comptime/lower.rs:41`, `flow/map.rs:46`).
- **What the profile shows of it.** `memcpy` 2.50%, `mi_free` 1.71%, `mi_theap_malloc_aligned` 1.59%, `_mi_page_malloc_zero` 0.93%: 6.7% of instructions in the allocator and in copies. Unit setup is 15% of worker time with five workers and 23% with one; it includes the second parse.

## 2. The target

Revised after the review of 2026-11-25 (`review-design-analyzer-data-model.md`). Two things changed everywhere: the order follows the adopted architecture ([analyzer replacement](../../decisions.md#replace-the-analyzer-one-responsibility-at-a-time), with the flat tree last once the engines read resolved forms), and each rule that shares or reuses memory now has a contract the code can check before anything is removed. A list as a run `{ start, length }` in a shared vector stays the one shape for lists, where a list is stored at all.

### 2.0 One memory budget for the process

Every tool stays under 512 MB, so no part of this design gets a private ceiling. One table, kept in the repository next to the pipeline's options, gives each owner of long-lived memory a ceiling; the sum is at most 448 MiB, measured as peak RSS, and a step that raises one ceiling lowers another in the same task.

| Owner | Today | Ceiling |
| --- | --- | --- |
| Trees waiting between the scan and their unit | 128 MiB of counted capacities, heap lists not counted (`session.rs:1467`) | set by the accounting task that follows M1, lists included |
| Scans, interfaces, sources kept | not measured | measured, then fixed |
| The shared store: types, late facts, atoms | 92,347 types at a million lines; bytes not measured | measured, then fixed; atoms counted in bytes, not in types |
| Units in flight, all workers together | not measured | measured at the largest single unit |
| Worker buffers, all workers together | none | 32 MiB in total, not per buffer |
| Sessions a sink keeps (the editor keeps the whole unit of an open file, `analyzer_backend.rs:176`–204) | not measured | measured on an edit replay |
| Key-loop snapshots (a whole `Analysis` cloned per key and all alive at once, `check/key_sets.rs:572`–575) | not measured | measured; any table change is charged once per live snapshot |

Two different things are gated, and neither stands for the other. *Charged bytes*: each allocation is charged to exactly one owner (a shared allocation to the owner that keeps it alive longest; reserved capacity to the owner of the vector), so the rows do not overlap. *Process peak RSS*: read from the system. The ceiling of a unit in flight is not assigned yet; until the accounting task assigns it, a task that needs it uses a before-and-after peak of the same run instead.

The gates on memory are the process's peak RSS on four runs: the ordinary pipeline at 2,000 files with default threads, a single large unit, a path that retains (the editor replay), and a program with key loops.

### 2.1 Rule 3: dense tables

**The type.** One generic type, in a new `tables.rs`:

```rust
pub struct Table<Key, Value> {
	limit: u32,                  // keys are 0..limit, fixed when the table is created
	slots: Vec<u32>,             // by key: 0 is absent, otherwise the row number plus one; allocated at the first insert
	rows: Vec<(Key, Value)>,     // storage order is private
}
```

**The key domain.** A table is created for a domain: the nodes of one tree, the symbols of one file. `insert` with a key at or above `limit` panics in every build with the table's name; it never grows the column. So a key that is not a real index cannot cost 16 GiB, it fails at once.

Keys that exist today and are not in a domain (read, `check/modules.rs:101`, `:145`–152, `:365`, `:845`–863): the imports scope is owned by `NodeId(u32::MAX)`, other proxy namespaces count down from there, and a proxy symbol's declaration node is its scope's synthetic owner. They enter `SymbolTable::by_owner` and `by_decl`, and `by_decl` keeps the first symbol of a node (`entry(…).or_insert(…)`, `symbols.rs:236`). **`by_owner` and `by_decl` stay hash maps.** Making them dense would first need the synthetic owners to leave the node domain (a scope owner that is "a node or a synthetic number"), which is a change of `Scope::owner` and of `declare_proxy`, not of storage, and nothing measured asks for it. For every other table, the conversion is preceded by a key audit (M2 does it for the walker candidates): the largest key and the number of keys at or above the node count, over the whole suite; a table with one such key is not converted.

**The iteration contract: increasing key order**, whatever the history of inserts and removes. `iter`, `keys`, `values` walk the slot column. `remove` moves the last row into the hole, which is invisible because the row order is private. The test of the contract is `insert A, B, C, D; remove B` giving A, C, D, and `insert D, A` giving A, D, against a `BTreeMap` as the model (an ordered model: a hash map as model accepts an order bug). Key order is the order in which the parser created the nodes, which is **not** source order (in `a + b` the outer node is created after `b` and starts at `a`). Where behaviour needs source order, the reader compares written spans with a stated tie-break. Walking the slot column costs the size of the domain even when the table is nearly empty: a table that is iterated often and filled little is a poor candidate, and the iteration work is part of the selection.

Today's order is the hash's. A reader that takes the first match of an iteration decides behaviour by it: `function_type_parameter_names` (`check/mod.rs:1504`–1533) puts the first matching function's parameter names in messages. **Before a table is converted, each such reader of it is made explicit under the hash map** (the minimum by node, in its own commit, with its diagnostics change shown alone). The dump cannot see these choices if it sorts; the suite and that commit can.

**No `freeze`.** A table that fails the memory gate stays the hash map it is. `clone` clones (the key-loop snapshots do).

**The methods** are those the candidate's sites use, found by a typed inventory of that table's sites (the compiler's errors after changing the field's type on a scratch branch), not by the spelling counts of §1.4: at least `get`, `get_mut`, `insert`, `remove`, `contains_key`, `iter`, `keys`, `values`, `len`, `is_empty`, `clear`, and `get_or_insert_default` for the `entry(…).or_default()` of `check/moves.rs:45`. A site that moves the whole container by value is rewritten in the same task or the table is not converted.

**The admission rule, one for each lifetime.**

- *A private table of the walker* (it dies with its unit, it is not cloned by snapshots): converted when its keys pass the audit, its measured inserts plus lookups are at least one per two nodes on the 2,000-file workload, and the peak of a unit in flight stays under its ceiling of §2.0. The reason is time; memory is only a bound.
- *A table of `Analysis`* (published, cloned by key-loop snapshots, kept by retaining sinks): converted only if, in addition, its bytes do not rise, computed from measured entries `E`, nodes `N`, value size `V` and live clones: dense `4N + (4 + V)E` against about `1.3 (5 + V)E` hashed. For a four-byte value the dense form never wins that comparison (12 against 11.7 bytes per node at full fill; 5 against 1.5 at one in eight), so **a four-byte fact that is kept converts only as a plain column with an absent value** (the rule is about retained tables; a walker table is judged on time and on its unit's peak, whatever its value size), like `types` today (4 bytes per node, wins from about one node in three), and a larger value only where the fill is high. I expect few `Analysis` tables to pass; that is the correct outcome of the rule, not a failure of the step.

**Where it starts (measured, M2 `ec0a4102`).** One walker table: `value_origins` (`check/mod.rs:495`). On the 2,000-file workload (2,013 walks, 7,848,992 nodes), M2 measures `value_origins` at **1.3447 inserts+lookups/node** (5,322,933 inserts, 5,231,924 lookups, 0 removes, 0 iterations, 56.9% node fill, 0 out-of-bounds keys, 96 B/row) — passing the 0.50 ops/node admission rule (actual container memory vs `FxHashMap` depends on row-vector capacity growth and remains undecided until measured under K2's RSS gate). The other three candidates **fail** the 0.50 ops/node admission rule on these workloads and stay hash maps: `reference_results` (0.4426 ops/node, 0.33% fill, max 14 entries), `capture_origins` (0.0237 ops/node, 186,366 inserts and 0 lookups), and `closure_effects` (0.0835 ops/node, 0 inserts, 0 capacity). `move_reads` and the files of the ownership series are not touched without the lead's sequencing. **Every field of `Analysis` and both maps of `SymbolTable` stay as they are** until a task names one with its numbers.

**What this does not do.** It does not answer the size audit's S7 (163 fields of walk state): storing the same fields by index removes no field. Which facts belong to a declaration, a type or a place, and which states leave, is the D, F and L designs' work.

### 2.2 Rule 2: atoms

**Ownership and lifetime.** One `Atoms` table per program, owned by the program's `GlobalStore` (so by the root `Session`), never a process static. The rule: **an `Atom` means something only with the table that made it, and whatever holds an atom holds that table alive**: a tree holds an `Arc<Atoms>`, a session holds its store. Checked where trees meet sessions: `Session::add_parsed` asserts `Arc::ptr_eq(tree.atoms, session.atoms)` in every build. The parser's standalone entry points stay (`parse(source)` makes a private table; `parse_with(source, &atoms)` is the new one), so the formatter, the tests and the CLI's dependency parse do not change. **A session builds every tree through one program-aware entry point**: `add_parsed`, `parse_shared`, and the replacement trees of `forget_tree` and `forget` (`session.rs:636`–640, `:753`–756), which call the standalone parser today. The migration lists these paths and the kept interfaces and types that hold names, with a test that reads an atom on each.

**The pilot uses what exists and adds nothing.** `GlobalSlices<u8>` as it is (`types/global.rs:418`–468; it owns one boxed allocation per string, which the pilot measures), moved under the parser crate; **no reserved id ranges and no per-thread cache**. The review is right that both need their own designs:

- a range reserved by a thread leaves holes below a later id, and `AppendVec::get`, its `Drop` and the scans over `0..len` (`types/store.rs:1231`) all assume an initialized prefix (`types/global.rs:101`–151);
- a per-thread cache outlives a program on a Rayon worker, so a hit must compare the text and the owning table, not only the hash.

Either is designed separately, with forced out-of-order writes and drops, only if the pilot's contention counter asks for it.

**What a name looks like.** `Name { atom, start }` in the tree; a missing name is `Atom::EMPTY` with its position; the written spelling (the `@` of `@import`) is part of the atom as it is part of the span today. `tree.name(name)` keeps its signature. `Sym` becomes the atom, so the local name layer and `Merger::sym` leave when the pilot's gates pass, not before.

**Retention.** The table holds more than identifiers: module paths, names the compiler synthesizes, strings (`types/store.rs:1900`). It is counted in bytes in the budget of §2.0. The editor's reset looks at type counts and a minimum (`analyzer_backend.rs:429`–435, `:781`); it gains a condition on atom bytes, tested by a replay that introduces unique names without growing the type count.

**Well-known names: one source, with the prelude.** Decision 4 of the adopted architecture makes the identity of a built-in an enum generated from the Fa prelude. The constants for well-known atoms are generated by the same step from the same source, and the comparisons of a name with a path string leave with the path registry in that series (the engines audit's E10), not here. This note adds no second lookup table for built-ins.

**Measurements.** Atom bytes, distinct strings, lookups, inserts, and the workers' blocked share during the scan, on the 2,000-file workload and on two programs analyzed in interleaved order on the same thread pool (the test that a number from one program is never read with the other's table).

### 2.3 Rule 5: one type store, no merge

**Not designed. See §8.1.** It is the last step with the flat tree, the merger and its publication guard stay as they are, and no task is cut from it.

### 2.4 Rule 6: per-thread memory

**The ownership boundary.** `Runner::analyze_unit` gives the session to the sink (`pipeline.rs:1169`, `:1186`), and a sink may keep it. So a unit cannot borrow a worker's storage. The rules:

1. **First, only scratch that never leaves a function call**: the token vector and the parser's list scratch, the walker's temporary vectors. They are borrowed for the call and cannot escape by construction.
2. **A buffer that becomes part of a unit is moved into it, and comes back only on a path that proves the unit is dead**: the default sink, which drops the session on the worker. A retaining sink gets owned analyses and returns nothing. The return is one function, `WorkerBuffers::recycle(session)`, called by the runner on its non-retaining path before ownership would pass to `UnitSink::keep` (`pipeline.rs:1169`–1186).
3. **One ceiling for all workers together** (§2.0), enforced at `recycle`: a buffer that would take the pool over it is freed instead.
4. **A buffer taken is empty**: asserted in every build (a length check), with a test that analyzes two different units on one worker and compares the second with a fresh run.

The key-loop snapshot cannot be borrowed, because the next key mutates the analysis it was cloned from; making it smaller is its own measured design. The measurement of allocations uses what exists: the allocator wrapper gives net bytes per thread, not a count of events (`interpreter/src/memory.rs:25`–34); an event counter is a separate small task if a gate needs it. No allocator heap freed without destructors.

### 2.5 The second parse

**The target.** On the ordinary cold pipeline at 2,000 files (2,004 modules, default threads): **no module parsed again, at a process peak of at most 448 MiB**, once the flat tree exists. Until then the accepted number is whatever an honestly counted cache keeps under the same peak; it is written in the budget table by the task that sets the budget. M1 (`4779a843`) measured the real starting number (zero failed reads): **2,004 scanned, 294 cached (134.1 MB counted), 1,710 real reparses** with one worker (observed peak RSS 273.7 MB / 261.0 MiB), and **2,004 scanned, 293 cached (134.2 MB counted), 1,711 real reparses** with five workers (observed peak RSS 458.5–507.5 MB / 437.3–484.0 MiB across runs, already above §2.0's 448 MiB ceiling on some runs; attributing that excess awaits the memory accounting task). What remains before the flat tree is an accepted cost, bounded by the parser's share of those parses (at most 5.3 percentage points of instructions), not an open defect. If V0's measurement shows that zero does not fit 448 MiB, the accepted remainder becomes a number in `design/decisions.md`.

**No scan over tokens.** The scan's contract is wider than dependencies and follows parsing rules (verified): `(library).chosen` is a use of the whole folder because its target is a group, where `library.chosen` reaches one file (`scan.rs:176`–196, `:209`–214); another unit's proxy takes the kind of the export from the scan (`check/modules.rs:821`–838); relation imports read `has_relations`; every write depends on the whole program's `has_reactivity` (`session.rs:323`–332); imports are ordered. One grammar and one resolver stay.

**What is decided, as three separate changes.**

1. *One source snapshot for the cold analyzer pass.* The disk resolver reads the file again for the second parse (`modules.rs:265`–272). The scan keeps a hash of the text it scanned; before a module is added to its unit the reread text is checked: absent or changed, the run reports the file and fails cleanly (today `add_files` goes on without the module, `pipeline.rs:1205`–1210). The CLI's earlier dependency discovery parses its own read of files with `@import` (`cli/src/dependencies.rs:1113`–1127): that gap is outside this gate and is listed for the tooling series, not closed here.
2. *Cache accounting.* `tree_bytes` charges the capacities of two vectors and omits the lists; it is changed to charge everything allocated. The budget then means what it says and is set from the account of §2.0.
3. *Pre-sizing the parser's vectors*, separately, tested by the capacity left unused after a parse on the corpus staying under a stated bound.

### 2.6 Rule 1: the flat tree, last

Three things are decided. Everything else about it is in §8.2.

1. **It comes last**: after the engines read resolved forms and their ratchet says no engine matches the tree ([analyzer replacement](../../decisions.md#replace-the-analyzer-one-responsibility-at-a-time)).
2. **Its builder is linear.** A chain's operands stay in a pooled vector until the expression that owns the chain returns, and its run is written once. (The first version moved a growing chain at each extension, which is quadratic when the operands are calls: the right operand is parsed before the left chain is extended, `parse_expression_right.rs:64`–85.) The test, on generated chains of 1,000 and 2,000 call operands with nested lists, asserts first that the parse succeeds with the right operand count and order, then that the ids of the chain itself are written at most twice each, and that the builder's peak capacity is linear in the input; the nested lists' own words are counted apart.
3. **V0 must contain a per-kind inventory before any layout**: for each of the 100 variants, its fields, the order in which its children are visited (`For`: the parallel arguments, the pattern, the iterable, the body, `packages/parser/src/nodes.rs:786`–799; a signature has five lists), its recovery forms (`Invalid` and `Placeholder` print differently and stay two kinds), its written spelling, empty lists, the helper types, and every reader of raw variants: `lifted_generics` (`syntax.rs:734`–747), the kind name a JavaScript diagnostic prints (`codegen-js/src/generate/expressions.rs:232`), the formatter, the language server, the CLI's dependency parse, `node_to_string`. Its acceptance compares child order and the diagnostics of recovered input, not only the formatter's and the compilers' output. Limits are checked: an offset or a count that does not fit `u32` is a diagnostic, never a wrap.

## 3. The order of the steps

**Units.** A share of the profile is in percentage points of total profiled instructions (`benchmarks/results/2026-11-17-check-speed.md`), and is an upper bound on a step, not a gain. A timing gate is the paired relative change of user CPU: `fa check`, default target, the generated 2,000-file workload of `benchmarks/compiler/` and its 100-file one, one worker pinned as in `check_speed.py`, at least seven pairs. **A timing claim is accepted only with a paired median change of 3% or more in two separate series taken with one-minute load under 6; otherwise the report says "not confirmed by time"** and the task lands or not on the one counter and bound its ticket names. The archive's own controls failed at default parallelism, so no gate uses that mode for time; it is used for peak RSS.

**Tools this machine lacks today.** Valgrind and hardware counters. Without them nothing can be said in points of instructions: the shares of this note are the archive's, and re-reading them after a step (the share of `syntax::view`, the callers of `HashMap<&str, ()>::insert`, cache misses of a table) waits for Callgrind or `perf`. Counters compiled into `fa` and paired CPU time need neither, and the five tasks of §6 use only those.

**What does not wait for the forms** (phase A, now):

| Step | What | Why it does not wait | Addresses (points of instructions) | Expect |
| --- | --- | --- | --- | --- |
| A1 | Counts of parses and cache hits; record sizes; the walker candidates' occupancy | measurement only (tasks M1 to M3) | — | — |
| A2 | The dump, one design with the engines audit's forms section | the oracle of every later step | — | — |
| A3 | The scan's contract as tests; one source snapshot; honest tree accounting | inside the scan and the pipeline | second parses: at most 5.3 | the budget choice, by measurement |
| A4 | A kind accessor in the analyzer | `syntax.rs` only matches `Node` (decision A5), and no engine site changes | `syntax::view` 9.78 | unknown until the kind-only calls are counted |
| A5 | The table type, then one walker table (tasks K1, K2) | private to `check/` | inside `record_value_origins`, 8.80 inclusive | unknown until M2 |
| A6 | Scratch that never escapes: tokens, parser lists | inside one call | allocator and `memcpy` 6.7, in part | small |

**What is staged with another design** (phase B):

| Step | Waits for | Then |
| --- | --- | --- |
| B1 Atoms pilot | nothing for the table and `Name`; the generated prelude enum (P0, E10) for well-known names and built-in lookups | `Sym` is the atom; the local name layer leaves after the two-program and editor tests |
| B2 Worker buffers that enter a unit | the budget table's accounting | `recycle` on the runner's non-retaining path |

**Last, each behind its own design note** (§8): the shared type store, after the declaration record (D0), the stable-identity inventory and the replacement of the layout inputs that read the store's size and order; the flat tree, after the forms' ratchet.

Of the first version's steps 1 to 4: the kind accessor, the table type and one walker table, and the atoms table itself do not wait. The move of `View` to the parser crate, the conversions of `Analysis` tables read by the engines, the tree accessors in the generators and everything of the flat tree wait.

**Hypothesis for the whole**, unchanged in size and still not additive: 20 to 30% of instructions when every phase is done, of which phase A alone is a small part. Phase A's value is that it replaces the scenarios of this note by numbers.

## 4. What must wait for the forms, and what need not

Covered by §3. Two corrections to the first version. The forms' design (E1) decides how an operand carries its transfer and conversion; a slice of child ids is not that contract, and this note asks nothing of E1. And the ratchet of direct reads of the tree is by receiver type, not by the spelling `Node::`: the CLI's dependency parse (`cli/src/dependencies.rs:1118`) and the formatter's comments pass (`formatter/src/comments.rs:20`) read the container without matching a variant.

## 5. Risks and their signals

| Risk | Signal |
| --- | --- |
| A synthetic key reaches a dense table | M2's key audit before a conversion; the domain panic after it; `repros/design-analyzer-data-model/scope-owner.fa` and an import through a nested folder alias must check clean |
| A reader's choice follows iteration order | the reader made explicit under the hash map first, in its own commit |
| Slot columns multiplied by key-loop snapshots or kept sessions | the admission rule's bytes with live clones; peak RSS on the key-loop and editor runs |
| A second worker sees an unfinished recursive instance, or flags that depend on timing | open: §8.1 defines the protocol and its forced test; today's guard stays |
| A late fact differs between two analyses of the same unit | open: §8.1 |
| A cancelled run leaves records | bytes of unreachable results in the store after a cancel-and-retry loop |
| Atoms grow without types growing | atom bytes in the editor's reset rule; the unique-names replay |
| A number from one program read with another's table | the `ptr_eq` assertion; the two-program interleaving test |
| Atom or store inserts contend | blocked share during the scan and with the store's switch on; reserved ranges only by their own design |
| A long chain makes the builder quadratic | words written per operand on generated chains (V0's acceptance) |
| Worker buffers exceed the bound together | the pool's ceiling at `recycle`; peak RSS with every worker having met the largest unit |
| An output string or a layout depends on an identity that changes | the stable-identity inventory before the store's live switch (§8.1) |
| A gain that time cannot show on this host | the tolerance rule of §3; counters decide |

## 6. The tasks

Five tasks are cut: three measurements, then the two the second review holds verifiable in one to two hours. The six others of the earlier cut are dropped or deferred (end of this section). Every task: the whole suite green (`cargo fmt`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`); the baseline taken on the same checkout, workload and build features as the candidate; non-test lines counted with the size audit's `map.py`, which excludes test files and `#[cfg(test)]` modules. **None of the five needs Valgrind or hardware counters.**

**M1. `parse-counts`** (measurement)
- *Scope.* Three counters in the pipeline's statistics: successful parses by the scan, trees taken from the cache, successful parses again by a worker. The existing counter moves after the source read (`pipeline.rs:1205`–1210). Nothing else: list bytes, live capacities, the CLI's import parses and tokenizations are later tasks.
- *Files.* `pipeline.rs`, `packages/cli/src/timings.rs`. About +30, −5.
- *Baseline.* Today's `parsed_again` at 100 and 2,000 files, one and five workers.
- *The case that fails before.* A two-file resolver and a budget that keeps exactly one tree: expected one cache hit and one parse again; and the same with the second read returning no source: expected zero parses again. Today the second case counts one.
- *Gate.* Both cases; the three numbers at 100 and 2,000 files in the report, which replace §1.1's scenario and give §2.5 its starting number.
- *Memory.* None. *Depends on.* Nothing.

**M2. `walker-candidate-counts`** (measurement)
- *Scope.* Behind a cargo feature that is off by default: for the four walker maps `value_origins`, `reference_results`, `capture_origins`, `closure_effects`, per unit and summed: inserts, lookups, removes, iterations and the entries they walk, entries at the end, the largest key against the tree's node count, the map's capacity and the size of a row. No other table.
- *Files.* A counting wrapper in a new `counted.rs`, four fields of `check/mod.rs`. About +80 behind the feature.
- *Baseline.* None: it is one.
- *The case that fails before.* A unit test on the wrapper with a written sequence of operations and its exact counts (it cannot exist before). With the feature off the four fields have their present types, checked by a compile-time type assertion, not by symbol names.
- *Gate.* The table of numbers at 100 and 2,000 files; for each candidate, inserts plus lookups per node and whether every key is below the node count.
- *Memory.* None when off. *Depends on.* Nothing.

**M3. `record-sizes`** (measurement)
- *Scope.* A test that prints and asserts `size_of` for `fa_parser::Node`, the parser's span, `View`, `Symbol`, `Resolution`, `TypeEntry`, `TypeKind`, `NodeFlags`: each asserted equal to today's value, so that a growth is seen.
- *Files.* One test in the parser, one in the analyzer. Non-test lines: 0.
- *Baseline.* None. *The case that fails before.* None: the sizes are unknown until it runs; the report gives them and corrects §1's "by layout" figures.
- *Gate.* The test passes on the two targets the suite builds. *Depends on.* Nothing.

**K1. `table-primitive`**
- *Scope.* `Table<Key, Value>` of §2.1 with exactly the methods the first client needs: `new(limit)`, `get`, `insert`, `remove`, `contains_key`, `iter`, `len`, `clear`, and `Clone`. No client.
- *Files.* `tables.rs` (new), `lib.rs`. About +110.
- *Baseline.* None.
- *The cases that fail before a correct implementation* (each written so that the obvious wrong one fails): `insert A, B, C, D; remove B` iterates A, C, D, and then `get(D)` is still right (a swap that forgets to update the moved row's slot fails); `insert D, A` iterates A, D (row order fails); a key equal to `limit` panics in a test built in release mode (growing the column fails); a clone changed after cloning leaves the original unchanged. Random operations against a `BTreeMap` as model.
- *Gate.* Those tests. *Memory.* None. *Depends on.* Nothing.

**K2. `value-origins-table`**
- *Scope.* The walker's `value_origins` becomes a `Table<NodeId, ValueOrigins>` created with the tree's node count. Its sites use `get` and `insert` only (read); if the typed inventory, done first by changing the type on a scratch branch, finds an iteration or a first-match reader, the task stops and reports: that would be a separate change with its own expected diagnostic.
- *Files.* `check/mod.rs` and the sites the compiler names in `check/provenance.rs`, `references.rs`, `control.rs`, `decl.rs`; none of the ownership series' files. About +5, −5.
- *Baseline.* M2's numbers for this table at 2,000 files; the process's peak RSS of that run and of the largest single unit of the fixtures; every diagnostic of the suite.
- *The case that fails before.* With M2's feature on, the count of hash lookups on `value_origins` is its baseline number; after, it is zero.
- *Gate.* Diagnostics of the whole suite identical; the generated reference matrix green (`cargo test -p fa --test programs generated_reference_matrix`); hash lookups on this table at zero; peak RSS of the two runs not above the baseline by more than 4 bytes per node of the largest unit in flight times the workers; the paired CPU change reported under §3's rule, as information.
- *Stop and roll back.* A key at or above the node count on any fixture (the panic names the table), or the RSS bound exceeded: the field goes back to the map, and the report says which.
- *Memory.* Plus four bytes per node of each unit in flight, minus the hash table. *Depends on.* M2, K1. Lands between merges of the ownership series, by the lead's sequencing.

**Dropped or deferred from the earlier cut, and why.**

| Earlier task | Now |
| --- | --- |
| Tree and list byte accounting, live capacities, tokenization and CLI import counts | Deferred: separate small measurements after M1, each with its own fixture; the tokenizer is also reached through `packages/parser/src/context.rs:341` |
| Occupancy of every map of `Analysis` and of the symbol table | Dropped for now: M2 covers the four walker candidates. The symbol table needs a resolver-backed proxy fixture of its own, and nothing plans to convert it |
| The dump (schema, then coverage) | Not this note's to cut: it is the size audit's T7 with the engines audit's forms section, to be cut there, starting with a single-file serializer for one or two families. K2 does not depend on it, because `value_origins` is not a published table: the suite's diagnostics are its oracle |
| The scan's contract as tests | Deferred and narrowed: first the field inventory and the two ordered cases (grouped against direct access; the order of imports); the flags, the export's kind, recovery and initialization order as follow-ups |
| The kind accessor | Deferred: it needs a counter of `view` calls first, and a first cut limited to a short classifier for the variants that counter shows, with a fallback to `view`, and a few named clients; a mirror of the whole 100-variant match with forty clients is not one task. Malformed comparison chains (`syntax.rs:888`–894) are a fourth data-dependent arm |
| Any table of `Analysis` | Dropped until a measurement names one |

## 7. What the lead must decide

1. **The budget table of §2.0**: its owners, the exclusive charging rule and the 448 MiB of peak RSS.
2. **The target of the second parse** (§2.5): zero at 448 MiB after the flat tree, an accepted and written number before.
3. **Key-order iteration** as the contract of a dense table.
4. **The tolerance rule for timing claims** (3%, two series, load under 6), or another.
5. **Well-known atoms generated with the prelude enum**, so the second half of the atoms step waits for P0.
6. **Who writes the two design notes of §8**, and when: the store's with D0, the tree's (V0) when the forms' ratchet nears zero.
7. **The probe of §8.1** (timing-dependent flags today) can be cut now; it changes no design.

## 8. Open: needs its own design note before any task

Nothing in this section is a design. Each part says what its note must settle; until then the existing implementation stays and no task is cut.

### 8.1 One shared type store

The step is last, after the declaration record (D0). The merger (`types/merge.rs`), the interface remap and the guard that publishes a unit's interfaces only after its merger has finished (`session.rs:287`–299) stay.

**What the design note must settle.**

1. **The cycle between a recursive target and its flags.** `recursive_reference` starts substituting the target before `set_rec_target` (`types/store.rs:1385`–1406); substituting a recursive object, tuple or union re-enters the reference and builds the containing type (`types/subst.rs:89`–126, `:214`–225), whose constructor reads its children's flags (`types/store.rs:405`–416, `:1745`–1866). So the worker needs the target's flags to build the target. The note must say which flags are final when a reference is created and which exist only once the whole recursive component is known; how a component derives, checks and publishes those; and what the release build does, not only what a debug assertion detects. The default to argue against: **an incomplete component stays out of every lookup another worker uses until it is complete**, which keeps a private construction space and a copy at publication for recursive components, that is, a part of today's merger.
2. **Why the rules of the previous revision are not that design.** They said: a shared record never changes; a late fact is a write-once cell that reads "not yet"; nothing computed from a "not yet" is shared; any worker completes an instance of a published generic by itself; a worker re-entering its own instance gets the id back. The last two contradict each other: the re-entry builds containers from a reference whose effective flags are still provisional, and the count of incomplete reads does not move. They are input to the note.
3. **An identity for a result before it is published.** A result was "numbered when published" while instances were keyed by that number. Within a cycle, a walk reads what the previous round of another file produced (`session.rs:244`–261, `:1016`–1030), so an instance needs its key before publication, and a final record must keep its id without a remap. The note chooses between an identity reserved before the walk and visible only to its owners, and another lifecycle; it names the late indexes updated at release; it places the cancellation check (today cancellation is checked before a unit starts and not again before it publishes, `pipeline.rs:1103`–1116, `:1164`–1167); it says what a mismatch on adoption does in a release build; and whether a new result with an unchanged interface hash invalidates its readers (the runner follows the hash today, `pipeline.rs:1034`–1089), with a measured bound on what one edit rebuilds.
4. **What must be true before the live switch**: the inventory of every consumer of stable names and of the stable hash (output strings such as JavaScript key-set tags, `codegen-js/src/generate/fields.rs:165`–188, and the LLVM attribute of a frozen field, `codegen-llvm/src/lower/frozen.rs:517`–532; layout decisions; persisted cache keys); native tree packing no longer reading the store's size and the numeric order of nominals (`codegen-llvm/src/lower/trees.rs:596`–633). `stable_names.rs` is not deleted by this step.
5. **Its tests**: a forced interleaving of two workers through a recursive aggregate *whose effective flags differ from its creation flags*, asserting the expected flags and not only agreement with a sequential run; a cycle that settles in more than one round; retargeting in both orders; cancellation, then retry; an edited bound and an edited union with an unchanged dependent open. Parity is the same target, baseline against candidate: a seeded fixture with key-set tags, a native fixture that exercises tree packing.
6. **Its memory number**: the records a program's bodies create, per table, and the bytes of results no longer reachable after a thousand edits.

**A probe that can be cut now** (one to two hours, by reading and one test, no missing tool). Predicted, not run: flags may already depend on timing today. `set_rec_target` updates only the reference's own entry (`types/store.rs:1431`–1443); a containing type's flags are computed when it is first interned and then kept (`:405`–416, `:1852`–1866); the merger copies an entry's flags as they are (`types/merge.rs:155`–160) and an equal structure already in the store wins (`types/global.rs:405`–414). So the same aggregate interned before the target is set in one unit and after it in another may be published with either set of flags. The probe traces one aggregate both ways and reports whether any flag differs; if one does, it writes the smallest program in which a consumer of that flag (comparable, copyable, move-only) answers differently, and runs it under the scheduling seeds. What is not established: that a reachable program sees a difference, or that an unchanging entry alone would fix it.

### 8.2 The flat tree's layout and reading interface

§2.6 holds what is decided. The design (V0), written when the forms' ratchet nears zero, must give:

1. **An exact record layout**, with its asserted sizes, after the inventory of §2.6. The first version of this note sketched one (a 12-byte record of a kind, a byte of small payload and two words; an 8-byte span; one shared vector of words for lists and for records of more than two fields; pools for literals; about 26 bytes per node against about 80 today). It is a starting point, not adopted: it was wrong about fixed nodes with more than two children.
2. **The safe interface for children and runs**: named, typed getters per kind, storage private, every run read through a checked slice, the absent child a value the builder never issues.
3. **An explicit choice on the typed projection.** The size audit's S6 says the view and its wrappers leave. This note proposes a revision of S6: keep a typed projection of a node (the analyzer names `View::` 1,842 times in 71 files, and `lower/` will add to that) and make it a borrowed read with no decoding (no `I256` built at each look, `syntax.rs:811`; no per-element conversion of lists, `:45`–70). Moving today's conversion to another crate would not meet S6's goal and is not proposed. V0 decides, on two numbers taken after the forms: the calls of `view` per node, and the instructions left in decoding.
4. **Its measured prerequisites**: the record sizes (M3), nodes and list words per file, and the count of trees the budget then keeps, which is what §2.5's target needs.

## 9. Answers to the reviews

Accepted in full and applied: findings 1, 2, 3, 4, 6, 7, 8, 9, 10, 11, both minor points, the recut of the eight tasks, and the corrections of counts in §1. Two remarks and one disagreement.

- **Finding 5, accepted for the order; not accepted where it treats the deletion of `View` as settled.** The order is now the adopted one and nothing of the tree is cut before the forms. But "the conversion and wrappers leave" (the size audit's S6) is a statement about the engines' 1,243 sites, which the forms remove. The analyzer itself names `View::` 1,842 times in 71 files (measured, §1.1), and `lower/` will add to that. Those sites need some typed way to match a node after the storage is flat. What costs today is building the value from an owning enum (an `I256` decoded at each look, lists converted element by element), not the existence of a typed pattern. So I keep, as an input to V0 and not as a task, the position that the typed projection stays and becomes field reads; the evidence that would refute it is a counter of `view` calls showing that most calls want only the kind and that the rest are few enough to rewrite by hand.
- **Finding 7's arithmetic** is right and I drew its consequence rather than defending the table: a four-byte fact is a plain column or stays hashed, and most `Analysis` tables will stay as they are.
- **After the second review**: keeping a typed projection is recorded as *a proposed revision to the size audit's S6*, to be chosen explicitly in V0 (§8.2); moving the old conversion would not meet S6's goal, and I do not propose that. The store's rules of the first revision contained the contradiction the second review names (V4 against V5's re-entry); they are kept in §8.1 as input, not as a design.
- **Finding 2** led to a prediction the review did not make: flags copied "as they are" by the merger may already depend on whether a container was interned before or after `set_rec_target` (§8.1). It is unverified and listed as a probe.

## 10. Method and limits

- First version written 07:09 to 07:29 by reading only; revised twice after its reviews, the last pass closing the note with its open points in §8, by reading only: the review's citations for findings 1 to 4, 7, 8 and 10 were opened and hold (`check/modules.rs:101`–152 and `:845`–863, `symbols.rs:232`–236, `types/store.rs:1368`–1407, `types/merge.rs:89`–115, `session.rs:244`–261 and `:284`–299, `types/global.rs:101`–151, `scan.rs:209`–214, `check/modules.rs:821`–838, `session.rs:323`–332, `check/key_sets.rs:572`–575, `codegen-js/src/generate/fields.rs:165`–172, `codegen-llvm/src/lower/frozen.rs:519`–526, [original architecture decision](../../archive/decisions-2026-12-13.md#architecture-designed-replacement-resolved-forms-and-the-data-layout-lead-2026-11-25)). Findings 9 and 11 and the rows of the review's source table were taken as stated.
- Not read: `check/` beyond the walker's fields and `expr.rs:60`–110; the formatter and the language server beyond counts; `types/relate.rs`; the engines.
- The counts by field spelling of §1.4 are estimates of where sites are, not inventories; the sizes "by layout" are arithmetic, to be replaced by M3's `size_of`.
- Every gain is a hypothesis until its gate is read. No code was written.
