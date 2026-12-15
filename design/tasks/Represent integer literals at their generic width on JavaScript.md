---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, generics, types, numbers, tests]
---

# Represent integer literals at their generic width on JavaScript

A [generic map with a constant value](../reviews/repros/collections-maps/js-generic-wide-literal/main.fa) fails the assertion `held == Int64(7)` on Bun, Node and the web bundle at `0d4542476`. Both sides print as 7. The failure on all three JavaScript targets predates the native map fixes. Both native levels print `readonly generic ok`.

Reduce this to a [generic function returning 7](../reviews/repros/alpha-integer-storage/test-scalar-Int64.fa). Even without a collection or optional, comparing the result to a typed `Int64` prints `false` on both JavaScript engines and `true` on native. The [map literal](../reviews/repros/alpha-integer-storage/test-mapping-Int64.fa) gives the same split. [Supplying a typed argument](../reviews/repros/alpha-integer-storage/test-parameter-Int64.fa) works on all four builds, as does instantiating each function at `Int16`.

Use the [representation](../../documentation/types/type-conversion.md#numbers) of the actual type argument wherever the literal is stored. Cover scalar, array and map constructors and forwarding through another generic function. Preserve checks on arguments outside the parameter's constraint. Test the value against a typed peer independently of [comparisons to literals](Compare%20optional%20wide%20integers%20on%20JavaScript.md).
