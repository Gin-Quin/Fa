---
status: backlog
priority: Non classée
area: JavaScript
tags:
  - javascript
  - concurrency
---

# Remove unused detached start temporaries

**Unused detached-start temporary.** A detached optional start emits `let $t1; … $t1 = faDetach(…)` with `$t1` never read; emit the guarded statement without a binding. Repro `design/reviews/repros/js-followups-2/optional-start-detached-temporary.fa` (golden `optional-start.js`).

[Exact Node/web ratchets and JavaScript follow-ups](../todo.md#Exact%20Node/web%20ratchets%20and%20JavaScript%20follow-ups)
