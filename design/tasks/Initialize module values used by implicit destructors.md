---
status: blocked
priority: P1
milestone: alpha
area: Modules
tags: [modules, ownership, effects, native, javascript, tests]
depends-on: ["[[Refresh program diagnostics after a module edit]]"]
---

# Initialize module values used by implicit destructors

Run the [program](../reviews/repros/alpha-drops/destructor-value/application/main.fa) with its [resource](../reviews/repros/alpha-drops/destructor-value/application/play.foreign.fa) from the [package directory](../reviews/repros/alpha-drops/destructor-value/package.fa). Only the implicit destruction reads `offset`. Require `initialize` once before the entry function, then `{ code = 42 }` and `drop 42 37`. Both package analysis modes on `a5756760d` accept it. Native O0 and O3 omit initialization and print 0 instead of 37. Bun, Node and web builds omit initialization and print `undefined`. An additional read in the entry function restores the expected initialization.

In the [array variant](../reviews/repros/alpha-drops/destructor-array/application/play.foreign.fa), run the [entry](../reviews/repros/alpha-drops/destructor-array/application/main.fa) from its [package](../reviews/repros/alpha-drops/destructor-array/package.fa). Expect `{ code = 42 }`, `drop 42 3` and exit 0. JavaScript stops while reading the length. Both native optimization levels stop after printing the first line. Neither example requires a union.

Include implicit destructor calls in [module initialization](../../documentation/architecture/modules.md#module-level-values-and-initialization). Retain the transitive reads and ordering of a helper called by the destructor. Check a local resource, a module resource, a resource inside a union, and a destructor in another module. An unused resource type alone must not trigger its initializer. Preserve cycle diagnostics and verify an edit to the reads followed by undo.

Verify [entry reachability](Start%20module%20initialization%20from%20executable%20entry%20points.md) together with these implicit calls. Check [owners filled later](Keep%20module%20dependencies%20alive%20for%20resources%20stored%20later.md) before exposing any new cleanup path.

A resource whose type is a generic instance that no code spells, or whose type is declared in a namespace, can still be missed. [Resolve the methods of that instance](Resolve%20the%20methods%20of%20a%20generic%20instance%20that%20no%20code%20spells.md) covers those cases. The initialization rule here applies to every destructor the lookup finds.
