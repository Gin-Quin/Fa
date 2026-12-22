# Enumerations

An enumeration holds exactly one of a set of named values. Declare the set with `Enum`. When the expected type is known, you can leave out the name and write just `.red`.

```fa
type Color = Enum { red, green, blue }
type Shade = Color

let myColor = Color.red
let favoriteColor: Shade = .red
console.log(favoriteColor == myColor) -- true
```

An enumeration has its own identity. Two declarations of `Enum { red, green, blue }` create distinct types. An alias like `Shade` keeps the identity of `Color`.

Each member is also a type with a single value. A test can narrow a `Color` to `Color.red`. Use a union or a [difference](/types/operations#difference) to select several members.

```fa
type Color = Enum { red, green, blue }
type Cool = Color - Color.red -- Color.green | Color.blue

let color: Cool = Color.green
console.log(Cool.members) -- [green, blue]
```

## Under the hood

Each member has an unsigned integer value. The smallest unsigned integer type that fits all the values is enough to store an enumeration. By default, members are numbered from 0 in declaration order. To choose the underlying values, pin every member to a distinct nonnegative integer literal.

```fa
type Status = Enum {
	pending = 0
	active = 1
	archived = 9
}

let isBefore = Integer(Status.pending) < Integer(Status.archived)
console.log(isBefore) -- true
```

Use `==` and `!=` to compare members. An enumeration has no ordering or arithmetic, so `Status.pending < Status.archived` is an error. Convert the members to integers to compare their underlying values.

## Matching

A `when` on an enumeration must handle every member or provide an `else` branch. Several members can share a branch.

```fa
type Color = Enum { red, green, blue }

function temperature = (color: Color): String => when color is {
	Color.red => "warm"
	Color.green | Color.blue => "cool"
}

console.log(temperature(.red), temperature(.green))
```

## Methods

An enumeration can declare methods. Inside the declaration, `Self` names the enumeration and `self` holds the receiver. A function without `self` is called through the type.

```fa
type Light = Enum {
	red
	green
	function stop = (self): Boolean => self == Self.red
	function start = (): Self => Self.green
}

let shouldStop = Light.stop
console.log(Light.start().stop(), shouldStop(Light.red)) -- false true
```

As a function value, `Light.stop` takes the receiver as its first argument. A private method such as `#stop` is accessible only inside the declaration. See [methods](/functions/defining-functions#methods-and-function-pointers).

## Iterating and converting

`Color.members` lists the members in declaration order, even when their pinned values are out of order. `toString()` returns the member name.

```fa
type Color = Enum { red, green, blue }

for color in Color.members {
	console.log(color.toString())
}

console.log(Color.red.toString(), Integer(Color.red)) -- red 0
```

`Color.parse` matches an exact, case-sensitive name. An invalid string is a failure, so parsing throws `ParseError`. Propagate it with `try` or recover with `catch`.

```fa
type Color = Enum { red, green, blue }

function readColor = (input: String): Color
	throws ParseError
	=> try Color.parse(input)

let color = readColor("Red") catch error => Color.red
console.log(color) -- red
```

See [errors](/values/errors) and [type conversion](/types/type-conversion).

## Enumerations versus other types

- Need **one** value from a set? Use an `Enum`.
- Need **any combination** of a set? Use [`Fields`](/types/fields).
- Need members that carry **different data**? Use a [`Union`](/types/unions).
- Need names that are really **strings** at runtime, for a wire format or an API? Use a union of string literals.

```fa
type Direction = "north" | "south" | "east" | "west"
```

:::implementation
## Implementation details

The [checker](../../design/checker.md#522-enumerations) records each declaration, its members in source order and their integer values. A member type or a subset retains the declaration's identity. Narrowing changes the permitted values. The [IR type](../../design/intermediate-representation.md#enumerations) retains the full enumeration.

The engines represent a member by its number. Printing uses the corresponding name. `members` enumerates in declaration order even when values are pinned out of order. `parse` matches names exactly and throws `ParseError` on a miss. See the [enumeration programs](../../conformance/level-1/enumerations/).

The [method checker](../../packages/checker/src/functions/methods.rs) looks up methods on the full declaration, even for an alias or subset. See [named methods](../../conformance/level-2/methods/named.fa) and [subsets](../../conformance/level-2/type-difference/members.fa).

Native code may choose a dense declaration index internally. Conversion to an integer must still return the declared value.
:::
