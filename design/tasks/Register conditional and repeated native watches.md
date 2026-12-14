---
status: todo
priority: P1
milestone: alpha
area: Reactivity
tags: [native, reactivity, ownership]
---

# Register conditional and repeated native watches

On `1a904fba1` the [short-circuit condition](../reviews/repros/alpha-watch/condition.fa) and [omitted default](../reviews/repros/alpha-watch/default.fa) fail LLVM verification with `Instruction does not dominate all uses`. In the [repeated condition](../reviews/repros/alpha-watch/repeat.fa) native disposes only index 2 at return. Indices 0 and 1 still run after `count` changes.

Register each actual creation in its [lexical scope](../../documentation/advanced/reactivity.md#lifetime). A skipped branch registers nothing. At return clean up 2, 1, 0 with no subsequent runs. Test explicit and omitted defaults, both paths of a conditional, loops and early exits. Keep the existing memory retention for used subscriptions until [safe release](Release%20local%20native%20observers%20after%20scope%20cleanup.md).
