# Pools

How a pool keeps its elements in place, and how the compiler tells two of them apart. [The documentation](../documentation/collections/pools.md) gives the rules of the language. The lead decided this design on 29 December 2026. The [conformance programs](../conformance/level-7/pools/) show each rule on every engine.

## A pool is an array with free slots

In the [IR](intermediate-representation.md), `pool` is one more storage of an array: a slot is an index, `pool[slot]` is a place, and the loops, the copies and the ownership of the items are those of an array. Four operations are new:

| Operation | What it gives |
| --- | --- |
| `pool.add(pool, item)` | the slot that receives the item |
| `is_live(pool, slot)` | whether the slot holds an item |
| `slot_of(pool, element)` | the slot of the item that a place designates |
| `departures(pool, slot)` | how many items have left the slot |

`walk(pool)` counts every slot, and `length(pool)` the items. A loop goes from 0 to `walk`, and asks `is_live` before each round. `array.delete` and `array.take` free a slot and move nothing.

`Pool` and `GrowingPool` have the same storage. Nothing frees a slot of a growing pool, and a copy into one closes the holes of its source. So its slots follow the order of insertion, with no other rule for the engines.

`add` reuses the slot that was freed last. Every engine makes this choice, so a program prints the same order everywhere.

A pool shares the kind of the arrays, as a growing array does. A union written without names therefore can't have both (`TY040`): an engine would need a mark in each pool to tell them apart, which a [named union](../documentation/types/unions.md#named-unions) gives where it is useful.

## The slot of a reference

A reference to an element is what it is for an array: an address on native, the object itself or its index in JavaScript, a path in the interpreter. `T in pool` parameters and returned references needed nothing either. Only `delete` and `take` need a slot, and `slot_of` finds it:

- The three engines use the last index of the reference when the code knows it.
- On native, a reference that came from another function is an address. The runtime looks for its segment, and there are few of them since each one doubles.
- In JavaScript, a [selection](javascript-output.md) carries its indices.

A local function takes a reference from the code around it as a place, without its indices. It can remove this element when it is an object: an address tells the slot on native, and JavaScript searches for the object once, then remembers its slot. For anything else, the checker refuses to remove the element (`REF020`), to pass it on as `T in pool` or to take it with `reuse`: the function can receive the collection and the element as parameters. A reference that carried its slot everywhere would cost all the others.

The alternative was a slot number as the reference, with one more read of the segment at each access to the element.

## The identity of an element

The checker proves that two places of an array differ [from their indices](checker.md). The elements of a pool have no position to compare. What tells them apart is the moment when each one was added.

The flow facts hold a clock. `add` advances it, and its element has this exact moment. Any other element, such as the one that `find` gives, was added at some moment up to now. These moments are the interval of an index, so all the comparisons of the arrays apply: two intervals that don't meet are two elements, and one same exact moment is the same element.

- **Loops.** The way back of a loop mixes the elements of all the rounds. The start of a round reserves one moment, which stands for all the rounds before it. A reference that comes back gets a moment up to this one, and loses its exact identity.
- **Branches.** A `mutable use` that took one of two elements is a new choice where the branches meet. Two names of this choice designate one element only when they come from the same meeting.
- **Local functions.** The clock of the body continues the one of the code around it. A reference keeps its moment, unless `reuse` can move it.
- **Functions.** A returned element is `Added` when the body itself added it on every path. The caller then advances its own clock. The [interface](incremental-compilation.md#what-crosses-a-module-boundary) of the function holds this fact, and a function type doesn't.

## The rows of a component list

A `for` of a [component](components.md) keeps the instances of a row as long as its element stays in the pool. The slot is not enough: in one turn, an element can leave and another one can take its slot. The key of a row is therefore the slot with its `departures`. Each engine counts them when an element leaves, so a pool that loses nothing pays nothing.

`clear()` and an assignment give a new pool, whose counts start again. When they happen in the same turn as the additions that follow, the rows keep their instances by position, as those of an array do. An identity that survives a replacement would need a number in each element.

## Removing an element

`delete` is a change of the element itself, `Change::Element`. It ends the references that may designate this element or a place below it, and no other. In a signature, it is `invalidates element`, or `invalidates pool[..]` when no parameter names the element. It also changes the size, so it is refused during a loop over the pool, and it satisfies a declared `mutates pool.size`.

Only a whole element can leave. A parameter `Tree in trees` can be a part of an element when a `Tree` holds other trees, so `delete` refuses it. The path of the parameter says so with a step that means “somewhere below”, which every other name of this reference keeps.

## Equality

Two pools are equal when each element of one has its own equal element in the other. Equality is an equivalence, so the first match is always a good one. This takes a quadratic time at worst, and a linear time for a pool and its copy. Each candidate needs its answer at once, so a tree of pools compares with the stack, and stops the program when it is tens of thousands of levels deep. A pool can't be in the key of a table: it has no order to hash.

## Columnars

A [columnar](../documentation/collections/columnars.md) has every rule above. It is one more storage in the IR, which only [native code](native-code.md#columnars) reads: the interpreter and JavaScript run a pool. Two columnars compare on native as two pools that borrow the parts of their items.
