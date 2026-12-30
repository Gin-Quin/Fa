---
status: backlog
priority: P3
milestone: beta
area: Compiler
tags: [compiler, javascript, performance]
ids: []
---

# Leave out the functions that a JavaScript program never calls

The JavaScript output holds every function of the program and of the library files that it uses. A small program with one relation gets the 60 functions of the [relations](../../packages/std/library/relations.fa), about 15 kB. Native code already leaves out what nothing calls.

Emit only what the entry and the exported functions reach, for a page first.
