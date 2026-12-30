# Relations

How the compiler keeps the two sides of a relation consistent. [The documentation](../documentation/advanced/relations.md) gives the rules of the language. The lead decided this design on 30 December 2026. It is not built yet: [the task](tasks/Store%20objects%20in%20pools.md) says what is done.

## The links live beside the pool

An element of a linked [pool](pools.md) holds its data and nothing else. The compiler adds one hidden value for each relation, next to the collection that its reverse side names: a hidden field of the type that owns this collection, or a hidden value of the module. This value holds the links in arrays, by slot:

| Kind | Direct side of the element in slot `i` | Reverse side |
| --- | --- | --- |
| one-to-many | `targets[i]`, a slot or `-1` | `holders[i]`, a set of slots |
| one-to-one | `targets[i]` | `holders[i]`, a slot or `-1` |
| many-to-many | `targets[i]`, a set of slots | `holders[i]`, a set of slots |
| symmetric | `targets[i]` | the same array |
| owner field | one slot or `-1`, with no array | none |

Several rules of the language then need no code:

- A copy of an element has no links, wherever the copy is made, because the element never held them.
- A copy of the owner keeps them, because a copy of a pool keeps its slots.
- Printing, equality, hashing, JSON and conversions never see the links of an element. Only the hidden field of an owner has to be skipped.
- Assigning a whole value to an element keeps its links.
- An element without links costs nothing. An array grows when the first link reaches its slot.

The alternative was a hidden field in each element. Every copy would then have to erase it, at any depth, and every operation that lists the fields would have to skip it. A pointer instead of a slot would make the copy of an owner rewrite each link.

## The maintenance is a library in Fa

The functions that link, unlink and clean up are ordinary Fa code of the [standard library](../packages/std/library/), one type for each kind. The compiler only writes calls of them:

| Source | Calls |
| --- | --- |
| `ana.bestFriend = bao` | `links.link(slot of ana, slot of bao)` |
| `ana.friends.delete(bao)` | `links.unlink(slot of ana, slot of bao)` |
| `people.delete(ana)` | `links.forget(slot of ana)` for each relation that touches `people`, then the removal |
| `ana.bestFriend` | `people[links.target(slot of ana)]`, absent for `-1`, as `find` gives it |

The engines learn nothing, and an observer follows the change of a link as it follows any other item of an array.

## Which reference can read a relation

The slot and the owner must be known. So the code reads or writes a side through a reference that the checker places in the collection: what `add`, `find`, a loop or another relation gives, or a parameter typed `Person in people`. A plain parameter `person: Person` can receive a copy, which has no slot. It is refused, and the message gives the type to write.

A collection whose relations reach other places of its owner is changed through this owner. A function that receives the collection alone can't find these places.

## What the checker follows

A side is a place below its element, with its own step in a path. So the loops, the declared effects and the [arguments that alias](../documentation/advanced/reference-checking.md#arguments-that-alias) need no new rule. A write adds the implied effects of [the table of the documentation](../documentation/advanced/reference-checking.md#relations) to its own.
