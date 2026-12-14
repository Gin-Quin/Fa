---
status: backlog
priority: Non classée
milestone: beta
area: Calls
tags:
  - types
  - codegen
  - calls
  - native
  - concurrency
  - ownership
ids:
- E5
- '31'
- WP11
---

# Share optional chain lowering across engines

Adopt the [optional-chain form](../resolved-forms.md#73-first-batches) across engines. Inside the present branch, lower the entire guarded suffix with the type of the present result. Check both per-unit and whole-program compilation.

**Whole-program native present continuations.**
`v?.direct().upper().length` (a present method result followed by more members) compiles through the per-unit pipeline (`fa run`), but whole-program lowering (`fa build file.fa`, `compile_file`, the LLVM harness: `optional-calls.fa` ratchets) refuses it with internal type names (`converting a value from Optional(Object(TypeId(…)))…`). Lower it with the chain normalizer and name Fa types in refusals; repro `design/reviews/repros/js-followups-2/native-present-continuation.fa`.

WP11 — Optional builtin/local/imported/worker calls and lifted arguments now share the guarded continuation on JavaScript and in pure compile-time evaluation; optional starts return Task<T>? and nullable intermediates require their own guard. LLVM still needs whole-chain present-result lowering (`optional-calls.fa`, explicitly ratcheted on native/wasm/freestanding); optional imported/generic methods and worker dispatch now reuse the guarded receiver, and native closure discovery excludes named-argument labels.

**Native method calls after a longer optional chain.**
A method called after `?.` and more members is refused by the native backend, for an optional value as well as a reference: `maybe?.scores.push(2)` ("`push` on this value"), `maybe?.scores.indexOf(1)` ("this array method"), with `maybe: Team?`; Bun runs them. Also refused after `?.` alone: `row?.reverse()` ("this array method") and `row?.map(…)` (`Array#map`) on `row: Array<Integer>?`. The call lowering only takes the optional path when the callee itself is `?.member` (`lower/calls.rs`); `value?.a.b` for properties is continued by `objects.rs` (`View::OptionalAccess` target), calls should be the same.

**A native optional lookup cannot call a method on a required child field.**
In `design/reviews/repros/safety5-optional/child.foreign.fa`, Bun runs `items.get(0)?.inside.bump()` and prints `result 1 3 3`. Native refuses the conversion from an optional object to an object. Preserve the required field's type inside the present branch.
