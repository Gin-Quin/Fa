---
status: todo
priority: P4
milestone: alpha
area: Reactivity
tags:
  - references
  - reactivity
depends-on:
  - "[[Pass hidden reactive sources on JavaScript]]"
  - "[[Pass hidden reactive sources on native]]"
---

# Notify writes through rebindable reactive aliases

**A `mutable use` that may designate one of several reactive values notifies none.**
`mutable use chosen = first`, `if … { reuse chosen = second }`, `chosen = 9`: with two possible places the write is not instrumented (`chain` follows a single designated place); notifying both would run the `watch` blocks of the unchanged one. Natively the source sits next to a local `state` value in its cell and could be found from the reference; JavaScript has no such address. The same for a `state` field (reactivity-field-reference, 2026-12-06): a reference finds its field's source from the value of its declaration (`declared_chain`, `check/reactivity.rs`), so after `mutable use chosen = first.count`, `reuse chosen = second.count`, `chosen = 3` runs nothing (`design/reviews/repros/reactivity-field-reference/reuse.fa`, expected `first 1`, `second 1`, `first 2`, `second 3`); the chain of the `reuse` that made the place would do when it is the only one. Likewise a reference made through a `mutable use` (`use field = whole.count` after `mutable use whole = a`) notifies nothing, so that a later `reuse whole = b` can't make it notify `b` (review of reactivity-field-reference, round 1: `design/reviews/repros/reactivity-field-reference/review-1/rebind-owner.fa`, expected `a 1`, `b 10`, `a 2`, `end 2 10`).
