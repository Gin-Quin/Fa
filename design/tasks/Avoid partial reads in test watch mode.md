---
status: backlog
priority: Non classée
area: Tests
tags:
  - tests
  - tooling
---

# Avoid partial reads in test watch mode

**`fa test --watch` can read a file the test is still writing (flaky under load, 2026-12-01).**
`test_watch_preserves_the_llvm_target_after_a_change` (`packages/cli/tests/workspaces.rs`) failed once in the landing validation of E3k/E7c with `MOD005` on an empty `library/value.fa`, then passed three times alone: the scripted change is not written atomically, or the polling watcher reacts to a half-written file. Write the change through a temporary file and a rename in the test, and make the watcher wait for a stable size before running again.

[Test harness and performance](../todo.md#Test%20harness%20and%20performance)
