# Compiler architecture

The decisions that every crate of the Fa toolchain follows. The language itself is specified in `documentation/`; the implementation briefs derived from it are in `design/archive/implementation/`.

## Pipeline

```
source ──tokenize──▶ tokens ──parse──▶ TypedSyntaxTree ──analyze──▶ Analysis ──┬─▶ JavaScript (fa-codegen-js)
                                                                               └─▶ LLVM IR ─▶ native / wasm (fa-codegen-llvm)
```

Exactly three passes over the source of a file: tokenizing, parsing, analyzing. Analyzing resolves names, infers types, infers and checks effects, tracks narrowing and reference validity, and emits every diagnostic, **in one walk**. The backends then each walk the analyzed tree once.

## Crates

| Crate | Path | Role |
| --- | --- | --- |
| `fa-parser` | `packages/parser` | tokenizer, parser, `TypedSyntaxTree`, parse diagnostics |
| `fa-analyzer` | `packages/analyzer` | the single-pass checker: names, types, effects, flow facts, diagnostics |
| `fa-interpreter` | `packages/interpreter` | the compile-time interpreter: values, the lowered code the analyzer gives it, evaluation with limits (`static`, `@` calls, configuration files) |
| `fa-codebase-parser` | `packages/codebase-parser` | file system modules: the module graph of a standalone file, a package or a workspace |
| `fa-codegen-js` | `packages/codegen-js` | Fa → JavaScript (ES2022 modules) plus a small runtime, and `.d.ts` declarations so that JavaScript and TypeScript code can import Fa modules |
| `fa-native-api` | `packages/native-api` | shared targets, options, compiled programs and host tool lookup using only the standard library |
| `fa-codegen-llvm` | `packages/codegen-llvm` | Fa → LLVM IR → native executables and WebAssembly |
| `fa` | `packages/cli` | the `fa` command (`check`, `build`, `run`, `test`, …) |
| `fa-language-server` | `packages/language-server` | the LSP server (tower-lsp) |

No crate depends on a backend except `fa` and the benchmarks. The analyzer does not depend on `tower-lsp`: diagnostics have their own type, converted to LSP types in the language server.

