---
status: todo
priority: P1
area: Reactivity
tags:
  - javascript
  - native
  - ownership
  - reactivity
---

# Close escaped subscriptions at scope exit

**On JavaScript, a `watch` whose `Subscription` is stored outside its function keeps running after the function returned.**
`held.push(watch { … })` in a function declaring `mutates held`, then a change of the `state` it reads: Bun runs the block, native doesn't (its scope disposed it, as `reactivity.md`, "Lifetime", says). JavaScript disposes a `watch` in any position at its scope's end, and the analyzer refuses a `Subscription` that leaves its `watch` block's scope (with O15); then the native rule "only a statement `watch` is freed by its scope" goes. Program: `design/reviews/repros/architect-reactive-owner/sub-outer.fa`. The same disposal bug affects subscriptions stored in a local array in a function, block, loop or test body: `design/reviews/repros/native-element-subscription-stop/function-array.fa`, `review-1/inner-scopes.fa`, `review-1/test-body-held` (the latter two below the same reproduction folder). All positions must respect the declaring scope's lifetime, not only direct local bindings.

**A `watch` held by a module-level value lives on JavaScript, and ends with its scope natively.**
Natively every `watch` that is not a module-level statement gets a `Cleanup::Dispose` of the scope that declares it (`lower/reactivity.rs`), even when its subscription moves into a module-level value; JavaScript disposes only the scoped statements (`scoped_watch`). `design/reviews/repros/watch-batching-engines/entry-held.fa` (`kept.push(watch { … })` in the entry function, then two writes): Bun and Node print `held 2` when the entry code ends, native and wasm don't. Apply the decided scope lifetime (`documentation/advanced/reactivity.md`, "Lifetime"): the block ends with the scope that declared it even when its subscription is stored elsewhere. Fix JavaScript disposal and reject an escaping subscription, as described above. See also [test module state](Expose%20test%20module%20state%20on%20JavaScript.md).

[Reactive reads and subscriptions](../todo.md#Reactive%20reads%20and%20subscriptions)
