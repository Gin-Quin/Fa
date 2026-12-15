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

[Store copies of two views of one field](../reviews/repros/alpha-projections/selected-copies.fa). At `8cf0cddbc` both checks pass but native O0 and O3 reject the first union store. Bun and Node retain just `x = 1` and `y = 2` respectively and give false for both comparisons. Honor the selected view when materializing each stored value. Include a plain record field entering the same exact record member with no narrowing and no discarded sibling. Contrast [a borrowed argument](Lend%20record%20fields%20entering%20a%20union%20to%20native%20calls.md).
