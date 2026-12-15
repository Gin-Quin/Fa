---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, references, records, types]
depends-on: ["[[Keep field refinements within the declared view]]", "[[Check writes through callback reference results]]", "[[Check writes through constrained type parameters]]", "[[Align copy semantics for mutating parameter aliases]]"]
---

# Keep narrower JavaScript references attached to their owner

[Write through both names of a record](../reviews/repros/alpha-projections/narrow-alias.fa). Both checks accept it at `8cf0cddbc`. Bun and Node print 3 then `14 9`. Native O0 and O3 print the expected 14 then `12 9`. The two JavaScript failures also occur separately with nested fields, grouped bindings and `mutable use`. There is no union or replacement in this example.

[Binding a reference](../../documentation/advanced/structural-typing.md#copying-narrows-referencing-does-not) must leave it on the same record as the owner. Cover changes in both directions, method calls, returned references, field bindings, optional receivers, replacement and observable destruction. Check that the alias sees only [its declared members](Keep%20field%20refinements%20within%20the%20declared%20view.md) and retains the correct method selection. Keep readonly checks. A [stored copy](Align%20copy%20semantics%20for%20mutating%20parameter%20aliases.md) must still be independent.

Changing the declared view exposes eight additional stale reads and writes in JavaScript. Keep the two changes together. Test an optional record inside an ordinary receiver with the extra field first or last, directly and one level deeper. Saving the old record before the write must preserve its earlier value.

Preserve the visible member while keeping the reference live. For [equal projections](../reviews/repros/alpha-projections/selected-equality.fa) at `8cf0cddbc` Bun and Node include `before = 9` and give false twice. Require `{ slot = { public = 3 } } true true`. [The same visible fields](../reviews/repros/alpha-projections/same-fields.fa) must compare equal even if only one view contains a union. [Two different selected views](../reviews/repros/alpha-projections/selected-views.fa) of one source must still print different fields and give false twice. Check all three before enabling live writes.

[Observe a plain field through a union member](../reviews/repros/alpha-projections/union-field-observation.fa). Bun and Node print the extra `before = 9` and two false comparisons. Expect `5 { m = 5, slot = { public = 3 } } true true` as in the [native observation](Observe%20union%20fields%20through%20the%20selected%20native%20member.md). Also verify [an inferred field reference](Preserve%20optional%20fields%20when%20inferring%20a%20narrower%20reference.md) after its owner clears or replaces the slot. An explicit `Part?` gives 3 after clearing where 7 is required.

[Pass a named member to a parameter with one matching record alternative](../reviews/repros/alpha-projections/choice-named-single.fa). On `a14ae3d95` both checker paths accept the program. Bun, Node and web in both output formats print `{ slot = { x = 1, y = 2 } }`. The visible field type is `A | String`. Only `A` fits, so require `{ slot = { x = 1 } }`. The same extra field appears with a grouped argument or a nonoptional parameter. Selecting `use view: Box<A> = item` before the call already prints just `x` in all three cases. Preserve that selection and keep the original owner live.
