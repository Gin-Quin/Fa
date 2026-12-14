---
status: todo
priority: P4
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
