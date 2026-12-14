---
status: backlog
priority: Non classée
area: Tasks
tags:
  - concurrency
  - checks
  - calls
  - tasks
  - recursion
---

# Check recursive task arguments against actual escapes

**A recursive function given a task over a local is `CONC018` even when it only awaits it (false refusal, sound; task-kept-parameter, 2026-12-11).**
A function that gives its task parameter to itself, or to a function of its cycle, keeps it while that function is still being walked (`keeping_arguments` reads `walking_functions`): a recursive drain given `start upload(local)` is refused. The closures' deferral (`recursive_arguments`, resolved when the cycle's walk ends) would make it precise; only when a program needs it.

[Task ownership and requirements](../todo.md#Task%20ownership%20and%20requirements)
