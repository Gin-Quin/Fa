# Parallel and streaming compilation

The [analyzer pipeline](../packages/analyzer/src/pipeline.rs) schedules units of a package. A unit is a strongly connected component of the module graph. It can contain several mutually dependent files. Parallelism changes the order of work but must preserve outputs, diagnostics and the identity of exported types.

See the [compiler architecture](compiler-architecture.md), the [memory design](analyzer-data-model.md) and the [original P1–P10 plan](archive/2026-12-13/parallel-pipeline.md).

## 1. Shared state

### 1.1 Ownership

A worker owns the session of its current unit, including syntax trees, local types, analysis tables and diagnostics. Published interfaces and reachable types outlive that session. Retaining a whole session in every result would make the memory bound depend on total source size.

### 1.2 GlobalStore

P1–P2. The [global tables](../packages/analyzer/src/types/global.rs) hold immutable interned values and slices. Segmented storage gives readers stable addresses as the tables grow. Each insertion locks its index shard. Independent merges can therefore proceed while other workers read published data.

### 1.3 TypeStore views

The [local view](../packages/analyzer/src/types/store.rs) can read global entries and create private entries. A high bit identifies a local index. On publication the [merger](../packages/analyzer/src/types/merge.rs) translates all reachable local identifiers, including nested lists and recursive edges. No local identifier may escape into shared storage.

### 1.4 Stable identity

P3. Scheduling affects allocation order. Use declarations, paths and source positions where order or identity is visible. Sort the report by module path and diagnostics within a module. Change the thread count and `FA_SCHEDULE_SEED` to test independence from tie breaking.

## 2. Scheduling

### 2.1 Module graph

1. Read, parse and [scan](../packages/analyzer/src/scan.rs) files in parallel. Keep trees within the cache budget. A discarded tree can be parsed again when needed.
2. Collapse cycles in the [graph](../packages/analyzer/src/graph.rs). A unit becomes ready when all dependencies have published. Among ready units prioritize the longest remaining chain of dependents.
3. Analyze each ready unit in its own session. For a cycle, resolve dependencies inside that unit before exposing its results to others.
4. Publish the interfaces and make their dependents ready. The unit sink uses the local session while it is still live.
5. Assemble program initialization order, entry checks and diagnostics from the published results.

### 2.2 Interfaces

A dependent needs the observable behavior of a declaration, including types, effects, reference paths, generic contracts and compile-time data. Changing such a fact must change the interface hash even if the public spelling is unchanged. For example, reordering exported fields can change output in an unchanged reader.

### 2.3 Running units

P8. The scheduler uses Rayon workers with enlarged stacks for deep analysis. The tree budget limits waiting trees only. An unusually large cycle, concurrent live units and retained sessions still contribute to peak memory.

## 3. Streaming and memory

### 3.1 Lifetimes

After the sink returns, release the unit's source, tree and per-node results unless a consumer explicitly retains them. A later pass may reconstruct a unit from the report. Use this path when generation needs information that only becomes available after all files have been analyzed.

### 3.2 JavaScript

A package build resolves cross-unit proofs before generating modules. The generator can then consult the same proofs as LLVM while keeping only the analysis of the current unit. Preserve the program's initialization order independently of module emission order.

### 3.3 LLVM

Step 6. The [unit driver](../packages/codegen-llvm/src/units.rs) builds a separate LLVM module per unit. It records references to other units and the generic instances they require. New instances can themselves request instances. Finish these rounds before defining the shared function tables and instance indices.

The entry object initializes modules in program order, calls the entry and handles program-wide dispatch and teardown. Link it with the unit objects and the runtime. Development can reuse objects when the sources, input interfaces, options and consulted program facts still agree. See [LLVM compilation](compilation-with-llvm.md).

### 3.4 Language server

A retaining sink keeps analysis for the units needed by open documents. Recheck a changed file's readers when its interface changes. Compare the diagnostics and exported facts after an edit with a fresh analysis, including after deleting or renaming an export.

### Whole-program facts in builds per unit (2026-11-04)

A unit cannot prove that a map's entries may move by inspecting only its own uses. Another unit might hold a reference across an insertion. The [fact registry](../packages/codegen-llvm/src/facts.rs) lets every unit contribute claims, merges the sets and resolves dependent claims once the program is complete.

Use a stable key that different sessions can reconstruct. If a type cannot be named or a claim cannot be established, retain the conservative representation or check. Record the answers a cached unit used. Adding the first forbidden use in a different unit must invalidate the affected object even when the local source is unchanged.

## Verification

Exercise cycles, independent branches, repeated builds and interface changes. Check deterministic output and incremental results separately from memory and throughput. Use the [compiler benchmark](../benchmarks/README.md#compiler) and [component tests](compiler-architecture.md#tests-by-component).
