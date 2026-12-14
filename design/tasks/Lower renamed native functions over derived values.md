---
status: backlog
priority: Non classée
area: Closures
tags:
  - native
  - reactivity
  - codegen
  - closures
---

# Lower renamed native functions over derived values

**Natively, a renamed local function over a `derived` value is refused (closure escape, found by the landing review, 2026-12-02; the lead's decision).**
`function read = (): Integer => double; function alias = read; console.log(alias())` in a function: `function alias = read` is not a direct use, so `read` copies (closed forms), and a copying function can't keep a `derived` value natively ([escaping native functions](Support%20escaping%20native%20function%20environments.md)). `main` accepted it and printed `20`. JavaScript reads the derived value live (`count = 15` after the rename prints `30 30`), so a native snapshot of its value would be wrong. Options: own the observer in the copied environment, or add back the closed form "a local alias only called" (precision on demand). Programs: `design/reviews/repros/closure-escape-landing/review-1/derived-rename.fa`, `design/reviews/repros/closure-escape-landing/derived-rename-live.fa`.

[Escaping functions and stored tasks](../todo.md#Escaping%20functions%20and%20stored%20tasks)
