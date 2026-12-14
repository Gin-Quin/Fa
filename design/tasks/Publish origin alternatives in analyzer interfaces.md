---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - unions
  - types
  - checks
  - ownership
  - runtime
ids:
- O34a
depends-on:
  - "[[Run generic resource finalizers once per instance]]"
  - "[[Apply inline named union payload defaults]]"
---

# Publish origin alternatives in analyzer interfaces

**O34a — Origin alternatives in analyzer/interface.**
Fresh design/implementation of equal-field written origin joins and union identity; common single-origin code only as reference. ([§3.4, slice 34a](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: unions §Written alternatives with identical fields / general compatible common fields and methods; structural-typing §What is compared.

**Written alternatives with identical fields are one type.** `Person | Greeting` (same fields, different methods): `member is Greeting` warns "always true" and every engine prints `true true`, against "Written alternatives with identical fields" of the unions page. Program: `design/reviews/repros/js-union-is/review-1/written-alternatives.fa`. Check the analyzer's warning here and verify the runtime result with [backend dispatch](Dispatch%20and%20destroy%20origin%20unions%20in%20both%20backends.md).

[Ownership snapshots](../archive/README.md#ownership-snapshots)
