---
status: backlog
priority: Non classée
milestone: beta
area: JavaScript
tags:
  - javascript
  - strings
  - generics
ids:
- WP11
---

# Resolve constrained generic items in JSON schemas

JSON schemas also reject constrained generic items (`Item: Integer`) in ordinary Array and InlineArray; resolve the constraint when checking JSON compatibility and lowering its schema (capacity-only generic InlineArray JSON is covered).
