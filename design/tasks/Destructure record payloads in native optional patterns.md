---
status: todo
priority: P1
milestone: alpha
area: Native
tags: [native, optionals, patterns, records]
---

# Destructure record payloads in native optional patterns

[Destructure a present record in a pattern](../reviews/repros/alpha-projections/structural-destruct.fa). Both package checks at `8cf0cddbc` pass. Bun and Node print 3 then 7. Both native levels refuse the `as` pattern even with the exact declared type.

Support [pattern bindings](../../documentation/control-flow/conditionals.md#when) on the selected payload. Check a field binding with and without renaming, a named binding of the whole record, and absence. Repeat through a narrower alias, preserving the checked view and the original owner.
