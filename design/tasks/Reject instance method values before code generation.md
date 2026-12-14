---
status: backlog
priority: Non classée
area: Analyzer
tags:
  - calls
  - checks
  - analyzer
ids:
- WP11
- F7
---

# Reject instance method values before code generation

The frontend also still accepts instance method values (`person.describe`, `person?.describe`) forbidden by the documented explicit type-method form; reject them before code generation (`design/reviews/repros/js-followups/instance-method-value.fa`), rather than adding hidden receiver captures.

The diagnostics audit also reports a method without a call. Check the missing `FN086` emitter. See [diagnostics audit F7](../reviews/diagnostics-2026-11-17.md#4-findings-ranked-by-how-much-they-hurt-a-user).

[3. Completeness](../todo.md#3.%20Completeness)
