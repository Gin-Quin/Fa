---
status: todo
priority: P1
milestone: alpha
area: Native
tags: [native, unions, records, references, calls]
---

# Lend record fields entering a union to native calls

[Pass a record view to a synchronous helper](../reviews/repros/alpha-projections/lend-field.fa). Both checker paths at `8cf0cddbc` accept it. Native O0 and O3 report an unsupported store into a union at the call. Direct observation of this exact member works. Bun and Node print `{ slot = { before = 9, public = 3 } }`.

Honor the checked representation and [borrowing rules](../../documentation/advanced/reference-checking.md) for the call. Test an exact record member and a narrower member exposing only `public`, either member order, legal writes, returning a reference and an error path. Retain the original owner through the call and destroy it exactly once. Compare [storing a copy](Convert%20fields%20entering%20a%20union%20during%20native%20record%20projection.md).
