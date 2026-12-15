---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, unions, references, records, checks]
---

# Reject ambiguous union choices inside record fields

[Bind a record whose field fits two different alternatives](../reviews/repros/alpha-projections/ambiguous-view.fa). At `8cf0cddbc` both checker paths pass. A test of the field against `A` even reports true in all six tested runs. Applying the same ambiguous [union](../../documentation/types/unions.md) directly at the field value gives the required `TY041`.

Check each retained field at the conversion where a choice is required, including copies, references, calls and nested fields. Keep [both disambiguated paths](../reviews/repros/alpha-projections/selected-views.fa) legal. Selecting through `A` or `B` first leaves exactly one possible member even though the original record fits both. Preserve pending generic checks until the arguments are available.
