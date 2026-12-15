---
status: blocked
priority: P1
milestone: alpha
area: Generics
tags: [generics, unions, checks, recursion, tests]
depends-on: ["[[Check member bodies against complete recursive types]]"]
---

# Reject recursive type applications that change their own arguments

The [recursive type rules](../../documentation/types/unions.md#unions-and-recursion) require a recursive reference to preserve its own parameters. Check each of these separately. On `8cf0cddbc` the checker accepts all three.

```fa
type Grow<Item> = Union { Data = Item, Next = Grow<Array<Item>> }
```

```fa
type Left<Item> = Union { Data = Item, Next = Right<Item> }
type Right<Value> = Union { Data = Value, Next = Left<Array<Value>> }
```

```fa
type Swap<A, B> = Errors { Data = A, Next = Swap<B, A> }
```

Report `GN020` at the offending application before attempting to expand the changed arguments. The equivalent record already reports this diagnostic. Eagerly [completing pending members](Complete%20pending%20union%20payloads%20before%20publishing%20types.md) can otherwise generate ever larger applications even when the program never constructs a value.

Check both declaration orders, changes on either edge, aliases, defaults, fixed arguments, separate units and both package analysis paths. Keep identity recursion, mutual recursion forwarding the same arguments under different parameter names and ordinary nested applications outside the declaration legal. Retain the existing type function diagnostics.

Include a reference through a type without parameters. In the first example, change the payload of `Next` to `Other` and add `type Other = Grow<Integer>`. This still changes the argument. Also preserve earlier diagnostics. `Grow<Item, Item>` with only one declared parameter requires `GN007`. An unknown argument requires its own diagnostic. Check both orders of a mutual record pair forwarding its parameters unchanged.

Forwarding parameters under different local names can make method bodies newly reachable. Keep the [recursive ownership checks](Check%20member%20bodies%20against%20complete%20recursive%20types.md) independent of declaration order, including a method taking a concrete application.
