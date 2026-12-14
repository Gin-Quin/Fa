---
status: backlog
priority: Non classée
milestone: beta
area: Reactivity
tags:
  - types
  - reactivity
---

# Allow writes to unrelated fields during derived loops

Conservative rejection (lower priority) — during a loop over a `derived` value, a write of a part of a root it reads that it doesn't read (`box.label` while it reads `box.items`, derived-loop-change compares roots; `design/reviews/repros/derived-loop-change/review-1/state-field-other.fa`).
