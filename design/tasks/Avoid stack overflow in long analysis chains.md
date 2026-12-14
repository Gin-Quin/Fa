---
status: backlog
priority: Non classée
area: Analyzer
tags:
  - checks
  - analyzer
---

# Avoid stack overflow in long analysis chains

**2000 functions analyzed on demand one from the other overflow the analysis thread's stack.** `generate-large.py parser 2000` (`design/reviews/repros/variadic-module-effects/review-2/generate-large.py`): "thread 'fa-analysis' has overflowed its stack", abort, on the base and the head.

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
