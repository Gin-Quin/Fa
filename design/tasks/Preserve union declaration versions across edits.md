---
status: blocked
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, unions, incremental, tests]
depends-on: ["[[Complete pending union payloads before publishing types]]"]
---

# Preserve union declaration versions across edits

Change [a literal payload](../reviews/repros/ownership-categories/retained-instance-before.fa) to [an array](../reviews/repros/ownership-categories/retained-instance-after.fa) and add the assignment from [the diagnostic probe](../reviews/repros/ownership-categories/store_reader_review.rs). On `a2895d6a0`, a reused session misses `E-TYPE-1` from a fresh session. Starting from the array declaration and making the opposite edit leaves a spurious `E-TYPE-1`. The single-file session shows three failing edits in each direction, with two returns to the original declaration. In a package, both sequential updates and the incremental pipeline reproduce the discrepancy on three complete edit and undo cycles, with one and three analysis threads.

Keep the logical declaration and argument identities stable. The old and new analyses must simultaneously answer with their own payloads, even for an argument used in both versions. Preserve [all retained readers](../reviews/repros/ownership-categories/README.md), including downstream engines. Reuse an equivalent definition across unchanged analyses. Invalidate affected readers of nested types, concrete exports and forwarded interfaces on a real change. Compare both pipelines, retained and rehydrated reports, different publication orders, cycles and shared definitions. Check that comment-only edits and unrelated units still reuse their results. Measure both full and single-edit cost.

Change only `library/Input.fa` in a two-module package. Start with `export type = Union { Part = { slot: { x: Integer } }, Other = { slot: { x: Integer } } }`. Define `A` as a record with just `x: Integer` in the consumer. Pass the whole imported union in a loop to a parameter of type `{ slot: A | B }?`, with `B` containing only `y: Integer`. Change `Part.slot` to `{ z: Integer }`, undo and repeat. On `a14ae3d95` both fresh checks give `E-TYPE-1` on the changed input. A reused session and the package pipeline with a prior analysis miss that diagnostic. Check the reverse order too.

After [record choice validation](Reject%20ambiguous%20union%20choices%20inside%20record%20fields.md), changing the payload to `{ x: Integer, y: Integer }` must instead produce `TY041`. Require the same diagnostic and location as a fresh check for every edit, undo and replay with one or several threads. Keep an ordinary structural record provider as a control.

## A member reused in a changed file

Check this single file on `a14ae3d95`. Keep the old analysis alive while editing the same file. Remove `, y: Integer` from `Both` and change the type of `slot` in `take` to `{ p: B }` in the same edit. A fresh check accepts the initial file and reports one `E-TYPE-1` on `item` in the edited call. A reused session can miss that error even when it checks the file again.

```fa
type A = { x: Integer }
type B = { y: Integer }
type C = { p: B, z: Integer }
type Named = Union { Both = { x: Integer, y: Integer } }
type Extra = Union { One = { x: Integer, p: Named.Both } }
function take = (a: { slot: A | C }) => console.log(a)
function probe = (item: { slot: Extra.One }) => take(item)
export function = () => {}
```

For the opposite result, omit `C` and `Extra`, use `Named.Both` in place of `Extra.One`, and set the target slot to `B`. Start with just `x` in `Both` and add `y`. A reused check can keep the error on a valid call. Check both signs of the member relation directly and in both edit orders. Retain the previous answers for the previous analysis.

When checking [every record alternative](Reject%20ambiguous%20union%20choices%20inside%20record%20fields.md), repeat the first pair with `zz` instead of `z`. In the second pair start with `A | B` as the slot and switch to `B` while adding `y`. Both files in that pair are legal. Keeping `A | B` instead requires `TY041` only when both fields are present. Check undo and replay with one and three analysis threads.

In a third pair, start with `B | A` and make the same edit to `B` while adding `y`. Keep the declarations in the same order. For all three pairs, retain a reused session with a single rechecked file. Keeping only the first completed list also fails previously correct checks on the first edit and replay. Replacing the list in place can invalidate the answers retained by the old report. Check simultaneous old and new members, parent relations, aliases, bounds and imports. Equal definitions must still share results.

Keep recursive references and their templates on the same definition as the nominal payloads. In three application files use `export type = { field: Integer }` in `Bound.fa`, `export type<T> = { value: T, dep: Bound, next: Box<T>? }` in `Box.fa`, and `export type = Box<Integer>` in `Actual.fa`. Update only `Bound` to use `String`. On `13a1a2b7c`, in the same session the outer `dep.field` is a string but unfolding the recursive edge still gives an integer. Replacing `next` with `items: Array<Box<T>>` reproduces this. With `export type<T> = Union { Some = { value: T, dep: Bound }, Empty }`, the payload of the concrete application still gives an integer. A fresh session gives a string in all three cases.

Keep each earlier application and generic declaration. After the edit instantiate each template with a previously unused argument such as `Boolean`. The new Boolean application of the old template can incorrectly give the new field type. The retained Integer application still gives the original field type. Check both lookup orders, undo, blank lines, concrete arguments and captured outer parameters. Require the field type from the corresponding declaration throughout each application. These version checks must also hold when [the generic parameter itself is reused](Reuse%20unchanged%20generic%20parameters%20on%20reanalysis.md).
