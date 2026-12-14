---
status: backlog
priority: Non classée
area: Calls
tags:
  - native
  - codegen
  - concurrency
  - calls
ids:
- WP11
---

# Lower present continuations in whole native programs

**Whole-program native present continuations.**
`v?.direct().upper().length` (a present method result followed by more members) compiles through the per-unit pipeline (`fa run`), but whole-program lowering (`fa build file.fa`, `compile_file`, the LLVM harness: `optional-calls.fa` ratchets) refuses it with internal type names (`converting a value from Optional(Object(TypeId(…)))…`). Lower it with the chain normalizer and name Fa types in refusals; repro `design/reviews/repros/js-followups-2/native-present-continuation.fa`.

WP11 — Optional builtin/local/imported/worker calls and lifted arguments now share the guarded continuation on JavaScript and in pure compile-time evaluation; optional starts return Task<T>? and nullable intermediates require their own guard. LLVM still needs whole-chain present-result lowering (`optional-calls.fa`, explicitly ratcheted on native/wasm/freestanding); optional imported/generic methods and worker dispatch now reuse the guarded receiver, and native closure discovery excludes named-argument labels.

[Exact Node/web ratchets and JavaScript follow-ups](../todo.md#Exact%20Node/web%20ratchets%20and%20JavaScript%20follow-ups)
