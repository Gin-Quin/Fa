---
status: blocked
priority: P1
milestone: alpha
area: Native
depends-on: ["[[Observe borrowed native records through their checked type]]", "[[Respect when binding write restrictions through aliases]]"]
tags: [native, optionals, patterns, records]
---

# Destructure record payloads in native optional patterns

[Destructure a present record in a pattern](../reviews/repros/alpha-projections/structural-destruct.fa). Both package checks at `8cf0cddbc` pass. Bun and Node print 3 then 7. Both native levels refuse the `as` pattern even with the exact declared type.

Support [pattern bindings](../../documentation/control-flow/conditionals.md#when) on the selected payload. Check a field binding with and without renaming, a named binding of the whole record, and absence. Repeat through a narrower alias, preserving the checked view and the original owner.

[Read a matched record after changing its owner](../reviews/repros/alpha-projections/arm-live.fa). Native O0 and O3 print the original 3 through the name, while Bun and Node see the new 5. Preserve live record bindings and previously loaded scalars in both arm orders. Check both kinds against [the effective view](Observe%20borrowed%20native%20records%20through%20their%20checked%20type.md) and preserve [write restrictions](Respect%20when%20binding%20write%20restrictions%20through%20aliases.md).

[Save a matched field before a write through the owner](../reviews/repros/alpha-projections/arm-snapshot.fa). The stored value must remain 5, the live binding must read 7 and the owner must still contain 7 on return. At `334baa0ee` native O0 and O3 print `5 5` then `7`, even with an explicit copy of the saved value. Reading the owner directly gives `5 7` then `7`. Check the live name also on wasm and freestanding. Keep the [copy decision](Align%20copy%20semantics%20for%20mutating%20parameter%20aliases.md) independent of how the live binding is implemented.
