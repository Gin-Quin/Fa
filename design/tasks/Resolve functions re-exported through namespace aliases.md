---
status: todo
priority: P1
milestone: alpha
area: Modules
tags: [modules, functions, javascript, native, tests]
---

# Resolve functions re-exported through namespace aliases

[Call a function through a namespace member](../reviews/repros/alpha-defaults/cross-factory-reexport/) declared with `use make = make`. Both analysis modes accept the program. Bun references an undeclared `api$make`, and native reports an unsupported foreign name at the call. Both generators must follow the alias to the defining function. Require `init` then `{ item = 37 }`.

The [explicit-field variant](../reviews/repros/alpha-defaults/cross-factory-reexport-given/) fails the same way and should print only `{ item = 42 }`. Compare [function declaration aliases](Resolve%20imported%20function%20declaration%20aliases%20at%20calls.md).