`fa` delegates operations that need LLVM to `fa-native`, which also hosts the native JIT. Both binaries use the [same driver](../packages/cli/src/native.rs). Only [the helper](../packages/cli/src/native_main.rs) references `fa-codegen-llvm` in production and registers the backend. The [distribution decision](decisions.md#compiler-distribution) keeps this helper private. Both executables use [the same lookup](../packages/native-api/src/host.rs) for tools under `libexec`, relative to the running executable.

## Data model

- `TypedSyntaxTree` keeps nodes in a `Vec<Node>` addressed by index, with a parallel `Vec<SourceSpan>`. The analyzer never rewrites nodes.
- The analysis stores its results in **side tables indexed by node index**, allocated once with the node count:
  - `types: Vec<TypeId>`: the type of every expression node (`TypeId::NONE` for nodes without one),
  - `resolutions`: the symbol each identifier node designates,
  - instantiations of generic calls (the type arguments chosen at each call node), used by the LLVM backend to monomorphize,
  - per-function facts: inferred effects, purity, escaping parameters.
- Types are **interned** in a `TypeStore`: a `TypeId` is a `u32` index; structurally equal types have the same id, so type equality is an integer comparison. Literal types, ranged integers, unions, function types with effects and reference types (`T in path`) are all variants of the same table.
- Symbols live in a `SymbolTable` (`SymbolId` = `u32`), with their declaration node, kind and type.
- Diagnostics: `{ severity, code, message, span, related: Vec<(span, message)> }`. Messages follow the documentation's rule: written to be acted upon.

## The single analysis walk

- **Bidirectional checking**: `check(node, expected: Option<TypeId>) -> TypeId`. The expected type flows down (object literals, lambdas, number literals adapt to it), the inferred type flows up.
- **Hoisting without a pre-pass over bodies**: entering a block scans its statements, never their bodies, for the hoisted declarations (`syntax::block_declarations` of the analyzer) and declares them as *pending*; the first lookup of a pending symbol analyzes its declaration on demand (memoized), and a lookup of a symbol being analyzed reports a cycle. So every declaration is analyzed exactly once, in the order needed.
- **Flow facts in the same walk**: narrowing, exact literals and ranges, and the validity of references are a *flow state* carried along the walk. Branches fork it and join it; loops re-run the flow transfer of their body until the state stops changing (only the flow transfer, not the type inference, which is memoized per node).
- **Effects**: a function with a single-expression body gets its effects inferred while its body is analyzed; a block body is checked against its declared effects. Calls add the callee's effects (renamed to the arguments) to the current function.
- **Multi-file**: each file is parsed independently (in parallel); the analyzer resolves names across files through the module graph and analyzes another module's declaration on demand, the same way as hoisted symbols.
- The language server re-runs the parse and the analysis of the changed file and of its dependents; everything is designed so a full re-analysis of a file is fast (no global passes).

## Performance principles (user requirements, 2026-11-02)

- **Fast on big projects, using every core**: parsing, analysis and code generation run in parallel with Rayon. Files are parsed in parallel; modules are analyzed in parallel by dependency layers (a module once the interfaces it reads are known); each backend generates modules in parallel (one JavaScript module per Fa file; LLVM modules per file or per group, then linked).
- **Memory independent of the project size**: the toolchain streams. It keeps the interfaces of analyzed modules (exported signatures, types, summaries) and the module being processed, and drops a module's tree and side tables once its code is generated; outputs are written as they are produced, never accumulated. Only the language server keeps the open files. Checking validity (`fa check`, `fa format --check`, the language server) stays under 512 MB whatever the project.
- **Minimal output (user requirement, 2026-11-03)**: a Fa value is never bigger, and an operation never costs more, than what a C programmer would write by hand with the same type information. The strict typing exists to generate *less*: exact types give unboxed, tag-free layouts (`T?` of a pointer is a nullable pointer, a narrowed union has no tag check, a field stores its proven range's width), value semantics and the alias rule remove copies and reloads, ownership allows arenas and bulk frees, and code specialized on the exact type replaces generic runtime paths. Every benchmark where Fa executes more instructions or uses more memory than the reference (Rust, Goose) is a bug to explain and fix.
- **Code quality**: as few passes and loops as possible (one analysis walk, one generation walk), little mutation of data (side tables written once per node, interned immutable types), no copies of trees.

## Backends

- Both backends walk the analyzed tree directly; there is no shared intermediate representation at first. Desugarings that both need (for example the lowering of `when` patterns) live in small helpers of `fa-analyzer` so they are written once.
- **JavaScript**: generics are erased; integers are numbers with overflow checks against `2^53 − 1` (64-bit and wider types are `BigInt`s), as the documentation says. The runtime is a tree-shakeable ES module, inlined only for what a program uses. Output must be readable and not surprise a JavaScript developer.
- The **[LLVM backend](compilation-with-llvm.md)** monomorphizes generics from the instantiation side table. It uses `*.with.overflow` intrinsics only where the analyzer could not rule out integer overflow. Separate units share string operations through the runtime. Synchronous release builds merge equivalent functions before link-time optimization. Keep code friendly to `-Oz`, the runtime small and dead code removable. Omit unwinding tables.

## Testing

- Every crate has unit tests; the toolchain has end-to-end tests: a directory of Fa programs with their expected output (or expected diagnostics), run through `fa check`, Bun, Node, the web sandbox and the native backend, and compared.
- Every ```fa block of the documentation must parse; the ones that are complete programs must also check.

### Tests by component

Run these from the repository root after [setting up the test tools](../README.md#testing-the-compiler). For tests that regenerate expected results, review the diff before committing.

| What changed | Focused check |
| --- | --- |
| Syntax or recovery | `cargo test -p fa-parser` (see the [parser guide](../packages/parser/README.md#tests)) |
| Diagnostics and inferred types | `cargo test -p fa-analyzer --test cases` compares [case annotations](../packages/analyzer/tests/cases.rs) with the analysis. |
| Raw analyzer interfaces, deprecation marks or engine roots | Run `cargo test -p fa-analyzer --test boundary -- --ignored` before landing. [Boundary tests](../packages/analyzer/tests/boundary.rs) detect unmarked access and stale marks. `TRYBUILD=overwrite` replaces expected diagnostics. |
| Formatting | `cargo test -p fa-formatter --test corpus -- --nocapture` checks tree preservation, idempotence and comments. |
| JavaScript output | `cargo test -p fa-codegen-js --test main golden::` compares generated code with snapshots. `FA_UPDATE_GOLDEN=1` rewrites them. |
| JavaScript runtime | `bun test packages/codegen-js/runtime` and `cargo test -p fa-codegen-js --test main helpers_run_alone::` |
| Packages and workspaces | `cargo test -p fa --test packages` covers multi-file programs. `cargo test -p fa --test workspaces` exercises offline dependency resolution, hot reload and watch mode with Git and Bun. |
| Native execution | `cargo test -p fa --test jit` compares JIT and linked execution. `FA_JIT_TRACE=1` reports the path taken by `fa run` or `fa test` with `--target=native`. |
| C library exports | `cargo test -p fa --test c_library` and `cargo test -p fa-codegen-llvm --test main c_library::` cover API diagnostics, headers, linking and loading. |
| LLVM code generation | `cargo test -p fa-codegen-llvm --test main --test programs --test both_levels` includes [annotated programs](../packages/codegen-llvm/tests/programs.rs) and selected regressions at O0 and O3 with leak checks. Use `FA_PROGRAMS` to filter program paths. |
| Reproductions cited in the [task notes](tasks/) | `cargo test -p fa --test cited_reproductions` checks that cited programs pass `fa check` or report the code declared in their first line with `-- refused: <code>`. |

Additional checks outside the regular suite depend on the change.

- For changes intended to preserve LLVM IR, run [`scripts/ir-oracle.sh`](../scripts/ir-oracle.sh) with a different empty output directory on each revision. Run `scripts/ir-oracle.sh --compare <before> <after>` to locate the first differing function per file.
- For new or edited fixtures that call `sleep`, run [`scripts/stall-fixtures.sh 1% 10 <filter>`](../scripts/stall-fixtures.sh) to detect output that depends on timing. Set `FA_STALL_TARGET=native` for native execution.
- For C runtime or native cleanup changes, run [`scripts/valgrind-fixtures.sh [-O0|-O3] [filter]`](../scripts/valgrind-fixtures.sh) on affected fixtures. The script enables leak checks so Valgrind sees individual allocations. Inspect the verdicts under `target/tmp/valgrind-fixtures/` for programs that did not build.

### JavaScript program tests

`cargo test -p fa --test programs` exercises the CLI fixtures, runnable analyzer cases and LLVM async fixtures. Bun uses `fa run`; Node and web build into isolated temporary directories and execute `main.js`. Cargo builds `fa` once. All three targets share annotation parsing, stdout/exit/stderr comparisons, argument forwarding, `FA_PROGRAMS` filtering and `FA_VERBOSE` logging. Three bounded workers run across all targets; simultaneous executions of the same filesystem fixture are serialized because some write fixed external paths; builds and runs have process-group timeouts, and Linux monitors each child's resident memory (512 MiB).

The web runner (`packages/cli/tests/programs/web-runner.mjs`) uses `node:vm` ES modules, including for Web Workers. Its contexts expose web globals only; imports resolve only inside the build directory. Node/Bun imports fail. Message ports, worker handles and timers expose web interfaces, and cloned messages get the receiving realm's prototypes. This tests accidental server API use; it is not a security boundary for hostile JavaScript or a browser conformance test.

The emitted runtime's `faRun`/`faRunAsync` pass the result or error status to `faExit`. On web `faExit` does nothing, so the runner inserts a private module import that observes its argument, leaving its body and the program's status decisions intact. It forwards `console.log` to stdout and `console.error` to stderr. A synchronous main proven unable to fail and returning void is called directly and finishes naturally with status 0. A JavaScript exception fails the process. Web arguments remain the compiler's empty list; the runner does not inject command-line arguments into the context.

Documented target restrictions must fail at build time with their diagnostic (`AN004` for absent standard primitives, `FFI008` for C calls, `CONC001` for parallel execution, `CONC010` for unsupported blocking, `E-NUM-19` for JavaScript integer limits). Other Node/web build or execution failures belong in `packages/cli/tests/expected-skips/<target>.txt`, one path relative to `packages/` and one reason per line. Every entry runs: an unlisted failure, a listed success or an entry no longer exercised fails the suite. `FA_UPDATE_SKIPS=1` refreshes the lists only on unfiltered runs; review every addition. Annotation skips use the actual target name. Bun's pre-existing pending cases stay separate from the Node/web ratchets.

### Generated programs

The regular suite samples deterministic combinations. For full coverage of feasible pairs, install Bun and Node.js and enable LLVM before running the relevant matrix.

```bash
FA_REFERENCE_MATRIX_FULL=1 cargo test -p fa --test programs generated_reference_matrix
FA_CALL_MATRIX_FULL=1 cargo test -p fa --test programs generated_call_matrix
```

- The [reference matrix](../packages/cli/tests/programs/reference_matrix.rs) varies the collection, how a reference is obtained and passed on, the intervening operation, referent representation and read or write access. Both tiers include fixed regressions for joins, escapes and locator handling.
- The [call matrix](../packages/cli/tests/programs/call_matrix.rs) varies the callee, how it is reached, execution mode, parameter and argument. Both tiers include the complete set of generated rejection cases.

Each matrix derives expected diagnostics or output independently of the engines. Accepted programs run on Bun, Node and web, plus native, wasm and native-freestanding when LLVM is enabled. Compile-time checks cover references and synchronous calls. Inspect the generated sources under `target/tmp/reference-matrix/` and `target/tmp/call-matrix/`.

The call matrix rejects new failures, unexpected successes and stale [expected failures](../packages/cli/tests/call-matrix/expected-failures.txt). To refresh the list, add `FA_UPDATE_CALL_MATRIX=1` to the full call command **with LLVM enabled**. The update writes only observed failures, so omitting LLVM drops the native and wasm entries. Review the diff and replace each `unclassified` with the path to its [task note](tasks/).

The [generated string/Bytes differential test](../packages/cli/tests/strings-differential/README.md) runs a fixed seeded quick sample in the regular suite, using three parallel workers. Its independent JavaScript/Python oracle checks compile-time values and all runtime targets (LLVM O0 in the quick tier, O0/O3 in the full tier, with leak checks). Run `FA_STRINGS_DIFFERENTIAL_FULL=1 cargo test -p fa --test programs generated_string_differential -- --nocapture` with LLVM enabled for the full corpus: the required set must pass before any change to string code lands. The lead-deferred field-enumeration classes are explicitly named in `DEFERRED_CASE_CLASSES` and linked to [O34c](tasks/Complete%20static%20type%20field%20enumeration.md); their exclusion is printed, and `FA_STRINGS_DIFFERENTIAL_DEFERRED=1` opts into them. The full tier requires Bun and LLVM and rejects a nonempty `FA_PROGRAMS` filter. Use the quick tier to isolate a generated shard. Failed sources are retained.

## Benchmarks

`benchmarks/` holds the same programs in Fa and in Rust (and TypeScript where useful), and a runner that builds them, checks they print the same output, and reports run time and binary size: Fa native vs Rust `-O`, Fa wasm, Fa JavaScript on Bun.

The [compiler benchmark](../benchmarks/README.md#cross-language-compilation) compares native builds with Rust, C, Go and Zig. The web suite measures checking, JavaScript generation and execution against TypeScript with Bun.

## Scope of the first version

Everything the documentation describes, except `async`/`await`/`start` and tasks. Implemented in this order:

1. Core: numbers with overflow and range checks, booleans, strings and interpolation, declarations, functions, control flow, objects and types, unions and enumerations, `when`, optionals, errors, arrays, `console`, tests and `assert`, a standalone file.
2. Generics, methods, tuples, ranges, destructuring, maps and sets, narrowing, effects checking, reference checking, multi-file modules, requirements.
3. Pools, relations, columnars, growing collections, reactivity, compile-time evaluation (`static`, `@` operations), foreign code, `for parallel` and workers, configuration files, packages and workspaces.
