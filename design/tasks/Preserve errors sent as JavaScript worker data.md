---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, workers, errors]
depends-on: ["[[Preserve deeply nested JavaScript worker values]]"]
---

# Preserve errors sent as JavaScript worker data

An [error as an ordinary value](../../documentation/values/errors.md#the-error-type) must keep its declaration and data in each direction across a worker boundary. At `1a904fba1` the [caller](../reviews/repros/alpha-transport/errors/application/main.fa) prints `Problem.Bad { data = 1 }` locally. On Bun, [passing and returning](../reviews/repros/alpha-transport/errors/application/Reader.worker.fa) an error prints `[object Object]` twice. Native prints the qualified error all three times.

Preserve error identities when declarations have the same name or payload, handle nested data and avoid confusing projected plain records with errors. Check errors in arguments, inside results and on the thrown path.
