---
status: backlog
priority: Non classée
area: Tasks
tags:
  - javascript
  - concurrency
  - ownership
  - tasks
---

# Destroy detached method field receivers on JavaScript

**On JavaScript, a detached method start on a field receiver never destroys it.**
`start holder.resource.show()`, `start Holder { … }.resource.show()` or `start hold(5).other.show()`: Bun never destroys the receiver, nor the rest of a temporary owner; natively the statement destroys the rest of the owner and the task the receiver when it ends. js-detached-arguments takes only a whole receiver (`value.method()`); js-detached-leftovers copies a field receiver of a type that is not move-only with the field's type (`detached_receiver`), but passes a move-only one (a resource) as before, never destroyed. Two parts, each its own task: (1) a temporary owner: the field moved out of it and the rest destroyed by the statement, as `temporary_access` (`generate/resources.rs`) does for a field read, then the field taken with its own type (`take_argument` given the type, not a node); (2) a local owner: the field moved out (`field_moved_out`, which needs the analyzer's `moved_reads` fact for the receiver, which is not a node of its own in a flat access chain), and the rest destroyed when native does (`drop 8` before `begun` in `receivers.foreign.fa`: at the statement, though a field moved out by `let moved = holder.resource` leaves the rest to the scope's end: check native's rule first). Programs: `design/reviews/repros/js-detached-arguments/review-1/receivers.foreign.fa`, `design/reviews/repros/js-detached-arguments/review-1/field-receiver-wrong-destroy.foreign.fa`. The same for a field receiver that is not move-only of an owner holding a resource (`start holder.inner.show()`, `start hold("Te", 2).inner.show()` with `Holder = { inner: Person, resource: Resource }`): Bun never destroys the owner, natively `drop 1` and `drop 2` at the statements (found by the review of js-detached-leftovers; `design/reviews/repros/js-detached-leftovers/review-1/field-receiver-owner.foreign.fa`).

[Detached calls and argument lifetime](../todo.md#Detached%20calls%20and%20argument%20lifetime)
