---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, references, records, types]
depends-on: ["[[Keep field refinements within the declared view]]"]
---

# Keep narrower JavaScript references attached to their owner

[Write through both names of a record](../reviews/repros/alpha-projections/narrow-alias.fa). Both checks accept it at `8cf0cddbc`. Bun and Node print 3 then `14 9`. Native O0 and O3 print the expected 14 then `12 9`. The two JavaScript failures also occur separately with nested fields, grouped bindings and `mutable use`. There is no union or replacement in this example.

[Binding a reference](../../documentation/advanced/structural-typing.md#copying-narrows-referencing-does-not) must leave it on the same record as the owner. Cover changes in both directions, method calls, returned references, field bindings, optional receivers, replacement and observable destruction. Check that the alias sees only [its declared members](Keep%20field%20refinements%20within%20the%20declared%20view.md) and retains the correct method selection. Keep readonly checks. A [stored copy](Copy%20JavaScript%20records%20read%20through%20an%20alias.md) must still be independent.
