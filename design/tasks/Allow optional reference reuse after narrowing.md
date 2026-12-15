---
status: blocked
priority: P1
milestone: alpha
depends-on: ["[[Keep possible absence when assigning a generic value]]"]
area: References
tags:
  - types
  - patterns
  - checks
  - references
---

# Allow optional reference reuse after narrowing

**`reuse` of an optional reference from a narrowed one is refused.**
`mutable use other = values[0]` on `Array<Integer?>`, then `if slot is not none { reuse other = slot }` gives `REF006` ("`other` is an `Integer?`: it can't designate an `Integer`"), on the trunk too: `reuse` compares the narrowed type of `slot` with the declared type of `other` exactly. Expected: accepted, printing `[1, 5] [5, 2]` ([program](../reviews/repros/absent-reference-write/p06-bound-in-narrowed-branch.fa)).

[Reseat an inferred reference after a guard](../reviews/repros/alpha-projections/inferred-reseat.fa). At `8cf0cddbc` both checker paths accept it. An explicit optional binding gets `REF006` and `E-OPT-1`. Retaining the [optional declaration](Preserve%20optional%20fields%20when%20inferring%20a%20narrower%20reference.md) must keep this legal. Preserve the old binding and its evidence. Require 3 and the new record with just `m = 3`.

Alpha needs compatible complete optional slots with matching owners, including a proven hit in an array of optional elements. Retain refusals for incompatible declarations and owners, and distinguish a possibly missing lookup from an optional stored element. Recheck after [transferring presence](Keep%20possible%20absence%20when%20assigning%20a%20generic%20value.md).
