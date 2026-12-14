---
status: backlog
priority: Non classée
area: Tests
tags:
  - tests
  - performance
  - javascript
  - interpreter
---

# Reduce division boundary corpus build time

**Division stress-harness build timing.**
The unchanged `division-boundaries-bigint.fa` and `division-boundaries-int128.fa` fixtures hit the then-fixed 20-second build/run limit under the three-program Bun harness on 2026-11-17; Int128 also timed out in one web build. All six individual Bun/Node/web controls pass with the original limits and exact output (the BigInt Bun control took 19.42 s). Reproduce with `FA_PROGRAMS=division-boundaries-bigint.fa cargo test -p fa --test programs programs_print_what_they_say -- --exact --nocapture`, and compare the full unfiltered harness. The harness now scales its 20-second idle deadline with host load (`time_limit`, test-harness-load); investigate remaining compile-time evaluation cost with current controls, preserving the original failure evidence and value oracles.

**Boundary corpus compilation time.**
The default Rust debug compiler takes 34.58 s wall / 9.26 s user CPU to build `division-boundaries-bigint.fa` on the loaded shared host, above the historical 20 s program-harness deadline (now scaled by host load); the emitted Bun program takes 0.11 s wall. Profile its compile-time evaluation or shard the independent boundary checks while preserving every input and oracle. Use the current load-scaled harness when reproducing; the old timeout alone is not a current failing acceptance test.

[Test harness and performance](../todo.md#Test%20harness%20and%20performance)
