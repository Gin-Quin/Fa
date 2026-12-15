---
status: blocked
priority: P1
milestone: alpha
area: Types
tags: [types, references, effects, optionals, checks]
depends-on: ["[[Keep possible absence when assigning a generic value]]"]
---

# Validate captured narrowings at invocation

[Call a local function while the optional slot is still present](../reviews/repros/alpha-projections/capture-present.fa). At `8cf0cddbc` both checker paths give `E-OPT-1` on the captured read. A lambda gives 3 on all six JavaScript runs and both native levels. Both forms must give 3.

[Clear a narrower slot between declaring and invoking the function](../reviews/repros/alpha-projections/capture-after-clear.fa). Both checker paths allow the call. JavaScript gives 3 and both native levels give 0. Require `E-OPT-1`. Recheck the slot in the function and return 7 if absent. Keep the equivalent lambda, a forwarded callback, repeat calls and writes in later arguments covered.

Recheck the [presence proof](Keep%20possible%20absence%20when%20assigning%20a%20generic%20value.md) at every invocation of a borrowing function. Preserve the existing capture rules for copies. Compare the exact and [inferred narrower](Preserve%20optional%20fields%20when%20inferring%20a%20narrower%20reference.md) declarations before enabling new reads.
