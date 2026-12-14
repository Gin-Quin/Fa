---
status: blocked
priority: P1
milestone: alpha
area: Analyzer
depends-on: ["[[Schedule key specializations only for active applications]]"]
tags: [analyzer, generics, concurrency, checks, diagnostics]
---

# Preserve target diagnostics through quiet analysis

In a [generic key loop](../reviews/repros/alpha-workers/keys/main.fa), instantiating the function with a nonempty key set still builds workers and a pool on both unsupported targets. The [imported factory](../reviews/repros/alpha-workers/keys-import/library/work.fa) shows the same failure. A suppressed diagnostic in an earlier pass must not prevent the concrete instance from reporting the error.

On `1a904fba1` the wasm build succeeds even though each creation by itself outside the loop yields `CONC010`. Keep target reads during summary collection. Claim a once-only diagnostic only when it can be reported. Check all affected sites, including parallel and blocking operations. Follow [key specialization](../../documentation/types/fields.md#implementation-details) for `TF011` and its underlying error, location and application. Exercise multiple keys, repeated uses and imported functions. Empty sets, unapplied functions and discarded arms must stay quiet.

A nested loop must respect every enclosing application. With an empty outer key set, a nonempty inner set alone must never expose errors in the unreachable body. A first change to the once-only reporting sites restored worker diagnostics on active instances but also emitted two `TF011` errors for that empty outer loop. Check the underlying application scheduling before landing.
