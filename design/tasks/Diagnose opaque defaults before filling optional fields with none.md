---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, modules, defaults, optionals, checks]
---

# Diagnose opaque defaults before filling optional fields with none

[Omitting an optional field with a computed default in another file](../reviews/repros/alpha-defaults/cross-optional/) silently gives `{ item = none }` on Bun and native. The [object checker](../../packages/analyzer/src/check/objects.rs#L599) fills the field with `none` before checking whether the declared default is opaque. Diagnose `E-OBJ-2` as for required fields while computed defaults cannot cross files.

Keep [explicit none](../reviews/repros/alpha-defaults/cross-optional-given/) legal and preserve the [local default](../reviews/repros/alpha-defaults/optional/), which must initialize once and give 37.
