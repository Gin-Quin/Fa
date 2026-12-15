---
status: todo
priority: P1
milestone: alpha
area: Modules
tags: [modules, calls, parameters, native, references]
---

# Resolve imported function declaration aliases at calls

[Declare a function alias of an import](../reviews/repros/alpha-bindings/function-alias/application/main.fa) with [two default arguments](../reviews/repros/alpha-bindings/function-alias/library/options.fa). Both checks at `8cf0cddbc` accept the positional call, Bun and Node print `3 5 8`, but native O0 and O3 fail to lower it. Using `other(3, later = 8)` gives `FN027`, and `other(3)` gives `FN024`. All three forms work when the declaration is local.

A [function declaration alias](../../documentation/functions/defining-functions.md#function-expressions) retains names and defaults. Require `3 42 8` and `3 42 9` on the omitted forms. Check an alias exported by the defining module too, and repeat after editing a parameter. A true `let` binding keeps positional calls only. This example needs neither hoisting nor a qualified initializer.
