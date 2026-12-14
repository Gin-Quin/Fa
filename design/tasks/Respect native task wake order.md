---
status: backlog
priority: Non classée
area: Tasks
tags:
  - native
  - concurrency
  - javascript
  - tasks
---

# Respect native task wake order

**The awaiter of a task that ends runs before a task woken earlier, natively.**
`quick` sends a value to a channel a reader waits on, then ends: Bun runs the reader first (`first received 1`, then `awaiter after quick`); natively the trampoline resumes the awaiter first (`design/reviews/repros/native-cancel-order/review-1/order.fa`, first half). With a lender listed, the awaiter is queued and the order is Bun's.

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)
