---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - types
  - ownership
  - unions
  - javascript
  - native
  - interpreter
  - codegen
ids:
- O34c
---

# Complete static type field enumeration

**O34c — Static-type field enumeration residuals (lead, 2026-11-16; updated 2026-12-11).**
Complete same-shape declared identities and anonymous-type ordering with ownership/written origins, alongside the metadata that selects methods of written types. Declared identities for reflection/order are distinct; structural assignability is unchanged. Every enumeration uses the static type at its site: declared order for `A = { z: Integer, a: Integer }`, declared order for `B = { a: Integer, z: Integer }`, UTF-16 name order for the anonymous type, and B's order after conversion to B. Apply to printing, JSON, reflection/schemas and key loops on every target and at compile time, never using runtime object key order. Acceptance: [shared fixtures and runner notes](../reviews/repros/strings/field-enumeration/README.md), including both literals of one anonymous type, nested/recursive values, A/B/anonymous printing and JSON, converted values, and moved source effects. Run both generated `field-order-` and `field-enumeration-` classes with `FA_STRINGS_DIFFERENTIAL_DEFERRED=1`; remove their explicit exclusions from `DEFERRED_CASE_CLASSES` only when they pass. Field-order publication and its readers landed in field-order-fact/field-order-readers (2026-12-11); same-shape declared identities and anonymous-type ordering remain open.

**Two declared types of one shape share their printed order through a union box.**
`type First = { x: Integer, label: String }` and `type Second = { label: String, x: Integer }`, each boxed in `Permissions | First` and `Permissions | Second`: Bun prints both `label` first, native both `x` first since field-order-fact (both `label` first before; one shape, one runtime tag; natively `field_order` reads the order recorded first for the shape). The box would carry the declared type's identity, or printing would read the static member type at the place. Programs: `design/reviews/repros/native-boxed-object-print/same-shape-order.fa`; `same-shape-anonymous.fa` there: an anonymous member `{ label: String, x: Integer }` of the shape of a declared `Point = { x, label }` prints `label` first on Bun (construction order), `x` first natively since this task, while Bun prints a plain literal of that shape in `Point`'s order: which engine is wrong is decided here. Fable folded this case into O34c in "The printed order of an object's fields is a fact of the type store". Today a union box carries no identity; `First`, `Second` and the anonymous type are one `TypeId`, so they keep one order per shape until O34c (its own architect question first; the leaning: the field order part of an object type's identity).

**At compile time, a `Pick` or `Omit` value keeps its fields in the shape's order.**
`"{Omit<Box, { depth }> { label = "omitted", width = 1 }}"` with `Box = { width, label, depth }`: every engine prints `width` first at run time (`inline_field_orders`), the same text computed by `static` prints `label` first: construction (`object_declaration`, `check/objects.rs`) orders by the declared order only, not by the inline orders of the anonymous tier. Program: `design/reviews/repros/field-order-readers/omit-compile-time.fa`. Likewise `DeepKeys` of another file's type lists a nested anonymous field's keys in name order (`inner: { zeta, alpha }`: `inner.alpha` first on Bun; declared in the same file, `inner.zeta` first): its written order stays in the declaring file's `key_sets.field_orders` (review 1 of field-order-readers; `design/reviews/repros/field-order-readers/nested-deep-keys/main.fa`).

**Rest objects print in name order natively.**
`for { name, ...rest } in people` with `Person = { name, zeta, alpha }` prints `{ alpha = 0, zeta = 0 }` on LLVM targets and `{ zeta = 0, alpha = 0 }` on Bun and at compile time ([program](../reviews/repros/native-completeness/rest-order-loop.fa); object order already differs between targets on trunk: [control](../reviews/repros/native-completeness/anon-order.fa)). The rest type is a structural type, whose order is its static type's.

[Implementation order and acceptance criteria](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices) · [Ownership snapshots](../archive/README.md#ownership-snapshots)

**Destruction also needs the static identity.** In [two records of the same shape](../reviews/repros/alpha-drops/same-shape.foreign.fa), the declared orders differ. Destroy the fields in reverse declaration order, retaining the forward order of the array elements. Expect `5 7 9 3` for `Holder` and `3 5 7 9` for `Bag`. On `1a904fba1` both engines give `5 3 7 9` twice. Consulting the single order stored for the structural type fixes each declaration in isolation but gives both records the same order when used together.
