---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, checks, flow, effects, optionals]
---

# Invalidate changed field facts after a batch update

[Prove a field present, then replace it with an absent value](../reviews/repros/alpha-projections/batch-field.fa) using `box .= { slot = replacement }`. Both checker paths at `70d392588` still assume presence. The program prints `NaN` on Bun and Node, 1 on native O0 and O3. Assigning the field directly or replacing the whole record correctly produces `E-OPT-1` on `n` at line 9.

Keep the test of the new value reachable. Repeat for two fields in one update and for [a generic optional field](Keep%20possible%20absence%20when%20assigning%20a%20generic%20value.md). If the absent branch returns 7 instead of assigning `none`, the program must print 7. Updating only a different field must preserve the evidence for the unchanged slot and the program must print 42. Check nested fields, aliases, earlier proofs and updates in loops.
