---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
depends-on: ["[[Select the blocking JavaScript entry for specialized imports]]", "[[Borrow JavaScript object references returned by parameter defaults]]"]
tags: [javascript, calls, parameters, modules, optionals]
---

# Preserve omitted optional arguments across JavaScript imports

[Supply only the second argument](../reviews/repros/alpha-bindings/import/application/main.fa) of an [imported declaration](../reviews/repros/alpha-bindings/import/library/options.fa). At `8cf0cddbc` both checks pass. Bun and Node print `none 8` twice, then `41 9`. Native O0 and O3 print the expected `41 8`, `none 8`, `41 9`. A local declaration works. Boolean and String defaults fail the same way as Integer.

Preserve the [distinction between omission and explicit absence](../../documentation/functions/defining-functions.md#parameters) at the call. Check named arguments, several missing positions, methods with a receiver, generic imports, computed defaults and explicit `none`. Test plain and awaited calls, trailing defaults, optional parameters without a default and a nonoptional first parameter. Keep side effects in order, evaluating each selected default once. Compare [awaited parameter defaults](Generate%20awaited%20parameter%20defaults%20in%20the%20correct%20JavaScript%20instance.md).

Check the physical positions as well as the marker for each omitted argument. [An omitted value next to a reference](../reviews/repros/alpha-bindings/reference-slots.fa) must leave the explicit last argument `none`. At `8cf0cddbc` Bun and Node print `none none none 42` instead of four absent values. The equivalent imported call already works but regressed when only the markers changed. Check a fully supplied call, both scopes, optional receivers and an awaited method. [An omitted nonoptional reference](../reviews/repros/alpha-bindings/reference-marker.fa) prints `undefined 41 8` on both JavaScript engines. Both native levels print the required `7 41 8`.

Test several adjacent references, hidden arguments, a trailing omission, optional values and explicit absence in every position. Preserve source order and reference identity. Restoring omissions can activate [a suspending binding](Generate%20awaited%20parameter%20defaults%20in%20the%20correct%20JavaScript%20instance.md). Check the two changes together before landing.
