---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, references, effects, loops]
---

# Recheck alias writability on flow retries

[Assign to an alias that later refers to an immutable local](../reviews/repros/alpha-projections/retry-local.fa). At `8cf0cddbc` both checker paths accept this program. Writing through `bridge` directly gives the required `REF015`. A mutating call on `link0` already detects the immutable binding and reports `EFF007`.

Recheck permissions against the destinations reachable on each visit. Preserve a single diagnostic at the original write. Include compound and batch assignment, saved references, reversed rebinding and a legal chain that stays mutable.
