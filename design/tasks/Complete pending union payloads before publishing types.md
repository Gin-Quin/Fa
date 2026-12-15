---
status: blocked
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, unions, checks, tests]
---

# Complete pending union payloads before publishing types

In the [early instance and delayed publication cases](../reviews/repros/ownership-categories/stale-instance-cases.rs), the type store on `a2895d6a0` reports that a payload list exists while returning an unset payload. The member requested before its generic declaration is complete still lacks its task after completion, even after requesting the same instance again. A local placeholder also hides a published array, even after a second local assignment.

Separate requests in progress from complete member data, including a complete list of bare members. Within one revision, complete the same instance without requiring a second request. Read a completed publication without resetting the reader. A relation that reads provisional data cannot supply a cached positive or negative answer. Preserve the [reader checks](../reviews/repros/ownership-categories/store_reader_review.rs). Check nested and recursive substitutions, requests before registration, type-only merges and publication in either order. Ensure successful checks, exposed interfaces and lowering use complete payloads.

Keep the existing ownership restriction on generic instances until [the remaining prerequisites](Refresh%20generic%20union%20payloads%20after%20declaration%20changes.md) are met. Measure construction, reuse and completion at 4,500 and 9,000 declarations. Avoid a scan of all instances per declaration.
