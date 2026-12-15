---
status: backlog
priority: Non classée
milestone: alpha
area: Unions
tags: [unions, native, ownership, tests]
---

# Compile nested copies into native unions

The [second copy of an integer](../reviews/repros/alpha-workers/ownership/generic-twice.fa) should run silently, as the [conditional version](../reviews/repros/alpha-workers/ownership/generic-twice-conditional.fa) does. On `64afdef57` both pass analysis and run on Bun and Node. Native generation refuses the first at 3:68 with “storing this value in a union is not supported by the native backend yet”.

The same failure needs neither a worker nor a type parameter.

```fa
let result: Integer | String = copy (copy 42)
if result is Integer { console.log(result) }
```

Bun and Node print `42`. Native generation stops at 1:32. With one `copy`, all three print `42`. Preserve the selected member through the outer [copy](../../documentation/advanced/memory-management.md#explicit-copy) and require the same output with both copies.
