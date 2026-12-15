---
status: blocked
depends-on: ["[[Validate captured narrowings at invocation]]", "[[Allow optional reference reuse after narrowing]]", "[[Match optional native payloads against structural record types]]", "[[Observe union fields through the selected native member]]"]
priority: P1
milestone: alpha
area: References
tags: [references, types, optionals, checks, records]
---

# Preserve optional fields when inferring a narrower reference

[Infer a reference through a narrower view](../reviews/repros/alpha-projections/inferred-view-read.fa) after checking that its optional field is present. Clear that field through its owner. At `8cf0cddbc` both checker paths still allow `one.m`. Bun and Node read 3, native O0 and O3 read 0. Require `E-OPT-1` as with an explicit `Part?` annotation. A required `Part` binding selects a payload and keeps its `REF001` restriction.

[Test the same reference for absence](../reviews/repros/alpha-projections/inferred-view-test.fa). Both paths give `E-CMP-7`. Require 7 as with an inferred binding to the original slot. Keep the [declared view](../../documentation/advanced/reference-checking.md#use-and-mutable-use) separate from the current proof of presence. Preserve valid reads while that proof holds. Check grouped expressions, captures, both kinds of reference, removal, replacement, unaffected siblings and hidden fields.

Before accepting the absence test, verify that [native reads](Keep%20explicitly%20optional%20native%20references%20on%20the%20complete%20slot.md) and [JavaScript reads](Keep%20narrower%20JavaScript%20references%20attached%20to%20their%20owner.md) see the same slot. A replacement with a present value must read its new field.

[Start with the string member of a union](../reviews/repros/alpha-projections/inferred-view-hidden.fa). Bind the field twice, then replace it through the owner. At `8cf0cddbc` both checks allow the hidden field and all six JavaScript runs and both native levels print 8. Require `E-OBJ-5`. Conversely, [the visible method](../reviews/repros/alpha-projections/inferred-view-method.fa) gets `E-OBJ-5` and should print 5. Try starting with absence too. Inference must retain the declaration of the reference even when the initially selected alternative is common to both types.

Verify the [slot representation](Keep%20explicitly%20optional%20native%20references%20on%20the%20complete%20slot.md), [captured reads](Validate%20captured%20narrowings%20at%20invocation.md) and [guarded reseats](Allow%20optional%20reference%20reuse%20after%20narrowing.md) together before accepting more uses. Retain the presence of a known replacement through the correct alias, and discard that proof after an unknown change. Require a guard after clearing the slot.
