---
status: backlog
priority: Non classée
milestone: next
area: JavaScript
tags:
  - javascript
  - concurrency
---

# Remove unused detached start temporaries

**Unused detached-start temporary.** A detached optional start emits `let $t1; … $t1 = faDetach(…)` with `$t1` never read; emit the guarded statement without a binding. Repro `design/reviews/repros/js-followups-2/optional-start-detached-temporary.fa` (golden `optional-start.js`).
