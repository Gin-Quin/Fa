---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, checks, flow, parameters, errors]
---

# Join paths that skip parameter defaults

[Supply an argument that skips an early return](../reviews/repros/alpha-bindings/skip.fa). Both package checks at `8cf0cddbc` accept an unhandled `fail()` in the following default. Moving that call to the body has the same result. Require `E-ERR-3` in either position. With propagation and a matching declaration, keep the error reachable and remove the spurious `E-ERR-10`.

[Skip a guard in a default](../reviews/repros/alpha-bindings/guard.fa). Both checks accept arithmetic on a possibly absent argument. Require `E-OPT-1` on the addition. At every [parameter binding](../../documentation/functions/defining-functions.md#parameters), allow for both supplied and omitted values. Keep a guard inside its own path. Check ordered and destructured defaults, early exits, writes, moves, captures, task obligations and an unconditional guard in the body.
