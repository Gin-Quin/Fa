---
status: blocked
priority: P1
milestone: alpha
area: Native
tags: [native, references, types, records, optionals]
---

# Lower native field reads through narrower structural references

[Read a visible field through a narrower alias](../reviews/repros/alpha-projections/narrow-public.fa). Both package checks at `8cf0cddbc` accept this program. Bun and Node print 3. Native O0 and O3 reject the field access during lowering. With the optional receiver proved present first, the same read fails. Grouping the receiver makes no difference.

Keep the [structural reference](../../documentation/advanced/structural-typing.md#copying-narrows-referencing-does-not) attached to its owner. Read the correct visible field even when layouts differ. Preserve the wider fields and writes through legal aliases. Check both guard orders, grouped and nested receivers, absence, repeated reads, a changed owner and plain record fields. Keep the [declared view](Keep%20field%20refinements%20within%20the%20declared%20view.md) intact. In particular, correcting the observer type must not break the four ordinary wide-first public reads which currently work.
