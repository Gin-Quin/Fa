---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, collections, records, unions]
---

# Project collection items into JavaScript record unions

[Copy wider rows into an array of unions](../reviews/repros/alpha-projections/array-union.fa). Only the record containing `kept` fits. At `0d4542476` Bun and Node print `[{ n = 1, kept = 42 }]`. Expect `[{ kept = 42 }]`, as for [the direct projection](../reviews/repros/alpha-projections/array-narrow.fa). The source row retains both fields.

Check explicit copies and implicit returns. The additional field survives in both cases for `Array`, `GrowingArray`, `InlineArray`, `Map` and `GrowingMap`. Project each retained value using the checked conversion and preserve map keys. Exercise fields with managed data and nested records. The programs need no type parameter or worker. Keep the [native conversion](Convert%20collections%20of%20wider%20records%20on%20native.md) separate.
