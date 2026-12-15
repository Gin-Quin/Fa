---
status: todo
priority: P2
milestone: alpha
area: Collections
tags: [collections, native, arrays, sets, tests]
depends-on: ["[[Convert items passed to native collection constructors]]"]
---

# Build growing arrays from sets on native

A [growing array built from a set](../reviews/repros/alpha-collection-conversions/GrowingArray-Set-plain.fa) should print 1 and 42. With a set or growing set as source, Bun and Node work and both package analysis paths accept it on `699e69655`. Both native levels reject `GrowingArray.from`. An ordinary array works with the same integer source. No change of item type is needed to reproduce this.

Respect [growing storage](../../documentation/collections/growing-collections.md), capacity, source order and independent ownership. Check an empty source, a live source, consumed items and both successful and throwing capacity expressions. Use the same item conversion as the other constructors when the types differ.
