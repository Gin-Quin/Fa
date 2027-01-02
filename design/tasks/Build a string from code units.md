---
status: backlog
priority: P4
milestone: next
area: Library
tags: [library, strings]
ids: []
depends-on: []
---

# Build a string from code units

[`codeUnitAt`](../../documentation/values/strings.md) gives the number of a code unit, and nothing goes the other way. A lexer, a decoder or a generator of names that computes a character goes through bytes, `String.fromUtf8(Bytes.from([…]))`, or through a table of all the characters that it needs.

## To decide

`String.fromCodeUnits(units: Array<UInt16>)` is the reverse of `codeUnitAt`. A function on whole characters (`fromCodePoint` in JavaScript) is better for most programs, but it fails for the numbers of half a pair.

## Acceptance

- The result of `codeUnitAt` on each position of a string, given back, is the same string, with lone halves too.
