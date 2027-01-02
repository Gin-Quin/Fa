---
status: backlog
priority: P4
milestone: next
area: Language
tags: [language, numbers, facts]
ids: []
depends-on: []
---

# Know the range of a masked integer

The result of a mask or of a shift has the type of its receiver, without any range:

```fa
function low = (value: UInt64): Byte => Byte(value.bitAnd(255)) -- error: E-ERR-3
function high = (value: UInt32): Byte => Byte(value.shiftRight(24)) -- error: E-ERR-3
```

Each conversion needs a `catch` that never runs, or `%% 256`, whose range the compiler does know. Code that writes bytes, colors or digests meets it all the time.

## Acceptance

- `bitAnd` with a positive constant gives `0..=constant`, and a shift to the right of an unsigned number by a constant gives its exact range.
