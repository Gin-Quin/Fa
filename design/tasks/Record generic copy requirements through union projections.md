---
status: blocked
priority: P1
milestone: alpha
area: Ownership
depends-on: ["[[Keep possible absence when assigning a generic value]]", "[[Preserve absence in negative tests on generic parameters]]"]
tags: [ownership, generics, unions, checks, tests]
---

# Record generic copy requirements through union projections

A generic function [copies a parameter into a union](../reviews/repros/alpha-workers/ownership/generic-duplicate.fa). Its other possible result is a pool. On `d1aaa78e5` the standalone checker accepts a task, worker or pool as the item. The same happens for [a conditional](../reviews/repros/alpha-workers/ownership/generic-conditional.fa) and [a retained field inside a projection](../reviews/repros/alpha-workers/ownership/generic-nested.fa). Require one `MEM003` at each invalid instantiation. The generic definition and a call with an integer must pass.

Record each type parameter whose data the conversion can actually copy. An unrelated unique alternative can settle the ownership of the entire target without settling which parameters need to be copyable. Keep every possible result, including after a conditional join. Check fields by the selected projection. The [omitted parameter](../reviews/repros/alpha-workers/ownership/generic-omit.fa) contains a pool but contributes no copied data. This program must print `42`.

Cover nested products, a forwarded generic call, shared handles and recursive types. Preserve previously required checks. These examples need neither [a stale named union](Refresh%20generic%20union%20payloads%20after%20declaration%20changes.md) nor [an import cycle](Propagate%20generic%20copy%20checks%20through%20import%20cycles.md).

[Select the same generic record type](../reviews/repros/alpha-workers/ownership/generic-equal-record.fa) inside a union. Its field has a unique alternative alongside the generic parameter. The standalone checker on `d1aaa78e5` accepts a task here. Matching source and destination types still need every retained parameter checked. The type of a sibling field or an alternative cannot discharge that obligation.

An [object built from a factory result](../reviews/repros/alpha-workers/ownership/generic-factory.fa) can copy a worker even when there is no named source binding. Require `MEM003` at the call. Its [integer factory](../reviews/repros/alpha-workers/ownership/generic-integer-factory.fa) must remain valid. Both pass on `a2895d6a0`.

A [second copy](../reviews/repros/alpha-workers/ownership/generic-twice.fa) of a copied integer, including [a choice between copied integers](../reviews/repros/alpha-workers/ownership/generic-twice-conditional.fa), does not copy an unrelated worker. Both must still pass even when the expected type mentions the worker. [One arm copying the worker](../reviews/repros/alpha-workers/ownership/generic-twice-item.fa) requires exactly one call error. Use each result's selected data before combining choices with the same contextual type.

For each reachable result, follow the conversion into every retained slot before collecting the type parameters of unchanged owned parts. A unique owner in another slot may settle the ownership category early. It cannot end this collection. Respect selected members and ownership boundaries. Visit shared and recursive structures once per query. Check two distinct parameters, repeated parameters, an unresolved sibling and a selection beyond the first 64 members. Keep existing category queries and their early exits.

Handle stored inputs and ordinary function results first. Keep each argument's remaining alternatives at the use, even if a particular caller supplied only one of them. A named union can need a different conversion for each member. Require `MEM003` when a [record with a destructor supplies a field](../reviews/repros/alpha-projections/generic-named-owner.foreign.fa) or [a possible member retains the parameter](../reviews/repros/alpha-projections/generic-named-retain.fa). When [neither member keeps the field](../reviews/repros/alpha-projections/generic-named-projection.fa), accept the program. Preserve the active subset and the guards on incomplete payloads.

Then follow the same conversions from each checked input of an expression through to its selected fields. Keep this task open until both groups pass. A [literal](../reviews/repros/alpha-projections/generic-literal.fa) selects only its matching member. A [direct or recursive field](../reviews/repros/alpha-projections/generic-recursive.fa) omits the same data. The [literal in a recursive field](../reviews/repros/alpha-projections/generic-recursive-literal.fa) must pass too. All three are accepted on `699e69655`. The trial at `3b335a550` added false call errors.

[Read a field through a constructor or an earlier copy](../reviews/repros/alpha-projections/generic-access.fa). Only integers reach these reads. Preserve all three lines of `42`. Require one error at each of the four [calls that can copy an item](../reviews/repros/alpha-projections/generic-field-twins.fa). For [tuples and joined fields](../reviews/repros/alpha-projections/generic-tuple.fa) require the call error on line 12 alone. The trial also rejects lines 13 and 14.

