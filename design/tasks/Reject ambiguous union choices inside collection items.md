---
status: blocked
priority: P1
milestone: alpha
area: Types
depends-on: ["[[Reject ambiguous union choices inside record fields]]"]
tags: [types, unions, collections, records, references, checks]
---

# Reject ambiguous union choices inside collection items

[Copy an array of records whose retained field fits two members](../reviews/repros/alpha-projections/choice-array-test.fa). On `a14ae3d95` both checker paths accept the program. Bun and Node print `true true`. The conversion requires a unique [member](../../documentation/types/unions.md). Require one `TY041` on the source of the conversion. The same choice is required when the array is stored inside another record or passed directly to the annotated helper. A borrowing call must keep borrowing the original collection.

Use the [record field rule](Reject%20ambiguous%20union%20choices%20inside%20record%20fields.md) at the point where the collection item type changes. Check both member orders, nested collections and generic item types. Preserve [a single match](../reviews/repros/alpha-projections/choice-array-legal.fa) and [a prior selection](../reviews/repros/alpha-projections/choice-array-selected.fa). Their [native representation](Convert%20collections%20of%20wider%20records%20on%20native.md) needs a separate fix.
