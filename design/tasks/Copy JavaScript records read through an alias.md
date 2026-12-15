---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, references, records, ownership]
---

# Copy JavaScript records read through an alias

[Store a plain record read from an alias](../reviews/repros/alpha-projections/alias-snapshot.fa), then change a field through the owner. At `8cf0cddbc` both checks pass. Bun and Node print `5 5`, native O0 and O3 print `5 3`. Both names have the same type. Reading directly from the owner or spelling out the copy restores `5 3` everywhere.

Keep the [stored value](../../documentation/advanced/structural-typing.md#copying-narrows-referencing-does-not) independent while the [reference](Keep%20narrower%20JavaScript%20references%20attached%20to%20their%20owner.md) continues to reflect the owner. Check direct and grouped aliases, plain and optional receivers, same and narrower views, inferred and annotated copies and writes in both directions. Preserve the rules for collection and unique fields.
