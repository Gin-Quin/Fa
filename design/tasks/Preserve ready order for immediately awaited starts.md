---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Evaluate omitted defaults at start time on JavaScript]]", "[[Handle failing defaults before scheduling a task]]", "[[Schedule starts through plain native function values]]"]
tags: [tasks, concurrency, javascript, native, cancellation]
---

# Preserve ready order for immediately awaited starts

[Await a new task immediately](../reviews/repros/alpha-collection/ready-start.fa) while another task is already ready. The owner prints `entry` and creates a child. The earlier task must print `other` before the child prints `body`. Then the owner prints `continued`. At `70d392588` Bun and Node print `entry, body, other, continued`. Native O0 and O3 print `entry, body, continued, other`. [Binding the child first](../reviews/repros/alpha-collection/ready-named.fa) preserves the expected order on all four builds.

Apply the [execution rules](../async.md#12-execution-rules) to a direct start, a grouped start, a function value and a block. Bind arguments and defaults before the first turn. If the owner cancels itself before awaiting the child, stop at the wait without starting the child body. Include a child that prints before its first yield and a sibling that cancels the owner before the child's first turn. Check errors, retained borrows and owned inputs. A [plain call that never waits](Stop%20cancelled%20JavaScript%20tasks%20at%20the%20wait%20boundary.md) may still return immediately.

Preserve [observer flush points](../../documentation/advanced/reactivity.md#when-the-flush-happens), blocking starts and immediate registration of combinators. Do not treat every task factory as an async body. Compare first dispatch with [waking a task already waiting](Respect%20native%20task%20wake%20order.md).
