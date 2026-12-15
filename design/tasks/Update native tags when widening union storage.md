---
status: todo
priority: P1
milestone: alpha
area: Unions
tags:
  - native
  - types
  - patterns
  - unions
---

# Update native tags when widening union storage

**Natively, a union widened into a union whose member has a wider storage keeps the narrower tag.**
`let small: Int8 | String = 5`, `let wide: Integer | String = small`: native `wide is Integer` and `wide == 5` false, Bun true; the same through a function result and for `Float32 | String` into `Float | String` (`design/reviews/repros/native-union-member/p10-widen.fa`). The union-to-union path copies the box with its tag; the conversion of a union into another union whose member has another representation is missing (for `native-union-one-path`, or the union conversion).

This also changes the result of a [collection conversion](Convert%20items%20passed%20to%20native%20collection%20constructors.md). Read the first value of a growing array after widening [an integer](../reviews/repros/alpha-collection-conversions/GrowingArray-Int8.fa) or [a floating point number](../reviews/repros/alpha-collection-conversions/GrowingArray-Float32.fa). On `699e69655`, Bun and Node print `-1 true true` and `1.5 true true`. Native O0 and O3 print the same numbers with `false false`. Swapping the order of the destination alternatives still fails.

Keep the same declared input type and pass only `"other"`. Both native levels still recognize the string and compare it correctly. An empty input still gives length zero. Preserve both cases when correcting the numeric conversion. Check active values, type tests, equality and transfer across an imported function. Explicit `Array<Integer | String>.from` on an `Array<Int8 | String>` has a different constraint on the source. Keep its `CV005`.

First check ordinary storage, function parameters and returns, including indirect calls and generic instantiations. Test changes of width and changes of tag at a fixed width. Preserve active payloads, unmodified alternatives and borrowed sources. Keep optional absence distinct. The collection examples also require the [constructor](Convert%20items%20passed%20to%20native%20collection%20constructors.md) to use the conversion at its own store. Check [named sources](Convert%20named%20union%20members%20to%20structural%20alternatives%20on%20native.md) separately.
