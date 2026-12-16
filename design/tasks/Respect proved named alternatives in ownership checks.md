---
status: blocked
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, checks, unions, tests]
---

# Respect proved named alternatives in ownership checks

On `d1aaa78e5`, a stored `Choice.Idle` containing only an integer gets `MEM002` both [with](../reviews/repros/alpha-workers/ownership/narrowed-store.fa) and [without](../reviews/repros/alpha-workers/ownership/worker-implicit.fa) an explicit copy. A different tag owns a worker. [Reading a copied member](../reviews/repros/alpha-workers/ownership/task-read.fa) when a different tag contains a task gets `MEM003`. Expect `42` for all three.

For a named member or subset, consider the tags that remain possible at the operation. Use only a proven selection with current payloads. Keep every live owner in the enclosing value. Check direct access, a stored result, arrays, nested values, recursive paths and a subset spanning more than one word. Include both orders of the declarations. On `13a1a2b7c`, after an early return for the only task tag, copying the remaining choice still gets `MEM003` with 3, 65 and 129 tags.

Test a retained owner, a copy before narrowing, a join, a replacement through an alias and a subsequent use after a move. Preserve refusal when the ownership of a selected path is unresolved. Check what the call consumes, destruction and task cancellation on each engine. Keep [handle enforcement](Reject%20copies%20of%20unique%20handles%20and%20their%20owners.md) and [generic projections](Accept%20copies%20and%20stores%20of%20data%20after%20excluding%20unique%20alternatives.md) separate.

Use the [record replacement examples](Invalidate%20stale%20field%20facts%20after%20record%20writes.md) before relying on a tag. Set the field type to `Choice = Union { Running = { job: Task<Integer> }, Idle = { count: Integer } }`. Prove `box.slot` is `Idle`, then replace the record through `use alias = box` or use `box .= { slot = replacement }`. Supply a running task in the replacement. On `7e3ecc21f`, reading `box.slot.count` still succeeds. The explicit copy in `(copy box.slot).count` gets `MEM003`. A trial using only the selected tags admits both copies. Preserve the refusal whenever a write could have changed the tag.

Also check an [explicitly selected reference](Invalidate%20references%20to%20a%20selected%20union%20member%20on%20replacement.md). The trial accepts a copy after each of the four replacements. Require both the reference and the field proof to be valid when the copy executes. Cover chained aliases, a conditional batch and replacement of two fields at once. Preserve the copy after a fresh test on the current field, or after a write to a sibling. Verify these outcomes together with [fixed array items](Check%20ownership%20through%20fixed%20array%20items.md) before release.
