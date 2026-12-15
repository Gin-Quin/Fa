---
status: blocked
priority: P1
milestone: alpha
area: Native
depends-on: ["[[Check writes through narrower structural references]]"]
tags: [native, references, records, optionals, effects]
---

# Preserve untouched optional fields in native mutable views

[Change one exact sibling field](../reviews/repros/alpha-projections/write-sibling.fa). The [declared effect](../../documentation/advanced/structural-typing.md#mutating-through-a-narrower-type) permits writing only `other`. Both checks at `8cf0cddbc` accept this program. Bun and Node print `3 9 12`. Native O0 and O3 fail to convert the object with the unmodified optional field. The failure persists if the call throws after the update. A boxed alternative with a string member works.

Keep the stored optional and all its fields unchanged on return and on error. Test absence and presence, different field orders, a disjoint mutable path, direct and aliased arguments, a method and a function value. Preserve exact writable fields. Reject [an incompatible write](Check%20writes%20through%20narrower%20structural%20references.md) to the complete optional.
