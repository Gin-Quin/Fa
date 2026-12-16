---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, methods, checks, generics, tests]
---

# Resolve Self through its declaring type

[Call an associated function through Self](../reviews/repros/alpha-ownership/self-owner.fa). Both types have the same fields. Require 2 from `B.get`. On `723e1a46f` the call can resolve to `A.get`, printing 1. In a package on `a5756760d`, Bun, Node, web and native O0 and O3 all print 1. Reversing the declarations or writing `B.get()` yields 2. Interchanging only the two value bindings leaves the package result at 1.

[Select a nested type](../reviews/repros/alpha-ownership/self-nested.fa). Require `B.Inner`, an integer, and output 2. The checker instead expects `A.Inner`, a string, and reports `E-TYPE-1`. Retire that marker on correction.

Preserve the [written declaration](../decisions.md#written-declarations-select-behavior) and generic bindings for [methods and associated functions](../../documentation/functions/defining-functions.md#methods-and-function-pointers). Check exact resolved declarations, missing members, shadowing, aliases, generic instances, both declaration orders and both orders of first use. Check fresh and reused analysis after editing and undoing a member.
