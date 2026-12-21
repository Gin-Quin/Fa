---
status: todo
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-1, arrays, patterns, facts]
ids: []
depends-on: ["[[Decide the scope of is in]]"]
---

# Check membership in arrays

## Acceptance

- Check `is in` and `is not in` for literals and stored arrays with a single evaluation of both operands. Compare with `==`, including NaN.
- Test narrowing by a literal list, a saved condition and a subsequent assignment.
