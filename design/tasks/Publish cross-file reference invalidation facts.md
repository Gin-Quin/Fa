---
status: backlog
priority: Non classée
area: References
tags:
  - checks
  - references
ids:
- '25'
---

# Publish cross-file reference invalidation facts

**From another file, a reference into a namespace's `let` value is refused (analyzer; review of module-references M3, 2026-11-25).**
`library/frozenReader.fa` reads `utils.second` (`use second = frozen.get(1)`, `frozen` a `let` of the namespace `utils` of another file) and is refused with `REF023` ("declared in another file, which other code can change"), although nothing can invalidate it; the same file's read would be accepted ([program](../reviews/repros/module-references/round2/p1/)). Publish the "can be invalidated" bit of each module-level reference in its file's interface, and read it for proxies instead of assuming it.

[3. Completeness](../todo.md#3.%20Completeness)
