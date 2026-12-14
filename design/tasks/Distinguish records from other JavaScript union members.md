---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, unions, runtime, ownership]
depends-on: ["[[Preserve Range across JavaScript worker messages]]"]
---

# Distinguish records from other JavaScript union members

For [a record beside Range](../reviews/repros/alpha-drops/range.fa), Bun at `1a904fba1` prints `true true` twice. Native prints `false true` then `true false`. Object fields like `start` are insufficient to tell an ordinary record from a range. A recursive record with `length` can similarly be confused with an array.

Require a single matching alternative in type tests, pattern selection and cleanup. Unfold recursive alternatives consistently and respect runtime kinds before checking fields. Exercise nonempty task collections alongside values that superficially have the same properties. Preserve ordinary structural discrimination, including literal fields.

A worker can receive a range beside an ordinary record. Structured cloning loses the range prototype. Changing the test to require that prototype on its own changes the correct positive case to a failure. Resolve transport before landing the classifier.
