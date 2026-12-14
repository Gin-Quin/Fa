---
status: backlog
priority: Non classée
area: Tasks
tags:
  - javascript
  - concurrency
  - tasks
---

# Escape reserved filenames in asynchronous JavaScript

**A file name reserved in JavaScript can break an asynchronous export.**
`design/reviews/repros/safety4-before/default.fa` passes `fa check` and prints `called` natively. The JavaScript adapter for the exported suspending function declares `const default`, which is invalid syntax. Give the local binding a legal name.

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)
