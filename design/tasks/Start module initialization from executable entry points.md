---
status: blocked
priority: P1
milestone: alpha
area: Modules
tags: [modules, effects, javascript, native, tests]
depends-on: ["[[Separate application and test initialization]]"]
---

# Start module initialization from executable entry points

Build the [entry](../reviews/repros/alpha-drops/entry-reads/application/main.fa) from its [package](../reviews/repros/alpha-drops/entry-reads/package.fa). Only an uncalled function uses the computed value. Expect just `unused`. On `a5756760d` both analysis modes accept it. Bun, Node, web and native O0 and O3 print `initialize` then `unused`. An extra function between the two has the same result. Move all declarations into `play.foreign.fa` and export a call to `play()` from `main.fa`. Only `unused` prints. Calling the reader of the value must initialize it once in either arrangement.

Start from the [specified uses](../../documentation/architecture/modules.md#module-level-values-and-initialization) for each kind of program. Keep top-level effects, applicable test bodies, watches and indirect calls. Unused declarations still need checking, including initializer cycles. Verify with [implicit calls](Initialize%20module%20values%20used%20by%20implicit%20destructors.md) before landing. In particular a dead function must neither activate a factory nor supply the only apparent read made by a live destructor.
