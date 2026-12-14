---
status: todo
priority: P2
milestone: alpha
area: Ownership
tags:
  - generics
  - types
  - javascript
  - ownership
  - native
ids:
- O14
depends-on:
  - "[[Remap global Sync payloads]]"
  - "[[Implement unique JavaScript resource and task ownership]]"
  - "[[Handle native resource ownership through projections]]"
---

# Run generic resource finalizers once per instance

**A generic type's `destroy` never runs, on any engine.**
In a foreign file, `type Holder<T> = { value: T, function destroy = (self) => console.log("drop {self.value}") }`, then `Holder<Integer> { value = 1 }` and `Holder<String> { value = "x" }` in a function: Bun and native print no `drop` line; without the type parameter both print `drop 2`, `drop 1`. Either refuse `destroy` in a generic type or make its instances resources (`TypeStore::is_resource`), then find the instance's `destroy` natively (`destroy_function`, `lower/foreign.rs`, looks the method up by its source node). Programs: the lead's `design/reviews/repros/generic-instance-lookups/generic-destroy.foreign.fa` and `design/reviews/repros/generic-instance-lookups/plain-destroy.foreign.fa`.

**O14 — Written generic Resource finalizers.** Add ResourceDrop/written-parameter publication and selected finalizer capabilities using current single-origin data. ([§3.4, slice 14](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: foreign-code §Releasing C resources; memory-management §Lifetimes and destruction (Q4/Q8/Q9).
