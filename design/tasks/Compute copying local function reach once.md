---
status: backlog
priority: Non classée
milestone: alpha
area: Performance
tags:
  - closures
  - ownership
  - interpreter
  - performance
  - codegen
  - calls
---

# Compute copying local function reach once

**The reach of a copying local function is computed twice (comptime-closures-map, 2026-12-06).**
Compile time (`comptime/lower.rs`, a per-session cache in `comptime/mod.rs`) and the LLVM backend each work out which escaping local functions a function reaches, directly or through other local functions. Design rule 2: the analyzer should publish this fact once (with the closure-escape facts) and both engines read it. Include aliases in the same fact.

**At compile time, a helper calling an alias of a copying local function reads its captures at the call.**
`mutable count = 10; function read = () => count; function alias = read; function helper = () => alias(); count = 20; helper() + alias()` gives `30` through `static result = @run()`, every runtime engine `20`. `reached_closures` (`comptime/lower.rs`) follows only declarations with their own `FnInfo`; native follows aliases (`aliased_function`, `lower/closures.rs`): follow them there too, keeping the original closure (`design/reviews/repros/comptime-closures-map/review-1/alias.fa`).
