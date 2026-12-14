# Contained pool links and inline arrays

[Option A](decisions.md#relations-and-one-way-links-have-different-owners) was adopted on 2026-11-16. The language pages define [links](../documentation/advanced/relations.md#links-without-a-reverse-side), [growing collections](../documentation/collections/growing-collections.md), [owner paths](../documentation/advanced/owned-references.md#owner-paths-through-methods) and [inline arrays](../documentation/collections/inline-arrays.md).

**Implementation status.** Owner paths, reference results, ordinary reference storage checks and inline arrays of owned values are integrated. The [remaining work](tasks/Check%20link%20binding%20containment%20and%20effects.md) starts with the stored-link contract. Examples marked for acceptance describe the goal. The [original study](archive/2026-12-13/pool-links.md) keeps the alternatives, diagnostics, complete programs and benchmark comparisons.

## Ownership boundary

A contextual `link` marks a field in a record or union member, for example `link next: (Node in nodes)? = none`. Ordinary relation fields keep their reverse maintenance. A link identifies a whole element of a specific `GrowingPool` or `GrowingArray` inside a declared owner. The owner contains every holder and target of its internal links. A deletable pool continues to use relations.

Check the target path after substituting generic parameters, receiver paths and imported interfaces. A matching item type alone cannot distinguish two pools of nodes. Reuse the reference checker's path and effect analysis. A helper that updates a payload can be safe even when a helper that replaces its containing pool would invalidate links.

Move or copy the complete owner with all sharing and cycles intact. Reject extracting a linked element by value, resetting a target while holders survive and returning an escaping reference into a local owner. Borrow the element or project independent data. Account for destruction during partial construction, thrown errors and cancellation. A destructor cannot follow links into storage already being destroyed.

## Representation

The target collection chooses `Index` from `UInt8`, `UInt16`, `UInt32` (default) or `UInt64`. Native links encode the ordinal plus one. Zero represents absence. Reject an impossible static size and stop before publishing an element that exceeds the limit. Reserve and growth preserve the width.

The first native layout uses stable dense pages and fixed-stride slots sized for the largest union member. Distinguish the address of an encoded link from the target's address. A complete copy preserves ordinals and independently copies owned payloads. Following a link requires no generation check. Existing optimizations for [recursive owning trees](../packages/codegen-llvm/src/lower/trees.rs) depend on separate proofs.

JavaScript stores object targets directly and primitive targets by slot in the named collection. Replace an object's contents in place, even across a tag change. Copy an owner in two passes, allocating destinations before resolving edges with a temporary identity map. The interpreter can use owner identities and ordinals and export graph constants symbolically.

`InlineArray<Item, capacity>` stores its initialized prefix in the owner. Appending preserves earlier places. Prove space when possible, reject a certainly full push and raise `CapacityError` on a possible overflow without modifying the list. Test zero capacity, exact capacity, duplicate items and cleanup after partial initialization.

## Implementation and evidence

The [original slice plan](archive/2026-12-13/pool-links.md#implementation-plan-for-a) gives the full test matrix. Run the [analyzer acceptance programs](../packages/analyzer/tests/cases/references/) named `links-acceptance-{model,tree,scene,chain-index-copy,containment-errors,target-errors}.fa`.

| Slice | What to establish |
| --- | --- |
| 3. Checking | Bind the exact target and list shape. Accept cycles inside the owner. Reject cross-owner stores, subfield targets, invalidating effects and detached escapes. |
| 4. Native layout | Check small index limits, page growth, optional and required links, split builds and target ABIs. Inspect the inner scan and link load in IR. |
| 5. Ownership | Check independent copies, moves, failure cleanup and once-only destruction in native and compile-time execution. |
| 6. JavaScript | Observe a mutation through an existing link after element replacement. Verify cycles and shared children survive copying on Bun, Node and web. |
| 7. Boundaries | Transfer only complete owners. Validate incoming ordinals before publication. Omit links from printing, equality and hashing. Reject implicit JSON conversion. Track changes to an edge separately from changes to its target. |
| 8. Ports | Preserve construction order, visits, integer widths and checksums. Compare layout, instructions, CPU and peak memory using the [benchmark protocol](../benchmarks/README.md#native-performance-audit). |

Keep the current [Goose ports](../benchmarks/audit/ports/README.md) until growing pools support one-way links, compact widths and bounded inline link lists. Avoid approximations with integer links in `CArray`. Update the Rust pairings together with the Fa ports. Keep recursive implementations as separate variants. The [scene and tree examples](archive/2026-12-13/pool-links.md#complete-scene-and-tree-designs) show where traversal order matters. `lru` retains its map and reusable slots.
