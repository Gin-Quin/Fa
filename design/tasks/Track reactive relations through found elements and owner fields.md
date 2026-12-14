---
status: backlog
priority: Non classée
milestone: alpha
area: Reactivity
tags:
  - collections
  - references
  - links
  - reactivity
ids:
- '19'
- R4
depends-on:
  - "[[Pass hidden reactive sources on JavaScript]]"
  - "[[Pass hidden reactive sources on native]]"
---

# Track reactive relations through found elements and owner fields

**Reactivity through a found element (analyzer or runtime).**
A `watch` or `derived` that reaches an element through `town.people.find(…)` inside its body, or through an owner field of the reactive owner (`town.bao?.bestFriendOf.size`), doesn't run again when that element's reverse side changes (`dan.bestFriend = bao`): only a change of the pool's membership re-runs it. Since module-level references into a pool can't be read by a `watch` (`REF023`), these are the only ways to follow one element, and fine-grained reactivity of relations (`advanced/08-relations/adv-8.10-22.fa`, pending on this item) depends on them.

R4 — references typed `in` a collection (`packages/cli/tests/packages/reactiveRelations` reads its pool elements with a `for` in each `watch` block since reactive-refusals refused a reference made outside the block; a `find` in the block is not tracked: its acceptance, the three blocks of that fixture written with `use bao = town.people.find(…)` inside them, printing the same lines; the original program, now refused, is `design/reviews/repros/reactive-refusals/reactiveRelations-r4-acceptance/`).

Reactivity gaps — one design, decided by Fable on 2026-12-09 ([original reactivity questions](../archive/decisions-2026-12-13.md#the-reactivity-gaps-three-decisions-and-three-questions-architect-wave-k-2026-12-09); report and programs `fa-lead/reports/architect-reactivity-gaps.md`, `design/reviews/repros/architect-reactivity-gaps/`).
