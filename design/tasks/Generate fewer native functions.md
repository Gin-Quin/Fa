---
status: backlog
priority: Non classée
milestone: beta
area: Compiler
tags: [native, performance, generics, compiler]
ids: []
depends-on: ["[[Generate native units independently]]"]
---

# Generate fewer native functions

A generic function has one native function for each list of type arguments. A project of 122,000 lines of generic code gives LLVM 56,081 functions and 4.5 million lines, and `llc` is the longest stage of its development build.

[Shorter text does not help](../journal.md#clean-builds-in-parts): the time follows the number of functions and what they do. Instances that execute the same instructions could share one function.

## Acceptance

- Two instances of the same layout, whose code is the same, are generated once.
- The search for equal instances costs less than the generation that it saves, on ordinary code too.
- Stops, tests and the addresses of functions do not change.
