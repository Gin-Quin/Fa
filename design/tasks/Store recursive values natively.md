---
status: todo
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, types]
ids: []
---

# Store recursive values natively

Store each [`Rec<n>`](../intermediate-representation.md#23-types) in a [block of its own](../native-code.md#3-layouts).

## Scope

- Creation, access through a block, and stores between two recursive types
- Copy, release, equality, printing and hash
- A chain of any length without using the stack of the program
