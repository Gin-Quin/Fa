# Loops

Use `for` to visit elements, `while` to repeat while a condition holds, and `loop` to repeat until an explicit exit. Both `for` and `while` are statements. `loop` can also be an [expression](#loop-as-an-expression). A `for` can also [build the items of a list](/collections/arrays#items-chosen-with-if-and-for).

:::note
Collection loops, object and tuple patterns, writes through loop variables, references, callback methods and iterators work today. [Compile-time loops](#compile-time-for) work too. So do [parallel loops](#parallel-for), in native executables.
:::

## `for`

```
for [<pattern> in] <iterable> { <code> }
```

The loop evaluates its source once, before the first iteration. It can visit a range with a start, a collection or a string. It can also visit an [iterator](#element-by-element-with-values).

The pattern is a name, a name and an index (`item, index`), or a [destructuring](/operations/destructuring) pattern (`{ name, age }`, `(key, value)`). It is omitted when the elements are not used.

```fa
for 0..10 {
	console.log("Hello, world!")
}

for count in 0..10 {
	console.log("Count: {count}")
}

let fruits = ["apple", "banana", "cherry"]

for fruit in fruits {
	console.log("Fruit: {fruit}")
}
```

The [range](/values/ranges) `0..10` runs ten times with `count` going from 0 to 9. Use `0..=10` for eleven. A range variable is an immutable copy. The compiler knows its bounds, so `count` fits `Integer where self is in 0..=9`.

An open-ended range like `0..` runs until an exit such as `break` or `return`. The program [stops](/values/errors#stops) if the counter would exceed the largest `Integer`. An inclusive range ending at the maximum, such as `0..=Int8.maxValue` over `Int8`, ends normally. A range without a start such as `..10` cannot be iterated.

### Patterns

A second name receives the index. The index is an immutable `Integer`, and the compiler knows it is in bounds. See [numbers](/values/numbers).

```fa
let fruits = ["apple", "banana", "cherry"]
for fruit, index in fruits {
	console.log(index, fruit, fruits[index])
}
```

Arrays, growing arrays, inline arrays, bytes and strings have positions. So will ordered columnars. A string loop visits one [code point](/values/strings#iterating-over-a-string) at a time. Its index is the offset of the first UTF-16 code unit of that point.

```fa
for point, index in "a🌱b" {
	console.log(index, point)
}
-- The indices are 0, 1 and 3.
```

Ranges, maps and sets have no separate index. Each [map](/collections/maps) entry is a tuple. Parentheses bind its key and value.

```fa
let usersById: Map<Integer, String> = [(1, "Ana"), (2, "Bao")]
for (id, name) in usersById {
	console.log("{id} -> {name}")
}
```

An object pattern can select and rename fields. It can also be combined with an index.

```fa
let people = [{ name = "Ana", age = 28 }]
for { name as user, age }, index in people {
	console.log(index, user, age)
}
```

An array pattern in the loop header gives `E-LOOP-2`. Check the item's length and destructure it inside the body. A loop over a [columnar](/collections/columnars) reads only the columns of the fields that it uses.

### Loop variables and ownership

A collection loop normally binds each element in place. If the collection is immutable, its elements are read-only. Over a mutable place, writing through a loop variable changes the collection. This needs no `use` declaration.

A sequential loop that needs to store or return its item can [take ownership](/advanced/memory-management#iteration-and-ownership) of each whole item at the last use of a local `Array` or `InlineArray`. The usual borrowing rules still apply if the array is used again.

| Source | Loop bindings |
| --- | --- |
| `Array`, `GrowingArray`, `InlineArray`, `Bytes` | Elements, writable when the collection is mutable |
| `Map`, `GrowingMap` | A read-only key and a value writable when the map is mutable |
| `Set`, `GrowingSet` | Read-only items, because changing one could change its identity |
| A destructured element | The corresponding fields or tuple parts with the same write permissions |
| Range | An immutable integer |
| `String` | An immutable string containing one code point |
| `Pool`, `GrowingPool` | Elements, writable when the collection is mutable |
| [Iterator](#element-by-element-with-values) | The elements of the collection, or what the last `map` gave |

A loop binding continues to name the current place even when the body updates the item by index. A `...rest` binding holds a separate value.

```fa
mutable players = [{ name = "Ana", score = 10 }]
for { score }, index in players {
	score += 1
	players[index].score += 1
	console.log(score) -- 12
}

mutable scores = [1, 2, 3]
for score in scores {
	score += 1
}
console.log(scores) -- [2, 3, 4]
```

Replacing the collection, changing its size or order, or adding or deleting items during iteration is a compile error. For example, a loop over `scores` cannot call `scores.push(0)` or `scores.delete(index)`. Nor can the body move the reference that the loop reads its collection through: `reuse team = …` is an error in a loop over `team.members`. Updating an item through the loop binding or by index keeps it in place. Use `deleteWhere` to remove matching items.

```fa
mutable players = [{ name = "Ana", score = 0 }, { name = "Bo", score = 4 }]
players.deleteWhere((player) => player.score == 0)
console.log(players.length) -- 1
```

Under the [reference rules](/advanced/reference-checking), a mutable place also includes a parameter declared with `mutates` or an alias of a mutable place. Writing through a loop binding into a parameter requires an effect such as `mutates players` or `mutates players[..].score`. See [mutating parameters](/functions/defining-functions#mutating-parameters).

The [iteration rule](/advanced/reference-checking#iteration) covers all effects of the body, including calls and writes through aliases. For instance, a loop over `people` cannot call a function declaring `mutates people.size`. The rule also covers effects implied by [relations](/advanced/relations), since deletion writes the fields that point to the deleted item. During iteration over a [derived value](/advanced/reactivity#derived-values), changing one of its dependencies counts as changing the collection. Bind its current value with `let` before the loop to walk a snapshot.

### Compile-time `for`

`@for` unrolls a loop at compile time. Its iterable must be a compile-time value, like one declared with `static` (see [metaprogramming](/advanced/metaprogramming)).

```fa
static fruits = ["apple", "banana", "cherry"]

@for fruit in fruits {
	console.log("Fruit: {fruit}")
}
```

The expanded program contains three calls.

```fa
console.log("Fruit: apple")
console.log("Fruit: banana")
console.log("Fruit: cherry")
```

:::tip
The compile-time syntax applies only to `for`, not to `while`.
:::

### Parallel `for`

A `parallel` loop distributes the iterations across CPU cores, in native executables. Use `parallel(threads = ...)` to choose the number of threads. What the iterations may share and write is given in [parallel iterations](/advanced/concurrency#1-parallel-iterations).

```fa
let numbers = [1, 2, 3, 4]
mutable results: Array<Integer> = [0, 0, 0, 0]

for parallel number, index in numbers {
	results[index] = expensiveComputation(number)
}

for parallel(threads = 2) number in numbers {
	console.log(expensiveComputation(number))
}
```

An iteration can change its own item, and what is at its own index of a mutable array: two iterations never touch the same element. Here, `index` is in bounds of `results` because both arrays have four elements. When the compiler cannot prove the bound, write `try results[index] = ...` (see [errors](/values/errors)).

## `while`

```
while <expression> { <code> }
```

The body runs as long as the expression is `true`. Like every condition, it must be a `Boolean` (see [logical operators](/operations/logical#no-truthiness)).

```fa
mutable remaining = 10

while remaining > 0 {
	remaining -= 1
}
```

### Looping over an optional value

Use `while let` to repeat while an optional expression has a value. The expression is evaluated before each iteration. A fresh name holds the non-optional value for the duration of the body. The binding requires a single name. As with `let`, ordinary values copy and unique values such as tasks and resources move under the ownership rules.

```fa
mutable stack = [1, 2, 3]
while let value = stack.pop() {
	console.log(value, stack.length)
}
```

The first `none` ends the loop. Since `T??` is `T?` (see [optionals](/values/optionals)), popping a stored `none` from `Array<Integer?>` has the same result as popping an empty array. To visit every item of such an array, test `stack.length`.

The condition of a `while` also [narrows](/control-flow/conditionals#narrowing) the values it tests inside the body.

## `loop`

```
loop { <code> }
```

`loop` repeats until a `break`, `return` or `throw` leaves it. A loop without a `break` never ends normally and has type `Never`.

```fa
mutable stack = ["second", "first"]
loop {
	let line = stack.pop()
	if line is none {
		break
	}
	console.log(line)
}
```

### `loop` as an expression

A `break` can supply the result of a `loop`. Its type is the union of the break values, widened like the branches of an [`if`](/control-flow/conditionals#if-as-an-expression). In a loop used as an expression, every `break` must supply a value.

```fa
let target = 20
mutable candidate = 1
let ceilingRoot = loop {
	if candidate * candidate >= target {
		break candidate
	}
	candidate += 1
}
console.log(ceilingRoot) -- 5
```

A `for` or `while` might run zero times. Both reject `break value`. In a `loop` used as a statement, a break value is discarded and gives a warning.

`break`, `continue`, `return` and `throw` have type `Never`. They can appear wherever a value is expected, as in `let size = if text is none { break } else { text.length }`.

## `break` and `continue`

`break` leaves the innermost loop. `continue` skips to its next iteration.

```fa
let numbers = [-1, 2, 101, 3]
for number in numbers {
	if number < 0 {
		continue
	}
	if number > 100 {
		break
	}
	console.log(number)
}
```

`break` and `continue` act on the innermost loop of the current function, including from a [`do` block](/control-flow/do). They cannot cross a function boundary, so an inner lambda or function cannot break out of the surrounding loop. Fa has no labeled loops. A label such as `break outer` gives `E-LOOP-14`. To leave several nested loops at once, put them in a function and use `return`.

```fa
type Cell = String
function findEmptyCell = (
	rows: Array<Array<Cell?>>
): Tuple<Integer, Integer>? => {
	for row, rowIndex in rows {
		for cell, columnIndex in row {
			if cell is none {
				return (rowIndex, columnIndex)
			}
		}
	}
	return none
}
console.log(findEmptyCell([["one", none]])) -- (0, 1)
```

## Iterating with methods

Collection methods can express selection, transformation and accumulation directly. An array callback receives the item and its index. A set supplies its item and a map supplies its key and value. `reduce` passes the accumulator first. A callback can omit trailing arguments. See [callback arguments](/collections/arrays#callback-arguments).

```fa
let numbers = [1, 2, 3, 4]
let evens = numbers.filter((n) => n %% 2 == 0)
let doubled = numbers.map((n) => n * 2)
let total = numbers.reduce((sum, n) => sum + n, 0)
console.log(evens, doubled, total) -- [2, 4] [2, 4, 6, 8] 10
```

Each eager method finishes before the next starts. `find`, `some` and `every` stop once their result is known. A thrown error also stops traversal.

```fa
let numbers = [1, 2, 3, 4]
let total = numbers
	.filter((n) => n %% 2 == 0)
	.map((n) => n * 2)
	.reduce((sum, n) => sum + n, 0)
console.log(total) -- 12
```

A planned optimization can combine a chain of [pure](/functions/defining-functions#pure-functions) callbacks into one pass without an intermediate array. Such callbacks modify nothing outside themselves, throw nothing and perform no input or output. Fusion must preserve observable behavior. In the example below all three `filter` lines print before the first `map` line.

```fa
let numbers = [1, 2, 3]
let doubled = numbers
	.filter((n) => {
		console.log("filter {n}")
		n %% 2 == 0
	})
	.map((n) => {
		console.log("map {n}")
		n * 2
	})
console.log(doubled) -- [4]
```

### Element by element with `values()`

`values()` reads any collection element by element, and `keys()` does so for the keys of a map. Each element goes through the whole chain before the next one is read. Nothing is read once the result is known.

```fa
let numbers = [1, 2, 6, 7]
let firstLarge = numbers
	.values()
	.map((n) => n * 1000)
	.find((n) => n > 5000) -- stops at 6000
console.log(firstLarge ?? 0) -- 6000
```

The steps of a chain are `map`, `filter` and `firstValues`. Their callbacks receive the element alone, without an index. `firstValues(count = 1)` keeps at most the first `count` elements.

```fa
let numbers = [1, 2, 3, 4, 5, 6, 7, 8]
let firstEvens = numbers
	.values()
	.filter((n) => n %% 2 == 0)
	.firstValues(3)
	.toArray() -- stops after the third even number
console.log(firstEvens) -- [2, 4, 6]
```

A chain ends with `toArray()`, `reduce`, `find`, `some`, `every` or a `for` loop. The compiler turns it into one loop, without an intermediate array.

```fa
let numbers = [1, 2, 3]
let doubled = numbers
	.values()
	.filter((n) => {
		console.log("filter {n}")
		n %% 2 == 0
	})
	.map((n) => {
		console.log("map {n}")
		n * 2
	})
	.toArray()
-- prints "filter 1", "filter 2", "map 2", "filter 3"
```

In a `for` loop, the variable names the element of the collection, which the body can change. After a `map`, it names what the callback gave for this round.

```fa
mutable scores: Map<String, Integer> = [("Ana", 4), ("Bao", 12)]
for score in scores.values().filter((score) => score > 10) {
	score += 1
}
console.log(scores) -- [("Ana", 4), ("Bao", 13)]
```

An iterator is not a value. Its chain ends in the expression that starts it, so a variable, a field, a parameter or a result can't hold one (`CL030`). Collect the elements with `toArray()` to keep them.

```fa
let numbers = [1, 2, 3]
let large = numbers.values().filter((n) => n > 1) -- error: CL030
```

The collection follows the rules of a `for` loop while the chain reads it: its structure stays fixed. The callbacks run in turn with each other and with the body of the loop. A reference that one of them uses must therefore stay valid after what the others change.

A callback that can fail makes the chain fail. Write `try` before the chain, also in `for text in try items.values().map(label)`, or handle the error around it.

:::implementation
## Implementation details

### Levels 1 and 2

The [checker](../../packages/checker/src/iteration.rs) evaluates a loop source once. It records the path from a collection to each item binding and prevents structural changes to the collection during iteration. String counters advance by the UTF-16 width of the current code point. [Destructured loops](../../conformance/level-2/destructuring/loops.fa) exercise writes through nested bindings and by index. [Map iteration](../../conformance/level-2/tables/iteration.fa) keeps the key read-only.

[Loop checking](../../packages/checker/src/statements.rs) combines the facts at entry, on later iterations and on each exit. [Lowering](../../packages/lowering/src/ranges.rs) emits the counter test and step for the shared IR. [Callbacks](../../packages/checker/src/callbacks.rs) run eager traversals with early exits for `find`, `some` and `every`. [Error tests](../../conformance/level-2/callback-errors.fa) cover a throwing callback.

### Iterators

The checker writes [one loop](../../packages/checker/src/iterators.rs) for a whole chain, so the lowering and the engines know nothing of iterators. The arguments of the steps run once, before the loop. The [conformance programs](../../conformance/level-7/iterators/) check the order of the callbacks, the changes and the destruction of the elements.

### Writes and cleanup

The [reference checker](../../packages/checker/src/iteration.rs) follows writes through aliases and calls. [Loop cleanup](../../conformance/level-3/destroy/loops.foreign.fa) covers `break` and `continue`. [Parallel loops](../../design/threads.md#the-rounds-of-a-loop) add one check on the final code.
:::
