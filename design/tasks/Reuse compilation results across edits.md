---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, incremental, driver, tests]
ids: []
depends-on: ["[[Implement language level 4]]"]
---

# Reuse compilation results across edits

**Completed on 26 December 2026** · [Verification](../journal.md#incremental-builds) · [Design](../incremental-compilation.md)

A [session](../driver.md#sessions) of the driver compiles again only the function bodies that an edit can change, and gives the answer of a clean build.

## Acceptance

1. [Edit sequences](../incremental-compilation.md#clean-build-comparisons), written and random, compare a session with a clean build at every revision: diagnostics, IR and generated code for both targets. The engines read only these, so [one set of runs](../../conformance/README.md) serves both kinds of build.
2. The session keeps [a record for each file](../incremental-compilation.md#what-a-session-keeps). An edit follows the uses of the files, cycles included. A path that appears or disappears, or another target, discards the records.
3. Unchanged functions keep their IR and unchanged units their object. The [tests](../../packages/driver/tests/session.rs) read what each build did: an unchanged build does nothing, a private body checks one file, and a changed predicate reaches its unchanged caller.
4. A session keeps 8 entries and the objects of 8 executables. The tests exceed this limit, interrupt a build and start from the memory of another entry.

The parse of a file is [not kept](../incremental-compilation.md#decisions): the whole program is parsed in 12 ms for 38,500 lines.
