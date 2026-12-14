---
status: backlog
priority: Non classée
milestone: alpha
area: Reactivity
tags:
  - native
  - reactivity
---

# Initialize native held watches only once

See `design/reviews/repros/native-element-subscription-stop/review-1/`.

Native creates the library module's held blocks twice.
