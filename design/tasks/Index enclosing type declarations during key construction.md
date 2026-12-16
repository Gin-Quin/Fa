---
status: blocked
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, types, performance, incremental, tests]
---

# Index enclosing type declarations during key construction

The [recursive member correction](Check%20member%20bodies%20against%20complete%20recursive%20types.md) has a reproducible release-build slowdown when many independent types declare a method. In one file repeat the following declaration for `Item0` through `Item999`, changing only the type name.

```fa
type Item0 = { field: String?, function read = (self): String? => self.field }
```

All examples check cleanly. Count declarations decoded by [type_body_name](../../packages/analyzer/src/check/modules.rs) while checking and publishing keys. At 250, 500 and 1,000 methods the initial private implementation and its iterative hash-set revision each examine 62,750, 250,500 and 1,001,000 candidates respectively. The repeated scan predates the change. Profiles of the later inline-set variant point to syntax decoding as the largest contributor. Isolate the repeated scan with matched builds. Preserve the [declaration key](../analyzer-design.md#21-identity) selected from the exact body in its lexical parent. Bound work by the number of declarations and lookups per walk. Keep names and disambiguators identical, including declarations added after an earlier lookup.

Check ordinary and associated functions, generic and nested types, exports, equal layouts, misses, shadowing and recovery. Verify stable keys, diagnostics and independent interface reuse after a shifted declaration, edit and undo. Compare counters as well as alternating matched release timings on the original sizes, unrelated declarations and edits. Measure the recursive correction again with the same lookup on both sides.
