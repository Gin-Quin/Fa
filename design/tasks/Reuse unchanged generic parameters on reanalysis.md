---
status: blocked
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
