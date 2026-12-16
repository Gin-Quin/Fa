---
status: blocked
priority: P1
milestone: alpha
area: Modules
tags: [modules, ownership, effects, native, javascript, tests]
depends-on: ["[[Initialize module values used by implicit destructors]]"]
---

# Keep module dependencies alive for resources stored later

Run the [entry](../reviews/repros/alpha-drops/late-owner/application/main.fa) and [resource definitions](../reviews/repros/alpha-drops/late-owner/application/play.foreign.fa) from this [package](../reviews/repros/alpha-drops/late-owner/package.fa). Both values are explicitly used. A token enters the empty module array during execution. Its destructor reads `required`. On `a5756760d` both analysis paths accept this. Bun, Node, web and native O0 and O3 print `used 1 3`, `close 3`, `drop 42 3`. Reversing the declarations restores the needed order of the last two lines.

The dependency must remain live until the token is destroyed. Account for the eventual owner when ordering [initialization and reverse cleanup](../../documentation/architecture/modules.md#module-level-values-and-initialization). Check assignment of a fresh array, insertion through a helper and replacement of a live token. Replacement must destroy the old token immediately and the new one before the dependency closes. Cover an owner initialized with the token and a never-filled control. Preserve the order of independent initializers. Keep actual initializer reads distinct from later lifetime constraints and diagnose unsatisfiable cycles before execution.
