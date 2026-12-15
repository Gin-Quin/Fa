---
status: todo
priority: P1
milestone: alpha
area: Native
tags: [native, calls, generics, modules]
---

# Lower grouped generic calls on native targets

[Group an explicitly specialized callee](../reviews/repros/alpha-bindings/grouped-generic.fa). Both package checks at `8cf0cddbc` accept it and Bun and Node print `6 8`. Native O0 and O3 reject the generic call during lowering. Removing only the parentheses around the callee works.

Keep the selected [generic instantiation](../../documentation/types/generics.md) through grouping. Check local functions, qualified imports and renamed imports. All six grouped generic calls, with full arguments or with the middle argument omitted, fail on native. The corresponding ungrouped calls and grouped nongeneric controls work. Require `5 8` with `(repeat<Integer>)(5, later = 8)`. The [JavaScript omission rule](Preserve%20omitted%20optional%20arguments%20across%20JavaScript%20imports.md) is independent.
