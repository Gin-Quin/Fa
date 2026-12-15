---
status: blocked
priority: P1
milestone: alpha
area: Native
tags: [native, references, records, types, optionals]
---

# Observe borrowed native records through their checked type

[Compare two borrowed records](../reviews/repros/alpha-projections/observe-aliased.fa) with the same visible field and different hidden fields. At `8cf0cddbc` both checker paths pass. Bun and Node print `{ public = 3 } true 3`, then 7 twice. Native O0 and O3 also show `before` and `tail` and report false. [Observing the optional before a guard](../reviews/repros/alpha-projections/observe-optional.fa) also shows the hidden fields when present. Absence must print `none`.

Follow the original place for field and method access. Observe only the [checked view](../../documentation/advanced/structural-typing.md#copying-narrows-referencing-does-not) when printing, interpolating and comparing values. Check direct and grouped members, aliases of aliases, nested and optional records, two different underlying layouts, a literal on each side and unequal visible fields. Preserve owner lifetimes, move and copy choices, reference results and legal writes. A borrowed view must not acquire ownership.
