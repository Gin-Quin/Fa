---
status: done
priority: P2
milestone: alpha
area: Checker
tags: [checker, level-1, errors, types]
ids: ["15b3"]
depends-on: ["[[Integrate catch handlers]]"]
---

# Define Error and the built-in error types

Implement [the `Error` type](../../documentation/values/errors.md#the-error-type), `is Error` and built-in error members. Use catch handlers to test which alternatives survive a partial match.

## Acceptance

- Accept user-defined and built-in errors as `Error`. Require narrowing to read member data. Cover always-true and impossible tests.
- Settle the printed names and payloads of built-in errors. Compare a handled error with the same error escaping the entry point, including stderr and exit status.

## Result

`aaf7e18af`

[Root tags and payloads](../../conformance/level-1/errors/built-in-errors-have-data-and-distinct-tags.fa) share the ordinary error path. Narrowing, partial handling, a propagated message on stderr and exit status 1 agree on both engines.

`dae078c8c` · `ff96cc8e6`

An [error alternative](../../conformance/level-1/errors/errors-belong-in-throws.fa) belongs in `throws` for both written and inferred results. When only the right operand can fail, the checker points to `x = try f()`. A [fallible assignment](../../conformance/level-1/errors/try-on-an-assignment.fa) can place `try` before the whole statement.
