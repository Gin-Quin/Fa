---
status: blocked
priority: P1
milestone: alpha
area: Types
tags: [types, methods, checks, generics, tests]
depends-on: ["[[Retain the declaration that supplies nested type names]]"]
---

# Resolve Self through its declaring type

[Call an associated function through Self](../reviews/repros/alpha-ownership/self-owner.fa). Both types have the same fields. Require 2 from `B.get`. On `723e1a46f` the call can resolve to `A.get`, printing 1. In a package on `a5756760d`, Bun, Node, web and native O0 and O3 all print 1. Reversing the declarations or writing `B.get()` yields 2. Interchanging only the two value bindings leaves the package result at 1.

[Select a nested type](../reviews/repros/alpha-ownership/self-nested.fa). Require `B.Inner`, an integer, and output 2. The checker instead expects `A.Inner`, a string, and reports `E-TYPE-1`. Retire that marker on correction.

Preserve the [written declaration](../decisions.md#written-declarations-select-behavior) and generic bindings for [methods and associated functions](../../documentation/functions/defining-functions.md#methods-and-function-pointers). Check exact resolved declarations, missing members, shadowing, aliases, generic instances, both declaration orders and both orders of first use. Check fresh and reused analysis after editing and undoing a member.

In the first example, remove `B.get` and keep `A.get`. Require `E-OBJ-5` for the missing function. Also declare the result of `run` as `Integer` and let only one of the two functions return a string. Accept exactly the version where `B.get` returns the integer. On `a5756760d` the standalone checker accepts the missing function and chooses the opposite result. For a phantom `B<T>` whose `get` and `run` both pass through a `T`, exercise integer and string instances after constructing the equal-layout `A`. Keep the actual owner arguments and the method arguments separate.

Verify the lexical owner independently, then recheck the [nested selection](Retain%20the%20declaration%20that%20supplies%20nested%20type%20names.md) before closing this action.

For an imported owner, compare the provider's diagnostics while its analysis is present, discard its tree, then read the current declaration through the retained interface. Check a correct result, a wrong result, an absent member and undo against fresh sessions.

Exercise [a call on the child](../reviews/repros/alpha-ownership/self-inner-call.fa) where the outer type and child have identical fields. The parent at `387598abe` prints 2. A trial change keeps the outer declaration for the whole path and prints 1. When `Inner` declares its fields and function directly and the outer function is absent, the same change rejects the valid call with `E-OBJ-5`. Require 2 in both cases. The written declaration for `Self` starts the search. Each [nested selection](Retain%20the%20declaration%20that%20supplies%20nested%20type%20names.md) must supply the next owner and its bindings.
