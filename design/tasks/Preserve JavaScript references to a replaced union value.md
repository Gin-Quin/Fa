---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, references, unions, assignments]
depends-on:
  - "[[Keep copied JavaScript pool items independent]]"
  - "[[Destroy replaced JavaScript values after evaluating branches]]"
---

# Preserve JavaScript references to a replaced union value

[Replace a range with a record of the same shape](../reviews/repros/alpha-transport/replace-local.fa). On `0d4542476` Bun and Node report that the stored value is unequal to the input. Native O0 and O3 return `true`. In [the equivalent worker](../reviews/repros/alpha-transport/replace-worker/application/Reader.worker.fa), preserving the initial range during [transport](Preserve%20Range%20across%20JavaScript%20worker%20messages.md) exposes the same failure for [the caller](../reviews/repros/alpha-transport/replace-worker/application/main.fa).

A reference to the whole [location](../../documentation/advanced/owned-references.md#mutations) must follow the write. The replacement determines the active kind, fields and equality. Check both directions, disjoint records, changed discriminants, indexed locations, optional locations, maps, pools and returned references. Preserve references into stable fields of ordinary records. Ensure the pool copy and replacement rules hold when changing how these locations are represented.
