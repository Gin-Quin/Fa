---
status: todo
priority: P1
milestone: alpha
area: Checker
tags: [checker, effects, memory, level-3]
ids: []
depends-on: []
---

# Forget facts that a destructor changes

A `destroy` method can change a module value. It runs at the end of a scope, at a replacement or at a removal, where the code shows no call. The checker keeps what it knows about this value there, so this program is accepted and reads a missing item:

```fa
mutable log = ["a", "b"]
type Handle = {
	id: Integer
	function destroy = (self) mutates log => log.clear()
}
if log.length > 1 {
	do {
		let handle: Handle = { id = 1 }
		console.log(handle.id)
	}
	console.log(log[1])
}
```

A reference into `log` has the same problem.

## A direction

The cleanup function of a `watch` block had the same question. [It cannot change a module value](../decisions.md#refuse-effects-that-run-at-the-end-of-a-scope-without-a-trace), unless its block ends with the program. The same rule for `destroy` needs no analysis of the ends of scopes, but a counter of open resources then needs another place than a `mutable` module value. Keeping no fact and no reference about a module value that some destructor changes is the other choice.

## Acceptance

- The program above and one with a reference into `log` are refused, also when the destructor calls a function that changes `log`.
- [Programs that write in a destructor](../../conformance/level-3/destroy/) keep a clear way to do it.
