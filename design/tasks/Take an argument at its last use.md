---
status: backlog
priority: P3
milestone: beta
area: Compiler
tags: [compiler, ownership, performance]
ids: []
depends-on: []
---

# Take an argument at its last use

A parameter borrows, so a function that stores what it receives writes `copy item`. `Channel.send(item)` then copies an array that the caller never uses again.

When a function only copies a parameter to store it, the caller could give the value itself at its last use, and the copy would disappear. The function needs two versions, or a parameter that says who owns the value. Measure first how often a program meets this outside the library.

The compiler written in Fa met it in three forms (31 December 2026):

- **A record with one other field.** The copy happens even when the caller gives a value that nobody else reads:

  ```fa
  type Called = { name: String, parameters: Array<String>, test: String? = none }
  function unless = (called: Called, test: String): Called => Called { ...called, test } -- error: MEM004
  ```

- **A context built from its input.** The checker copies the syntax tree that the driver has just parsed for it: see [[Keep a borrowed value in an object]].
- **A function that gives back part of its argument**, such as the program that a check accepts. The caller now takes the parts itself.
