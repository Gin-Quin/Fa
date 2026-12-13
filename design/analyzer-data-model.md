# Analyzer data model

The [analyzer](analyzer-design.md) stores per-file facts separately from the interfaces retained by the [pipeline](parallel-pipeline.md). Change storage one measured owner at a time. The [replacement decision](decisions.md#replace-the-analyzer-one-responsibility-at-a-time) sets the order. The [original study](archive/2026-12-13/analyzer-data-model.md) includes the audits, proposals and review responses.

## 1. What we store

Node IDs index one parsed file. The walker keeps local flow state while checking it. [Analysis](../packages/analyzer/src/analysis.rs) publishes facts for later passes. A key loop can keep several snapshots of those facts alive at once. A change to a table in `Analysis` therefore has a different cost from a change to walker scratch space.

The first measurements identified three useful instruments.

- M1 counts scans, retained trees and actual reparses. Count failed reads separately.
- M2 measures key ranges, occupancy and accesses for candidate walker maps. Include clones in the cost of a lookup.
- M3 records [type sizes](../packages/analyzer/tests/record_sizes.rs). Include heap lists, spare vector capacity and allocator overhead when estimating the cost of a real file.

## 2. Storage rules

### 2.0 One memory budget for the process

Plan for **448 MiB of peak RSS** across the process under the 512 MB tool limit. A larger allowance for one owner has to come out of another. Measure both charged allocations and the operating system's peak RSS. The first explains a change and the second determines whether it fits.

Charge each allocation once. Assign shared storage to its longest-lived owner and reserved capacity to its vector. Count trees waiting for a worker, retained scans, interfaces and sources, shared types and atoms, all active units, reusable worker buffers, retained editor sessions and live key-loop snapshots. The allowance for reusable buffers is **32 MiB across all workers**. Bound retained capacity after large inputs.

Compare the same four runs before and after a change.

1. Cold pipeline with 2,000 files and default parallelism.
2. One large unit.
3. Editor replay with open files retained.
4. A key loop with simultaneous snapshots.

Use measured before-and-after peaks while individual ceilings remain unset. The [budget table](archive/2026-12-13/analyzer-data-model.md#20-one-memory-budget-for-the-process) records the original estimates and gaps.

### 2.1 Per-node tables

The walker stores one `u32` per node for `value_origins`, with an absent sentinel and interned values in [OriginStore](../packages/analyzer/src/flow/values.rs). This is K3. The generic dense table experiment (K1–K2) was rolled back. Its 96-byte rows increased peak memory by 8 MB for a 2.3–3.0% CPU saving. Repeated origins made interning worthwhile.

For any further conversion, audit the key domain first. `by_owner` and `by_decl` keep hash maps because imports use `NodeId(u32::MAX)` and proxies use other synthetic owners. A dense table has a fixed limit and rejects an out-of-range insertion in every build. Its public iteration order is increasing key order, independent of insertion, deletion and internal row order. Test against a `BTreeMap`.

Key order differs from written order. When a diagnostic depends on the first match, specify the span order and tie-break before changing storage. Include the cost of scanning empty slots, removing rows and cloning snapshots. Keep the existing representation if a candidate fails the memory or performance checks.

### 2.2 Names

Pilot program-owned atoms on the existing sharded store alongside the proposed [built-in identities](resolved-forms.md#3-built-in-identity). Avoid reserved ID ranges and thread-local caches. Text and stable declaration keys must survive independent parses and remain deterministic across thread counts. Count retained strings and index capacity in bytes.

### 2.3 Parsing twice

The scan uses the parser and resolver. Grouping can change module reachability, imports are ordered, and exported kinds, relations and reactivity affect other units. A token scan would duplicate these rules.

On the original 2,004-module workload, M1 measured 294 cached trees and 1,710 reparses with one worker, 293 cached and 1,711 reparses with five. Some five-worker runs already exceeded the planning budget. The long-term goal is zero reparses within 448 MiB. Until the tree layout changes, report the actual count under the budget.

## 3. Changes that need a design first

Keep the merger, interface remapping and publication guard in place. A shared type store needs rules for recursive types whose flags depend on their targets, identifiers visible within a cycle before publication, cancellation, adoption failures and invalidation on edits. Inventory users of stable names, hashes and numeric type order before switching.

Change the tree last, once [resolved forms](resolved-forms.md) isolate consumers from its layout. The design needs a linear builder, a per-kind inventory, a reading interface, list storage and measurements of nodes and list words per file. Recalculate how many trees fit before promising a reparse count. See the [open design questions](archive/2026-12-13/analyzer-data-model.md#8-open-needs-its-own-design-note-before-any-task).
