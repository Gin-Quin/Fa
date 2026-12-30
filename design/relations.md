# Relations

How the compiler keeps the two sides of a relation consistent. [The documentation](../documentation/advanced/relations.md) gives the rules of the language. The lead decided this design on 30 December 2026.

## The links live beside the pool

An element of a linked [pool](pools.md) holds its data and nothing else. The compiler adds one hidden value for each relation, next to the collection that its reverse side names: a hidden field of the type that owns this collection, or a hidden value of the module. This value holds the links in arrays, by slot:

| Kind | Direct side of the element in slot `i` | Reverse side |
| --- | --- | --- |
| one-to-many | `targets[i]`, a slot or `-1` | `holders[i + 1]`, a list of slots |
| one-to-one | `targets[i]` | `holders[i]`, a slot or `-1` |
| many-to-many | `targets[i + 1]`, a list of slots | `holders[i + 1]`, a list of slots |
| symmetric | `partners[i]` | the same array |
| one-way | `targets[i]`, or a list `targets[i + 1]` in order | none |
| owner field | one slot or `-1`, with no array | none |

Several rules of the language then need no code:

- A copy of an element has no links, wherever the copy is made, because the element never held them.
- A copy of the owner keeps them, because a copy of a pool keeps its slots.
- Printing, equality, hashing, JSON and conversions never see the links of an element. The hidden field of an owner is [private](intermediate-representation.md#23-types), so they skip it too.
- Assigning a whole value to an element keeps its links.
- An element without links costs nothing. An array grows when the first link reaches its slot, and the sides of a slot beyond its end are empty. The list at position 0 is always empty and stands for them, so a read of a side is always the read of an item.

The alternative was a hidden field in each element. Every copy would then have to erase it, at any depth, and every operation that lists the fields would have to skip it. A pointer instead of a slot would make the copy of an owner rewrite each link.

### Lists and places

Beside each list of holders, the value keeps the place of each link in the list of the other side. Removing a link then takes constant time: the last item of the list takes its place, and the place kept on the other side is updated. So deleting an element linked to `k` others takes `O(k)`, as documented. A program that [compares random changes](../conformance/level-7/relations/random-changes.fa) with a naive model checks these places.

A many-to-many relation must also know whether a link exists, for `add`, `delete` and `includes`. It reads the shorter of the two lists. An element with thousands of links costs nothing to one with few. Only two elements that both have thousands of links would make this slow.

A `Set` of slots for each element gave this answer at once, but natively [its removals take linear time](native-code.md#sets-and-maps): 100,000 removals took 32 seconds. The lists take less memory too, and the whole program now takes 0.2 seconds.

### Without a reverse side

A [one-way side](../documentation/advanced/relations.md#without-a-reverse-side) points at the elements of a growing pool. Nothing deletes its target, so the value needs only the direct side. No reverse side names the collection of its holders: it must be the only pool of the owner whose elements have this type. For two pools of a module, the checker would have to read the other files to know that no other pool holds the type, so it accepts only a pool that points at itself.

The hidden field has the path of the type of the holders in the owner, because the fields of an owner are known before the types of its collections. For the same reason, the checker reads the declarations to know which direct sides have a reverse side: it compares the declaration that each collection names, and not a type.

## The maintenance is a library in Fa

The functions that link, unlink and clean up are ordinary Fa code of the [standard library](../packages/std/library/relations.fa), one type for each kind. The compiler only writes calls of them:

| Source | Calls |
| --- | --- |
| `ana.bestFriend = bao` | `links.link(slot of ana, slot of bao)` |
| `ana.friends.delete(bao)` | `links.unlink(slot of ana, slot of bao)` |
| `people.add({ name = "Dan", bestFriend = ana })` | the addition, then `links.link(new slot, slot of ana)` |
| `people.delete(ana)` | `links.removeHolder(slot of ana)` or `links.removeTarget(slot of ana)` for each relation that touches `people`, then the removal |
| `people.clear()`, `people = other` | `links.clear()` for each relation that touches `people` |
| `ana.bestFriend` | `people[links.targetOf(slot of ana)]`, absent for `-1`, as `find` gives it |
| `ana.friends` | the list `links.targets[links.targetsAt(slot of ana)]`, whose items are slots of `people` |

The engines learn nothing, and an observer follows the change of a link as it follows any other item of an array. The checker reads the array itself, because a reference returned by a function would follow the whole array.

## Which reference can read a relation

The slot and the owner must be known. So the code reads or writes a side through a reference that the checker places in the collection: what `add`, `find`, a loop or another relation gives, or a parameter typed `Person in people`. A plain parameter `person: Person` can receive a copy, which has no slot. It is refused (`REL011`), and the message gives the type to write. A value that is certainly a copy has empty sides.

The parameter of a lambda given to a method of the collection has no written type. The lambda then receives the slot, and its parameter designates the element there, like the name of a `for` ([`elements.rs`](../packages/checker/src/relations/elements.rs)). The slot of an element is searched for only when a local function takes this element from the code around it, as [for a removal](pools.md).

The checker knows an element by its path: the owner, the collection, the slot. To read the links, it evaluates the path of the owner again (`place_at`). This path can hold an index, such as `towns[index]`, whose value may have changed since. So it starts from the longest name that designates a value on the way, a `use` or the item of a loop. An index that remains must have the value it had, or the code is refused (`REL012`), and the message asks for a name.

A function that runs later keeps a copy of the element that it names. This copy looks like the element in the source, so reading its sides is refused (`REL011`) instead of giving empty sides. The rows of a component meet this case. A property that keeps the slot instead could read the element after its removal.

The two sides of a relation are symmetric when they have the same name. The rule needs no comparison of types, so two types whose sides share a name are refused (`REL007`).

The targets given to `add` are found before the element is stored. They can call any function, and one of them could read the collection while the new element has no link yet.

## What the checker follows

The links of a relation are one place: its hidden field or its hidden value. The loops, the declared effects and the [arguments that alias](../documentation/advanced/reference-checking.md#arguments-that-alias) then need no new rule.

- `mutates person.bestFriend` stands for a change of this place. So `bestFriend` and `bestFriendOf` can't be told apart, nor the links of two elements. No program that the documentation promises needs it.
- `mutates people` and `invalidates person` imply the change of the links of `people`, because a removal ends them.
- A call that removes elements of a linked collection must change its links too. When none of its effects does, the function received the collection without its owner, and the call is refused (`REL016`).

## What stays out

- A side that is a pool is not a value. Keeping it would need a reference to the links, an element and a collection at once.
- A spread refuses the hidden field. Copying the links would be right only when the same spread gives every collection of the relation.
