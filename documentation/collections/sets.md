# Sets

A set stores unordered, unique values. Sets can be mutable or immutable.

Use a set for tags, IDs, points and other values that you compare by content. For objects you need to reference and modify, see [pools](/collections/pools).

A list literal takes its set type from context. Use `Set.from` to infer the type from the elements. See [creating collections](/collections/arrays#creating-collections).

```fa
let numbers: Set<Integer> = [1, 2, 2, 3]
let distinct = Set.from([3, 2, 1])
console.log(numbers.size, numbers == distinct) -- 3 true
```

An object is a value. Two people with the same name and different ages are distinct. Adding a person with the same fields as an existing one leaves the set unchanged.

```fa
type Human = { name: String, age: Integer }
mutable people: Set<Human> = [
	{ name = "John", age = 20 }
	{ name = "Jane", age = 21 }
	{ name = "John", age = 22 }
]

let anotherJohn = Human { name = "John", age = 20 }
console.log(people.add(anotherJohn), people.size) -- false 3
```

Storage can be planned with `from(source, capacity = n)`, the read-only `capacity` property and `reserve(additional)`. See [capacity and reservation](/collections/arrays#capacity-and-reservation) for the shared rules and effects.

## Standard hashing and equality

Sets and [map keys](/collections/maps#keys) compare the complete value by content. The rule follows [structural equality](/operations/logical#equality) with one detail for floats. Key comparison uses **SameValueZero**, so a `NaN` matches another `NaN` and the two signs of zero match. This applies inside objects, tuples and nested collections. Ordinary floating-point `==` still gives `false` for `Float.nan == Float.nan`.

```fa
let values = Set.from([Float.nan, Float.nan, 0.0, -0.0])
console.log(values.size, Float.nan is in values) -- 2 true
let rows: Set<Array<Float>> = [[Float.nan], [Float.nan]]
console.log(rows.size, rows.includes([Float.nan])) -- 1 true
```

A set element must support equality. For example, an object containing a function cannot be a set element. Passing a custom `key` option to `Set.from` or `GrowingSet.from` gives `FN023`. Use a map when the key is separate from the value.

```fa
type User = { id: Integer, name: String }
mutable users: Map<Integer, User> = []
users[1] = User { id = 1, name = "Ana" }
users[1] = User { id = 1, name = "Bao" } -- replaces the value at key 1
```

:::note
Set elements follow the [copy and move rules](/advanced/memory-management#structures). Comparing two elements only reads them. Structural equality never authorizes a copy of unique data.
:::

## Adding and removing

Test membership with `item is in set`, `item is not in set` or `set.includes(item)`. `add` returns whether it inserted a new value. `delete` reports whether it removed one. `take` removes and returns a value or gives `none` when absent.

```fa
mutable tags: Set<String> = ["fa", "docs"]
console.log(tags.add("parser"), tags.add("fa")) -- true false
console.log(tags.delete("docs"), "docs" is not in tags) -- true true
console.log(tags.take("parser"), tags.size) -- parser 1
tags.clear()
console.log(tags.includes("fa"), tags.isEmpty()) -- false true
```

The following effects describe which operations require a mutable receiver and which references they can affect.

| Operation | Effect |
| --- | --- |
| `add`, `delete`, `take`, `deleteWhere`, `clear` | `mutates self` |
| `reserve(additional)` | `mutates self` |
| `includes`, `size`, `capacity`, `find`, `union`, `intersection`, `difference`, `isSubsetOf` | none |

Set elements are read-only even in a mutable set, because their contents determine their identity. To change one, remove it and add the new value. The element type is exact. A `Set<Hero>` cannot stand in for a `Set<Human>` even where a [structural view](/advanced/structural-typing) would accept an individual `Hero`.

## Iteration

Order is unspecified. The loop variable is read-only. Adding or removing elements while iterating over a set is a compile error.

```fa
let tags: Set<String> = ["fa", "docs"]
for tag in tags {
	console.log(tag)
}
```

A callback receives the item. `reduce` passes the accumulator first. `filter` returns a new `Set`, including for a `GrowingSet`. `map` returns an array and keeps duplicate results. Use `Set.from` to merge them. `values()` reads the set [element by element](/control-flow/loops#element-by-element-with-values).

```fa
let tags: Set<String> = ["fa", "js", "docs"]
let lengths = tags.map((tag) => tag.length)
let short = tags.filter((tag) => tag.length == 2)
console.log(lengths.length, Set.from(lengths).size, short.size) -- 3 2 2
console.log(tags.reduce((n, tag) => n + tag.length, 0)) -- 8
```

`find`, `some` and `every` stop once their result is known. A thrown error stops traversal. On a mutable set, `deleteWhere` removes matching values as it visits them. Completed removals survive a later error. See [common methods](/collections/arrays#common-methods).

## Set operations

`union` combines both sets, `intersection` keeps their common values and `difference` keeps the values found only in the first. Each returns a new `Set`. `isSubsetOf` tests whether the second set contains every value of the first. All four leave their inputs unchanged. Two sets are equal when they contain the same values, in any order.

```fa
let a: Set<Integer> = [1, 2, 3]
let b: Set<Integer> = [2, 3, 4]
let c: Set<Integer> = [3, 2, 1]

console.log(a.union(b).size) -- 4
console.log(a.intersection(b).sum()) -- 5
console.log(a.difference(b).includes(1)) -- true
console.log(a.isSubsetOf(b), a == c) -- false true
```

## Stable references

Changing a set can move its elements. `add`, `delete`, `take`, `deleteWhere` and `clear` declare `mutates self`. Declare a reference again before using it after one of these calls. See [owned references](/advanced/owned-references#after-invalidation).

```fa
type Person = { name: String }
mutable people: Set<Person> = [{ name = "Ana" }]
use ana = people.find((person) => person.name == "Ana")
people.add({ name = "Bao" })

console.log(ana?.name) -- error: REF001

use ana = people.find((person) => person.name == "Ana")
console.log(ana?.name) -- "Ana"
```

When you need references that survive modification, use a [`Pool`](/collections/pools) or a [growing collection](/collections/growing-collections) instead.

:::tip
This is why the objects linked by [relations](/advanced/relations) live in a `Pool`, a `Columnar`, a `GrowingPool` or a `GrowingColumnar`, never in a `Set`.
:::

## How it works

The native target finds a value through a hash index. `includes` hashes the complete value and compares the candidates. `add` doubles the index when needed. The planned storage keeps values **inline** in the hash table, so a rebuild will move them. The following costs describe that design.

| Operation | Cost in the native design |
| --- | --- |
| `includes`, `add`, `delete` | constant on average |
| iteration | linear in the capacity of the table |

JavaScript finds a number or a text in constant time, as native code does for every value. It scans the stored values for an object, a tuple or a collection, and in a set that mixes `Integer` and `Int64`. `set.size` counts values. They have no positions. In the native design `set.capacity` counts how many values can fit before rebuilding. For now it [equals `set.size`](/collections/arrays#capacity-and-reservation) on every target.

The [`GrowingSet`](/collections/growing-collections) design keeps values in stable slots so references can survive insertions.

## Key sets

A regular set can restrict its elements to a finite type. Its contents can still change at runtime.

```fa
mutable greetings: Set<"hello" | "world" | "!"> = ["hello", "!"]
greetings.add("world")
console.log(greetings.size) -- 3
```

A **key set** selects fields from a type. Write it with braces, as in `{ foo, nested { bar } }`. The [type functions](/types/type-functions) `Keys` and `DeepKeys` describe the allowed choices. `Pick` keeps the selected fields and `Omit` drops them.

```fa
type MyType = {
	foo: String
	bar: Integer
	nested: {
		baz: Integer
		qux: Integer
	}
}

type Picked = Pick<MyType, { foo, nested { baz } }>
type Omitted = Omit<MyType, { bar }>
let item: Picked = { foo = "a", nested = { baz = 1 } }
console.log(item.nested.baz) -- 1
```

A generic function can take a key set as a compile-time parameter. It can use the selection in the result type and in the call to `pick`.

```fa
type User = { name: String, email: String, password: String }
function select = <Item, keys: Keys<Item>>(item: Item): Pick<Item, keys>
=> pick(item, keys)

let user = User { name = "Ana", email = "ana@example.com", password = "x" }
let published = select<User, { name, email }>(user)
console.log(published.name) -- Ana
```

Compile-time iteration with `@for` is planned for level 7.

```fa planned
function logProperties = <Item, keys: DeepKeys<Item>>(object: Item) => {
	@for key in keys {
		console.log("{key} = {object[key]}")
	}
}

let myObject = {
	foo = 12
	bar = 13
	baz = 14
	nested = {
		foo = 15
		bar = 16
	}
}

logProperties<Type<myObject>, { foo, baz, nested { foo } }>(myObject)
```

The planned expansion produces three `console.log` lines with no runtime lookup at all. See [fields](/types/fields#key-sets) and [generics](/types/generics).

## Choosing a set

- Need unique values and membership tests on primitives or small values? `Set`.
- Need many objects with stable references? [`Pool`](/collections/pools) is planned for level 7.
- Need a fixed set of names known at compile time? A [key set](/types/fields#key-sets), written `{ ... }`.

:::implementation
## Implementation details

### Level 2

The [checker](../../packages/checker/src/tables.rs) rejects keys containing functions. Constructors, membership and [set algebra](../../packages/checker/src/table_methods.rs) share the table operations in the [IR](../../packages/ir/src/program.rs). A set stores its items directly. Inserting a duplicate leaves it unchanged.

The [interpreter](../../packages/interpreter/src/lib.rs) and [JavaScript helpers](../../packages/codegen-js/src/helpers.rs) scan items with recursive SameValueZero comparison. [Structural key cases](../../conformance/level-2/tables/structural-keys.fa) exercise NaN, signed zero, nested maps and ordinary equality. [Key set cases](../../conformance/level-2/key-sets/) cover field selection and projection.

### Level 3

[Set lookups](../../conformance/level-3/references/set-find.fa) share the index search used by arrays. The [checker](../../packages/checker/tests/cases/references/set-find.fa) rejects writes through the resulting reference. A regular set can move its items even on `reserve`. A [growing set](../../conformance/level-3/references/stable-items.fa) preserves them across insertions and reservations.

### Native target

A set is an [array of entry addresses and an index of hashes](../../design/native-code.md#sets-and-maps). Equal values have equal hashes at every depth, and a candidate is compared completely. `delete` lowers the positions that follow its own, so it takes linear time. Iteration reads the entries in insertion order.

### Later work

The planned table keeps the values inline and marks a deleted slot for the next rebuild. A growing set must preserve the stable slots of existing values across a rebuild.
:::
