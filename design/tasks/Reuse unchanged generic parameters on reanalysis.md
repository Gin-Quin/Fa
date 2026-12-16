---
status: blocked
depends-on: ["[[Preserve union declaration versions across edits]]"]
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, generics, incremental, types, tests]
---

# Reuse unchanged generic parameters on reanalysis

Analyze a file exporting the [generic function](../../documentation/types/generics.md) `export function = <T>(x: T): T => x`. Keep the source and all imported inputs unchanged. Repeat `reset_analysis(file)` and `analyze_file(file)` 128 times in the same session. At `387598abe` the interface hash stays fixed but the type store grows from 48 to 304. With `<n: Integer>(): Integer => n` the count grows from 48 to 176. With `<T, U>(x: T, _y: U): T => x` it grows from 49 to 433. The ordinary integer identity function stays at 47. This happens with the live tree and no readers. [Restoring a discarded tree](Restore%20evicted%20source%20trees%20before%20rechecking%20readers.md) can multiply the growth by the number of readers.

Require stable local parameter and type counts and identities for unchanged declarations on repeated checks. Rebuild checked facts and diagnostics. Keep separate declarations distinct even with identical names or bounds. Check implicit parameters, value and key parameters, derived keys, builtins, anonymous functions, shadowing, defaults, nested scopes and recursive declarations. Preserve the visibility of earlier parameters and recovery from incomplete bounds.

Change an imported bound or default without editing the reader. Require fresh answers, keep old reports readable and compare reuse, undo, source replacement and subsequent checks with fresh sessions. Count retained storage and work on normal and repeated checks. Bound the lookup index by the current declarations in each source and preserve eviction. Old reports can still refer to records for earlier versions of a bound.

Use `export type = { field: Integer }` in `application/Bound.fa` and `export function = <T: Bound>(x: T): T => x` in `application/useIt.fa`. Change the field to `String`, then back. Between edits shift only the provider's source by one line. Repeat with a default, a bound and default together, and a nested bound. At `387598abe`, both orders of the two field types agree with fresh interface hashes. Yet each reset of the unchanged reader adds two types and changes its published parameter identity. Keep the identity when the definition is unchanged. Replace it on a real bound change and preserve every previous parameter record.

Preserve working recursive constraints. For `function echo = <T: { next: T? }>(x: T): T => x`, pass `Node` with integer `x` and `next: Node?`. With explicit and inferred arguments, a node containing 42 gives 42 on Bun, Node, web and native at `387598abe`. A record with `next: String?` gets `GN010` instead, and a reference to a later parameter gets `TY007`. Preserve these distinctions on every recheck. Keep [circular default diagnostics](Bind%20generic%20defaults%20to%20the%20selected%20earlier%20arguments.md) separate.

Add `value: Bound` to the recursive constraint and vary the recursive field between `next: T?`, `child: T`, `items: Array<T>` and `read: (other: T) => Integer`. Repeat the provider edits and line shifts above. Keep the same parameter on unchanged checks without exposing a previously completed bound to an incomplete declaration. On the same revision, 16 live resets per state across both orders, four forms and six versions add 2,880 types in total and change the published parameter on all 768 resets.

Keep a generic record such as `export type<T> = { value: T, dep: Bound, next: Box<T>? }` in an unchanged `application/Box.fa`. Change only the imported field type as above. The parameter declaration is the same, yet the recursive target changes. Also use an array of the record, a nested type capturing an outer parameter and a generic union payload. On `82113d6c1` the old and new targets remain distinct on real edits. Asking for the new declaration with the old arguments still selects the old target. This is a compatibility check for reuse. After each edit keep every earlier target, payload and relation answer readable, even when the declaration and argument descriptors match. Check the [union version](Preserve%20union%20declaration%20versions%20across%20edits.md) separately.
