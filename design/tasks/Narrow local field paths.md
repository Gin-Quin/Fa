---
status: todo
priority: P2
milestone: alpha
area: Checker
tags: [checker, level-1, narrowing, objects, arrays]
ids: []
---

# Narrow local field paths

Keep the [facts of a field](../../documentation/control-flow/conditionals.md#what-can-be-narrowed) across reads of the same local or parameter. Cover optional fields, nested paths and numeric tests in a loop.

## Acceptance

- Exercise early exits, short-circuit conditions and assignment. Replacing a prefix invalidates facts below it. An unrelated write leaves them intact.
- Use the narrowed place in an update or a method call. Changing the contents of an array preserves the proof that it is present.
- Review [writes through loop variables](../../documentation/control-flow/loops.md#loop-variables-are-references) and their indexed aliases. User-defined effects and references follow [level 3](Implement%20language%20level%203.md).
