---
status: blocked
priority: P1
milestone: alpha
area: Native
depends-on: ["[[Destructure record payloads in native optional patterns]]"]
tags: [native, references, types, records, optionals]
---

# Lower native field reads through narrower structural references

[Read a visible field through a narrower alias](../reviews/repros/alpha-projections/narrow-public.fa). Both package checks at `8cf0cddbc` accept this program. Bun and Node print 3. Native O0 and O3 reject the field access during lowering. With the optional receiver proved present first, the same read fails. Grouping the receiver makes no difference.

Keep the [structural reference](../../documentation/advanced/structural-typing.md#copying-narrows-referencing-does-not) attached to its owner. Read the correct visible field even when layouts differ. Preserve the wider fields and writes through legal aliases. Check both guard orders, grouped and nested receivers, absence, repeated reads, a changed owner and plain record fields. Keep the [declared view](Keep%20field%20refinements%20within%20the%20declared%20view.md) intact. In particular, correcting the observer type must not break the four ordinary wide-first public reads which currently work.

After a positive type test, binding the payload to a second name must preserve [the fields visible at that use](Observe%20borrowed%20native%20records%20through%20their%20checked%20type.md). A first change made six previously unbuildable examples run with incorrect whole-record output. Verify the selected layout and the visible value separately.

When a scalar read enables [an observation of the enclosing record](Observe%20union%20fields%20through%20the%20selected%20native%20member.md), require the selected member to control printing and equality. Repeat after checking both optional inputs for presence before binding the aliases.
