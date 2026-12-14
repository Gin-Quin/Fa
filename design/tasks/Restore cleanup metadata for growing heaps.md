---
status: backlog
priority: Non classée
area: Tests
tags:
  - tests
  - ownership
---

# Restore cleanup metadata for growing heaps

**Cleanup metadata.** Restore `dereferenceable` for growing-header cleanup loads only with a moved flag or proof that the local is never zeroed by a move.

Prove a moved local cannot be zero before annotating cleanup loads.

[Test harness and performance](../todo.md#Test%20harness%20and%20performance)
