---
status: backlog
priority: Non classée
area: Tasks
tags:
  - javascript
  - concurrency
  - ownership
  - tasks
---

# Align fatal stops in synchronous JavaScript scripts

**A fatal stop in a synchronous standalone script runs JavaScript cleanup.**
In `design/reviews/repros/safety4-before/fatal-sync.foreign.fa` the assertion ends the program with 101. Bun unwinds through the script's `finally` and prints `drop open` after `entry open`. Native stops immediately.

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)
