---
status: backlog
priority: Non classée
milestone: beta
area: Tasks
tags:
  - types
  - checks
  - concurrency
  - tasks
---

# Resolve default object field names in FN020

**`FN020` refuses a default whose object literal has a field named like the parameter.**
`async function either = (value: Resource | Integer = Resource { value = 9 })`: "the default value uses `value`, a later parameter", though `value` there is the field's name. The check of the default should skip the field names of an object literal. Program: `design/reviews/repros/native-detached-arguments/default-field-name.foreign.fa`.
