---
status: blocked
depends-on: ["[[Check writes through narrower structural references]]", "[[Align copy semantics for mutating parameter aliases]]"]
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, calls, parameters, references, ownership, modules]
---

# Borrow JavaScript object references returned by parameter defaults

[Write through a reference returned by a function](../reviews/repros/alpha-bindings/reference-default/application/main.fa). Its [default calls another function](../reviews/repros/alpha-bindings/reference-default/library/options.fa) which adds an object to the pool. At `8cf0cddbc` both checker paths pass. Bun and Node print 9 then 7. Native O0 and O3 print 9 then 5. The same issue occurs with an optional reference. Writing the addition directly in the default preserves the update.

The [reference](../../documentation/advanced/reference-checking.md) supplied by a default still designates the entry. Preserve its identity through forwarding, repeated reads and writes. Check ordinary and optional references, absent and supplied inputs, a trailing omission and a named argument after an omission. Confirm that the pool remains the sole owner and that owned defaults still receive their cleanup.

[Save the result before updating it](../reviews/repros/alpha-bindings/saved-result/application/main.fa). The [function](../reviews/repros/alpha-bindings/saved-result/library/options.fa) prints 9. Next, print the saved number and the current entry. At `8cf0cddbc` Bun, Node and both web formats print 5 then 7, while native O0 and O3 print the required 7 then 5. Updating the owner directly already preserves the saved 7 in all six tested runs. Repeat after binding a second reference.

The same lookup can return an entry with a readonly or bounded field. Passing it directly to a writer already gets `STR007` or `STR004`. Passing it through a wider field type wrongly succeeds and native stores 12. Prove these writes are rejected and snapshots stay independent before making more references live.
