---
status: todo
priority: P1
milestone: alpha
area: Reactivity
tags:
  - javascript
  - native
  - ownership
  - reactivity
  - performance
---

# Close escaped subscriptions at scope exit

**On JavaScript, a `watch` whose `Subscription` is stored outside its function keeps running after the function returned.**
`held.push(watch { … })` in a function declaring `mutates held`, then a change of the `state` it reads: Bun runs the block, native doesn't (its scope disposed it, as `reactivity.md`, "Lifetime", says). JavaScript disposes a `watch` in any position at its scope's end, and the analyzer refuses a `Subscription` that leaves its `watch` block's scope. Reject the escape before freeing any additional native watches. Program: `design/reviews/repros/architect-reactive-owner/sub-outer.fa`.

**A `watch` held by a module-level value lives on JavaScript, and ends with its scope natively.**
Natively every `watch` that is not a module-level statement gets a `Cleanup::Dispose` of the scope that declares it (`lower/reactivity.rs`), even when its subscription moves into a module-level value; JavaScript disposes only the scoped statements (`scoped_watch`). `design/reviews/repros/watch-batching-engines/entry-held.fa` (`kept.push(watch { … })` in the entry function, then two writes): Bun and Node print `held 2` when the entry code ends, native and wasm don't. Apply the decided scope lifetime (`documentation/advanced/reactivity.md`, "Lifetime"): the block ends with the scope that declared it even when its subscription is stored elsewhere. Reject the escape even when the observer has no local captures. See also [test module state](Expose%20test%20module%20state%20on%20JavaScript.md).

The analyzer must prevent a subscription, even nested inside another value, from leaving its declaring scope through a store, return, closure or call. A collection created in that scope may keep it. The caller owns a parameter’s storage. A module initializer can hold a module watch until shutdown, while an exported entry function, test and each loop body have local lifetimes. Preserve ordinary borrows.

Related independent work

- [Dispose local JavaScript watches in every expression](Dispose%20local%20JavaScript%20watches%20in%20every%20expression.md)
- [Register conditional and repeated native watches](Register%20conditional%20and%20repeated%20native%20watches.md)
- [Release local native observers after scope cleanup](Release%20local%20native%20observers%20after%20scope%20cleanup.md)
