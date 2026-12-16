---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, collections, unions, generics]
---

# Recognize all JavaScript representations of Set and Map

In [the collection example](../reviews/repros/alpha-transport/collections.fa), native prints `true false true false` for both collections and `false true false true` for the record. At `1a904fba1` Bun treats both collections created in generic functions as records with a `size` property.

The test must recognize each representation of the same collection kind independently of where it was constructed. Preserve lookup and copying, both `is` and `when`, and the distinct pool, columnar and record alternatives. Avoid reading arbitrary instance properties such as `constructor`.

Use the same calls with both orders of the union and with `when` branches in either order. Return 1 from the collection branch and 2 from the record branch. On `13a1a2b7c` the Bun, Node and web builds choose 2 for both generic results. The concrete collections still give 1 and the records give 2. Require 1 for both generic results too. Check growing collections, an absent optional, a record with its own `constructor` field, an effectful subject evaluated once, and a pool that must stay distinct from a set.

Verify that cleanup can use the same test. In the [module example](../reviews/repros/alpha-drops/union-module/application/play.foreign.fa), change `Entry` to `Token | Set<Integer>`, then `Token | Map<String, Integer>`. No explicit test or generic function is needed. The JavaScript builds at `5771601d0` print the record and `drop 42` once. The trial at `c5ed16f12` prints the record and gets a `ReferenceError` in the generated destructor. The temporary used in the test belongs to a different function. Repeat both orders and growing collections. Also store `[("item", Token { code = 42 })]` in `Map<String, Token> | Integer`. Require the entry and one `drop 42`. Keep the [native package issue](Keep%20native%20union%20destructors%20in%20package%20builds.md) separate.

Compare a program with only concrete collections against the generic one. Test both membership and record exclusion in a loop and measure the generated bundle. The trial brings both structural collection classes into an otherwise primitive program and significantly slows a previously correct `when` over the two collections and a record.
