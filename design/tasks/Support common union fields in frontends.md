---
status: backlog
priority: Non classée
area: Coverage
tags:
  - types
  - unions
  - tests
  - coverage
---

# Support common union fields in frontends

**Common union fields in the frontends.**
JavaScript rejects a write such as `mutable value: { kind: "a", count: Integer } | { kind: "b", count: Integer, extra: Integer } = { kind = "a", count = 1 }; value.count += 1` (write it on separate lines). The analyzer does not narrow a common optional field after testing it (bind the field to a local as a workaround). Common native reads, writes, generic instances and split builds are covered by the native-union-fields fixtures.

[3. Completeness](../todo.md#3.%20Completeness)
