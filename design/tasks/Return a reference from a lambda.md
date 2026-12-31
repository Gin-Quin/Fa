---
status: todo
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, references, functions]
ids: []
depends-on: ["[[Implement language level 3]]"]
---

# Return a reference from a lambda

Two programs about references in [function types](../../documentation/advanced/owned-references.md) fail, although a named function in the same place works. A review found them on 31 December 2026.

```fa
type Point = { x: Integer }
type Node = { points: Array<Point> }
function pick = (
	node: Node,
	choose: (node: Node) => (Point in node.points)?
) => {
	use point = choose(node)
	console.log(point)
}
pick({ points = [{ x = 1 }] }, (node) => node.points.get(0))
```

- **The lambda has no result type**, and the compiler stops with `cannot store Function<…>`. It gives a copy where its type expects a reference. The lambda should take the result of the expected type, as it takes the types of its parameters. It works when the lambda writes `(node): (Point in node.points)? =>`.
- **A function type with `node: Node in nodes` and `mutates node`** refuses each function with this same signature (`EFF007`). Either the type is refused where it is written, or the assignment is right.
