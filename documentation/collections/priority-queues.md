# Priority queues

A `PriorityQueue`, from `std.collections`, gives its smallest item first, and receives others in between. It suits a scheduler, a search that visits the nearest place first, or the merge of several sorted lists.

```fa
use { PriorityQueue } = std.collections

mutable numbers: PriorityQueue<Integer> = {}
for number in [5, 1, 3] {
	numbers.add(number)
}
console.log(numbers.takeFirst()) -- 1

numbers.add(2)
while let number = numbers.takeFirst() {
	console.log(number) -- 2, 3, 5
}
```

| Member | Result |
| --- | --- |
| `add(item)` | puts an item at its place |
| `first()` | a reference to the smallest item, or `none`, without removing it |
| `takeFirst()` | removes the smallest item and gives it, or `none` |
| `size` | the number of items |

To read a list once in order, [`sort`](/collections/arrays#ordering-and-deletion) is enough, and faster.

## The order of the items

Numbers, percentages and strings leave in the order of `sort`, from the smallest to the largest. `NaN` comes last. Every other item needs a `compare` function, which follows the rules of a [comparator](/collections/arrays#ordering-and-deletion): a negative result takes the `first` item before the `second` one. Without it, the queue is refused (`E-OBJ-2`).

```fa
use { PriorityQueue } = std.collections

type Job = { name: String, rank: UInt8 }

mutable jobs: PriorityQueue<Job> = {
	compare = (first, second) => first.rank - second.rank
}
jobs.add({ name = "write", rank = 2 })
jobs.add({ name = "read", rank = 1 })
jobs.add({ name = "send", rank = 2 })

while let job = jobs.takeFirst() {
	console.log(job.name) -- "read", "write", "send"
}
```

**Items that compare equal leave in the order of their arrival**, like `write` and `send`.

For the largest item first, subtract the other way: `compare = (first, second) => second - first`.

When the comparator gives a `Float` or a `BigInt`, write its type after the one of the items.

```fa
use { PriorityQueue } = std.collections

type Step = { place: String, distance: Float }

mutable steps: PriorityQueue<Step, Float> = {
	compare = (first, second) => first.distance - second.distance
}
steps.add({ place = "station", distance = 1.5 })
steps.add({ place = "market", distance = 0.5 })
console.log(steps.first()?.place) -- "market"
```

## Keeping the items

The queue keeps the item that it receives, without copying it, and `takeFirst` gives it back. So it can hold [resources](/advanced/memory-management#unique-values), such as open files. Write `copy` to keep an array or an object for yourself (`MEM004`).

```fa
use { PriorityQueue } = std.collections

mutable routes: PriorityQueue<Array<String>> = {
	compare = (first, second) => first.length - second.length
}
let route = ["market", "station"]
routes.add(copy route)
console.log(route.length, routes.size) -- 2 1
```

An item can't change while it is in the queue, because its place would be wrong. To change its priority, take it out and add it again, or add a second item and skip the old one when it comes out.

## How it works

The queue is a **pairing heap**: a tree whose every item leaves before the ones below it. The smallest is at the top.

- `add` compares the new item with the top, and puts one under the other. It takes the same time whatever the size, so filling a queue from a list takes a time proportional to its length.
- `first` reads the top.
- `takeFirst` joins the trees that were below the top, two by two, then all together. For `n` items, it takes a time proportional to `log n` on average over a series of calls. One call can take longer.

Joining two trees moves one of them without copying its items.

:::implementation
## Implementation details

`PriorityQueue` is [ordinary Fa code](../../packages/std/library/collections/PriorityQueue.fa), without any help from the compiler. The more common binary heap exchanges items inside an array, which Fa can't write [without copying them](<../../design/tasks/Exchange two items of an array without a copy.md>).

A parameter borrows its argument, except when its type can hold a [task](/advanced/memory-management#unique-values). So `add` declares its parameter as `Item | Task<Never>`, a type that error messages show, to [receive the item itself](<../../design/tasks/Take an argument at its last use.md>).

The [conformance programs](../../conformance/level-7/priority-queues/) cover the order, the comparators and the ownership of the items on every engine.
:::
