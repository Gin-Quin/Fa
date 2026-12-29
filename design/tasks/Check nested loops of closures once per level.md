---
status: backlog
priority: P4
milestone: next
area: Tooling
tags: [checker, performance, loops]
ids: []
---

# Check nested loops of closures once per level

The checker walks an outermost loop until its facts stop changing, then once more to keep the result. A closure inside starts its own walk, so each level of `for` around a closure multiplies the time by three to five:

- `for a in n { twice(() => { for b in n { … } }) }`, six levels deep, takes four seconds;
- a `for` in the children of an element, in another one, eight levels deep, takes two seconds, since a property is a closure.

Three levels take a few milliseconds, so no real program is slow yet.

A closure written in a loop could share the facts of the walk around it, as a nested loop does. Its body can be checked several times in one pass with other types, and its locals then have other numbers: the shared facts need the instance beside the node.
