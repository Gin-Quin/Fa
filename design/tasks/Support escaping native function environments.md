---
status: backlog
priority: Non classée
milestone: beta
area: Closures
tags:
  - native
  - reactivity
  - concurrency
  - closures
  - codegen
---

# Support escaping native function environments

**Natively, a function value that outlives its function cannot keep a `derived` value of that function (task 40, 2026-12-02).**
Its observer is scope-owned since native-scope-frees-reactive; an escaping environment must keep both the observer and the storage it reads alive. A function value that escapes (`function make = (): Reader => { state name = "hello"; derived text = "{name}!"; () => text }`) is refused by the LLVM backend ("a function value that keeps a `derived` value of a function is not supported by the native backend yet"); Bun prints `hello!`. The same for a detached `start do` reading one ("a detached task that reads a `derived` value of its function"). Borrowed callbacks and local functions read it (`derived-arguments.fa`). The fix is an observer whose environment holds copies or is kept by the function value.

**Natively, a renamed local function over a `derived` value is refused (closure escape, found by the landing review, 2026-12-02; the lead's decision).**
`function read = (): Integer => double; function alias = read; console.log(alias())` in a function: `function alias = read` is not a direct use, so `read` copies (closed forms), and a copying function can't keep a `derived` value natively. `main` accepted it and printed `20`. JavaScript reads the derived value live (`count = 15` after the rename prints `30 30`), so a native snapshot of its value would be wrong. Options: own the observer in the copied environment, or add back the closed form "a local alias only called" (precision on demand). Programs: `design/reviews/repros/closure-escape-landing/review-1/derived-rename.fa`, `design/reviews/repros/closure-escape-landing/derived-rename-live.fa`.
