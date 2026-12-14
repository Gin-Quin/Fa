---
status: backlog
priority: Non classée
area: Ownership
tags:
  - types
  - ownership
ids:
- O34c
---

# Complete static type field enumeration

**O34c — Static-type field enumeration residuals (lead, 2026-11-16; updated 2026-12-11).**
Complete same-shape declared identities and anonymous-type ordering with ownership/written origins, alongside the metadata that selects methods of written types. Declared identities for reflection/order are distinct; structural assignability is unchanged. Every enumeration uses the static type at its site: declared order for `A = { z: Integer, a: Integer }`, declared order for `B = { a: Integer, z: Integer }`, UTF-16 name order for the anonymous type, and B's order after conversion to B. Apply to printing, JSON, reflection/schemas and key loops on every target and at compile time, never using runtime object key order. Acceptance: [shared fixtures and runner notes](../reviews/repros/strings/field-enumeration/README.md), including both literals of one anonymous type, nested/recursive values, A/B/anonymous printing and JSON, converted values, and moved source effects. Run both generated `field-order-` and `field-enumeration-` classes with `FA_STRINGS_DIFFERENTIAL_DEFERRED=1`; remove their explicit exclusions from `DEFERRED_CASE_CLASSES` only when they pass. Field-order publication and its readers landed in field-order-fact/field-order-readers (2026-12-11); same-shape declared identities and anonymous-type ordering remain open.

[Implementation order and acceptance criteria](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices) · [Ownership snapshots](../archive/README.md#ownership-snapshots)
