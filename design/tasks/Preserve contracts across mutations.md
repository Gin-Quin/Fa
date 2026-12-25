---
status: done
priority: P2
milestone: alpha
area: Checker
tags: [checker, level-3, contracts, effects]
ids: []
depends-on:
  - "[[Check mutation and invalidation effects]]"
---

# Preserve contracts across mutations

## Acceptance

- Follow [a mutation through a call](../contracts.md#a-mutation-step-by-step). Capture `old` after binding arguments and defaults. Apply `new` guarantees on successful return.
- Keep facts about unaffected paths. Test writes through aliases, failing calls and joins. A new value guarantee cannot revive an invalidated reference.

## Result

`old` and `new` select the [entry or the exit](../checker.md#contracts-over-changes) of a call. They exist only in the proof.

- The [stock](../../conformance/level-3/contracts/stock.fa) keeps its known count through an alias and a stored function. The field that does not change keeps its facts.
- A [failing call](../../conformance/level-3/contracts/joins.fa) applies its changes and proves nothing. A guarantee about a new value [does not revive a reference](../../packages/checker/tests/cases/contracts/failed-mutation.fa).
- [Lengths](../../conformance/level-3/contracts/length.fa), [paths](../../conformance/level-3/contracts/paths.fa), [defaults](../../conformance/level-3/contracts/default.fa) and [partial applications](../../conformance/level-3/contracts/partial.fa) follow the same rule.
