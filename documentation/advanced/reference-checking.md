# Reference checking

This page is the specification of the reference checker: the part of the compiler that decides, for every local reference, whether it is still valid where it is used. [Owned references](/advanced/owned-references) and [relations](/advanced/relations) explain the model with examples; this page states the rules precisely. Every compiler version accepts exactly the programs these rules accept: a smarter analysis that would accept more programs is not allowed, so that a program that compiles today compiles everywhere.

The checker runs on every target, before any code is generated. It has no runtime counterpart: there is no generation counter and no liveness check.

## Vocabulary

- A **place** is a memory location that holds a value: a local value, a parameter, a module-level value, a field of a place, an element of a collection, the characters of a string, the payload of a union.
- A **local reference** is a name that designates a place without owning it: a `use` or `mutable use` alias, a parameter, a loop variable, a `when … as` binding of a place (unless its value is loaded: a number, a boolean, a member of an enumeration). "Reference" means local reference on this page; a reference stored in a field is a relation or an explicit [link](/advanced/relations#links-without-a-reverse-side).
- A reference is **valid** or **invalidated**. Using an invalidated reference (reading it, writing through it, passing it, moving another reference from it) is a compile error that names the operation that invalidated it.
- A **fact** is what the checker knows about a value at a point of the program: an exact literal, an integer range, a narrowed union member (see [range analysis](/values/numbers#range-analysis) and [narrowing](/control-flow/conditionals#narrowing)). The facts used here are listed in [may designate](#may-designate).

## Places and paths

Effects name places with **paths**. The same paths describe the place each reference designates.

```
path   = root { "." field | ".#" field | "[" index "]" | "[" range "]" | "[..]" }
root   = parameter | "self" | module-level value | requirement name
index  = term [ ("+" | "-") integer literal ]
term   = literal | parameter | root ".length" | root ".size"
range  = [ index ] ( ".." | "..=" ) [ index ]
```

- `[index]` designates the element at an index (`Array`, `GrowingArray`, `OrderedColumnar`, `String`) or at a key (`Map`, `GrowingMap`): `self[key]`.
- `[range]` designates the elements whose index is in the range: `self[index..]`.
- `[..]` designates every element: `mutates players[..].score` mutates the score of every player, and nothing else.
- `length` and `size` are read-only fields of a collection: `mutates people.size` says that elements may be added, without moving any.
- An effect lists several paths separated by commas: `mutates self.firstChild, self.lastChild`.

```fa
type Player = { name: String, score: Integer }

function resetScores = (players: Array<Player>) mutates players[..].score => {
	for player in players {
		player.score = 0
	}
}
```

Inside a body, the checker names every place from these roots, and from the function's own local values. A local reference stands for the place it designates; an element whose index or key isn't known is `[..]`; a place reached through a relation field starts again at the collection of the target: in `node.next?.data`, where `next: (Node in self.#nodes)?`, the place is `self.#nodes[..].data`.

The paths of an effect are evaluated with the values before the call: `Array.pop` declares `invalidates self[self.length - 1]`, the last element before it is removed. A path that designates no element (`pop` on an empty array) invalidates nothing. A call applies its effects on every exit, including when it throws.

### Owning edges

Each step of a path is an **edge**. An edge **owns memory** when the value it leads to may be destroyed or replaced by a mutation of the value it starts from:

| Edge | Owns memory |
| --- | --- |
| an element of a collection: `[index]`, `[key]`, `[range]`, `[..]` | yes |
| the characters of a string (a slice `text[1..3]`) | yes |
| the payload of a union or of an optional, including after narrowing, and the children of a recursive type | yes |
| a field of an object: `.field`, `.#field` | no: the field is stored inline |
| `.length`, `.size` | no |

A type is **flat** when no path below it goes through an owning edge: a primitive, a union of literals, a relation reference, an object whose fields are all flat. Any other union is not flat, even when it holds no heap memory (`Integer?`, `Union { Circle = { radius: Float }, Square = { side: Float } }`): changing the member changes what its payload is. A relation reference is flat because `use` never points into it: it binds its target (see [`use` and `mutable use`](#use-and-mutable-use)).

### Mutations

`mutates P` gives a new value to `P`, which stays a valid place. It invalidates a reference `R` if and only if `R` is strictly below `P` and the path from `P` to `R` goes through at least one owning edge.

```fa
type Pet = { name: String }
type Person = { name: String, age: Integer, pets: Array<Pet> }

mutable people = [
	Person { name = "Ana", age = 31, pets = [Pet { name = "Rex" }] }
]

use person = people[0] -- the place `people[0]`
use age = people[0].age -- no owning edge below `people[0]`
use initials = try people[0].name[0..1] -- the characters, an owning edge
use pet = try people[0].pets[0] -- the array element, an owning edge

people[0] = Person { name = "Bao", age = 12, pets = [] }
console.log(person.name, age) -- Bao 12
-- `initials` and `pet` are invalidated
```

A reference above `P` stays valid too: after `mutates people[0]`, a reference to `people` itself is still the same array. Mutating a flat place (`mutates people.size`, `mutates player.score`) invalidates nothing.

The type that decides the owning edges is the type of the path as the callee declares it, with the type arguments of the call substituted. A function `(person: { age: Integer }) mutates person` can only write `age`, so it invalidates nothing in the caller, whatever the other fields of the argument. Inside a generic body, a value of a type parameter is never flat.

### Invalidations

`invalidates P` means that the place `P` may disappear, or designate another element. It invalidates a reference `R` if and only if `R` may designate `P`, or a place below `P` (see [may designate](#may-designate)). `invalidates self[index..]` covers every index from `index` on.

`invalidates P` implies `mutates P`. When `P` is a parameter typed `T in c` (`invalidates element` in `Pool.delete`), it also implies `mutates c.size`: the collection loses an element. For [facts about the count](/functions/contracts#changes-to-mutable-values), every effect that permits removing an element may change the owner's `length` or `size`, including an array invalidation such as `pop`. This does not invalidate references to other elements.

### What a body may do

A function with a block body or an explicit [`ensures`](/functions/contracts#writing-a-contract) must declare effects covering every effect of the body. Other expression bodies infer them. A declared path covers the paths below it; `[..]` covers every index and key; a declared effect covers its implied effects (see [relations](#relations)). Effects on the function's own local values are not effects of the function. Neither are the changes of an element that the body itself adds to a pool, since nothing else designates it yet: its removal only `mutates pool.size`.

Every declared `mutates` path must also cover an effect that the body actually performs. Declaring an unused mutation is an error, including on a single-expression body or a function with an explicit function type. The covering rules still allow `mutates player` for a body that writes `player.score`.

`mutates rows` also covers a write to a parameter `item: Row in rows`, since the item is inside `rows`. When the item may be an element of a set, a key, a read-only field or a place of another type, name it with `mutates item`: the caller then checks the place it gives.

## May designate

The checker keeps, for each reference, its **owner** (the collection or string it points into, see [reference types](#reference-types)), its path below the owner, and an **identity** for each index or key on that path. An identity is one of:

- an **exact value**: a literal, or a value whose exact literal is a fact (`people[0]`, `scores.get("ana")`);
- an **integer range**, from the type or the facts of the index (see [range analysis](/values/numbers#range-analysis));
- a **symbol plus an offset**: an immutable binding (`let`, a parameter) or the `length` of a collection that hasn't changed since, plus a constant (`people[index + 1]`, `people[people.length - 1]`);
- **fresh**: the reference was returned by a call that creates a new element (below);
- **unknown**.

The identity is taken when the reference is created: a later change of a `mutable` index doesn't change it. A fact about a collection's `length` is dropped when the length changes.

Two places **may designate** the same place unless the checker proves them distinct with one of these rules, applied at the first step where their paths differ:

1. Different fields, or different roots: two local values, two parameters, a parameter and a module-level value. Parameters are distinct because of the rule on [arguments that alias](#arguments-that-alias), except a parameter typed `T in p`, which is inside `p`.
2. Two exact values that differ, two integer ranges that don't intersect, or the same symbol with different offsets. Against a range path (`[a..]`, `[a..b]`), an index is distinct when the same comparisons prove it below the start or above the end. Two range paths of one collection are never proved distinct: `items[0..2]` and `items[2..4]` may overlap.
3. One of them is fresh, and the other existed before the call that created it: a fresh reference is distinct from every reference live before its call, and from every later fresh reference.
4. Their owners are distinct by rules 1 to 3 (`towns[0].people` and `towns[1].people`).

These are the only rules for proving distinct identities. [Contracts](/functions/contracts) supply ranges and exact values to them. An ordering between two different symbols alone does not establish distinct identities here. A guarantee about a value never restores an invalidated reference.

**Fresh references** are returned by the built-in `add` of `Pool`, `GrowingPool`, `Columnar` and `GrowingColumnar`, and by a function whose every returned reference provably comes from such an `add` in its body, or from another function that returns fresh references. Freshness is inferred, and is part of the function's interface, like its inferred effects. A call through a function value never returns a fresh reference. An element that one round of a loop added is not fresh for the next rounds, which only know that it was there before they started.

A reference to a whole element is needed to remove it from a pool: `delete(element)`, `take(element)` and a call that `invalidates element` refuse a place inside the element, and a parameter `element: T in c` when a `T` can hold another `T` (`REF020`). A local function can remove an object that it takes from the code around it. It can't remove a number or a text taken this way, nor give it to a parameter typed `T in c`: the function finds the element again, or receives the collection and the element.

Other identity facts don't cross a user function: a reference returned by `pick(people, 2)` has an unknown index. Built-in operations keep them: `getOrInsert(key)` returns a reference whose key is the identity of `key`.

```fa
type Person = { name: String }
function example = (index: Integer<min = 0, max = 2>) => {
	mutable people: Array<Person> = [
		{ name = "Ana" }, { name = "Bao" },
		{ name = "Cleo" }, { name = "Dan" }
	]

	use current = people[index]
	use last = people[3]

	people.delete(index + 1)

	console.log(current.name) -- valid, `index` is below `index + 1`
	console.log(last.name) -- error, 3 can be at or above `index + 1`
}
```

## Control flow

The checker walks the structured code once, applying the effects of each operation in evaluation order. Its state holds, for each reference, whether it is valid, its identity, and for a `mutable use`, the set of places it may designate.

- **Branches** (`if`, `when`, `catch` handlers, the right side of `and`, `or` and `??`): after the branches, a reference is invalidated if it is invalidated in any branch. A reference that is only maybe invalidated counts as invalidated. A `mutable use` may designate any place it designates in one of the branches.
- A branch that ends with `return`, `throw`, `break` or `continue` doesn't reach the code after the branches.
- **Loops** (`for`, `while`, `loop`) are analysed to a fixpoint: the state at the start of the body joins the state before the loop and the state at the end of every iteration (and every `continue`); the state after the loop joins the exits and every `break`. The state is finite (identities follow the widening of [range analysis](/values/numbers#range-analysis)), so the fixpoint is reached.
- A **non-escaping closure** runs during the call it is passed to: its effects are effects of that call, and the references it captures are used during that call (see [arguments that alias](#arguments-that-alias)). Inside its body (a lambda's, or a function's declared in a block), a captured reference is valid when the body starts, and the body's operations, its calls of other local functions included, invalidate it as they would a reference declared in the body. An escaping closure owns immutable captures under the copy/move rules (explicit snapshots for borrowed collections, no unique captures), and holds no reference: it copies a captured reference to a value it copies (a number…), it can't capture a reference to a value it doesn't copy (`MEM004`), and it can't write a captured name (`REF021`, see [closures](/functions/defining-functions#closures)).

### Declaring again

- A `use` reference that is invalidated, or maybe invalidated, may be declared again with `use` in the same scope. Declaring again a valid reference is an error.
- A declaration in an inner block (a branch, a loop body) is a new name that ends with that block: after the block, the outer reference is still invalidated. To repair a reference from inside a branch or a loop, declare it with `mutable use` and move it with `reuse`.
- A declaration again may change the type: `Person in people` can become `(Person in people)?`.
- A `mutable use` is never declared again: it is moved with `reuse`, which makes it valid.

## Reference types

The type of a reference is `T in path`: `T` is the type of the designated value, and `path` names its owner, the nearest collection or string that contains the place.

| Declaration | Type |
| --- | --- |
| `use someone = persons[1]` | `Person in persons` |
| `use age = people[0].age` | `Integer in people` |
| `use pet = people[0].pets[0]` | `Pet in people[0].pets` |
| `use middle = text[1..3]` | `String in text` |
| `use score = scores.get("ana")` | `(Integer in scores)?` |
| `use address = user.address` (not inside a collection) | `Address`: an alias, tracked like any reference, that can't be returned |

- The type of a `use` is inferred, and may be written: `use someone: Person in persons = persons[1]`. It is written in full in parameters, return types, relation fields and link fields.
- The path after `in` follows the grammar of [paths](#places-and-paths). At a call, the parameter names in the callee's reference types are replaced by the argument paths: `firstPerson(persons: Array<Person>): (Person in persons)?` called as `firstPerson(town.people)` returns a `(Person in town.people)?`. When that argument isn't a place (a temporary), the result can only be copied with `let`. The argument must hold exactly the type of the parameter: a function that returns a `(Human in people)?` cannot receive an `Array<Hero>` (`REF006`), but a generic function can.
- `T` is the type that the collection stores. Write `(T in path)?`, not `T? in path`, for a reference that may be absent. A parameter can also show [fewer fields](/advanced/structural-typing#mutating-through-a-narrower-type) of the stored type, as in `item: Label in heroes`, when one stored type fits. Any other type is refused (`REF006`).
- A parameter can be typed by another parameter: in `(self, node: Node in self.#nodes)`, the argument of `node` must be a reference into the argument of `self`. Private paths like `self.#nodes` may appear in a public signature: the caller holds a `Node in list.#nodes`, but can't read `list.#nodes`.
- Owners are identified by their path, with the identities of [may designate](#may-designate): `town1.people` and `town2.people` are two owners; `towns[i].people` and `towns[j].people` may be the same one.
- Inside a type, a field type names a collection of the enclosing value: in `type Town = { people: Pool<Person> = [] ... }`, the field `bestFriend: (Person in people)?` of an element reached as `Person in town.people` has the type `(Person in town.people)?`.
- A function returns a reference only when its declared return type says `in`, and the path after `in` starts at a parameter or a module-level value. With an inferred return type, it returns a copy. A returned reference is valid after the effects of the call.

## `use` and `mutable use`

- `use x = place` makes `x` an alias of the place. When the place holds a relation reference (a direct side, a one-to-one reverse side, an owner field), `x` designates the **target**, not the field: after `use next = node.next`, a write to `node.next` doesn't change `next`.
- `use x = call(...)` binds the reference the call returns: `pool.add(...)`, `scores.get(key)` (an optional reference), `people.find(...)`, or a function whose return type says `in`. A `try` before the call or the place doesn't change this.
- Any other expression after `use` is an error: `use x = 5`, `use x = makePerson()`, `use x = if ready { a } else { b }`. Use `let` to copy a value, or `mutable use` and `reuse` to choose between places.
- `use x = owner.child?.name` is an error too, since `?.` computes an optional value. Test `owner.child` first, then declare `use x = owner.child.name`.
- `let x = reference` copies the designated value.
- `use { name, age } = person` declares one alias per field.
- A `mutable use` can be declared on an immutable collection: it designates read-only places, and can be moved with `reuse`. `reuse x = ...` takes the same forms as `use`, and must give the declared type, with the same owner: `none` if the type is optional.
- `use y = x`, where `x` is a `mutable use`, designates the place `x` designates at that moment: a later `reuse x` doesn't move `y`.
- A reference that [may designate nothing](#a-reference-that-may-designate-nothing) can't be written until a test proves it designates a place.
- References to the elements of a `Set` or `GrowingSet` and to the keys of a `Map` or `GrowingMap` are read-only, including loop variables over a `mutable` collection: changing them would change their place in the table. A function cannot declare `mutates item` for a parameter `item: Item in items` when `items` is a set (`REF014`). These element types are invariant under [structural views](/advanced/structural-typing): a `Set<Hero>` is not a `Set<Human>`.
- A local collection of references (`Array<Person in people>`) is not allowed in this version: keep indices, or declare a relation `Pool`.

### A reference that may designate nothing

A reference bound from a lookup that may find nothing (`get`, `find`, a function returning an optional reference), or moved with `reuse x = none`, **may designate nothing**. This is a fact of the reference, not of its type: `use slot = values[0]` on an `Array<Integer?>` designates a place that exists and holds an optional, while `values.get(index)` may designate no place at all, and both have the type `Integer?`.

- Reading such a reference is allowed: when it designates nothing, it reads as `none`.
- Every **write** through it is an error: an assignment, a compound assignment, `.=`, a call that mutates or invalidates it (as the receiver or as an argument). A lookup given itself to a `mutates` reference parameter is such a write: `replace(values, values.get(index), 0)` is an error, as `use slot = values.get(index)` then `replace(values, slot, 0)` is.
- A test proves it designates a place, exactly as it narrows an optional: `if slot is not none { … }`, `assert slot is not none`, an early exit when `slot is none`, a `while` or a `when`. The proof ends where the narrowing ends, and at `reuse`. After branches, a reference that may designate nothing in one of them may designate nothing; loops reach a fixpoint like the rest of the state.
- There is no check at run time: a program that passes the checker never writes through a reference that designates nothing.

```fa
function reset = (values: Array<Integer?>, index: Integer) mutates values => {
	mutable use slot = values.get(index)
	slot = 0 -- error: `slot` may designate nothing (when `index` is out of bounds)
	if slot is not none {
		slot = 0 -- valid: `slot` designates an element of `values`
		slot = none -- valid: the element exists, and holds an optional
	}
}
```

## Module-level references

A module-level reference (declared at the top of a file, or as a member of a namespace) that can be invalidated is read only by the **top-level code of the file** that declares it: its statements, and the lambdas they call without storing them. A function or a method (hoisted, it can run from anywhere), a `watch` block, a `derived` value, a test, a started block and a lambda that escapes can't read it (`REF023`, and `REF011` for a `mutable use`).

A reference can be invalidated when it is a `mutable use` (`reuse` moves it), or when its place is in memory owned by a value that is not a `let`: its path from that value crosses an [owning edge](#owning-edges) (an element of a collection, a slice of a string, the payload of a union or an optional, a recursive child). A reference into a `let` value, or an alias of a field (`use address = user.address`), is read freely.

A `when … as` binding that borrows part of a `derived` value is valid until a write to one of its inputs. To keep the part across a write, copy it with `let` before the write.

```fa
mutable numbers = [1, 2, 3]
use first = numbers[0]

function read = (): Integer => first -- error, `numbers` could change

-- Take it as a parameter or look it up inside the function.
function readParameter = (item: Integer in numbers): Integer => item
function readInside = (): Integer => {
	use item = numbers.get(0)
	item ?? 0
}

console.log(readParameter(first), [1, 2].map((value) => value + first))
```

The verdict depends only on the declaration and on where the read is written: never on the calls of the function, nor on the target. A lambda given to a function that keeps it (stores it in a collection, a field, an escaping closure, see [functions as parameters](/functions/defining-functions#functions-as-parameters)) escapes too.

A file of a package has no top-level statements: there, such a reference is read only by the initializers of the file's values. A `mutable use` can still be moved by a function (`reuse`), but nothing reads it afterwards, so declare it inside the function that uses it instead.

## Iteration

While a `for` loop iterates over a collection place `L`, its body can't:

- mutate `L`, or a place above `L`: `mutates P` where `L` may designate `P` or a place below `P`;
- mutate `L.length` or `L.size`;
- move with `reuse` the reference that `L` starts from;
- invalidate a place that may designate an element of `L`.

A loop inside a closure follows the same rules for collections the closure captures. Writing the elements, or places inside them, is allowed: `player.score += 1`, `scores[index] = 0`. Implied effects count (see [relations](#relations)). The same rules hold for the callbacks of an [iterator](/control-flow/loops#element-by-element-with-values) over `L`.

Nor can the body wait (`await`) when `L` is below a module-level `mutable` or `state` value: another task may change it meanwhile (without an `await`, such a loop [keeps the thread](/advanced/concurrency#letting-other-tasks-run): no other task runs before it ends). This includes a `derived` collection when another task can change one of its inputs. Loop over a copy (`for name in copy names`: the loop iterates the copy, not `L`) or a local. The top level of a program may wait in a loop over a value that no function nor block of its file changes, as it may [lend it](/advanced/concurrency#tasks-and-references).

## Relations

Writing or deleting linked objects changes other objects too. These **implied effects** are effects of the operation, like its declared ones: they count for the [iteration](#iteration) rule, for "calling a mutating function requires a `mutable` value", for [arguments that alias](#arguments-that-alias), and for [task conflicts](/advanced/concurrency#tasks-and-references). A signature declares the direct effects only; the implied ones follow from them.

In the table, a relation has a direct side `f` on the elements of a holder collection `H`, pointing into a target collection `C`, and a reverse side `r` on the elements of `C`. `H` and `C` are paths with the same owner as the operated collection (`town.people`). An owner field `g` is a field of the owner `o` of `C`.

| Operation | Declared effect | Implied effects |
| --- | --- | --- |
| `x.f = t`, one-to-many (`r: Pool<C->f>`) | `mutates x.f` | `mutates C[..].r`: the old and the new target |
| `x.f = t`, one-to-one (`r: (C->f)?`) | `mutates x.f` | `mutates C[..].r`, `mutates H[..].f`: the previous holder of `t` becomes `none` |
| `x.f = t`, symmetric | `mutates x.f` | `mutates C[..].f`: `t`, and the previous partners of `x` and `t` |
| `x.f.add(t)`, `x.f.delete(t)`, `x.f.clear()`, many-to-many (`r: Pool<in C->f>`) | `mutates x.f` | `mutates C[..].r` |
| `o.g = t`, owner field | `mutates o.g` | none |
| `c.add(value)` | `mutates c.size` | when the value sets direct sides: `mutates c[..].f` for each of them, and the implied effects of writing them. A signature declares both |
| `c.delete(e)`, `c.take(e)` | `invalidates e` | `mutates c.size`; for each relation whose target collection is `c`: `mutates H[..].f` (the direct sides that pointed at `e` become `none`, or lose `e`); for each relation held by the elements of `c`: `mutates C[..].r` (`e` leaves the reverse sides of its targets); `mutates o.g` for each owner field into `c` |
| `c.deleteWhere(...)`, `c.clear()`, `c = ...`, any `mutates c` | `mutates c` | the implied effects of `delete`, for every element |
| destroying the owner of both collections | | none: both sides are destroyed together |

```fa
for friend in ana.friends {
	town.people.delete(friend) -- error: deleting `friend` removes it from `ana.friends` (implied `mutates town.people[..].friends`), which is being iterated
}
```

Deleting a user of `blog.users` writes `blog.posts[..].author`: `blog` must be `mutable`, which it is to delete from `blog.users`. With module-level collections, `posts` must be declared `mutable` too. A function that receives the collection alone (`users: Pool<Blog.User>`) can't change it when it has links, because the function doesn't see them (`REL016`): it receives the owner.

### Writing relation fields

- A direct side is written only through a reference typed `T in H`, where `H` is the holder collection of the relation (the collection its reverse side names), and its new target must be a reference typed `U in C`, with the same owner as `H`. Linking the elements of two different owners (two `Town`s) is therefore an error, unless the relation's collections are module-level values.
- In a copy, or in an element of another collection, relation fields are `none` (or empty) and read-only: writing them is an error.
- A reverse side is never written.

## Arguments that alias

A place that a call mutates or invalidates must not overlap any other argument of the same call. When the call changes it through an argument, it must not overlap either any `requires` value the callee uses, any module-level value the callee reads or mutates, or anything a function given to the call uses from outside itself. Two places overlap when one may designate the other or a place below it. "May overlap" is an error. The places a call mutates are the paths of its declared effects, with the argument paths substituted, and their implied effects.

```fa
mutable numbers = [1, 2, 3]

numbers.push(numbers[0]) -- error: `push` mutates `numbers`, and its argument `numbers[0]` is inside `numbers`

let first = numbers[0]
numbers.push(first) -- valid: `first` is a copy
```

Two overlaps are allowed, because the callee's signature declares them, so the callee checks its body knowing them:

- the argument of a parameter typed `T in p` is inside the argument of `p`, or inside the module-level value `p` (`people.delete(ana)`, `list.remove(node)`);
- an implied effect on `C[..].f` overlaps the argument of a parameter typed `T in C`: [`befriend(ana, bao)`](/advanced/relations#effects), with two parameters typed `Person in people`, writes the reverse sides of `people[..]`.

No element holds its links, so `befriend(ana, ana)` is valid too: `mutates person.bestFriend` changes the links of the collection, and not the data that `friend` designates.

A function can also change a value by its own name, when it captures it or finds it in the module. If it clears `values`, it cannot borrow `values` as an argument in the same call. A callback given to that call can read `values`, because both use the same name. The callback must account for the change. For example, it must handle a missing element even if the index was in range before the call.

A function given to a call counts the other way too: the places it changes through what it captures are changed by the call, since the callee may run it while it uses its other arguments. They must not overlap another argument: `runWith(items, () => items.push(4))` is an error when `runWith` also takes `items`; change `items` after the call instead.

The callee may use a module-level value that the function given changes. It is then checked with these changes at each place where it runs this function: a loop over the value can't contain that place (`E-LOOP-4`), a reference taken before it can't be used after it (`REF001`), and what was known of the value has to be tested again.

```fa
mutable names = ["Ana", "Bao"]

function run = (action: () => Void) => {
	if names.length > 0 {
		action()
		console.log(names[0]) -- error, `action` can clear `names`
	}
	console.log(names.length) -- valid
}

run(() => names.clear())
```

While a call changes a place through an argument, the code it runs reaches that place only through the parameter: the callee and every function given to the call must not use it by another name, whether they name it, capture it, or call a function that does. This includes what runs without a word in the code: the destructor of a value that the call can end, and the cleanup function of a [`watch` block](/advanced/reactivity#watch-blocks) that it can stop (an engine may work on a copy of the argument during the call, as JavaScript doesn't). Reading only its length counts too:

```fa
type Item = { text: String }
type Show = (item: Item) => Void

mutable named = Item { text = "Ana" }
function changeWith = (show: Show, item: Item) mutates item.text => {
	item.text = "Bao"
	show(item)
}

changeWith((_) => console.log(named.text.length), named) -- error
let before = named.text.length
changeWith((_) => console.log(before), named) -- a snapshot
changeWith((item) => console.log(item.text.length), named) -- the new length
```

A function read from storage is code the checker can't see: a value whose type holds a function, other than a declared function, a function literal, or a `let` or `derived` value of the same file (which stand for what their initializer names), may use any place, whether it is a `mutable` value, a parameter, a loop item or a field. So a call that runs one, or is given one for a parameter whose type holds a function, can change through its arguments only places proved local, a value of the function or a parameter: change a local copy, then assign it back after the call.

```fa
type Item = { text: String }
type Show = (item: Item) => Void

mutable named = Item { text = "Ana" }
function changeWith = (show: Show, item: Item) mutates item.text => {
	item.text = "Bao"
	show(item)
}

function runAll = (handlers: Array<Show>) mutates named => {
	for handler in handlers {
		changeWith(handler, named) -- error, `handler` may use `named`
	}
	mutable changed = named
	for handler in handlers {
		changeWith(handler, changed) -- valid, `changed` is local
	}
	named = changed
}
```

A module-level [`state`](/advanced/reactivity) value is a module-level value here, and a callee that reads a `derived` value reads the `state` values it reads: with `run(() => names.clear())`, a loop of `run` over `names`, or over a `derived` value computed from `names`, can't run the function that it receives. A `derived` value given as an argument counts as the `state` values it reads too: `walk(long)` is an error when `walk` changes `names`. This includes a part borrowed through a `when … as` binding, such as a string from a field. A binding that loads a number keeps no reference. A union such as `Integer | Boolean` still borrows its storage. A plain local copied by a `derived` declaration is independent of its snapshot. The same holds for a `derived` value declared in a function, over the `state` values of that function it reads: `walk(short, values)` is an error when `walk` changes its second parameter while it reads its first, and so is a local function reading `short` given a function that changes `values`.

A named callback and a lambda follow the same rule for borrowed captures. If the callee can change a cached result before the callback reads a borrowed part, copy that part first. This check also includes private module values reached through calls in other files and the methods selected for a generic constraint. Every method supplied for that constraint counts, even when the body never calls it. Other methods on the type do not count. A callback that can receive a module-level `let` cannot mutate it through its parameter. If several callbacks accept the same type, the checker assumes each can receive the values lent to any of them.

`use` aliases can alias each other freely: only the arguments of a call are constrained. Inside the callee, two parameters are distinct roots, except for the declared overlaps above.

## Evaluated before, used after

A reference is held from where it is evaluated to where it is used, with a name or without. An operand is either stored when it is evaluated, or read by its operation and then held until the operation runs: an expression that evaluates a place, then runs code, then uses the place, holds a reference with no name in between. This is true of every operation: an operand of `==`, `!=`, `is in` or any other operator (the value of `is in` is evaluated before the collection), an argument until its call (a named one or a spread one too, in the written order), the receiver of a method until its call (an optional call too), the container of an element until the element is read, each step of the target of an assignment until the store. It has the verdict of the same code written with `use` and `let`:

```fa
function advance = (rows: Array<Array<Integer>>): Integer
	throws IndexError
	mutates rows
=> {
	try rows.delete(0)
	0
}
function show = (row: Array<Integer>, index: Integer) =>
	console.log(row.length, index)

mutable rows = [[1, 2, 3], [4]]
show(rows[0], try advance(rows)) -- error, `rows[0]` is held until the call

mutable other = [[1, 2, 3], [4]]
use first = other[0]
let index = try advance(other)
show(first, index) -- same error with a named reference

mutable last = [[1, 2, 3], [4]]
let position = try advance(last)
show(try last[0], position) -- valid, the lookup follows the mutation
```

- A name that designates a reference (a `use`, a reference parameter, a narrowed optional reference, a loop item, a `when … as` binding) is checked again where it is used, with the error of any read of it.
- A value with nothing below it (a number, a boolean, a member of an enumeration, a union of number literals) is loaded when it is evaluated: `add(counts[0], counts.pop())` holds nothing. An optional is not (`show(maybes[0], maybes.pop())` is an error), nor is a function read from a collection: `actions[0](removeFirst(actions))` is an error, as `apply(actions[0], removeFirst(actions))` is. A field of a constructor, an item of an array, tuple or object literal and a `copy` are stored (copied) when they are evaluated, so they hold nothing either: `copy rows[0] == [advance(rows), 2, 3]` is valid. A spread in a literal copies the items or the fields of its source at that point: `[...rows[0], advance(rows)]` is valid. A part of a template is converted to its text when it is evaluated, so it holds nothing: `"{rows[0]} {advance(rows)}"` is valid, and prints the element as it was.
- The children of what is not one operation are not its operands: a block, a condition and its branches, a loop, a function body, the right side of `and`, `or` and `??` (which may not run), a `let` or `use` value.
- A `do` block that ends with a place gives its value: plain data is copied when the block ends. A collection or a resource is never copied without `copy`, so the operation holds its place.
- A field read through `?.` holds its place like the field itself, when the receiver is there.
- Nothing is held when the code in between runs nothing: a name, a literal, arithmetic, a read of a field or of an element.
- A variable may grow or shrink in between: `items[grow(items)] = 7` computes the index, then finds the element. But nothing in between may assign the place the reference designates or a place it goes through, because the expression has already read it: the variable itself (`items = …`, a `reuse` of the reference the expression starts from), a field (`team.members = …` while `team.members` is held), an element (`rows[0] = …` while `rows[0]` is held), a union or optional value whose member holds it. The assignment may be written in a later step, in a `do` block, or in a function called there. A function that declares `mutates team` may assign any field of `team`, so `team.members[renew(team)] = 7` is an error: declare what it changes (`mutates team.count`), or compute its result first with `let`. If `team` is a module value, the function may also assign `team` itself, so `show(team, renew())` is an error too. An index or a key that may be the same counts as the same. A later step can still add or replace an entry of the map whose key is known to be another one: `show(scores["ana"], do { scores["bao"] = [] … })` is valid. Deleting any entry of the map is not.
- The last step of a map target written with `=` holds the map, not the entry, which may not exist yet: `scores["bao"] = addScore(scores)` is valid. The operators that read the entry (`op=`, `.=`) hold it.

## Tasks

`start f(...)` applies the effects of `f` (and `start do { … }` the effects of its block) to the caller's references at the `start`: the references they invalidate are invalidated there. Until the task ends (it is awaited, cancelled, or its scope ends), the places it reads can't be modified and the places it modifies can't be used (a module-level value that a function names is not lent: its tasks take turns), as [tasks and references](/advanced/concurrency#tasks-and-references) explains. The task of a function declared in a block reads what the function captures, as a `start do` block reads what it captures; a detached one makes the function escape: it copies what it captures where it is declared, so it can't capture a reference to a value it doesn't copy (`CONC017`: keep the task and await it, or copy the data with `let` before the `start`); a detached block copies what it captures at the `start` under the same rule, and neither can write a captured name (`REF021`); a detached call can't be given an argument for a reference parameter (`CONC017`), nor a place for a parameter its function changes (`REF021`: it changes a copy, give it `copy counter`). In a component, a detached task names the places that the component declares, and [takes turns](/advanced/components#tasks) with its event handlers to change them. A task value can't leave the scope of what it uses: the value of a block, a returned value or a value stored into something that lives longer is `CONC018`; the call of a function that returns a task using its parameters uses its arguments until the task ends, as a `start` written there would.

## Worked examples

### A reference kept across a loop that pushes

```fa
type Person = { name: String }
mutable people = [Person { name = "Ana" }, Person { name = "Bao" }]

use first = people[0]

for index in 0..10 {
	console.log(first.name) -- error, a previous iteration may have pushed
	if index == 3 {
		people.push(Person { name = "Cleo" })
		use first = people[0] -- this new `first` ends with the `if` block
	}
}
```

The fixpoint joins the end of each iteration into the start of the next one, so `first` is maybe invalidated at the start of the body. The declaration inside the `if` doesn't repair the outer `first`. With `mutable use`, it does:

```fa
type Person = { name: String }
mutable people = [Person { name = "Ana" }, Person { name = "Bao" }]

mutable use first = people[0]

for index in 0..10 {
	console.log(first.name) -- valid
	if index == 3 {
		people.push(Person { name = "Cleo" })
		reuse first = people[0] -- valid at the end of both branches
	}
}
```

### Two indices, then `delete`

```fa
type Person = { name: String }
function example = (
	i: Integer<min = 1, max = 2>,
	j: Integer<min = 0, max = 3>
) => {
	mutable people: Array<Person> = [
		{ name = "Ana" }, { name = "Bao" },
		{ name = "Cleo" }, { name = "Dan" }
	]

	use a = people[0]
	use b = people[i]
	use c = people[j]

	if j < i {
		people.delete(i)
		console.log(a.name) -- valid, 0 is below every value of `i`
		console.log(b.name) -- error, `b` is `people[i]`
		console.log(c.name) -- error, the ranges of `i` and `j` overlap
	}
}
```

### A reference found before an `add`

```fa
type Person = { name: String }
mutable pool: Pool<Person> = []
pool.add(Person { name = "Ana" })

use found = pool.find((person) => person.name == "Ana") -- `(Person in pool)?`
use added = pool.add(Person { name = "Bao" })          -- fresh

if found is not none {
	pool.delete(found)
	console.log(added.name) -- valid: `added` is distinct from `found`
}
```

`added` is distinct from every reference that existed before its `add`. A reference found after the `add` may designate the added element: deleting it invalidates `added`.

### A function that returns a reference into its parameter

```fa
type Person = { name: String }

function pick = (persons: Array<Person>, index: Integer): Person in persons
	throws IndexError
=> try persons[index]

function pickCopy = (persons: Array<Person>, index: Integer) =>
	try persons[index] -- inferred return type, a copy

mutable people: Array<Person> = [
	{ name = "Ana" }, { name = "Bao" }, { name = "Cleo" }
]

use chosen = try pick(people, 2)
people.delete(1)
console.log(chosen.name) -- error, `delete` may have moved `chosen`
```

### A callback that reads a reference into the mutated collection

```fa
type Person = { name: String, age: Integer }
mutable people: Pool<Person> = []
use ana = people.add(Person { name = "Ana", age = 31 })
let limit = ana.age

-- The callback captures `ana`, a reference into `people`,
-- which `deleteWhere` changes.
people.deleteWhere((person) => person.age < ana.age) -- error: REF013
people.deleteWhere((person) => person.age < limit) -- valid: `limit` is a copy
```

### Deleting while iterating a relation

`for friend in ana.friends { town.people.delete(friend) }` is an error, shown in [relations](#relations). Mark the elements, then delete them:

```fa
for friend in ana.friends {
	friend.leaving = true -- valid: writes a field of an element of `town.people`, not `ana.friends`
}

town.people.deleteWhere((person) => person.leaving)
```

### Unlinking a node of a linked list

In `LinkedList.remove` (see [relations](/advanced/relations#example-a-linked-list)), `use next = node.next` designates the next node. The one-to-one write `previous.next = next` sets `node.next` to `none`, but `next` still designates the next node, so `if next is none` tests the end of the list, as intended.

### Invalidated in one branch only

```fa
type Person = { name: String }
function leave = (leaving: Boolean) => {
	mutable people: Pool<Person> = []
	use ana = people.add(Person { name = "Ana" })

	if leaving {
		people.delete(ana)
	}

	console.log(ana.name) -- error: REF002, `ana` may have been invalidated
	-- It may be invalidated, so it can be declared again.
	use ana = people.find((person) => person.name == "Ana")
}
```

## Link containment

A stored link must point to an initialized whole element of its declared GrowingPool or GrowingArray. The collection must stay alive for as long as any field can hold a link into it. If links connect two pools, put both pools and their link holders in one record; two independent module-level variables do not supply that owner. A module-level GrowingPool can contain links between its own elements. A value inside a Mutex, task or escaping closure cannot hold links into a pool outside it: move or copy the complete owner into that value instead.

The compiler checks the fields declared by the type, rather than searching the current contents of the graph. Resetting a target is allowed if every incoming holder dies in that reset (including holders inside its own elements). A root field or sibling collection that may survive makes target-only reset/extraction invalid, even after clearing a visible root. Moving/copying requires outgoing target bindings as well as incoming holders; only the complete declared owner rebinds them. Internal holder relocation is allowed under the same binding and ordinary category rules.

| Rejection | Diagnostic and fix |
| --- | --- |
| Removable/unsupported target | Name the collection: use GrowingPool/GrowingArray or a relation with its reverse side. |
| Different owner instance | Name both full paths: expected Node in second.nodes, got Node in first.nodes. |
| Detached holder, return, throw or escaping capture | This value contains links into model.nodes; borrow with use, project its data, or copy/move the complete model. |
| Partial target reset/extraction | model.root / model.otherNodes[..].next may outlive model.nodes; replace/move the complete model. |
| Broad invalidating helper | Its declared mutates model.nodes may end the target collection’s lifetime; use the complete owner or declare the precise size/capacity/data effect. |
| Recursive mutation only names starting node | This call may write self.nodes[..].world; declare that path. |
| Destructor reaches dying target | The destructor/call reads a pool destroyed by this boundary; remove that access or move the resource outside the boundary. |

New diagnostic IDs are allocated when containment is implemented; `REF010` already rejects hidden ordinary reference storage and `REF020` checks dependent reference arguments. Relation/owner fields retain their cleanup and full-owner-path rules; they do not count as untracked incoming link holders.

Following a link restarts at its target collection, just like a relation: recursive traversal writes `self.nodes[..].world`. List/field writes and collection size/capacity effects do not invalidate target aliases. Replacing/removing InlineArray slots invalidates slot/payload aliases under its collection rules, while already bound link targets remain valid. Incoming links survive whole-element/tag replacement; old union payload borrows do not. A broad helper is checked by its declared effects even if its current body only appends.

Destructors must not access any pool destroyed in the same boundary, directly, through module values or callees. Destruction never follows a link. Complete-owner moves invalidate local aliases; copies make an independent owner whose links point into its own collections. Compile-time evaluation applies the same containment rules.

:::implementation
## Implementation details

Both active engines use the [same checker](../../design/checker.md#8-level-3). It records a reference's root, possible projections, write permission, designation and the source of an invalidation. An owning edge distinguishes replacing a field from destroying storage below it. A reference can stay valid while the facts about its contents change.

- [Reference targets](../../packages/checker/src/references/targets.rs) record each evaluated key or index. Negative indices use the length at evaluation. Appending later cannot turn a previous `-1` into a reference to the new last item. Map keys keep their original values.
- [Control flow](../../packages/checker/src/references.rs) joins alternatives on reachable exits, keeps possible invalidations and widens changing intervals at loop back edges. An alias made before `reuse` retains the [earlier selection](../../conformance/level-3/references/joined-keys.fa). A write through a possibly absent reference is `REF022`. A reseating that changes the storage type, owner or write permission is `REF006`.
- A named read reports `REF001` for a known invalidation or `REF002` for a possible one. The checker holds an [earlier operand](../../packages/checker/tests/cases/effects/held-index.fa) until its operation consumes it. Invalidating a held place reports `REF013`. A loaded scalar or an item already stored in a literal needs no such borrow. An assignment also holds the evaluated steps of its destination.
- [Module references](../../packages/checker/src/startup/references.rs) preserve the original declaration and a selection relative to it. Only the declaring file's top-level flow can depend on the initial contents of a mutable owner. [A function](../../conformance/level-3/references/module-parameter.fa) gets the current value or an element passed by the caller.

### Portable reference contracts

The checker substitutes caller places for the [declared effects](../../packages/checker/src/access/calls.rs), including receivers, defaulted arguments and requirements. It checks [overlaps](../../packages/checker/src/access/overlap.rs) with other arguments, module accesses and callbacks. An unknown callback from storage must also be safe when it has access to a module value. A callee can change a place before failing. Only successful calls add their [guarantees](/functions/contracts).

A [reference result](../../packages/checker/src/access/returns.rs) must be tied to the declared owner on every reachable exit. The checked function value and its direct and indirect callers agree on that owner. See the [cross-module examples](../../conformance/modules/level-3/owner/) and [selection representation](/advanced/owned-references#returning-a-reference).

The [incremental design](../../design/incremental-compilation.md#what-crosses-a-module-boundary) describes the future serialized interface. The current driver rechecks from source. Later levels add reactive inputs, fresh pool identities and implicit reverse effects of relations. The same held-place rule must cover suspension points and reads through those inputs.
:::
