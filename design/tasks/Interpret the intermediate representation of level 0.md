---
status: done
priority: P1
milestone: alpha
area: Compiler
depends-on: ["[[Define the intermediate representation of level 0]]"]
tags: [compiler, interpreter, tests]
---

# Interpret the intermediate representation of level 0

Create `fa-interpreter`: it runs a program of the [intermediate representation](../intermediate-representation.md) and gives its output and its exit status. It is the reference for the other engines.
