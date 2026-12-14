---
status: backlog
priority: Non classée
area: Closures
tags:
  - javascript
  - calls
  - types
  - closures
---

# Keep local type methods out of JavaScript exports

**JavaScript: a local type with a method in an exported function exports an undeclared name.** The generated module says `export { get as Holder$get, choose }` without declaring `get`, so `fa run` fails on base and head alike. Program: `design/reviews/repros/closure-escape-3/review-3/baseline/nested-type-module/main.fa`.

[Escaping functions and stored tasks](../todo.md#Escaping%20functions%20and%20stored%20tasks)
