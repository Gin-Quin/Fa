---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - checks
  - types
  - strings
  - reactivity
---

# Distinguish literal string keys in REA003

**`REA003` doesn't tell two literal string keys apart (false refusal, sound; found by the review of created-element-notifies, 2026-12-11).**
A `watch` block that reads `counts["k"]` and writes `counts["j"] = 0` is `REA003` on the trunk, and one that calls `counts.getOrInsert("j", 0)` since created-element-notifies: `literal_index` (`check/reactivity.rs`) knows integer literals only, so a string key is `SStep::Index(None)`, which overlaps every entry. A literal string key compared by its text would accept both. Programs: `design/reviews/repros/created-element-notifies/review-1/rea003-assign-other-key.fa`, `design/reviews/repros/created-element-notifies/review-1/rea003-getorinsert-other-key.fa` (`-- refused: REA003`).

[Reactive reads and subscriptions](../todo.md#Reactive%20reads%20and%20subscriptions)
