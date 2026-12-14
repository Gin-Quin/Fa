---
status: done
priority: Non classée
milestone: alpha
area: Tooling
tags:
  - cli
  - tooling
ids:
- D7
---

# Preserve file and line information in backtraces

**D7 — Keep file and line information in backtraces** (owner, 2026-12-13). Compare `split-debuginfo = "unpacked"` with the current `line-tables-only` baseline on a representative rebuild. Check total writes, elapsed time and backtrace locations in both dev and test builds before changing defaults.

Measured on Linux x86-64 at `1a904fba1` with LLVM 18. Both profiles retained `line-tables-only`. The comparison set `CARGO_PROFILE_DEV_SPLIT_DEBUGINFO=unpacked` and `CARGO_PROFILE_TEST_SPLIT_DEBUGINFO=unpacked` in a separate warm target directory. Each of four paired rounds touched the indicated crate’s `src/lib.rs` immediately before each command. The first and fourth rounds ran the baseline first. Times are medians on CPU 7. Total writes include Cargo and its children, measured with Linux `/proc/self/io` after waiting for Cargo.

| Rebuild | Current time | Unpacked time | Current writes | Unpacked writes |
| --- | ---: | ---: | ---: | ---: |
| Analyzer, `cargo build -p fa --bin fa` | 3.304 s | 3.205 s | 677,736,448 B | 654,139,392 B |
| Analyzer, `cargo test -p fa --lib --no-run` | 3.416 s | 3.142 s | 644,489,216 B | 621,875,200 B |
| CLI, same build | 0.630 s | 0.600 s | 136,798,208 B | 116,858,880 B |
| CLI, same test build | 0.560 s | 0.543 s | 103,550,976 B | 84,594,688 B |

With `RUST_BACKTRACE=1`, both configurations identified `packages/cli/src/lib.rs:156` and `main.rs:10` in the [closed pipe case](Handle%20broken%20output%20pipes.md), and `src/offline.rs:56` and `:27` in the test’s caught panic. Keep the current defaults. The analyzer rebuild wrote about 3.5% less with unpacked files and the elapsed ranges overlapped. The earlier [LLVM test executable comparison](../journal.md) also found slower split rebuilds on that workload.
