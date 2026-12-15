---
status: todo
priority: P2
milestone: alpha
area: Unions
tags: [unions, native, records, types, tests]
---

# Convert fields entering a union during native record projection

[Project an integer field into a record with an integer or string](../reviews/repros/alpha-projections/convert-wide-inline.fa). The source also has a discarded field. Bun and Node print 42. Native O0 and O3 at `699e69655` reject union storage. No collection, generic or recursive type is needed.

The same happens with a returned record, an array literal and [a map literal containing a returned pair](../reviews/repros/alpha-projections/convert-wide-map.fa). With [a recursive field](../reviews/repros/alpha-projections/recursive-wide-deeper.fa), native can instead report a conversion from an integer to an object. Both JavaScript builds still print 42. In all eight cases, changing the destination field to `Integer` or `Integer?` gives 42 on every build.

Check the selected member and its stored representation at each retained field. Preserve ownership of the source and dispose of omitted fields exactly once. Cover a nonfirst member and an already matching union. Distinguish the conversion inside one record from [conversion of a whole collection](Convert%20collections%20of%20wider%20records%20on%20native.md).
