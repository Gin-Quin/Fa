---
status: backlog
priority: Non classée
milestone: alpha
area: Analyzer
tags:
  - checks
  - analyzer
  - calls
  - diagnostics
---

# Avoid stack overflow in long analysis chains

**2000 functions analyzed on demand one from the other overflow the analysis thread's stack.** `generate-large.py parser 2000` (`design/reviews/repros/variadic-module-effects/review-2/generate-large.py`): "thread 'fa-analysis' has overflowed its stack", abort, on the base and the head.

Recheck the earlier `stack-overflow-chain-1500` report alongside the 2,000-function case. Include the undocumented compile-time depth limit in the audit and distinguish it from a host stack overflow.

Also check a chain of record functions. Each `ShapeN` has an integer field `number` and a function `step` whose only parameter has type `ShapeNPlusOne`. The function returns its parameter's `number`. The last shape has only the field. There is no recursive call or cyclic field. On the debug compiler at `723e1a46f`, 2,200 associated functions pass but 2,300 exhaust the analysis thread. Preparing function signatures in a separate call can make the shorter chain fail as well.

Include these acyclic demands when changing [forward references](Resolve%20forward%20function%20references%20in%20object%20field%20defaults.md) and [recursive member checking](Check%20member%20bodies%20against%20complete%20recursive%20types.md). Check both declaration orders and retain a genuine inference cycle as a diagnostic control. Checking one function must not retain an entire analysis call for each remaining function.

Test overlapping demands too. Declare 2,200 optional record fields in a chain, leaf first, ending in a string. Then declare 4,770 function-type aliases, each taking the next type and returning an integer. The final type has an identity function taking and returning the outermost record. Standalone and both package checks pass on `723e1a46f`. Preserve that depth when querying owned data. Repeat with a task leaf and check each chain independently.
