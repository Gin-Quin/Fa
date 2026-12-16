---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, checks, arrays, recursion, tests]
---

# Reject recursive layouts through fixed array items

A [record containing itself](../reviews/repros/alpha-ownership/inline-recursion.fa) through a positive-length `CArray` has no finite layout. The [mutual case](../reviews/repros/alpha-ownership/inline-mutual.fa) has the same problem in either declaration order. On `a5756760d` standalone analysis and both package analysis paths accept these. Replacing the whole array with the element type gets `TY060`. Require the same refusal for the [inline storage](../../documentation/advanced/foreign-code.md) including nested fixed counts, tuples and record fields.

Respect the [indirection of recursive types](../../documentation/advanced/memory-management.md#recursive-types). Keep `CArray<Node?, 1>`, `CArray<Node, 1>?`, `CArray<Node | Integer, 1>`, `Array<CArray<Node, 1>>` and `CArray<Array<Node>, 1>` legal. Check current declarations after an edit and undo. Preserve `TY003` for an invalid count of zero. Whether a finite item [owns a unique value](Check%20ownership%20through%20fixed%20array%20items.md) is a separate question.
