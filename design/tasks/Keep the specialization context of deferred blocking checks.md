---
status: todo
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, generics, concurrency, diagnostics]
---

# Keep the specialization context of deferred blocking checks

[This package](../reviews/repros/alpha-keys/blocking/application/main.fa) defines a same-file helper that calls `sleep`. Its only caller is inside an unapplied key loop. Both pipelines on `1a904fba1` report a raw `CONC010` at the helper call on wasm. The same happens for an empty set and a discarded application. A live application also lacks the required `TF011` wrapper at this site.

Keep the concrete key, call chain and application when delayed blocking requirements settle. Do not publish requirements from an inactive iteration. Preserve actual target dependencies and call-site diagnostics. Compare with direct primitive and imported calls, including a real use after a quiet one.
