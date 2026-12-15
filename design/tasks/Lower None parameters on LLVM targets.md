---
status: todo
priority: P2
milestone: alpha
area: Native
tags: [native, codegen, optionals, generics]
---

# Lower None parameters on LLVM targets

Build [this package](../reviews/repros/alpha-projections/none-parameter/package.fa) for native O0 and O3. [The caller](../reviews/repros/alpha-projections/none-parameter/application/main.fa) prints 5 while evaluating the middle argument and then 7 from [the subtraction](../reviews/repros/alpha-projections/none-parameter/library/probe.fa). At `70d392588` both checker paths accept it and Bun and Node print those lines. Native rejects the parameter at `library/probe.fa:1:32`. The same failure occurs in a local function and for a generic function specialized with `None`. Even an unused parameter passed the literal `none` is refused.

Preserve argument positions and evaluate every supplied argument exactly once in order, including ones with no payload. Check local and imported calls, the direct and specialized signatures, and the same calls with `Integer?` and `Integer` parameters. Keep the existing behavior for valid optionals. [Blocks producing only none](Lower%20none-only%20blocks%20on%20LLVM%20targets.md) concern a separate result type.
