---
status: done
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-1, strings, loops, checker, lowering]
ids: ["22b"]
depends-on: ["[[Integrate UTF-16 strings in the IR and engines]]", "[[Define Error and the built-in error types]]", "[[Integrate numeric constants and float methods]]"]
---

# Check string indexing and iteration

Expose [string indexing](../../documentation/values/strings.md#indexing), `length`, `codeUnitAt` and [iteration](../../documentation/values/strings.md#iterating-over-a-string) on the UTF-16 operations.

## Acceptance

- Index by code unit, including negative indices. Exercise a proven access, a missing element via `get` and a runtime `IndexError`.
- Iterate by code point and report the code unit index. In `A😀B`, the three iterations start at 0, 1 and 3. Check both engines.

## Result

`744935e39` · `c41c04eca`

Reads and `get` use signed UTF-16 indices. Iteration over `A😀B` visits three code points at positions 0, 1 and 3.
