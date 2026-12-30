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
