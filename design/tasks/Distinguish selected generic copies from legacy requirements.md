---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, unions, modules, checks, tests]
depends-on:
  - "[[Check implicit generic copies through union projections]]"
  - "[[Check generic copies of retained spread fields and items]]"
  - "[[Check generic copies in destructuring patterns]]"
---

# Distinguish selected generic copies from legacy requirements

In [the argument and constant examples](Refresh%20generic%20union%20payloads%20after%20declaration%20changes.md), change only the expression being copied on the same line. Both functions can currently record a requirement on the same parameter from their declared return type. Only one actually copies the argument. Ordinary task calls show the [existing false refusal](Accept%20copies%20and%20stores%20of%20data%20after%20excluding%20unique%20alternatives.md). The union calls currently pass in both cases.

Keep independent evidence for selected copies and for earlier refusals. Preserve existing diagnostics without extending a requirement inferred solely from the destination to newly understood data. Propagate both kinds through a generic call, a forwarded export and incremental interface reuse. Check a change and undo that keeps the same line and signature but changes the copied expression. The interface must distinguish the two and invalidate the affected importer. Keep one error per invalid call and test both orders of the two kinds of evidence for the same parameter.

Start by keeping both sources distinct for [explicit whole copies](Record%20generic%20copy%20requirements%20through%20union%20projections.md) as soon as their requirements propagate to a call or an importer. Keep this task open until the same distinction works for implicit copies, collection operations, retained spreads and patterns, including updates that leave the source line unchanged.
