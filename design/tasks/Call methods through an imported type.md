---
status: todo
priority: P1
milestone: alpha
area: Modules
tags: [modules, methods, calls, javascript, native]
---

# Call methods through an imported type

[Supply the receiver at the first position](../reviews/repros/alpha-bindings/explicit-self/application/main.fa) when calling [a method through its type](../reviews/repros/alpha-bindings/explicit-self/library/options.fa). At `8cf0cddbc` both checker paths pass, but JavaScript and both native builds fail. Grouping `Box.read` in parentheses or using a local declaration restores `3 5 8`. Storing the imported method with `let read = Box.read` and calling `read(box, 3, 5, 8)` also gives `3 5 8`.

Support the [type method form](../../documentation/functions/defining-functions.md#methods-and-function-pointers) with the explicit receiver evaluated once. Test a positional call with all inputs, a renamed or qualified import, and reference arguments. Check named and default inputs against the same declaration in the caller's file. Keep the distinction between calling a declaration and a stored function value.
