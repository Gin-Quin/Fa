---
status: backlog
priority: Non classée
area: References
tags:
  - ownership
  - calls
  - closures
  - references
---

# Stop rechecking copied references in escaping functions

**A call of an escaping local function checks the reference it copied (a false refusal, on the trunk; found by E11, 2026-12-02).**
`use r = original; function captured = () => r; let holder = { callback = captured }; act(owner.items); () => holder.callback()` over a `GrowingMap<String, Integer>` (`act` deletes the element) is `REF001` ("this call runs `captured`, which reads `r`"), though `captured` escapes, so it copied `r` where it is declared on every engine and its calls read the copy. `check_captured_references` would skip a reference the function copies (`!captures_reference`) once the function is known to escape, which may be decided after the call is checked. The generated reference matrix keeps expecting `REF001`/`REF002` there (`reference_matrix.rs`, `Row::rejected`); lift it with the fix.

[References held across operations](../todo.md#References%20held%20across%20operations)
