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

[Save the result of an awaited call](../reviews/repros/alpha-projections/snapshot-awaited.fa) through such a type. Both checks accept it at `8cf0cddbc`. After the owner changes, JavaScript prints `5 5` and native prints `3 5`. [Return the result as data](../reviews/repros/alpha-projections/snapshot-async-return.fa) and change it later. JavaScript gives `9 9` and native gives `3 9`. Refuse the invalid async reference signature in both programs, even if the caller explicitly copies the result. Keep a direct synchronous reference call valid.
