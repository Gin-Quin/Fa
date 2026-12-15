---
status: blocked
priority: P1
milestone: alpha
area: Collections
depends-on: ["[[Update native tags when widening union storage]]"]
tags: [collections, native, unions, ownership, tests]
---

# Convert items passed to native collection constructors

On `a2895d6a0`, [an array parameter of integers](../reviews/repros/alpha-collection-conversions/Array-parameter-wide.fa) is copied to an array of integers or strings. Both package analysis paths accept the program. Bun and Node print `1`. Native O0 and O3 print the same length and then exit with status 139. [Reading the source again](../reviews/repros/alpha-collection-conversions/Array-again-wide.fa) prints `1` then `42` before the same failure. [A direct literal](../reviews/repros/alpha-collection-conversions/Array-direct-wide.fa) and [an empty argument](../reviews/repros/alpha-collection-conversions/Array-empty-wide.fa) already exit normally with lengths one and zero.

The same [collection construction](../../documentation/collections/arrays.md) with a [growing array](../reviews/repros/alpha-collection-conversions/GrowingArray-parameter-wide.fa) or [a set](../reviews/repros/alpha-collection-conversions/Set-parameter-wide.fa) fails during native compilation. A [growing array of optional integers](../reviews/repros/alpha-collection-conversions/GrowingArray-local-option.fa) also fails. Each should print `1`. Check the values and their member tags as well as length or size, source preservation, independent storage and destruction of each owned item. Cover fields with managed data and ordinary, empty, borrowed, last-use and literal sources at both optimization levels. Preserve the existing [record projection](Convert%20collections%20of%20wider%20records%20on%20native.md) scope.

Read the converted element. With [a named source](../reviews/repros/alpha-collection-conversions/read-Array-local-option.fa), converting `[42]` to `Array<Integer?>` prints the fallback `-1` on native O0 and O3. [The same literal passed directly](../reviews/repros/alpha-collection-conversions/read-Array-direct-option.fa) correctly prints `42`. Reading the union element from [a local array](../reviews/repros/alpha-collection-conversions/read-Array-local-wide.fa) or [a parameter](../reviews/repros/alpha-collection-conversions/read-Array-parameter-wide.fa) exits with status 139. Bun and Node print `42` on all four. Reading only the length of the local array misses this defect.

Check other destinations on `699e69655` too. A [pool from an array](../reviews/repros/alpha-collection-conversions/Pool-stored-wide.fa) and [an array from a set](../reviews/repros/alpha-collection-conversions/Array-Set-wide.fa) should print 1 and 42. A [map widening its keys](../reviews/repros/alpha-collection-conversions/Map-key-stored-wide.fa) or [its values](../reviews/repros/alpha-collection-conversions/Map-value-stored-wide.fa) should print 1 and `7 42`. Repeat with [a map source](../reviews/repros/alpha-collection-conversions/Map-Map-key.fa) and the growing variants of maps, sets and pools. Bun and Node give these results. Both package analysis paths accept the examples. Native O0 and O3 reject union storage. Direct array literals work for the same pool and map constructors. The [missing source traversal](Build%20growing%20arrays%20from%20sets%20on%20native.md) for a growing array also affects plain integers.

Use the actual item types at each write. Check keys and values separately, including replacement and destruction. Preserve an existing union's selected member when possible and [update the stored tag](Update%20native%20tags%20when%20widening%20union%20storage.md) when the selected representation changes.

Apply the same value conversion used by ordinary [union storage](Update%20native%20tags%20when%20widening%20union%20storage.md) to each loaded item that needs it. Keep the source representation until the active member has been read. Convert keys before hashing. Confirm the array paths first, then sets, maps and pools, including both keys and values of map entries. Keep this task open until every supported traversal converts its elements correctly.
