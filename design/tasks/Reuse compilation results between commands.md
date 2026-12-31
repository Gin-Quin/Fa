---
status: backlog
priority: P2
milestone: beta
area: Compiler
tags: [compiler, incremental, driver, checker, native, performance, blood]
ids: []
depends-on:
  - "[[Reuse compilation results across edits]]"
---

# Reuse compilation results between commands

A [driver session](../incremental-compilation.md) ends with the command, so the next `fa check` starts cold. Even within a session, a one-line edit can make the [checker](../../packages/checker/src/memory.rs) revisit every function in a file. The [native generator](../../packages/codegen-native/src/toolchain.rs) writes LLVM IR for every unit before it can look up the object.

Keep the current parsing and declaration passes and the ordinary final link. Caching syntax trees and declarations, incremental linking and patching executables are out of scope.

## Acceptance

1. **Reuse native objects before generating LLVM IR.** Identify a unit from the Fa IR and everything that affects its object, including imported layouts and calling conventions, target, toolchain and options. Count units written as LLVM IR separately from objects compiled. With a warm cache, an unchanged build emits neither. Editing one private body with no other observable change emits only its unit.
2. **Fingerprint each definition.** Track its signature, effects, ownership, contracts and body separately. An edit to one ordinary function keeps the checks and lowered IR of unrelated functions in the same file. A caller that uses only the signature keeps its check after a body edit. Track consumers of the body itself, including generic specializations, defaults and compile-time evaluation.
3. **Index dependencies by the result read.** Record which definitions read each result and update the reverse index when a dependency appears or disappears. Revisit readers only when the result they read changes. In a chain of three calls, a signature change reaches the direct caller and stops there if its own observable results stay equal. Cover cycles and failed name lookups.
4. **Load saved results on demand across commands.** Persist the dependency index and reusable checked bodies, lowered functions and native objects under [stable identities](../incremental-compilation.md#identity-across-edits). A fresh process can validate a local edit without decoding the entire previous program. Document the cache location, ownership, size limit, eviction and how to clear it.

## Verification

- Extend the [session tests](../../packages/driver/tests/session.rs) to compare a warm session and fresh processes with clean builds. Compare diagnostics, Fa IR and program results after a private edit, a public signature change, a changed compile-time input, a removed module and changes to the compiler, target or build options.
- Treat missing, incompatible, incomplete or damaged records as misses. Exercise an interrupted write and two simultaneous builds. Keep executable objects out of caches supplied by an untrusted checkout.
- Extend the [measurements](../incremental-compilation.md#cost) for cold, unchanged and single-edit commands on ordinary and generic programs. Report elapsed and CPU time, peak memory, cache size, bytes read and written, definitions checked, functions lowered and native units emitted and compiled. Add unrelated functions and verify that the same private edit still checks, lowers and emits the same amount of code.

[Blood · Tracked reads and outputs](https://github.com/anomalyco/blood/blob/v0.0.28/pkg/core/query.blood) · [Work after a local edit](https://github.com/anomalyco/blood/blob/v0.0.28/compiler/query/wave/work_budget_tests.blood#L307-L335)
