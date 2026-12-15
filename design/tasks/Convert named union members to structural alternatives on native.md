---
status: todo
priority: P1
milestone: alpha
area: Unions
tags: [unions, native, records, types, ownership]
---

# Convert named union members to structural alternatives on native

[Project a named union to two structural records](../reviews/repros/alpha-collection-conversions/named-projection.fa). Bun and Node print 42. On `699e69655` both native levels exit successfully without printing anything. Testing `choice is Left` and `choice is Right` gives two false results on native for either input. For the other input use `Local.A { left = 42, extra = 7 }`. Only the left test should succeed then.

Select the [destination member](../../documentation/types/unions.md) for the value that arrived. Preserve the selected member's fields, tag and ownership through the projection. Check both orders, a whole union, a narrowed input, a direct constructor and a return with or without `copy`. All five forms fail for both inputs. Also check the omitted field's lifetime. Keep same-nominal conversions and [numeric widening](Update%20native%20tags%20when%20widening%20union%20storage.md) covered separately.