For a map entry, follow the conversion from the actual pair to the map's key and value. [Retaining a token](../reviews/repros/alpha-projections/generic-map-destroy.foreign.fa) from a returned row with a destructor requires `MEM003` at 7:13. At `699e69655` both package paths accept it. Native O0 and O3 destroy one token three times, Bun and Node once. The trial still misses this refusal and wrongly rejects [an omitted item](../reviews/repros/alpha-projections/generic-map-pair-wide.fa) that should print `1`. Cover written, stored and returned pairs in both map types. Check [implicit conversions](Check%20implicit%20generic%20copies%20through%20union%20projections.md) separately.

Check the inner copy of the stored tuple on line 7 before introducing field or index reads. This copy alone can require the error on line 12. Keep lines 13 and 14 valid when following the outer projections.

A later read of just the integer sibling still requires that earlier whole copy. A direct read of the integer alone does not. Repeat with a record. If the inner conversion itself discards the parameter, it contributes no copy requirement. Attribute each requirement to the copy that retained it, once.

On `3078dd1d2`, the checker also accepts these copies in single files and in packages through both analysis paths. Require one `MEM003` per call.

- In [a fallback chain](../reviews/repros/alpha-projections/generic-fallback.foreign.fa) the inner copy accounts for the optional integer alone. The fallback can still select the item. Bun and Node destroy one token twice. Native O0 and O3 destroy it three times. Preserve a definitely present first operand and check a returned optional as well as a stored one.
- [A typed row](../reviews/repros/alpha-projections/generic-row-view.foreign.fa) fits the first record as a view. Converting its integer field to `Int64` is unavailable in that view. Preserve the checked conversion at each nested slot. Bun and Node each destroy one token twice. Keep the ambiguity diagnostic when a standalone row allows both conversions.
- [Widening a local error to Error](../reviews/repros/alpha-projections/generic-widen-error.foreign.fa) keeps the payload. Apply the same rule to a single member and a set of possible members. Keep a narrowed alternative without the item valid.

Check these rules in combination before moving on to constructed values. In `copy ((copy p) ?? rows)`, use rows of tuples with a retained error field and a second alternative whose field would require a numeric conversion. Require the item to be copyable precisely when the fallback is reachable and the retained error can contain it. Change presence, the selected row and the error mask independently. Compare with the corresponding explicit intermediate conversion, including on an edit and its undo. Preserve diagnostics on earlier copies.

Repeatedly wrap an optional input in `(copy previous) ?? p` and use the result as the prefix of a final fallback to the item. The number of reachable results grows linearly with depth. Avoid revisiting the same prefix at every enclosing copy. Inferring absence from a widened result alone would incorrectly reach the fallback for a known present input.

At depths 8, 16 and 32 the trial examined 200, 716 and 2,708 results. Check each whole copy once per visit and reuse its answer about a possible absent result. An input skipped by the generic check has no such answer. Keep inner copy requirements at the inner operand. Check narrowed and forwarded parameters, reachable handlers, loop exits and selected compile-time branches, including after an edit and its undo. A whole copy cannot establish which field a later projection retains.

A copy may itself occur inside a result that cannot be taken. On `0a1650712`, a [fallback after a present integer](../reviews/repros/alpha-projections/generic-absent-right.fa) passes. An [infallible handler](../reviews/repros/alpha-projections/generic-absent-handler.fa) gives only `W-ERR-2`. The trial at `b68d190ed` adds a false `MEM003` for the copy inside each unused branch. Change the integer to an optional or let the protected call throw and require the copy check. Keep the existing warning.

An [unconstrained parameter](../reviews/repros/alpha-projections/generic-optional-parameter.fa) can itself be `None` or `Integer?`. The item can be copied in the fallback in either case. Require one `MEM003` for the contained task, just as after assigning the parameter to an optional local. A guard excluding `none` must keep the fallback unreachable. Do not infer top-level absence from a parameter nested inside a record.

Check whether an expression can run separately from whether its value can reach the result. A copy evaluated before an exit can still require a copyable argument. A discarded flow visit or an unreachable handler must not add a new requirement. Retain the checked exclusion of `none` at each read. A later assignment can invalidate it. Test joins, both guard polarities, nested arguments, loop retries and selected compile-time branches.

Keep [selected and earlier requirements distinct](Distinguish%20selected%20generic%20copies%20from%20legacy%20requirements.md) from their first publication. In [a call with two affected parameters](../reviews/repros/alpha-projections/generic-preserve-site.fa) the existing `MEM003` names `Old` and cites line 4. The trial at `b68d190ed` replaces that explanation with `New`. Preserve the original diagnostic. Passing an integer for `Old` must expose the error for `New`. Check the reverse declaration and argument order, a direct import and a forwarding function.

After [assigning a generic value](Keep%20possible%20absence%20when%20assigning%20a%20generic%20value.md), preserve [the copy in the absent branch](../reviews/repros/alpha-projections/generic-copy-assigned.fa). In both package paths at `c6a826c10` and in the trial at `9d8a1ca30` the checker accepts the task. Require one `MEM003` at line 8 citing line 6. Preserve the integer control.
