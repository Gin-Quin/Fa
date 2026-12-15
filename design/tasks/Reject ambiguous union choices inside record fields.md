---
status: blocked
priority: P1
milestone: alpha
area: Types
tags: [types, unions, references, records, checks]
---

# Reject ambiguous union choices inside record fields

[Bind a record whose field fits two different alternatives](../reviews/repros/alpha-projections/ambiguous-view.fa). At `8cf0cddbc` both checker paths pass. A test of the field against `A` even reports true in all six tested runs. Applying the same ambiguous [union](../../documentation/types/unions.md) directly at the field value gives the required `TY041`.

Check each retained field at the conversion where a choice is required, including copies, references, calls and nested fields. Keep [both disambiguated paths](../reviews/repros/alpha-projections/selected-views.fa) legal. Selecting through `A` or `B` first leaves exactly one possible member even though the original record fits both. Preserve pending generic checks until the arguments are available.

Include a retained field whose destination also permits absence. A present value that fits two members still needs an explicit choice. Preserve existing behavior for unique matches and unresolved arguments. Check the work needed for a wide source reused by several fields. When each field selects a different single member, avoid rebuilding an index of the entire source for every selection. Measure with widths 16 through 128 as well as a single wide conversion.
