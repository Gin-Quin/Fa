---
status: blocked
priority: P1
milestone: alpha
area: Types
tags: [types, references, effects, generics, incremental]
depends-on: ["[[Check writes through narrower structural references]]"]
---

# Check writes through constrained type parameters

[Write through a constrained type parameter](../reviews/repros/alpha-projections/constrained-write.fa). At `8cf0cddbc` both checks pass. Bun, Node and native O0 and O3 store 12 in a field limited to 0 through 10. Require `STR004` for the incompatible declared write, even if the body happens to assign 3.

Check the operation at each instantiation, including a forwarded or imported call, a field of a slot and a collection element. An unrestricted record still prints 12. Preserve writes between two values of the same exact type and calls that only read the restricted field. Repeat after editing the body with the signature unchanged.
