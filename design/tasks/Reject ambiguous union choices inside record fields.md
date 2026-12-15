---
status: blocked
priority: P1
milestone: alpha
area: Types
depends-on: ["[[Preserve union declaration versions across edits]]"]
tags: [types, unions, references, records, checks]
---

# Reject ambiguous union choices inside record fields

[Bind a record whose field fits two different alternatives](../reviews/repros/alpha-projections/ambiguous-view.fa). At `8cf0cddbc` both checker paths pass. A test of the field against `A` even reports true in all six tested runs. Applying the same ambiguous [union](../../documentation/types/unions.md) directly at the field value gives the required `TY041`.

Check each retained field at the conversion where a choice is required, including copies, references, calls and nested fields. Keep [both disambiguated paths](../reviews/repros/alpha-projections/selected-views.fa) legal. Selecting through `A` or `B` first leaves exactly one possible member even though the original record fits both. Preserve pending generic checks until the arguments are available.

Include a retained field whose destination also permits absence. A present value that fits two members still needs an explicit choice. Preserve existing behavior for unique matches and unresolved arguments. Check the work needed for a wide source reused by several fields. When each field selects a different single member, avoid rebuilding an index of the entire source for every selection. Measure with widths 16 through 128 as well as a single wide conversion.

[Start with a named member whose field is already selected](../reviews/repros/alpha-projections/choice-named-optional-legal.fa). Change its field to `AB` and initialize it with both `x` and `y`. Passing the member to `Box<A | B>?` now needs one `TY041`. Repeat with a named record containing both fields in the slot itself. Preserve a matching named identity when it remains a destination member. A structural projection that has already selected `A` remains legal.

Check an explicit parameter `<Value: Box<AB>>` and an implicit parameter introduced by returning `Type<item>` from a function that takes `item: Box<AB>`. Passing either to the same optional parameter must diagnose the known field, including under another box. A field that is itself an open parameter must remain undecided. On `a14ae3d95` both checker paths miss all four kinds of ambiguity. Preserve the existing outer conversion facts when inspecting nested fields, including a narrowed recursive child passed to an optional parameter. See also [collection items](Reject%20ambiguous%20union%20choices%20inside%20collection%20items.md).

Inspect each present alternative against the destination after normalization. A preserved identity takes precedence over structural matches. Keep the two existing facts for a direct projection into the sole record alternative. Unfolding a recursive child for comparison must not introduce a new outer conversion or a copy. Measure the first compatibility checks as well as repeated ones, including distinct losing alternatives that would otherwise each scan the same wide source.

Compare the [single-file and imported edits](Preserve%20union%20declaration%20versions%20across%20edits.md) in both directions. Inspecting all candidates can query a member relation even when another candidate already fits. Neither success nor failure on the old payload may determine a later check. Repeat each edit and undo with a fresh session, a reused session and an incremental package report. Preserve the selected member and the conversion facts as well as the diagnostic and its location.
