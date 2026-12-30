---
status: backlog
priority: P3
milestone: beta
area: Compiler
tags: [compiler, javascript, numbers, performance]
ids: []
---

# Compute the bits of an Integer without BigInt

In JavaScript, `bitXor` and the other bit operations of an `Integer` convert both numbers to `BigInt` and back. A program that sums a tree of 4 million nodes eight times takes 4.9 seconds on Bun with one `bitXor` for each visit, and 2.3 seconds with an addition instead.

Split each number into two parts of 32 bits, or use the 32-bit operators when the intervals allow it.
