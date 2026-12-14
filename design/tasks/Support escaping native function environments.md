---
status: backlog
priority: Non classée
area: Closures
tags:
  - native
  - reactivity
  - concurrency
  - closures
---

# Support escaping native function environments

**Natively, a function value that outlives its function cannot keep a `derived` value of that function (task 40, 2026-12-02).**
Its observer is scope-owned since native-scope-frees-reactive; an escaping environment must keep both the observer and the storage it reads alive. A function value that escapes (`function make = (): Reader => { state name = "hello"; derived text = "{name}!"; () => text }`) is refused by the LLVM backend ("a function value that keeps a `derived` value of a function is not supported by the native backend yet"); Bun prints `hello!`. The same for a detached `start do` reading one ("a detached task that reads a `derived` value of its function"). Borrowed callbacks and local functions read it (`derived-arguments.fa`). The fix is an observer whose environment holds copies or is kept by the function value.

[Escaping functions and stored tasks](../todo.md#Escaping%20functions%20and%20stored%20tasks)
