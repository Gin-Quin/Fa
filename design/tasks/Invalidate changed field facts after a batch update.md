---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, checks, flow, effects, optionals]
---

# Invalidate changed field facts after a batch update

[Prove a field present, then replace it with an absent value](../reviews/repros/alpha-projections/batch-field.fa) using `box .= { slot = replacement }`. Both checker paths at `70d392588` still assume presence. The concrete program prints `NaN` on Bun and Node, 42 on native O0 and O3. With the optional field and both parameters supplied by an open binder it prints `NaN` and 1 respectively. Assigning the field directly or replacing the whole record correctly produces `E-OPT-1` on `n` at line 9.

Keep the test of the new value reachable. Repeat for two fields in one update and for [a generic optional field](Keep%20possible%20absence%20when%20assigning%20a%20generic%20value.md). If the absent branch returns 7 instead of assigning `none`, the program must print 7. Updating only a different field must preserve the evidence for the unchanged slot and the program must print 42. Check nested fields, aliases, earlier proofs and updates in loops.

The valid early return distinguishes the targets without relying on the invalid addition. For the concrete version, Bun and Node print 7 but native O0 and O3 print 42. A generic version instantiated with `Integer?` prints 7 everywhere. Require 7 on all targets for the one-field and two-field updates.

Read the field immediately after the update with absence and 5 as the two successive replacements. Also try `box.slot = 3` in place of the first assignment and assertion. Both variants incorrectly reject `box.slot ?? 7` with `E-OPT-6`. Printing the absent field gives `undefined` on Bun and Node, 0 on native. Without the prior proof, or with a direct or whole-record replacement, the fallback yields 7 and 5, and printing the absent field gives `none`. Preserve the same results for the batch.
