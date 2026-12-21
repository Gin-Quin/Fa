---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, enumerations, patterns]
ids: []
---

# Enumerate and parse enumeration members

## Acceptance

Check member types and the declaration order of `members`, including pinned values. Cover printing, exact name matching and `ParseError`.

## Result

`58ba644fc` · `68fb8ab8e`

[Member types](../../conformance/level-1/enumerations/) select a subset of a declaration. A union keeps that declaration through narrowing, conversion and lowering. `members` lists members in declaration order. `parse` matches names exactly and can throw `ParseError`.
