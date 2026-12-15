---
status: todo
priority: P1
milestone: alpha
area: Modules
tags: [modules, parameters, checks, incremental]
---

# Preserve parameter names and defaults across import cycles

In [this import cycle](../reviews/repros/alpha-bindings/cycle/application/main.fa), [right](../reviews/repros/alpha-bindings/cycle/library/right.fa) calls [left](../reviews/repros/alpha-bindings/cycle/library/left.fa) with its second parameter omitted. Both package paths at `8cf0cddbc` give `FN024`. Supplying `amount = 0` gives `FN027`. Two positional inputs and the reverse discovery order work.

Resolve [direct declaration arguments](../../documentation/functions/defining-functions.md#parameters) with the same names, defaults and callback eligibility in either order. Check methods and imports, renamed parameters, bad names, changes to required inputs and undo. Retain the distinct rules for calls through function values. Compare [copy requirements across cycles](Propagate%20generic%20copy%20checks%20through%20import%20cycles.md).
