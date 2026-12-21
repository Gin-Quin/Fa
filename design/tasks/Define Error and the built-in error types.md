---
status: blocked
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
