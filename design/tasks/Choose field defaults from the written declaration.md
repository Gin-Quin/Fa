---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, records, modules, defaults, checks, incremental]
---

# Choose field defaults from the written declaration

[Construct the second of two equal record shapes](../reviews/repros/alpha-callable/fields/application/main.fa). Only `A` provides a default for `x`. Both checks at `8cf0cddbc` accept `B {}` when `A` is declared first. Reversing the declarations makes `A {}` fail with `E-OBJ-2`. Require 1 for `A {}` and `E-OBJ-2` for `B {}` in either order.

Use the [declared fields](../../documentation/types/declaring-types.md) of the written type for missing fields and defaults. Cover an anonymous literal in a parameter or result, branches, an alias of a specialized record, a projected field and a call across files. Change only the selected declaration and repeat after undo. Preserve structural compatibility for already constructed values.

## Local type matching an imported type

A local `Mirror` with the same fields as `Holder` supplies 54 instead of the [imported constant](../reviews/repros/alpha-defaults/shape-constant/) 37. [Reading the local value directly](../reviews/repros/alpha-defaults/shape-forced/) isolates the wrong selection from initialization. The [computed variant](../reviews/repros/alpha-defaults/shape-computed/) should require the field with `E-OBJ-2` while the default is opaque.

Repeat with implicit worker pool state. Without a local type the [constant](../reviews/repros/alpha-defaults/pool-constant/) gives 37 and the [computed default](../reviews/repros/alpha-defaults/pool-computed/) is refused with `E-OBJ-2`. Preserve these results when a local type matches the [constant](../reviews/repros/alpha-defaults/pool-local-constant/) or [computed](../reviews/repros/alpha-defaults/pool-local-computed/) variant, including [a direct read of the local value](../reviews/repros/alpha-defaults/pool-forced/).
