---
status: backlog
priority: Non classée
area: JavaScript
tags:
  - javascript
  - collections
  - patterns
  - types
ids:
- WP11
---

# Distinguish object rest from empty array patterns on JavaScript

**JavaScript object rest without named fields.** `let { ...all } = { x = 1 }; console.log(all.x)` fails on Bun because `generate/patterns.rs` decides array versus object from `elements.iter().all(...)`, which is true for an empty element list. Select from the analyzed rest/source type instead; keep `[...all]` as an array slice. Native prints `1`.

[3. Completeness](../todo.md#3.%20Completeness)
