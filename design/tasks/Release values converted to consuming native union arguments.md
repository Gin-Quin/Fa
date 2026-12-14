---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, native, unions, tasks]
---

# Release values converted to consuming native union arguments

At `af7830955`, [a record holding an array of tasks](../reviews/repros/alpha-record-test/temporary.fa) prints `true`, then the native leak check reports two blocks at both -O0 and -O3. A parameter declared with a plain composite that owns tasks [consumes the argument](../../documentation/advanced/memory-management.md#parameters-are-references). A second call with the same named argument gets `MEM002`.

On `1a904fba1` the [array alone](../reviews/repros/alpha-record-test/array.fa) also leaks two blocks, even when empty. [A named nested array in a record](../reviews/repros/alpha-record-test/nested.fa) leaks three. Passing the same values to the exact parameter type, or first storing them in a binding explicitly typed as the destination union, exits cleanly. The same conversion of an array of plain integers or strings is clean.

Transfer the selected owner exactly once, release the converted argument and cancel any remaining tasks on callee exit. Test anonymous union parameters with different alternatives, nested and empty arrays, optionals, tuples and records. Preserve borrowed resource parameters, borrowed generics and explicit union storage. Check native, wasm and native-freestanding.
