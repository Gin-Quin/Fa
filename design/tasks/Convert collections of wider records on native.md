---
status: blocked
priority: P1
milestone: alpha
area: Unions
depends-on: ["[[Convert fields entering a union during native record projection]]"]
tags:
  - native
  - collections
  - types
  - unions
---

# Convert collections of wider records on native

**Natively, a collection of wider objects is not converted to the collection of the narrower ones.**
`Array<Wide>` returned as `Array<Point>` (also as `Array<Point> | String`), `Map<String, Wide>` as `Map<String, Point>`, `Pool<Wide>` as `Pool<Point>`: `fa check` accepts them, Bun prints the narrower items, native, wasm and native-freestanding refuse "converting a value from Array(…) to Array(…)" (`convert` has no item conversion). Fixture: `packages/cli/tests/programs/union-member-narrower-collection.fa` (in the three LLVM skip lists).

## Arrays stored in a record

[Copy an array of records whose field enters a union](../reviews/repros/alpha-projections/choice-array-legal.fa). At `a14ae3d95` both analysis paths accept the conversion. Native O0 and O3 terminate with signal 11. Bun and Node print `{ entries = [{ slot = { x = 1, y = 2 } }] }`. [Select a narrower member before copying](../reviews/repros/alpha-projections/choice-array-selected.fa). Both native levels fail again. Require `{ entries = [{ slot = { x = 1 } }] }`, as on Bun and Node. These accepted programs make the item conversion necessary for alpha.

On the same compiler, [copying an array directly](../reviews/repros/alpha-projections/array-narrow.fa) or [into an array of unions](../reviews/repros/alpha-projections/array-union.fa) still fails to build at both native levels. Both should print `[{ kept = 42 }]`. The latter also has a [JavaScript projection issue](Project%20collection%20items%20into%20JavaScript%20record%20unions.md). Exercise the [ordinary record conversion](Convert%20fields%20entering%20a%20union%20during%20native%20record%20projection.md) on each live element when the array occurs inside a record too. Preserve the source and verify empty collections, destruction and exit status. Check [explicit collection constructors](Convert%20items%20passed%20to%20native%20collection%20constructors.md) separately.
