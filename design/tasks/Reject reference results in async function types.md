---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, references, concurrency, checks]
---

# Reject reference results in async function types

[Assign a synchronous function to an async type that returns a reference](../reviews/repros/alpha-collection/async-reference-signature.fa). Both package checks at `8cf0cddbc` accept the type, with an ordinary call, an awaited call, a named start and an immediately awaited start. An async declaration with the same result gets `REF008`.

[Reference results must be synchronous](../../documentation/advanced/owned-references.md#returning-a-reference). Check the signature itself, including aliases, parameter types, imports and nested function types. Preserve valid synchronous references, async data results and conversion of a synchronous data function to an async one. Keep `CONC015` for awaiting a synchronous call directly. Check fresh analysis, edits and undo.
