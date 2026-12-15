---
status: blocked
priority: P1
milestone: alpha
area: Types
tags: [types, references, effects, callbacks, incremental]
depends-on: ["[[Check dependent writes covered by the owner]]"]
---

# Check writes through callback reference results

[Supply a callback returning an element through a readonly view](../reviews/repros/alpha-projections/callback-result.fa). Both checker paths accept the write at `8cf0cddbc`. Require `STR007`. Returning `xs[0]` directly from the callback permits the write and prints 1.

Retain the selected callback's restrictions when its result supplies a write or a further return. Check stored functions, branches selecting different callbacks and an imported wrapper. Keep valid reads and direct writable paths. Compare a fresh check with an edit and undo that change the callback's return path alone.
