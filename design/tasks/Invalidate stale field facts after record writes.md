---
status: blocked
priority: P1
milestone: alpha
area: Types
tags: [types, checks, flow, effects, optionals]
---

# Invalidate stale field facts after record writes

[Prove a field present, then replace it with an absent value](../reviews/repros/alpha-projections/batch-field.fa) using `box .= { slot = replacement }`. Both checker paths at `70d392588` still assume presence. The concrete program prints `NaN` on Bun and Node, 42 on native O0 and O3. With the optional field and both parameters supplied by an open binder it prints `NaN` and 1 respectively. In the concrete program, assigning the field directly or replacing the whole record correctly produces `E-OPT-1` on `n` at line 9.

Keep the test of the new value reachable. Repeat for two fields in one update and for [a generic optional field](Keep%20possible%20absence%20when%20assigning%20a%20generic%20value.md). If the absent branch returns 7 instead of assigning `none`, the program must print 7. Updating only a different field must preserve the evidence for the unchanged slot and the program must print 42. Check nested fields, aliases, earlier proofs and updates in loops.

The valid early return distinguishes the targets without relying on the invalid addition. For the concrete version, Bun and Node print 7 but native O0 and O3 print 42. A generic version instantiated with `Integer?` prints 7 on all four builds. Require 7 on all targets for the one-field and two-field updates.

Read the field immediately after the update with absence and 5 as the two successive replacements. Also try `box.slot = 3` in place of the first assignment and assertion. Both variants incorrectly reject `box.slot ?? 7` with `E-OPT-6`. Printing the absent field gives `undefined` on Bun and Node, 0 on native. Without the prior proof, or with a direct or whole-record replacement, the fallback yields 7 and 5, and printing the absent field gives `none`. Preserve the same results for the batch.

[Replace the whole record through an alias](../reviews/repros/alpha-projections/alias-field.fa) after proving a field present on the original. Require 7 then 42. On `70d392588` and the initial flow trial, Bun and Node produce those results, while native O0 and O3 print 42 twice. The same divergence occurs if the alias itself supplied the guard. Reversing the direction of the assignment works. Direct field writes and writes through a reference to the field also work.

Use the actual place written when clearing earlier proofs. A whole-record replacement must clear all its child facts even if the spelling on the left is an alias. A batch or field write must preserve unrelated siblings. Apply the same invalidation to ordinary typing, branch decisions, guarded arithmetic and reads through the original or another alias.

Project each actual write onto the evaluated receiver. Keep the receiver's tag and unaffected field evidence. A write to a parent replaces its descendants. Check inferred and declared mutation paths, capture through calls, map entries, the empty update and a write whose receiver is narrowed. Preserve valid reads after staged self-updates and known-value stores. [Generic assignments](Keep%20possible%20absence%20when%20assigning%20a%20generic%20value.md) also need the selected type and presence of the value at evaluation.

For `P = Integer?` the [direct generic assignment](Keep%20possible%20absence%20when%20assigning%20a%20generic%20value.md) also loses `E-OPT-1` on the base, unlike a whole-record replacement. The first generic flow trial restores the direct refusal. Both versions still miss the batch update.

[Bind a typed alias after proving the optional receiver present](../reviews/repros/alpha-projections/alias-payload-field.fa). Both checker paths at `f12a7697e` accept the addition after the other spelling writes the field. Reversing the original and the alias on lines 6–8 also passes. Require `E-OPT-1` on the field at line 8, as when guard, write and read use one spelling. Preserve the tag and the reference while the record remains in place. Check replacement of the containing optional separately. A [false alias invalidation below an optional](Preserve%20field%20aliases%20below%20narrowed%20optionals.md) is already recorded separately.

With that typed alias, replace the addition by an early return of 7 on absence and 42 otherwise. Call with replacements `none` and 5. At `e4f44c5b2`, direct writes across the two spellings in either direction give 7 then 42 on Bun and Node, 42 twice on native O0 and O3. A fallback is wrongly rejected with `E-OPT-6`. Using the same spelling throughout gives the expected answers, including 7 then 5 for the fallback. Preserve a second field proved present and a known present replacement. A batch through the alias also loses the test on the original. A batch through the original currently triggers `REF001` on the alias, even for an unrelated field.

Check storage identity before the batch effects. A field reached through a typed payload alias designates the same storage as that field reached through the narrowed receiver. Replacing the payload preserves its enclosing tag and invalidates earlier facts about its contents. Replacing the optional itself can invalidate the reference even if the new value is present. Cover nested payloads, reseated references, potentially equal indices, joined aliases and callback effects. A possible overlap can invalidate a proof. Establishing a new proof requires a definite destination and compatible views.

With both spellings set to the alias, a batch on one field currently loses proof of its sibling, and writing a known 5 can lose proof of the updated field. Preserve both proofs as well as a staged self-assignment. Verify direct writes and batches together before relying on the result for generic transfer.

The first storage trial corrected direct reads but introduced a refusal on `box.slot + 1` after `alias .= { slot = alias.slot }` with the field proved present. The same trial rejects the unchanged sibling and the known replacement through the original. Check the [value at evaluation](Keep%20possible%20absence%20when%20assigning%20a%20generic%20value.md) with precise writes before landing either change. Never preserve the old destination fact merely because the same field occurs on the right.

A stable loop binding can use its own test even without a known collection index. Other bindings and repeated lookups at unknown indices cannot inherit that proof. A possible write through another name can invalidate it. Clear it on the next iteration or reseat. Keep the existing protection of a held map entry against replacement through an unknown key. Check both the valid [field interval](../../packages/analyzer/tests/cases/flow/text-and-field-narrowing.fa) and the [held map refusal](../../packages/analyzer/tests/cases/values/05-declarations-and-assignment/assignment-held-map-parameter.fa). Check field identity and exact effects before transferring the value. Land together after the assignment checks pass.

Check work added by projection at increasing alias depths, loop retries and equal-width batches. Keep the cost of building and comparing a path bounded by the work on the corresponding direct path. In the first revision that restored the loop and held-map controls, the extra instruction count grew from about 0.35 to 1.04 to 3.50 million at depths 16, 32 and 64. Also cross the original and a typed payload alias when replacing a nested record. A reference to an inline field can remain valid while a reference to an earlier collection element cannot.

Determine whether the steps of a path can be repeated as each step is interned. Recheck live origins, bounds and the current binding on each use. Include two nested optional receivers when testing replacement through different views. Prove the surviving inline alias still reads the new length, and check the exact refusal on the old element. Retain the unrelated [optional reference case](Preserve%20field%20aliases%20below%20narrowed%20optionals.md).

Exercise every index category in the path test. A nonrepeatable ancestor must keep its descendants nonrepeatable even when later steps are exact. Reuse an existing path and insert it in either order with its projected counterpart. Keep both cases in the same checks as the deep aliases.
