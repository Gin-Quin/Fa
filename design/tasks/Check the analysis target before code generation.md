---
status: todo
priority: P1
milestone: alpha
area: Compilation
tags: [compilation, analyzer, javascript, native, wasm, checks]
depends-on: ["[[Combine edits and target changes during incremental analysis]]"]
---

# Check the analysis target before code generation

On `1a904fba1` a caller of the compiler libraries can request one target and get a program specialized for another. Use a constant branch on `std.build.target` that prints 111 for native and 222 otherwise. Call `Session::set_target("native")`, analyze the file, then pass `Target::Wasm` to [compile](../../packages/codegen-llvm/src/compile.rs). The loader prints 111. In reverse, the native binary prints 222. Both matched combinations behave correctly. With a native program containing worker creation, `compile_program` also emits wasm where fresh wasm analysis gives `CONC010`.

For [generate](../../packages/codegen-js/src/lib.rs), give the Bun, Node and web arms distinct integers. Set the session to each target in turn and request all three via `Options`. Each output follows the session's target, even on a fresh source file with no prior analysis.

Establish one contract for the validity of analyzed inputs. Check the execution identity, including the freestanding distinction, and whether the results are current before emission. Require fresh analysis for a changed target or a controlled rejection, preserving actual source diagnostics. Exercise file, program and separate-unit paths, including a target switch with a previously analyzed program. Matching requests must keep working. Keep the shared rule independent of backend syntax and of particular constructs such as workers. The usual CLI builds set the requested target before analysis.
