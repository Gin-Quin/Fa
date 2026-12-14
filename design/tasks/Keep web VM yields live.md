---
status: backlog
priority: Non classée
area: JavaScript
tags:
  - javascript
  - concurrency
---

# Keep web VM yields live

**Web VM yield liveness.** Repeated `Task.yield()` uses MessageChannel ports that keep the Node web sandbox alive after main finishes. Give those host ports a correct lifecycle without losing pending messages; repro: `design/reviews/repros/inline-array/web-yield-liveness.fa`. Browser scheduling semantics remain unchanged.

[Exact Node/web ratchets and JavaScript follow-ups](../todo.md#Exact%20Node/web%20ratchets%20and%20JavaScript%20follow-ups)
