---
status: backlog
priority: Non classée
area: Tasks
tags:
  - concurrency
  - ownership
  - javascript
  - tasks
---

# Align temporary holder destruction across await

**A temporary holder whose task is awaited in the same statement is destroyed at different times on JavaScript and natively.**
`await Holder { resource = Resource { value = 7 }, task = start noisy(7) }.task`: natively the holder is destroyed when its task is read out, before the `await` (`drop 7`, then `computed 7`); on JavaScript at the end of the statement (`temporary_access`, `generate/resources.rs`: `computed 7`, then `drop 7`). Which one the documentation means (a temporary lives to the end of its statement) is to settle first. `design/reviews/repros/js-task-beside-resource/temporary-holder-await.foreign.fa`.

[Detached calls and argument lifetime](../todo.md#Detached%20calls%20and%20argument%20lifetime)
