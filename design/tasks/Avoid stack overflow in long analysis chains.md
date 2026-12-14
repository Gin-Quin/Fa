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
