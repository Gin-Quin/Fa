---
status: todo
priority: P5
area: Effects
tags:
  - checks
  - effects
---

# Propagate rotated parameter effects to convergence

**Parameter effects rotated along a recursion need more walks than three (unsound, pre-existing; cycle-effects, 2026-12-10; `check/functions.rs`, `check_named_function`).**
A function called while its body is walked is walked again while the effects applied at those calls are not its own, at most three walks: an effect on a parameter that moves to another parameter at each call of a cycle (`rotate(b, c, d, a, …)`, or the same through three functions) needs one walk per position, so the functions walked last publish partial effects: `callsRotate` (`rotate` of four parameters) and `callsRotateB`, `callsRotateC` (a cycle of three functions) are accepted without `mutates c` / `mutates d` (`design/reviews/repros/cycle-effects/rotated-parameters.fa`; on the base, even the two-parameter `swap` is accepted). A path growing at each call (`walk(tree.children[0], …)`) never settles. The same for a chain of back edges (`f(i)` calls `f(i+1)` and `f(i-1)`, the effect entering at `f0`): each walk carries it one function further, so from the fourth function on, callers are accepted without `EFF001` (`design/reviews/repros/cycle-effects/review-2/a1-back-chain-4.fa`, `design/reviews/repros/cycle-effects/review-2/gen3.py`; the base refuses one caller). A bound on the walks above a constant is exponential on a cycle that branches over a growing path (`design/reviews/repros/cycle-effects/review-5/gen6.py`: tried and reverted by cycle-effects, review 5): this needs the widening first. Needs the walks to go on until the applied effects are the function's own, with a bound on the paths (a widening to the parameter past a depth).

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
