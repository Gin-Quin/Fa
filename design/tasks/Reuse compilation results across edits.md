---
status: blocked
priority: Non classée
milestone: alpha
area: Compiler
tags: [compiler, incremental, driver, tests]
ids: []
depends-on: ["[[Implement language level 4]]"]
---

# Reuse compilation results across edits

Start after [native execution covers levels 1 to 3](../compiler-architecture.md#rules-of-the-rebuild). Keep the clean compilation path available.

## Acceptance

1. Run [edit sequences](../incremental-compilation.md#clean-build-comparisons) against both a retained driver session and a fresh project at every revision. Compare successful builds, diagnostics and recovery on every active engine.
2. Cache file-local parses and checked module groups in the driver. Track [dependencies](../incremental-compilation.md#processing-a-revision) and their readers across additions, removals, failed lookups, cycles and changes to configuration or target.
3. Reuse valid IR and native objects. Verify with stage counters that repeating an unchanged build skips checking and that editing a private helper updates execution without rechecking its callers. A changed predicate must reach the unchanged caller.
4. Bound retained state. Exercise eviction and interrupted builds. Discard incompatible entries and verify that an empty cache gives the same answer.
