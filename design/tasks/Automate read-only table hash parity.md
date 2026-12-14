---
status: backlog
priority: Non classée
area: Tests
tags:
  - tests
  - coverage
---

# Automate read-only table hash parity

**Read-only table hash parity.** Automate key-by-key equality of compile-time `constant_key` and runtime hashes. The review's `design/reviews/repros/trunk-merge/table-keys.fa` verifies observable scalar-key behavior but is not yet a CI hash-parity test.

[Test harness and performance](../todo.md#Test%20harness%20and%20performance)
