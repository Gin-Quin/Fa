---
status: backlog
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, native, unions, tasks]
---

# Release temporary task records passed to native union parameters

At `af7830955`, `design/reviews/repros/alpha-record-test/temporary.fa` prints `true`, then the native leak check reports two blocks at both -O0 and -O3. A temporary record holds a live task array and goes directly to a borrowing union parameter. A local owner typed as the union has a clean exit.

Release the temporary and cancel its tasks exactly once at the statement boundary. Check the same case with an array alternative and a recursive child on native, wasm and native-freestanding.
