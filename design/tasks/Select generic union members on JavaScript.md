---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, unions, generics, ownership]
depends-on:
  - "[[Distinguish records from other JavaScript union members]]"
  - "[[Distinguish Pool and Columnar in type tests]]"
  - "[[Check dependent union members after generic substitution]]"
---

# Select generic union members on JavaScript

For [an erased parameter beside a record](../reviews/repros/alpha-drops/parameter-record.fa), Bun at `1a904fba1` prints `true true`. Native prints `false true`. Pass sufficient information from the instantiation to make `is` and `when` agree on the active member. Different written resources can have the same visible fields. The selected resource must retain its own behavior.

Check both arms through borrowed values, forwarding, function values, imports, reassignment, projection and collections. Preserve shared handles, optionals and normalized duplicates. No representation detail may appear in enumeration or JSON. Use the same selection for [destruction](Drop%20JavaScript%20record%20tasks%20in%20the%20required%20order.md) when replacing the untyped walk.
