# Maps

A map associates each key with one value. A list of `(key, value)` [tuples](/values/tuples) takes its map type from context. Use `Map.from` to infer the type from the entries. See [creating collections](/collections/arrays#creating-collections).

```fa
let scores: Map<String, Integer> = [
	("ana", 12)
	("bao", 17)
]

let same = Map.from([("bao", 17), ("ana", 12)])
console.log(scores == same) -- true
```

An empty map needs its type. Use `mutable` to add, replace or remove entries.

```fa
mutable inventory: Map<String, Integer> = []
inventory["apples"] = 3
```

Writing the same literal key twice in a map literal is an error. When keys computed at runtime coincide, the last entry supplies the value. A spread such as `[...scores, ("ana", 14)]` also processes entries in source order.

```fa
let scores: Map<String, Integer> = [("ana", 12)]
let revised: Map<String, Integer> = [...scores, ("ana", 14)]
console.log(scores.get("ana"), revised.get("ana")) -- 12 14
```

Storage can be planned with `from(source, capacity = n)`, the read-only `capacity` property and `reserve(additional)`. See [capacity and reservation](/collections/arrays#capacity-and-reservation) for the shared rules and effects.

:::note
A map moves at its last use. Write `copy` to keep two independent maps. Each stored key and value follows its own [ownership rules](/advanced/memory-management#structures).
:::

## Access and update

Use `map[key]` when the key must exist. If the compiler cannot prove its presence, the read throws `KeyNotFound` on a miss. Propagate it with `try` or handle it with `catch`. See [errors](/values/errors).

```fa
function scoreOf = (scores: Map<String, Integer>, name: String): Integer
	throws KeyNotFound
=> try scores[name]

let scores: Map<String, Integer> = [("ana", 12), ("bao", 17)]
console.log(scores["ana"]) -- 12
let cleoScore = scoreOf(scores, "cleo") catch _ => 0
console.log(cleoScore) -- 0
```

A map literal proves the presence of its literal keys. A successful `scores.includes(name)` or `name is in scores` also proves presence when the key is a literal or an immutable binding. The proof belongs to the tested map and key. Changing the set of keys can invalidate it. With references, the compiler also knows the key of a reference returned by [`getOrInsert`](#default-values).

```fa
function report = (scores: Map<String, Integer>, name: String) => {
	if name is in scores {
		console.log(scores[name]) -- no try needed
	}
}
report([("ana", 12)], "ana")
```

Use `get` when absence is expected. It returns an [optional](/values/optionals) value. A missing key and a stored `none` both give `none`. A membership test distinguishes the two.

```fa
let scores: Map<String, Integer?> = [("ana", none)]
console.log("ana" is in scores, scores.get("ana")) -- true none
console.log("cleo" is not in scores, scores.get("cleo") ?? 0) -- true 0
```

A plain assignment `map[key] = value` replaces the value or adds an entry. Only the last step of this assignment can insert a missing key. A field update such as `people[name].age = 9`, a compound assignment such as `visits[name] += 1` and a merge such as `people[name] .= { age = 9 }` all read the entry first. If the key is missing the read fails before evaluating the right side and the map stays unchanged.

```fa
type Person = { age: Integer }
function birthday = (name: String): Integer
	throws KeyNotFound
=> {
	mutable people: Map<String, Person> = [("ana", { age = 12 })]
	try people[name].age += 1
	(try people[name]).age
}
console.log(birthday("ana") catch _ => 0) -- 13
console.log(birthday("bao") catch _ => 0) -- 0
```

## Adding and removing

```fa
mutable inventory: Map<String, Integer> = []
inventory["apples"] = 3
inventory["oranges"] = 2
console.log(inventory.delete("apples")) -- true
console.log(inventory.take("oranges")) -- 2
console.log(inventory.take("oranges")) -- none

inventory["oranges"] = 2
console.log(inventory.includes("oranges"), inventory.size) -- true 1
inventory.clear()
console.log(inventory.isEmpty()) -- true
```

`delete` reports whether it removed a key. `take` returns the removed value or `none` if the key was absent. `deleteWhere` removes entries selected by a predicate. All these operations require a mutable map.

## Iteration

A loop can destructure each entry into its key and value. The key is always read-only. Writing through the value in a loop over a mutable map updates the entry.

```fa
mutable scores: Map<String, Integer> = [("ana", 12), ("bao", 17)]
for (name, score) in scores {
	score += name.length
}
console.log(scores.get("ana"), scores.get("bao")) -- 15 20
```

Iteration order is unspecified. Adding or removing keys during iteration is a compile error. To iterate over keys or values separately, use `keys()` or `values()`. They read the map [element by element](/control-flow/loops#element-by-element-with-values). Write `users.keys().toArray()` to keep the keys.

```fa
let users: Map<Integer, String> = [(1, "Ana"), (2, "Bao")]
for id in users.keys() {
	console.log(id)
}
for name in users.values() {
	console.log(name)
}
```

### Callbacks

A map supplies `(key, value)` to `map`, `filter`, `find`, `some`, `every` and `deleteWhere`. A callback can omit trailing parameters. `reduce` supplies the accumulator first. `find` returns the first matching `(key, value)` tuple or `none`. `map` keeps the keys and transforms the values. Both `map` and `filter` return a new `Map`, including when called on a `GrowingMap`.

```fa
let users: Map<Integer, String> = [(1, "Ana"), (2, "Bao")]
let labels = users.map((id, name) => "{id} - {name}")
let second = users.find((id) => id == 2)
let total = users.reduce((sum, _id, name) => sum + name.length, 0)
console.log(labels.get(1), second, total) -- 1 - Ana (2, "Bao") 6
```

`find`, `some` and `every` stop once the result is known. A thrown error also stops traversal. Earlier deletions by `deleteWhere` remain in effect. See [common methods](/collections/arrays#common-methods).

## Default values

`getOrInsert(key, value)` reads an existing entry or inserts and returns the supplied default. Both arguments are evaluated once, in source order, even when the key already exists. The unused default then follows normal cleanup rules, including destruction or task cancellation where applicable.

```fa
mutable counts: Map<String, Integer> = []
for word in ["tea", "coffee", "tea"] {
	let previous = counts.getOrInsert(word, 0)
	counts[word] = previous + 1
}
console.log(counts.get("tea")) -- 2
```

The result is the value in the map, so a method can change it directly.

```fa
mutable positions: Map<String, Array<Integer>> = []
for word, index in ["tea", "coffee", "tea"] {
	positions.getOrInsert(word, []).push(index)
}
console.log(positions) -- [("tea", [0, 2]), ("coffee", [1])]
```

Bind the result with `use` to assign it. A `let` binding stores its own value.

```fa
mutable counts: Map<String, Integer> = []
for word in ["tea", "coffee", "tea"] {
	use count = counts.getOrInsert(word, 0)
	count += 1
}
console.log(counts.get("tea")) -- 2
```

## Keys

A key needs well-defined equality. Numbers, strings, booleans, enumerations, tuples and objects can be keys. A function, task, reference or [thread-safe handle](/advanced/concurrency#thread-safety-and-synchronization) anywhere in a key prevents comparison.

Map keys use the same [structural comparison](/collections/sets#standard-hashing-and-equality) as set elements. Two `NaN` keys match, and both signs of zero denote one key. This applies at every depth. Map equality compares keys independently of order and compares their corresponding values with ordinary `==`. A `NaN` value therefore differs from itself.

```fa
let labels: Map<Float, String> = [(Float.nan, "missing"), (0.0, "zero")]
console.log(labels.get(Float.nan), labels.get(-0.0)) -- missing zero
```

Keys are read-only even in a mutable map. Their type is exact. A `Map<Hero, Integer>` cannot stand in for a `Map<Human, Integer>` even where a [structural view](/advanced/structural-typing) would accept an individual `Hero`.

```fa
let byPoint: Map<Tuple<Integer, Integer>, String> = [
	((0, 0), "origin")
]
```

## Stable references

The [reference rules](/advanced/reference-checking) give every value a stable slot. Adding a key leaves other values in place. Writing `map[key] = value` declares `mutates self[key], self.size` because it can add a key. The read before `+=` or `.=` ensures those operations only need `mutates self[key]`. Replacement invalidates references into memory owned by the old value. Flat items such as integers own no such memory. `getOrInsert` only adds a key and declares `mutates self.size`.

A reference bound with `use` survives an insertion.

```fa
mutable scores: Map<String, Integer> = [("ana", 10)]

use score = scores.get("ana") -- `(Integer in scores)?`

scores["bao"] = 7 -- adding a key keeps other values in place

if score is not none {
	console.log(score) -- 10
}
```

Removing a key invalidates references to its value. When the compiler knows that two keys differ, deleting one leaves references to the other valid. Otherwise, [declare the reference again](/advanced/owned-references#after-invalidation) before using it.

```fa
function remove = (loser: String) => {
	mutable scores: Map<String, Integer> = [("ana", 10), ("bao", 7)]
	use score = scores.get("ana")
	scores.delete("bao") -- a different key
	console.log(score) -- 10

	scores.delete(loser) -- `loser` may be "ana"
	console.log(score) -- error: REF001

	use score = scores.get("ana")
	console.log(score) -- the new lookup may return none
}
```

`deleteWhere` and `clear` declare `mutates self` and invalidate every reference into the map.

| Operation | Effect |
| --- | --- |
| `map[key] = value` | `mutates self[key], self.size` |
| `getOrInsert(key, value)` | `mutates self.size` |
| `delete(key)`, `take(key)` | `invalidates self[key]` |
| `deleteWhere`, `clear` | `mutates self` |
| `reserve(additional)` | `mutates self.capacity` |
| `map[key]`, `get`, `includes`, `size`, `capacity`, `keys`, `values` | none |

In the native design, `Map<String, Integer>.from([], capacity = 1000)` requests room for 1000 keys. `reserve(additional)` requests room for that many more entries and leaves all references valid.

## How it works

The native target finds a key through a hash index, and an entry never moves. The planned storage keeps entries in stable [pages](/collections/pools#how-it-works). A separate hash index holds their slot numbers. Lookup hashes the key, follows each candidate slot and compares the complete key. Insertion fills a free slot and records it in the index. Rebuilding the index at twice its size leaves entries in place. This costs one indirection per lookup and preserves references across insertions.

Iteration walks entry pages and skips free slots using each page's occupancy bitmap. The following costs describe that design.

| Operation | Cost |
| --- | --- |
| `map[key]`, `get`, `includes` | constant on average |
| `map[key] = value`, `getOrInsert` | constant on average |
| `delete(key)` | constant on average |
| iteration | linear in the number of slots |

JavaScript finds a key that is a number or a text in constant time, as native code does for every key. It scans the entries for a key that is an object, a tuple or a collection, and in a map that mixes `Integer` and `Int64`. `map.size` counts keys. Entries have no numeric positions.

## Maps versus objects

An object has a fixed set of fields known at compile time. A map has keys discovered at runtime.

```fa
type Settings = { host: String, port: Integer } -- known fields
let headers: Map<String, String> = []           -- arbitrary keys
```

If you find yourself writing `Map<String, Item>` with a fixed set of keys, use an object or a [`Record`](/types/type-functions#recordkeys-item) to check those names at compile time.

:::implementation
## Implementation details

### Level 2

The [checker](../../packages/checker/src/tables.rs) represents an entry as a tuple, rejects duplicate literal keys and tracks proofs of key presence against the tested map value. The [write path](../../packages/checker/src/table_methods.rs) evaluates the receiver and arguments once. An indexed read or nested update uses the checked key lookup and a `KeyNotFound` path when necessary.

The [IR](../../packages/ir/src/program.rs) distinguishes maps, sets and arrays. The [interpreter](../../packages/interpreter/src/lib.rs) and [JavaScript helpers](../../packages/codegen-js/src/helpers.rs) scan entries with recursive key equality. Replacement preserves the number of entries. A [map iteration](../../conformance/level-2/tables/iteration.fa) can write the value in place. [Callback tests](../../conformance/level-2/tables/callbacks.fa) cover key and value arguments, projection and error propagation.

### Level 3

The [checker](../../packages/checker/src/table_methods.rs) saves the key once. A [reference to a map value](../../conformance/level-3/references/map.fa) follows its key even when removing another entry changes the position in the dense table. [Replacing or removing a value](../../conformance/level-3/destroy/map.foreign.fa) releases the old value unless ownership passes to the caller.

### Native target

Each entry has a [block of its own](../../design/native-code.md#sets-and-maps), so a reference to a value survives the insertion and the removal of other keys. An array holds the addresses of the entries and an index gives the position of a hash. `delete` lowers the positions that follow its own, so it takes linear time.

### Later work

The [pages](/collections/pools#how-it-works) replace a block per entry and make a removal constant. The current representation promises no iteration order.
:::
