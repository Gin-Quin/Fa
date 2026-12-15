---
status: todo
priority: P2
milestone: alpha
area: Unions
tags: [unions, native, literals, types, tests]
---

# Accept copied literals as named union members on native

[Copy a string literal into a named union](../reviews/repros/alpha-collection-conversions/named-literal.fa). Bun and Node print 42. Native O0 and O3 on `699e69655` reject storage at 2:21. Removing `copy` or copying `Local.Ready` instead gives 42. Repeat with an integer and a Boolean, at module scope, inside a function and with a generic alternative in a local type.

Keep the selection made by the [literal](../../documentation/types/unions.md) across the copy. A different payload cannot influence the choice. Cover grouping and a second copy, and preserve diagnostics for a literal outside the union.
