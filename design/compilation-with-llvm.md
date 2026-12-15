# Compiling Fa with LLVM

[fa-codegen-llvm](../packages/codegen-llvm/src/lib.rs) emits hosted native programs, freestanding programs and WebAssembly. The public `fa` command delegates operations that require LLVM to the private `fa-native` helper. See the [crate map](compiler-architecture.md#crates), [distribution decision](decisions.md#compiler-distribution) and [remaining packaging work](tasks/Automate%20compiler%20packaging%20and%20installation.md).

Build against LLVM 18 using the [compiler setup](../README.md#testing-the-compiler). `LLVM_SYS_181_PREFIX` selects the installation at build time. A build without it still supports checking and JavaScript. The [original strategy](archive/2026-12-13/compilation-with-llvm.md) records the proposed interfaces, alternatives and milestones.

The command driver uses [fa-native-api](../packages/native-api/src/lib.rs) for shared types and runtime lookup. Even a reference to a utility in the LLVM crate can pull static LLVM initializers into the public command. The [release check](../scripts/test-static-llvm.sh) inspects both executables before stripping. The [backend fingerprint](../packages/codegen-llvm/fingerprint.rs) covers the shared sources, and the emission fingerprint includes the options that select optimization passes.

## Compilation paths

| Path | Entry point | Output |
| --- | --- | --- |
| Whole program | [compile.rs](../packages/codegen-llvm/src/compile.rs) | Lower the analyzed program into one module, link runtime definitions, optimize, emit and link. |
| Per unit | [units.rs](../packages/codegen-llvm/src/units.rs) | Each worker lowers its unit in a private LLVM context. The driver combines units, entry and runtime. |
| In memory | [jit.rs](../packages/codegen-llvm/src/jit.rs) | Load a native object with ORC for eligible runs and tests. The helper hosts the JIT. |
| WebAssembly | [link.rs](../packages/codegen-llvm/src/link.rs) | Link for `wasm32-unknown-unknown` and supply a JavaScript loader for the required host imports. |

The [compile-time interpreter](../packages/interpreter/src/lib.rs) evaluates bounded, explicit inputs during analysis. Generated native code can consume the resulting constants. Running arbitrary native code in the compiler would bypass those limits.

## Units, proofs and caching

The [pipeline](parallel-pipeline.md#33-llvm) groups mutually dependent files into units. A worker consumes resolved interfaces and [whole-program facts](../packages/codegen-llvm/src/facts.rs). The [split-build records](../packages/codegen-llvm/src/split.rs) carry the information needed for linking. The entry object orders initialization, top-level execution and normal teardown.

Monomorphize from the analyzer's chosen type arguments. Record requests for generic instances across units. Assign shared table positions after discovering the requests so a function value has the same interpretation in every object. Use stable keys at unit boundaries. A local type number has meaning only within its store.

A representation proof must cover every relevant writer and observer. For example, a map entry can move only when references and iteration cannot observe it. A field initializer alone gives no invariant about later writes. Invalidate proofs at the affected path and include consulted answers in reuse decisions. See [publishing proofs](decisions.md#publish-proofs-across-compilation-units).

- Development builds can reuse unit and runtime objects. Include sources, interfaces read, target, resolved options and backend identity as applicable. A cache that can hit before lowering needs the backend fingerprint.
- The [whole-module object cache](decisions.md#an-object-cache-for-whole-modules-perfllvm-object-cache-2026-12-01) starts from verified bitcode. A hit skips optimization and emission. Linking still runs. Keep JIT objects and IR dumps out of this cache. See the [separate runtime measurements at -O0](../benchmarks/results/2026-12-13-llvm-runtime.md).
- Prefer full link-time optimization in release builds when it fits the memory budget. Use ThinLTO for larger builds. See [options](../packages/native-api/src/options.rs) and [optimization](../packages/codegen-llvm/src/optimize.rs).

In synchronous release units, [unit emission](../packages/codegen-llvm/src/units.rs) first merges equivalent functions. This lets the backend count the uses of a shared body, including forwarding calls. A short source function can expand into many ownership operations and calls to other units. Keep nontrivial functions with calls out of line when many sites use them. A unit cannot see callers in other units, so exports with many calls of their own get the same treatment. Clear the inline hints LLVM copied onto forwarding calls to these bodies. A second merge after optimization catches definitions that became identical. External names remain callable. The generated entry module, runtime and coroutine pipeline keep their usual inlining decisions.

The runtime always retains its own ThinLTO summary in release builds. Its cache key can omit both the program facts and the subsequent choice between full LTO and ThinLTO for the application. When a persistent cache is available, one of the unit workers can prepare it while the other workers compile the application. This uses the existing memory budget.

For hosted native full LTO, the linker optimizes one program module before partitioning machine code generation. Allow one partition per started MiB of unit bitcode, capped by the job count. Reserve a worker’s memory budget for each additional partition out of the memory left after the full LTO estimate. Size builds use a single partition. See the [IR measurements](../benchmarks/results/2026-12-13-llvm-ir.md).

## Layout and calls

[Values](../packages/codegen-llvm/src/lower/values.rs) pair an LLVM value with its physical representation. Choose widths and alignment for the target. Preserve checked overflow unless the analyzer proves it impossible or the selected mode allows wrapping. Respect that mode when using a range to eliminate a bounds check.

Structural compatibility can require a projection. For a read, select the fields required by the callee. For a write, [reference lowering](../packages/codegen-llvm/src/lower/references.rs) passes the original place when possible. Otherwise retain a view and the original destination. Write changed fields back without losing unrelated fields, including on exceptional exits. A task may need to [keep the view alive](async.md#32-task-representation) beyond the call.

An optional pointer can use a null representation. A union can require a tag, a box or an inline payload. Distinguish borrowing a payload from owning the enclosing box. When a conversion changes layout, preserve which storage owns each initialized field, which writes reach the caller and when the old value can be destroyed.

## Ownership and errors

[Ownership lowering](../packages/codegen-llvm/src/lower/ownership.rs) implements the analyzer's transfer decisions. Track cleanup as expressions create owners. A failed argument releases earlier temporaries. A successful transfer removes the old cleanup. An explicit error result takes the appropriate cleanup edge before reaching its handler. These paths also work without native unwinding.

Use a [caller-owned destination](../packages/codegen-llvm/src/lower/return_destinations.rs) for eligible large fresh results. A local can occupy the result slot only when every successful exit returns that local. Otherwise a different return could overwrite a live owner before its destructor runs. A throwing path cleans up only initialized parts. Coroutine promises have their own ABI.

Immutable constants can use read-only storage. Bound frame allocation by size, lifetime and recursion. A temporary view can share backing storage while it stays valid. For instance, a split string can refer to the original bytes until an escape or mutation requires a copy. A scratch buffer on the stack cannot back a value across suspension.

## Collections and text

Use the general representation when a specialization lacks proof. Packed union arrays require compatible access patterns. Compressed tree edges require a common region and offsets that fit. Stable map chunks protect borrowed entries during growth. Check these assumptions in split builds too. The [pool link design](pool-links.md) specifies a separate contract for explicit links.

[String operations](../documentation/values/strings.md) observe UTF-16 code units for indexing, slicing and ordering. The native runtime stores encoded bytes and can represent lone surrogates with WTF-8. A single cut can split a pair and joining strings can restore one. Keep code-point iteration, byte access and code-unit positions distinct.

[Text lowering](../packages/codegen-llvm/src/lower/text.rs) uses one runtime call for a fresh template containing one decimal integer up to 64 bits and literal text. The digits separate two valid UTF-8 spans. When the enclosing object or tuple has a fresh result slot, the runtime can write directly into the string field. A bare integer still uses scratch storage where its lifetime allows. Direct replacement, frame strings and appends keep their buffer reuse paths.

String comparisons pass the six words of two evaluated strings directly. Equality uses the same operation as table lookups. A whole module can specialize individual comparisons with literals. For inline ASCII strings, the first word often suffices to decide the order. The general comparison handles equal prefixes, external storage and UTF-16 views. A single comparison returns its boolean directly. Chains preserve short-circuit evaluation.

[Copy and drop](../packages/codegen-llvm/src/lower/ownership.rs) share the runtime's storage checks. Only inline bytes and immortal literals copy without materialization. A drop needs just the data word and the tagged capacity. A single indexed code unit is inline or static, so reading it needs no temporary cleanup. The runtime already checks where an array is stored when freeing it. The generated drop helper needs a separate check only before it visits owned elements.

<a id="questions-to-decide"></a>
<a id="q7-the-internal-intrinsic-layer-for-the-standard-library"></a>
<a id="q9-the-native-runtime-and-the-documented-use-of-tokio-and-rayon"></a>

## Runtime and validation

The [platform layer](../packages/codegen-llvm/src/runtime.rs) emits target-specific IR on demand. The [C runtime](../packages/codegen-llvm/runtime/fa_runtime.c) supplies shared operations. Check in its target-specific IR and load reachable definitions through bitcode. Regenerate with [generate.sh](../packages/codegen-llvm/runtime/generate.sh) after C changes. Freestanding builds must avoid unavailable host services. See [async execution](async.md) for coroutine cleanup, timers and I/O.

Earlier plans refer to the [standard library intrinsics](archive/2026-12-13/compilation-with-llvm.md#q7-the-internal-intrinsic-layer-for-the-standard-library) and [runtime alternatives](archive/2026-12-13/compilation-with-llvm.md#q9-the-native-runtime-and-the-documented-use-of-tokio-and-rayon) discussed in the original proposal.

Use the [component checks](compiler-architecture.md#tests-by-component) for annotated programs, both optimization levels, leak checks and IR comparisons. For a new representation cover normal and exceptional exits, moves, copies and a use across units. Run the [string differential suite](../packages/cli/tests/strings-differential/README.md) for string changes.
