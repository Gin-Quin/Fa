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

Check a worker that changes an error field and immediately prints it. The sender must retain the old field and the receiver must display the new one, including when only the sender constructed the original error. Check the reverse direction, two declarations with the same name, scalar variants, nested errors in a thrown payload and state restored after restart. Passing an unused chain of 20,000 nested errors or catching it without printing must not format its ancestors eagerly or overflow. Keep typed display when the receiving side lacks the declaration. Preserve the existing direct path for plain scalar messages.

A worker program may have both a used module and an unrelated one that generate the same error class. Preserve the required formatters without loading unrelated application modules or changing initialization order. Check an enum field and a `Float32` field, duplicate providers, cycles and hot updates. Include a program with no workers.
