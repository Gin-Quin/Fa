---
status: backlog
priority: Non classée
area: Performance
tags:
  - closures
  - ownership
  - interpreter
  - performance
---

# Compute copying local function reach once

**The reach of a copying local function is computed twice (comptime-closures-map, 2026-12-06).**
Compile time (`comptime/lower.rs`, a per-session cache in `comptime/mod.rs`) and the LLVM backend each work out which escaping local functions a function reaches, directly or through other local functions. Design rule 2: the analyzer should publish this fact once (with the closure-escape facts) and both engines read it; the alias case above belongs to the same fact.

[Calls, callbacks and generic lifetimes](../todo.md#Calls,%20callbacks%20and%20generic%20lifetimes)
