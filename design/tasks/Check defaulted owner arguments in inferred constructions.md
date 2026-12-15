---
status: blocked
depends-on: ["[[Apply generic defaults to bare type names]]", "[[Choose field defaults from the written declaration]]", "[[Infer generic arguments through deeply nested types]]"]
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, inference, checks, modules]
---

# Check defaulted owner arguments in inferred constructions

[Construct a record without type arguments](../reviews/repros/alpha-callable/inferred/application/main.fa) in [this package](../reviews/repros/alpha-callable/inferred/package.fa). The [owner declaration](../reviews/repros/alpha-callable/inferred/library/Dummy.fa) infers `Value` from `x` and defaults `T` to `Task<Integer>`. Its method copies an array of `T`. Require one `MEM003` on construction citing line 5, even if the method is never called and no field mentions `T`.

Both checker paths accept the inferred version at `70d392588` and `ed4fae1fc`, even with the declaration in the caller's file. The local forms `Dummy<Integer>` and `Dummy<Integer, Task<Integer>>` both produce the refusal. The [imported witness](Retain%20generic%20owner%20parameters%20in%20imported%20copy%20checks.md) alone repairs only the explicit applications.

Use the [inference order](../../documentation/types/generics.md#inference) for the full declaration, including defaults for parameters absent from the fields. Check the same case with only a defaulted parameter, expected types, forwarding, and edits to the defaults or method. A move at the last use or `T = Integer` must pass.

After publication along direct declaration paths, all four local and imported cases with no explicit arguments still pass incorrectly. They require no nested lookup. Recheck alias paths when [nested name selection](Retain%20the%20declaration%20that%20supplies%20nested%20type%20names.md) and the remaining imported owner checks are complete.

Use explicit and contextual evidence before inferring from fields and applying defaults. Preserve the same owner across a short application, the expected type, a constrained method and an omitted field. An unrelated record with identical fields cannot supply the owner's arguments. Exercise both declaration orders and check an empty collection whose type comes from the context. Keep the existing diagnostic witness when several arguments fail.
