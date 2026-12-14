---
status: backlog
priority: Non classée
area: Strings
tags:
  - data
  - strings
---

# Implement locale collation

**Locale collation.**
Keep `String.compareLocale` runtime-only. Complete native locale collation and decide the deferred policy: the review recommends a deterministic root default, root fallback for malformed/unsupported locales with the current nonthrowing signature, and collation equality that need not imply code-unit String equality (promise only the sign). Document normalization and locale-data-version dependence, with tests on every target. These remain recommendations, not implemented policy.

[Standard library string follow-ups (lead, 2026-11-16)](../todo.md#Standard%20library%20string%20follow-ups%20%28lead,%202026-11-16%29)
