---
status: backlog
priority: Non classée
area: Runtime
tags:
  - generics
  - checks
  - unions
  - runtime
---

# Infer generic union items from arguments

**A generic parameter of a union type doesn't infer its item from a list literal.**
`function generic = <Item>(values: Array<Item> | Set<Item>)` called as `generic([5, 5])` is `GN015` (on the base too); `generic<Integer>([5, 5])` builds the array. Inference would read the literal against the union's chosen member (`expected_collection`). Program: `design/reviews/repros/list-literal-union/generic-union-inference.fa`.

[Runtime type tests and printing](../todo.md#Runtime%20type%20tests%20and%20printing)
