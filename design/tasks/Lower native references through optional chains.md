---
status: backlog
priority: Non classée
area: Effects
tags:
  - native
  - types
  - references
  - effects
---

# Lower native references through optional chains

**Native cannot lower a reference to a field reached through `?.`.**
`use a = holder.maybe?.value.other` passes checking. Native refuses this alias and Bun reads the new field after `holder.maybe?.set(…)`. The field stays valid under [the owning-edge rule](../../documentation/advanced/reference-checking.md#mutations). The method mutates a `Box` and both field steps below it are inline. A reference to an array item, or the same field reference across replacement of the optional itself, gets `REF001` ([analyzer case](../../packages/analyzer/tests/cases/references/optional-ownership.fa)). Program: `design/reviews/repros/effects-callee-mapping/review-1/a06-optional-chain-reference-run.fa`.

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
