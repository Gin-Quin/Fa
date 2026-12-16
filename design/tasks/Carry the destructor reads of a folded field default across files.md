---
status: todo
priority: P1
milestone: alpha
area: Modules
tags: [modules, defaults, ownership, javascript, native, tests]
depends-on: ["[[Include omitted field defaults in module initialization]]", "[[Initialize module values used by implicit destructors]]"]
---

# Carry the destructor reads of a folded field default across files

A default folded in the defining file can create a resource in another file. When the caller takes that default, include the reads of the actual value's destructors in [initialization order and cycle detection](../../documentation/architecture/modules.md#module-level-values-and-initialization). Extend each existing `Interface.field_defaults` entry with those dependencies and follow them for the selected `FieldValue::Constant`. A separate table is unnecessary.

Both package paths on `bb9c67148` wrongly pass `fa check` without accounting for those reads. On Bun and native the [omitted token](../reviews/repros/alpha-defaults/foreign-token/) prints 42 followed by a drop with `undefined` or 0. Require `init`, `42`, `drop 42 37`, as for the [explicit token](../reviews/repros/alpha-defaults/foreign-explicit/). When [another read already reaches the value](../reviews/repros/alpha-defaults/order-reached/), initialization still comes too late. Require `init`, `drop 42 37`, `42 37` in that order.

Cover an [array](../reviews/repros/alpha-defaults/foreign-token-array/), [nested object](../reviews/repros/alpha-defaults/foreign-token-nested/) and [optional token](../reviews/repros/alpha-defaults/foreign-token-optional/). Neither [empty defaults](../reviews/repros/alpha-defaults/foreign-token-empty/) nor [explicit none](../reviews/repros/alpha-defaults/foreign-token-none/) creates a token. Both print only 0. The [helper supplying none](../reviews/repros/alpha-defaults/foreign-token-ignored/) prints only 42.
