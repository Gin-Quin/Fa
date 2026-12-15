---
status: blocked
priority: P1
milestone: alpha
area: Types
tags: [types, references, effects, parameters, defaults]
depends-on: ["[[Preserve write restrictions on returned references]]"]
---

# Check dependent writes covered by the owner

[Call a writer with a constrained element and its array](../reviews/repros/alpha-projections/covered-write.fa). Both checker paths at `8cf0cddbc` accept the call. The declaration covers the write through the array, but the supplied dependent reference requires `STR007`.

Check writes through the dependent parameter even when its effect is covered by the owner. Include a bounded field requiring `STR004`, omitted and explicit arguments and a returned element. Keep a plain writable element valid. A read through a restricted argument must not acquire the writer's obligations for unrelated fields.
