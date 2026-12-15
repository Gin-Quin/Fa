---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, calls, parameters, modules, optionals]
---

# Preserve omitted optional arguments across JavaScript imports

[Supply only the second argument](../reviews/repros/alpha-bindings/import/application/main.fa) of an [imported declaration](../reviews/repros/alpha-bindings/import/library/options.fa). At `8cf0cddbc` both checks pass. Bun and Node print `none 8` twice, then `41 9`. Native O0 and O3 print the expected `41 8`, `none 8`, `41 9`. A local declaration works. Boolean and String defaults fail the same way as Integer.

Preserve the [distinction between omission and explicit absence](../../documentation/functions/defining-functions.md#parameters) at the call. Check named arguments, several missing positions, methods with a receiver, generic imports, computed defaults and explicit `none`. Test plain and awaited calls, trailing defaults, optional parameters without a default and a nonoptional first parameter. Keep side effects in order, evaluating each selected default once. Compare [awaited parameter defaults](Generate%20awaited%20parameter%20defaults%20in%20the%20correct%20JavaScript%20instance.md).
