---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, objects, unions, narrowing]
ids: []
---

# Distinguish anonymous object alternatives

## Acceptance

Accept objects distinguished by required fields or disjoint discriminants. Check ambiguity, narrowing, common fields and behavior after a store on both engines.

## Result

`9c7b0bd65` · `d93871ad2` · `f8ed8aebf` · `a9368e23a` · `616c4cb9e` · `286043331` · `d72e14168`

[Object alternatives](../../conformance/level-1/unions/) keep a tag across stores, inferred joins and comparisons. A required field, a string or an integer discriminant can select a member. Tests cover ambiguous stores, writable shared fields and a [saved discriminant](../../conformance/level-1/unions/saved-discriminants.fa) after reassignment.
