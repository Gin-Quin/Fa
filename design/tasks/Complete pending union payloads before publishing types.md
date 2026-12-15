---
status: blocked
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, unions, checks, tests]
depends-on: ["[[Complete recursive applications requested before their target]]"]
---

# Complete pending union payloads before publishing types

In the [early instance and delayed publication cases](../reviews/repros/ownership-categories/stale-instance-cases.rs), the type store on `a2895d6a0` reports that a payload list exists while returning an unset payload. The member requested before its generic declaration is complete still lacks its task after completion, even after requesting the same instance again. A local placeholder also hides a published array, even after a second local assignment.

Separate requests in progress from complete member data, including a complete list of bare members. Within one revision, complete the same instance without requiring a second request. Read a completed publication without resetting the reader. A relation that reads provisional data cannot supply a cached positive or negative answer. Preserve the [reader checks](../reviews/repros/ownership-categories/store_reader_review.rs). Check nested and recursive substitutions, requests before registration, type-only merges and publication in either order. Ensure successful checks, exposed interfaces and lowering use complete payloads.

Keep the existing ownership restriction on generic instances until [the remaining prerequisites](Refresh%20generic%20union%20payloads%20after%20declaration%20changes.md) are met. Measure construction, reuse and completion at 4,500 and 9,000 declarations. Avoid a scan of all instances per declaration.

After [checking recursive arguments](Reject%20recursive%20type%20applications%20that%20change%20their%20own%20arguments.md), exercise a legal recursive callback.

```fa
type Choice<Item> = Union { Data = Item, Next = (node: Choice<Item>) => Item }
type Concrete = Choice<Integer>
let value: Concrete = Choice<Integer>.Data(42)
```

On `8cf0cddbc` this is legal and dropping `(42)` gives `E-TYPE-1`. Waiting for a complete list can make a callback wait for its own list, reject the valid call with `TY054` and accept the missing argument. Verify both member orders, a mutually recursive pair, a wrong argument, and callback borrowing with ordinary and task arguments. Check completion in the reader when it requested an instance before publication. Verify all of this together with [preserving old and new definitions](Preserve%20union%20declaration%20versions%20across%20edits.md).

Also check a request through a [recursive record](Complete%20recursive%20applications%20requested%20before%20their%20target.md).

```fa
type Left<T> = Union { Data = T, Next = Middle<T> }
type Middle<U> = { next: Right<U>? }
type Right<V> = {
	x: V
	l: Left<V>?
	m: Middle<V>?
	type Concrete = Right<Integer>
}
let b: Left<Integer> = Left<Integer>.Data(1)
```

Allowing identity recursion alone can turn `Data(1)` into `TY054` and make bare `Data` pass. Without `Concrete`, the constructor works and the missing argument gets `E-TYPE-1`. Require the same answers with the alias present. Repeat with a string argument, a typed read, reversed declarations, imports, standalone analysis and both package paths. Reversal alone can make the standalone result differ from both package checks.

For the ownership control, change `Data` to hold `Task<Integer>`, replace the alias with `function clone = (x: Right<V>): Right<V> => copy x` and omit the final binding. Before exposing a newly accepted recursive type, verify that the copy is refused in both orders. Keep the [generic ownership requirements](Refresh%20generic%20union%20payloads%20after%20declaration%20changes.md) in force.
