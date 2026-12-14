---
status: backlog
priority: Non classée
milestone: alpha
area: Tasks
tags:
  - ownership
  - calls
  - types
  - tasks
  - concurrency
  - javascript
---

# Align destruction of temporary owners after field access

Settle how the statement lifetime of a temporary owner applies when only one field is read. Check the destruction order of the remaining fields before and after a call or an `await`.

**A resource field read out of a temporary for a call leaves its sibling alive longer on JavaScript.**
`consume(hold(1).resource)` borrows the field. Bun prints `consume 1`, `drop 1`, `drop 2`. Native prints `drop 2`, `consume 1`, `drop 1`. Both destroy the selected field after the call. See `design/reviews/repros/js-detached-leftovers/field-of-temporary.foreign.fa`.
Nested fields also differ in sibling drop order. For `outer(4).pair.left` Bun destroys 5 then 6 while native destroys 6 then 5. See `design/reviews/repros/alpha-js/nested-fields.foreign.fa`. The same difference occurs for `chain(60).next?.item.value` in `design/reviews/repros/native-moves-leftovers/review-1/edges.foreign.fa`. Native drops 60 before printing the field and JavaScript drops 61 then 60 after printing it.

**A temporary holder whose task is awaited in the same statement is destroyed at different times on JavaScript and natively.**
`await Holder { resource = Resource { value = 7 }, task = start noisy(7) }.task`: natively the holder is destroyed when its task is read out, before the `await` (`drop 7`, then `computed 7`); on JavaScript at the end of the statement (`temporary_access`, `generate/resources.rs`: `computed 7`, then `drop 7`). Which one the documentation means (a temporary lives to the end of its statement) is to settle first. `design/reviews/repros/js-task-beside-resource/temporary-holder-await.foreign.fa`.
