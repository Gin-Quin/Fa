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

A changed argument can also occur on a cycle inside a larger group. On `9a7b301f4`, checking this example overflows the stack. Use all six declaration orders.

```fa
type A<T> = Union { X = B<T>, Y = C<T> }
type B<U> = Union { X = C<U>, Y = A<U> }
type C<V> = Union { Y = B<Array<V>> }
```

Check the argument mapping along every path back to a declaration. Two inverse switches preserve the original binding. One switch, duplication or loss of a parameter does not. Cover nested declarations capturing an outer parameter, an unused nested declaration and exported records. For the two-type example above, also put the types in `library/Left.fa` and `library/Right.fa` as `export type <Item> = …` and `export type <Value> = …`. The current package check accepts the change. Verify the diagnostic in the defining file, then correct and undo it in the same session.

A selected default can introduce the edge. Both package paths on `9a7b301f4` accept this change.

```fa
type A<T> = Union { X = B<T> }
type B<U, V = A<Array<U>>> = V
```

Replacing the default with `A<U>` or explicitly supplying `B<T, T>` is legal. Keep `GN010` for `type Grow<T: Integer> = Union { Next = Grow<String> }`. Check aliases across imports as well. Before exposing any new acceptance, verify [early recursive applications](Complete%20recursive%20applications%20requested%20before%20their%20target.md) and [union payloads](Complete%20pending%20union%20payloads%20before%20publishing%20types.md) together.

## Arguments lost on the way back

A parameter can be lost instead of changed. In [the record cycle](../reviews/repros/recursive-arguments/loss-record.fa), starting from `C<V, W>` returns `C<V, V>`. [The alias cycle](../reviews/repros/recursive-arguments/loss-alias.fa) hides the lost parameter behind `A<V>`. In [the callback cycle](../reviews/repros/recursive-arguments/loss-callback.fa) it only occurs in the function result. All three pass on `72b6ef3b9`. Require `GN020` on the application that closes the path, in every declaration order, standalone and in both package analyses with each declaration in its own file. Keep identity aliases, callbacks that forward all their parameters and records that receive a recursive argument from their caller legal.

Two applications of one record can have the same fields. In [this program](../reviews/repros/recursive-arguments/first.fa) `B` applies `C` twice, the harmless application first, and the check passes on `72b6ef3b9`. With the wrapped argument first, the compiler overflows its stack:

```fa
type A<T> = Union { Next = B<T> }
type B<U> = Union { Two = C<U, A<Array<U>>>, One = C<U, Integer> }
type C<V, W> = { value: V }
type Concrete = A<Integer>
```

Both orders must report `GN020` at `B<T>`. [A fixed argument](../reviews/repros/recursive-arguments/fixed.fa) that `C` does not store must too. `TypeStore::record_application` keeps the first argument list of a shape only. Keep the arguments of each application. Replacing `Array<U>` with `U` must stay legal in either order.

## A first implementation, held

A first implementation was held on 16 December after three reviews, as `fix/recursive-type-arguments` at `bb83f67c9`. It refused the three examples at the top, both package paths and the six orders of the larger group. It walked the inputs of each recursive application and told two applications of one shape apart by their spelling. Do not repeat these.

- A spelling is not the origin of an application. [An unused alias that captures an enclosing parameter](../reviews/repros/recursive-arguments/captured.fa) was refused, because its sibling field has the fields of `Box`. It is legal and must stay accepted, also with `Outer<String>` used. The fixed argument above was accepted for the same reason. Record which application each argument list comes from.
- A walk that starts again from each declaration is quadratic. A cutoff that held only in files without an export took 3,200 chained unions with one export from 0.26 s to 4.9 s. Expect near-linear growth standalone and in both package modes, on records, nested unions and callbacks.
- A reference through a type whose own reference is still being resolved must report `GN020`, not overflow the stack, with and without a concrete use.
- `GN020` must name a type that has parameters, at the application that closes the path.
- After the second file of a two-file cycle is corrected through `Session::update`, the first file keeps its `GN020` in the reused session. [Preserve union declaration versions across edits](Preserve%20union%20declaration%20versions%20across%20edits.md) owns that.

