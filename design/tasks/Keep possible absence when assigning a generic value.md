---
status: blocked
priority: P1
milestone: alpha
area: Types
depends-on: ["[[Invalidate stale field facts after record writes]]"]
tags: [types, generics, optionals, checks, ownership]
---

# Keep possible absence when assigning a generic value

[Assign a value of type `P` to a mutable `P?` slot](../reviews/repros/alpha-projections/generic-assign-optional.fa). At `c6a826c10` the checker marks the return of 7 unreachable. Bun, Node and native O0 and O3 all execute it for `probe<Integer?>(none)`. The program must print 7 then 42. A [generic optional](../../documentation/values/optionals.md) can remain absent after the assignment. A type argument can already include `None`.

Replace the test and final result with `when slot is` and the arms `none => 7` and `else => 42`. Both package paths currently reject `none` with `E-WHEN-3`. Preserve the same feasible branches for initialization and assignment, both test polarities, a parameter with an optional bound and a forwarded parameter. A guard excluding absence must keep that fact until the place is changed. Preserve concrete and nonoptional bounds, unrelated diagnostics and copy checks on live branches.

Keep the selected type for uses that still require `P`. An earlier proof of presence must survive a payload update but expire on replacement. Preserve a restriction at a join only if all live predecessors prove it, including on loop retries when the selected type stays the same. To observe a lost path, start with a present optional integer, assign it `none` only if the slot is absent, then add one. Require `E-OPT-1` on that integer. The control in which the absent branch returns must pass. Check local and field reads, aliases and `None` patterns without changing the operations permitted on a bare type parameter. The [copy requirement](Record%20generic%20copy%20requirements%20through%20union%20projections.md) uses the same branch after it becomes reachable.

[Coalesce the declared optional after the assignment](../reviews/repros/alpha-projections/generic-coalesce.fa). Both paths at `70d392588` incorrectly give `E-OPT-6` at line 5. Initializing the slot from the value or assigning an explicitly optional source is accepted and prints 7. A real guard that returns on absence must still rule out `??` on the continuation. In the unguarded example, replace the coalescing line with `assert slot is none`. It prints 7 on Bun, Node and native O0 and O3 despite `W-BOOL-1`. Require the assertion to succeed on all targets. Also check [a negative test on a bare generic parameter](Preserve%20absence%20in%20negative%20tests%20on%20generic%20parameters.md).

Compare the same program with a concrete optional. Start with a present optional integer `n`. Return if the slot is present, then set `n` to `none` if the slot is absent. The addition `n + 1` is invalid. The initial trial changes the concrete diagnostic from `E-OPT-1` on the name to `E-NUM-18` on the addition. Resolve the meaning of the second test and check existing diagnostic ranges and reachability before landing.

Require `E-NUM-18` on the addition when every surviving path proves `None`. Require `E-OPT-1` on the name if a present value can still reach it. In each version, setting `n` to 6 instead is valid. Retain the current [integer literal diagnostic](Narrow%20optional%20integers%20in%20literal%20patterns.md).

A [test against alternatives](../reviews/repros/alpha-projections/generic-alternative.fa) must keep both present and absent matches of an open parameter. On `70d392588` and the first trial both orders of `none | Integer` print 42 followed by `NaN` on Bun and Node or 1 on native O0 and O3. Require `E-OPT-1` on `n`. Replacing the inner assignment with `return 7` must print 42 then 7. Check the same control with concrete `Integer?` and retain the declared type for a later use of the parameter. Measure the cost of type bounds, branches and loop retries against the same live paths.

Verify [batch replacement of a previously guarded field](Invalidate%20stale%20field%20facts%20after%20record%20writes.md). An update that writes a different optional value can restore the absent path. A change to an unrelated sibling must not erase the existing proof.

After invalidating the old proof, transfer each checked right-hand side to the exact field it replaces. Save what was known at evaluation, before later operands can change a source. Check a swap, a self-write, an update where a later operand changes an earlier source and a write through a newly bound alias. Keep both outcomes for an unconstrained parameter that might be optional.

Use the same transfer for direct assignment and [staged field updates](Invalidate%20stale%20field%20facts%20after%20record%20writes.md). Record the selected type and presence when evaluating each operand, before a later operand can change its source. Install that evidence only after a successful write has invalidated every prior proof on its destination. Check both spellings of a guarded field, self-assignment, a later operand that changes an earlier source and failure before commit. Require the field and assignment cases to pass together.
