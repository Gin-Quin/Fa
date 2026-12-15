---
status: blocked
depends-on: ["[[Check writes through narrower structural references]]"]
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, references, patterns, effects]
---

# Respect when binding write restrictions through aliases

[Assign through a field alias inside a match arm](../reviews/repros/alpha-projections/arm-write.fa). Both checker paths at `8cf0cddbc` accept the write. Direct assignment through the matched name gets `E-DECL-4`. Using a second name must preserve that restriction.

Keep reads through the binding live and allow writes through the original mutable owner. Check a second alias, grouped paths, a mutating call and an already loaded integer. Preserve the current rule while [broader language choices](Decide%20write%20semantics%20for%20when%20bindings.md) remain open.

Apply [the restrictions along the reference path](Check%20writes%20through%20narrower%20structural%20references.md) through an alias, a second binding, a grouped or batch assignment and a mutating call. Keep a direct write through the separate owner legal and visible through a live record binding.
