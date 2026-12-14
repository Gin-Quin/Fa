---
status: backlog
priority: Non classée
milestone: beta
area: Closures
tags:
  - native
  - codegen
  - checks
  - closures
  - recursion
---

# Lower recursive started blocks in native local functions

**Natively, a started block inside a local function calling that function is refused (minor, pre-existing; same review).**
`async function down` capturing `text`, `start do { await down(depth - 1) }` inside it: Bun `321rr`; native: "a function reading a local of the function around it (a closure) is not supported by the native backend yet" (`named_local_functions` leaves out the function around the block). `review-1/started-recursive.fa`.
