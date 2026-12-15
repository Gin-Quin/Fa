---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, calls, workers, ownership]
---

# Evaluate the JavaScript pool receiver before the work argument

[Make the pool and choose its work](../reviews/repros/alpha-workers/submit/receiver.fa). On `5fff5e1ba` and `3153a5fa9` Bun and Node print `argument`, `receiver`, 42. Native at both optimization levels prints `receiver`, `argument`, 42. If the argument exits early, JavaScript can skip the receiver altogether.

Evaluate the [receiver and arguments](../resolved-forms.md) once in written order even when evaluating the work emits statements, suspends, propagates an error or exits early. Keep the receiver live until the call or exit. Check temporary and stored receivers, evaluation and destruction order and a full queue. The [first direct call batch](Evaluate%20direct%20calls%20in%20written%20order.md) covers synchronous direct calls.
