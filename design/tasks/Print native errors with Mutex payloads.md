---
status: done
priority: Non classée
milestone: alpha
area: Diagnostics
tags:
  - native
  - concurrency
  - checks
  - diagnostics
ids:
- '29'
---

# Print native errors with Mutex payloads

Native: the printer of an error type that holds a `Mutex` payload cannot be built (found by M7)

Verified on `1a904fba1`. The original M7 case before `363f2505b` prints `3` and `-1`. [The regression added in b31d4cf9e](../../packages/cli/tests/programs/print-not-data.foreign.fa) exercises the error printer and checks `Failure.Locked { lock = <Mutex> }`. Direct construction and a thrown and caught value also print the opaque handle. All four programs produced identical output on Bun, native, native-freestanding and wasm. The native binaries passed leak checks under Valgrind at both optimization levels.
