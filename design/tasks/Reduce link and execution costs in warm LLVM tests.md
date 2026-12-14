---
status: backlog
priority: Non classée
milestone: next
area: Benchmarks
tags:
  - native
  - tests
  - performance
  - benchmarks
---

# Reduce link and execution costs in warm LLVM tests

**Link and execution cost of warm-cache programs in `fa-codegen-llvm --test programs` (native-program-fixed-cost, 2026-12-10).**
After lazy tier-1 runtime bitcode (D6: interleaved empty `native -O0` 119.0 → 44.0 ms; warm-cache `tests/programs` 73.5 s under the lock at load 3.6–4.0, versus 248–505 s in validations `ah`–`al` and 316.2 s in audit 2026-12-10d at load 9 with unstated cache state), linking (~20 ms native, ~14 ms freestanding/wasm, floored by `ld.lld`/`wasm-ld` `libLLVM-18.so` startup at 13.2–13.8 ms) and running (~0.5 ms native, ~22 ms wasm on Node) account for ~70–85% of every warm-cache program (`wasm_programs` is the slowest target at 73.5 s while `native_programs` and `freestanding_programs` finish under 60 s). A pass mark beside a cached object (keyed by the object, runtime and expected annotations) is the next lever if `tests/programs` needs to get faster still.

[Benchmark protocol and baseline](../../benchmarks/README.md#native-performance-audit)
