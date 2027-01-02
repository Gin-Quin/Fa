---
status: backlog
priority: P4
milestone: next
area: Library
tags: [library, numbers]
ids: []
depends-on: []
---

# Read the bits of a float

A program can't write a `Float` in a binary file or in a digest without going through its text. The compiler in Fa computes the 64 bits with divisions by powers of two, in [its own function](../../compiler/packages/foundation/library/).

Add the two conversions between a `Float` and the 64 bits of its representation, and the same for `Float32`. JavaScript has them with `DataView`, and every other target has an instruction.

## Acceptance

- A float goes to its bits and back without any change, with the two zeros, the infinities and the smallest numbers. All the values that are not a number give the same bits on every engine.
