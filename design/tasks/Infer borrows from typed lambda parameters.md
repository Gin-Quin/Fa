---
status: backlog
priority: Non classée
area: Calls
tags:
  - checks
  - ownership
  - closures
  - calls
---

# Infer borrows from typed lambda parameters

**A lambda whose parameter's written type infers a generic callee's type argument owns it, and is refused (a sound false refusal; generic-instance-borrows, 2026-12-11).**
`retain((_task: Task<Integer>) => 7)` with `retain = <Item>(callback: (item: Item) => Integer)`: the lambda is checked against `(item: Item) => Integer` (its parameter owns its `Task`), then compared with the instance, whose parameter borrows: `E-TYPE-1` with a hint asking for the lambda it is. Writing the type argument runs (`retain<Task<Integer>>((_task) => 7)`). Making the lambda borrow where the expected parameter's type is a type parameter would accept it; doing so for every expected type also accepted `run((_value: Task<Integer> | Resource) => …)` for a `(value: Resource) => Void`, which native destroys twice (refused on the base).

[Calls, callbacks and generic lifetimes](../todo.md#Calls,%20callbacks%20and%20generic%20lifetimes)
