---
status: todo
priority: P1
milestone: alpha
area: Errors
depends-on: ["[[Preserve parameter names and defaults across import cycles]]"]
tags: [errors, checks, recursion, incremental, modules]
---

# Settle inferred errors on recursive calls

[Call a recursive function without handling its error](../reviews/repros/alpha-bindings/recursive.fa). Both checks at `8cf0cddbc` miss `E-ERR-3` in the recursive arm. [Use a typed handler instead](../reviews/repros/alpha-bindings/payload.fa). Both checks report `W-ERR-2` and `AN001` instead of allowing the payload read.

Settle [inferred errors](../../documentation/values/errors.md) and check the types of handlers and rethrows against the result. Across two modules a chain of 14 calls replaces the required entry error with six `W-ERR-1` warnings. Lengths two and six give the required error. Cover longer chains, reversed discovery, a cycle with no source of errors, ordinary calls and joins, edited variants and removal of the last source. Require diagnostics and published types to match fresh analysis. Compare [recursive effects](Refresh%20recursive%20function%20value%20effects.md).
