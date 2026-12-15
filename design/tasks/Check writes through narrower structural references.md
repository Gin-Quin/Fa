---
status: blocked
priority: P1
milestone: alpha
area: Types
tags: [types, references, effects, records, checks]
---

# Check writes through narrower structural references

[Call a mutating function through an alias of a bounded field](../reviews/repros/alpha-projections/limited-call.fa). At `8cf0cddbc` both checker paths accept the call. Native O0 and O3 store 12 in a field limited to 0 through 10. A direct call on `box` gets `STR004`. [The readonly variant](../reviews/repros/alpha-projections/readonly-call.fa) also passes through the alias while the direct call gets `STR007`. Bun and Node print the old value 3 because of [a detached alias](Keep%20narrower%20JavaScript%20references%20attached%20to%20their%20owner.md).

Apply [write compatibility](../../documentation/advanced/structural-typing.md#mutating-through-a-narrower-type) to each possible destination, respecting restrictions along the path. Check ordinary, compound and batch assignment, parameters, methods, reference chains, captures and reseating. Check the declared effect even where the current body only touches a leaf. A replaceable optional or union field must have the exact writable type. Check this through its parent and a direct alias, including on an error path.

Keep legal reads. A declared write to an exact leaf through a required record remains valid. Check a proven payload and disjoint writable siblings separately. A wrapper with a matching effect does not authorize an incompatible destination. Preserve existing reference and effect diagnostics, including incompatible reseating and insufficient coverage.
