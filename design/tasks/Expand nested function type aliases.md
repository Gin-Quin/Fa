---
status: backlog
priority: Non classée
area: Calls
tags:
  - types
  - references
  - ownership
  - calls
---

# Expand nested function type aliases

**An alias whose expansion holds a function type below its top level marks its parameters borrowed (a sound false refusal; review 2 of generic-instance-borrows, 2026-12-11).**
`type Callbacks<Item> = Array<(value: Item) => Void>` or `type Maybe<Item> = ((value: Item) => Void)?`, applied as `Callbacks<Task<Integer> | Resource>` and given an owning function: `E-TYPE-1` (accepted on the base); `Array<Callback<…>>` with `Callback<Item>` an alias of a function type is accepted. `Bindings::alias` is set only where the alias's type is a function type (`check/generics.rs`); widening it to every alias without methods must keep marking a nominal instance whose methods lend. `design/reviews/repros/generic-instance-borrows/alias-variants.foreign.fa`.

[Calls, callbacks and generic lifetimes](../todo.md#Calls,%20callbacks%20and%20generic%20lifetimes)
