---
status: done
priority: P2
milestone: alpha
area: Documentation
tags: [documentation, level-1, contracts, checker, website]
ids: []
---

# Reconcile the contracts documentation with the checker

Review the 21 December draft of `design/contracts.md` and `documentation/functions/contracts.md` with the related language pages, site navigation and highlighting. Compare the proposal with [the implemented rules](../checker.md#6-facts-and-contracts).

## Acceptance

- Separate working single-file examples from planned cross-file predicates, higher-order contracts and effects. Verify the `isPosition` example and the missing upper bound diagnostic.
- Preserve both draft files with their links. Check `fa-parser`, the site checks, snippets, articles and static build before publishing the changes in the repository.

## Result

`3bd8acbf0` · `379ae2644`

Seven [single-file examples](../../documentation/functions/contracts.md) pass `fa check`. Four examples need modules, function values or effects. The [lowered example](../../packages/lowering/tests/programs/position.ir) calls the predicate once. The missing upper bound is reported in the caller’s terms, including with named arguments. Parser, snippet, article, type and site build checks pass.
