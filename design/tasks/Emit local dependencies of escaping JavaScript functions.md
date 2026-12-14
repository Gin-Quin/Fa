---
status: backlog
priority: Non classée
area: References
tags:
  - javascript
  - ownership
  - calls
  - references
---

# Emit local dependencies of escaping JavaScript functions

**JavaScript: an escaping function carries the bodies of the local functions it calls (js-escaping-copies review 1, 2026-12-10).**
Each escaping function declares again, at the top of its body, the non-escaping local functions it calls that read its copies (`function_parts`), so a chain of local functions each creating escaping lambdas that call the previous one generates the callee's body once per lambda: ×n per level for n lambdas (`design/reviews/repros/js-escaping-copies/review-1/chain-8.fa`: 64 693 B, the base 1 942 B; `design/reviews/repros/js-escaping-copies/review-1/single-10.fa` 4 775 B, quadratic). The walk no longer descends into an escaping function nested in what it walks (it was exponential). The rest goes away with per-call copies (the copies passed to the function, as the native frame lends them; rejected for now by Fable, [recursive detached blocks](../archive/decisions-2026-12-13.md#a-detached-block-calling-the-function-around-it-in-javascript-declared-again-once-architect-wave-l-2026-12-10-decided-by-fable)). The same growth, pre-existing since js-start-captures, goes through nested detached blocks: the walk still descends into a `start do` block nested in what it walks, though that block copies for itself and declares again what it calls (`design/reviews/repros/js-escaping-copies/review-2/blocks-8.fa`: 413 825 B, identical on the base); the fix is the same rule for a detached block (`StartInfo::block`) in the same condition of `Analysis::functions_reading`. The redeclaration also happens for a capture that is aliased but can't change (a loop variable's per-iteration copy: `captured-local-function-calls.fa`); harmless. Since js-recursive-starter, a block nested in the function around it declares that function again, whose text holds every block: the output is quadratic in the nesting of such blocks (`design/reviews/repros/js-recursive-starter/review-1/nest-8.fa`: 4 801 bytes on the base, 27 736 on the branch for eight), correct; per-call copies would remove it.

[References held across operations](../todo.md#References%20held%20across%20operations)
