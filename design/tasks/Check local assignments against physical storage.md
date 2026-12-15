---
status: blocked
depends-on: ["[[Reject ambiguous union choices inside collection items]]"]
priority: P1
milestone: alpha
area: Types
tags: [types, references, records, effects, unions, checks]
---

# Check local assignments against physical storage

[Write through an alias of a bounded field](../reviews/repros/alpha-projections/limited-assignment.fa). Both checker paths at `8cf0cddbc` allow assigning 12. Native O0 and O3 store it in a field limited to 0 through 10. Require `E-DECL-3`. [The common field of a union](../reviews/repros/alpha-projections/common-readonly.fa) can also be readonly on one alternative, even without an alias. Require `E-OBJ-10`. Keep the [existing frontend limitation](Support%20common%20union%20fields%20in%20frontends.md) separate.

[Save a field reference, then reseat its parent](../reviews/repros/alpha-projections/saved-destination.fa). On the `B` path the saved name designates the bounded field of `C`. Writing through the unrestricted declaration requires `E-DECL-3` even for 3. Both checker paths accept the example. Change the guard to `if alias is A` and require 3 then 2. With the restriction removed from `C`, the `B` path must print 1 then 3.

[Assign absence through a successful lookup](../reviews/repros/alpha-projections/lookup-absence.fa) into `Array<Integer>`. Bun and Node print `undefined 1` and both native builds fail. The lookup can miss, but its element cannot store `none`. Require `E-OPT-2` as with a second reference saved after the guard. Accept 9. An `Array<Integer?>` can store both, and an unguarded write still gets `REF022`.

Apply [write compatibility](../../documentation/advanced/structural-typing.md#mutating-through-a-narrower-type) to each reachable destination for plain, compound and batch assignment. Preserve a whole replaceable slot under a guard. Only check fields actually supplied in a batch. Keep legal reads, exact payload writes, sibling updates and diagnostics for invalidated references. Check the destination as selected before evaluating the right side.

[Replace a guarded optional slot through a narrower reference](../reviews/repros/alpha-projections/replace-slot.fa). Both checks accept a replacement that loses a required field. Bun and Node print `undefined`, and both native builds fail. Reject this assignment and [clearing through the same view](../reviews/repros/alpha-projections/clear-slot.fa) with `E-DECL-3`. Replacing the complete slot requires compatibility in both directions even when the particular value fits. Keep legal assignments to its common field and whole replacements under the exact declared type.

Resolve the [visible member](Reject%20ambiguous%20union%20choices%20inside%20record%20fields.md) before comparing a selected field with its storage. Preserve every physical alternative that maps to that member. A prior unambiguous choice through a narrower declaration remains valid.
