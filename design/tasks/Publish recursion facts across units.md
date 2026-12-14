---
status: backlog
priority: Non classée
area: Tests
tags:
  - tests
  - coverage
  - recursion
---

# Publish recursion facts across units

**Recursion across units.** Publish the shared call graph through `facts.rs` so a cross-unit call does not automatically reduce a caller's frame collections from 4 KiB to 512 bytes. See [trunk integration](../archive/decisions-2026-12-13.md#trunk-integration-lead-2026-11-15).

Publish these facts before increasing frame budgets. Keep the recursive offer and small-stack test.

[Test harness and performance](../todo.md#Test%20harness%20and%20performance)
