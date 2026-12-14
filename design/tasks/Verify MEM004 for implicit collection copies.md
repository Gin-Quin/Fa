---
status: backlog
priority: Non classée
area: Ownership
tags:
  - checks
  - collections
  - ownership
ids:
- M8
- F7
---

# Verify MEM004 for implicit collection copies

**Implicit copies of a collection are accepted (confirmed 2026-11-30, trunk `49bb38b2`; user: "it shouldn't").** Storing a collection into another binding must move it at its last use, and is `MEM004` (write `copy`) as soon as the source is used afterwards, even through a reference. Both cases pass `fa check` today and run on Bun with a silent deep copy:

- the source used afterwards: `mutable scores = [3, 8, 1, 9]`, `mutable backup = scores`, `backup.push(4)`, `console.log(scores, backup)` prints `[3, 8, 1, 9] [3, 8, 1, 9, 4]`;
- the source used through a reference: `mutable scores = [3, 8, 1, 9]`, `use first = scores[0]`, `mutable backup = scores`, `backup.push(4)`, `console.log(first, backup)` prints `3 [3, 8, 1, 9, 4]`.

Both are acceptance cases of the [ownership plan](../reviews/ownership-branch-verdict-2026-11-25.md#5-the-plan-i-recommend) (M8 `MEM004`). When `MEM004` is reported for them, remove the note about copies in section 6 of `packages/website/articles/what-makes-a-good-programming-language-when-ai-is-coding.md`, and show the real diagnostic there.

The diagnostics audit assigns the implicit copy case to the ownership work. The separate `Set.from(…, key = …)` case belongs to its own branch. See [diagnostics audit F7](../reviews/diagnostics-2026-11-17.md#4-findings-ranked-by-how-much-they-hurt-a-user).

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
