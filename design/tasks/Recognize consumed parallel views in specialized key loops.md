---
status: todo
priority: P2
milestone: alpha
area: Analyzer
tags: [analyzer, generics, concurrency, diagnostics]
---

# Recognize consumed parallel views in specialized key loops

[The parallel view](../reviews/repros/alpha-keys/consumed.fa) is immediately consumed by `sum()`. Native compilation on `1a904fba1` nevertheless reports the unused-view form of `CONC001`. The same expression outside the key loop works.

Check consumption on the concrete body and preserve real unused-view errors. Exercise several consumers, repeated applications, closures and an empty key set. Native should print 1 and 3. Preserve the independent target availability diagnostic on wasm.
