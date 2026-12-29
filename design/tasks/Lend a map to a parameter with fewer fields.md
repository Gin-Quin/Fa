---
status: backlog
priority: P3
milestone: beta
area: Checker
tags: [checker, level-3, memory]
ids: []
depends-on: ["[[Implement language level 3]]"]
---

# Lend a map to a parameter with fewer fields

```fa
type Hero = { name: String, powers: Array<String> }
type Powered = { powers: Array<String> }
function count = (heroes: Map<Integer, Powered>): Integer => heroes.size
let team: Map<Integer, Hero> = [(7, Hero { name = "Ada", powers = ["code"] })]
console.log(count(team))
console.log(team.size) -- error on the line before: MEM004, which says to write `copy team`
```

The [documentation](../../documentation/advanced/structural-typing.md) says that a map follows the rule of an array: a function that only reads it can receive one whose values have more fields. An array does, without a copy. A map is built again, because the IR only accepts maps with the same key and value types, so its structures need `count(copy team)`. Maps of numbers and strings are copied without a word.

The IR should accept a borrowed map whose values have more fields, as it does for an array. The native code reads the entries with the layout of the stored type.
