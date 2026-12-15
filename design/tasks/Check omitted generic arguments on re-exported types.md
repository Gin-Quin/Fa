---
status: blocked
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, modules, checks, types]
depends-on: ["[[Apply generic defaults to bare type names]]", "[[Check defaulted owner arguments in inferred constructions]]"]
---

# Check omitted generic arguments on re-exported types

[Use a re-exported record without writing arguments](../reviews/repros/alpha-callable/alias/application/main.fa). The [underlying declaration](../reviews/repros/alpha-callable/alias/library/Dummy.fa) defaults its parameter to a task and copies an array of that parameter. Both checker paths at `8cf0cddbc` accept the construction. Require one `MEM003`. Without the default and without a field supplying the parameter, report the missing argument. An integer default must pass.

Preserve the selected declaration and its [copy conditions](../../documentation/types/generics.md#copy-conditions) through a namespace alias. Check the same paths in signatures and after editing the private target. Keep [explicit applications through namespace use](Resolve%20generic%20types%20re-exported%20by%20namespace%20use.md) separate.
