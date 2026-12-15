---
status: todo
priority: P1
milestone: alpha
area: Reactivity
tags:
  - collections
  - references
  - reactivity
depends-on:
  - "[[Pass hidden reactive sources on JavaScript]]"
  - "[[Pass hidden reactive sources on native]]"
---

# Notify writes through collection element aliases

**A write through a `use` of an element of a reactive collection notifies nothing (the `use` half of the loop element sources; after them).** Entry = the place of the `use`'s value, the hidden source at the declaration, on both engines (`design/reviews/repros/architect-loop-element-source/use-element.fa`: `first 5`, `length` once).

**Other references to a collection element also lose the source.** Keep the same key as `collection[key]` for each of the following forms after the loop element sources.

- A map's `(key, value)`
- A destructured pattern, following the element's child and then the field
- Pools and columnars
- `array.values()`
- A local `function` of the body writing through the variable. A lambda of the body already has the place because it is walked where it is written.

[Update an element through an optional lookup](../reviews/repros/alpha-state/notify.fa). On `100928d0d`, Bun, Node and native print `first 40`, `second 80`, `length 2` and `result 41`. All omit the final `first 41`. Changing only the writer to [an indexed access](../reviews/repros/alpha-state/direct.fa) restores this notification. The value in the collection changes in both programs.

Keep the [reactive path](../../documentation/advanced/reactivity.md#reactive-collections-and-objects) of a successful element lookup through a mutating call. Only the changed element and its dependents should run again. Check dynamic and absent keys, sibling fields, length and size. Distinguish references produced by the collection from [references returned through a user function](Return%20reactive%20sources%20with%20borrowed%20results.md).
