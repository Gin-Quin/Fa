---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, calls, parameters, references, ownership, modules]
---

# Borrow JavaScript object references returned by parameter defaults

[Write through a reference returned by a function](../reviews/repros/alpha-bindings/reference-default/application/main.fa). Its [default calls another function](../reviews/repros/alpha-bindings/reference-default/library/options.fa) which adds an object to the pool. At `8cf0cddbc` both checker paths pass. Bun and Node print 9 then 7. Native O0 and O3 print 9 then 5. The same issue occurs with an optional reference. Writing the addition directly in the default preserves the update.

The [reference](../../documentation/advanced/reference-checking.md) supplied by a default still designates the entry. Preserve its identity through forwarding, repeated reads and writes. Check ordinary and optional references, absent and supplied inputs, a trailing omission and a named argument after an omission. Confirm that the pool remains the sole owner and that owned defaults still receive their cleanup.
