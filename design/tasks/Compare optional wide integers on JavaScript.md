---
status: backlog
priority: Non classée
milestone: alpha
area: JavaScript
tags:
  - javascript
  - types
  - tests
  - generics
---

# Compare optional wide integers on JavaScript

[Look up an Int64 in a map](../reviews/repros/alpha-integer-storage/compare-optional.fa) and compare the optional result with 11 and an explicitly typed `Int64` of the same value. On `0d4542476`, Bun and Node print `false true`. Native O0 and O3 print the expected `true true`. The comparison with a literal already failed on `574bcf21`.

Preserve numeric equality between an optional BigInt-backed `Int64` and an [explicitly typed `Integer`](../reviews/repros/alpha-integer-storage/compare-typed-integer.fa), in both operand orders. Expect `true true false` for 11 and `false false false` for 12. On `0d4542476` Bun, Node and the web bundle print only `false`. Native O0 and O3 give the expected answers.

The same issue affects [an Int64 or String](../reviews/repros/alpha-integer-storage/compare-wide.fa) and [a UInt64 or String](../reviews/repros/alpha-integer-storage/compare-unsigned.fa). Expect `true true true`. On both JavaScript engines the type test and typed comparison succeed, but the literal comparison fails. Both comparisons of a plain Int64 already succeed. Check the absent alternative, narrower types and unequal values too.

Keep equality independent of [converting the member itself](Convert%20integer%20members%20between%20JavaScript%20union%20representations.md) and [constructing constants of a generic type](Represent%20integer%20literals%20at%20their%20generic%20width%20on%20JavaScript.md).
