---
status: blocked
priority: P1
milestone: alpha
area: Types
depends-on: ["[[Check declared writes against physical storage]]", "[[Prevent replacement of ordinary parameters through aliases]]", "[[Recheck alias writability on flow retries]]", "[[Close loop reference origins before accepting writes]]"]
tags: [types, references, effects, records, checks]
---

# Check writes through narrower structural references

[Pass a readonly field through a second alias](../reviews/repros/alpha-projections/middle-initial.fa). Both checkers accept this at `8cf0cddbc` and native O0 and O3 modify the original field to 12. Passing `limited.slot` directly gives the expected `STR007`. The [physical storage](Check%20declared%20writes%20against%20physical%20storage.md) is writable in both cases.

Keep every [restriction on a reference](../../documentation/advanced/structural-typing.md#mutating-through-a-narrower-type) as long as it designates the value through that view. Preserve these restrictions across fields, indexed access, closures, sibling updates, both orders of a join and subsequent loop iterations. Rebinding the alias directly to `box.slot` unconditionally permits the write and prints `12 true`. Conditional rebinding does not. A saved alias retains the restriction in either case. Preserve the reference's identity and the independent storage of a real copy.
