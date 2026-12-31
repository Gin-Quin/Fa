---
status: todo
priority: Non classée
milestone: beta
area: Compiler
tags: [compiler, self-hosting, bootstrap, native, tests]
ids: []
depends-on:
  - "[[Read files and use the network]]"
  - "[[Compile native programs from the command line]]"
---

# Self-host the Fa compiler

Write the compiler in Fa and use it to build the next version of itself. Keep [LLVM and ThinLTO](../native-code.md#8-units) throughout the port. The [native runtime](../native-code.md#7-the-runtime) can stay in Rust. Replacing LLVM is a separate project.

## 1. Parse and format Fa source files

- [x] Write a standalone tokenizer in Fa. Read files as [bytes](../../documentation/values/bytes.md) to keep the [Rust tokenizer's](../../packages/parser/src/tokenize.rs) UTF-8 offsets. In `let text = "hé 😁"`, the quoted token spans bytes `11..21`.
- [x] Compare token kinds, spans, comments and diagnostics with Rust on the repository and the documentation examples. Include incomplete input and invalid escapes.
- [x] Port the [parser](../../packages/parser/README.md). Compare syntax trees and error recovery, including truncated and deeply nested inputs.
- [x] Port `fa format` and run it on its own sources and the [formatter corpus](../../packages/formatter/tests/corpus.rs). Check tree preservation, comments and idempotence.

## 2. Check and lower programs

- [x] Load packages, resolve names and port the [checker](../checker.md). Match diagnostic codes, files and positions on the [checker cases](../../packages/checker/tests/cases/).
- [x] Implement the [IR](../intermediate-representation.md), its text format and validator. Round-trip valid fixtures and reject the [invalid ones](../../packages/ir/tests/invalid/).
- [x] Port [lowering](../lowering.md) and ownership analysis. Compare the [expected IR](../../packages/lowering/tests/programs/), including copies, moves and cleanup on every exit.
- [x] Run the [IR programs](../../conformance/ir/) in the Fa interpreter. Use it for [compile-time evaluation](../compile-time.md), including package configuration.

## 3. Build a native compiler

- [x] Generate [LLVM IR](../native-code.md#2-from-the-ir-to-a-program) per file. Run native programs with and without optimization and check for leaks with the checked runtime.
- [x] Give the [driver](../driver.md) a way to run `opt`, `llc` and `cc` with argument lists, collect diagnostics and propagate failures. Test a missing tool and paths containing spaces.
- [x] Make the [standard library](../../packages/std/build.rs) and [runtime archive](../../packages/codegen-native/build.rs) available to each generation. Build a multi-file application from a clean checkout.

## 4. Bootstrap from a known compiler

- [x] Use the current Fa compiler written in Rust as stage 0 and record its revision. Pin the Fa sources, standard library, runtime archive, target, tool versions and build options for the comparison.
- [x] Use stage 0 to build stage 1 from the Fa sources. Use stage 1 to build stage 2, then stage 2 to build stage 3 from the same sources, each with a fresh build directory.
- [x] Compare the stage 2 and 3 executables byte for byte. If they differ, compare the Fa IR, LLVM IR and objects in order to locate the first difference.
- [ ] Automate the bootstrap in CI. Document how to rebuild from the last working compiler when a change breaks the build.

## 5. Switch everyday development to Fa

- [x] Port the [JavaScript generator](../javascript-output.md) and remaining [commands](../driver.md#2-the-command-line). Check Bun and browser output and compare command results with Rust.
- [x] Run the [conformance suite](../../conformance/README.md) with the self-hosted compiler on every applicable engine. Check diagnostics, output, error stream and exit status independently of the bootstrap comparison.
- [ ] Compare [incremental builds](../incremental-compilation.md) with clean builds after edits. Record build time and peak memory for both compilers on the compiler sources.
- [ ] Use the verified stage 2 compiler as the seed for the next build. Rebuild from a clean checkout without calling the Rust implementation of the compiler, then make the self-hosted compiler the default for development.

## Results

See the [journal](../journal.md#a-compiler-written-in-fa) of 2026-12-31. The sources are in [`compiler/`](../../compiler/README.md).

The compiler in Fa is right before it is fast: it takes about 2.4 times as long as the Rust one. On its own sources, on a machine with 8 cores that did little else:

| Compiler | Time | Peak of memory |
| --- | --- | --- |
| Rust, optimized | 83 to 86 s | 1.7 GB |
| Fa, optimized (stages 1 and 2) | 202 to 207 s | 1.8 GB |

A busy machine widens the gap: the same build in Fa took 466 to 556 s beside a test suite.

`scripts/bootstrap.sh --seed` ran from a clean checkout of `7554d87ac`, with a seed written in Fa and neither `cargo` nor `rustc` in its path: stages 2 and 3 are the same file (SHA-256 `be15af599036…`). When the Rust compiler builds stage 1, stage 1 has the size of stage 2, but a few thousand bytes of its 8.2 MB of code differ.

What makes it slower:

- `Facts` copies its tables at each branch of a body. The Rust checker shares them until one changes.
- The intervals are big integers, and each read copies two of them.
- The driver compiles everything again: it has no session and no build in parts.

What remains before it is the default for development:

- Make it faster, first with the three points above.
- Give the driver sessions and builds in parts, then compare incremental and clean builds.
- Let `std.process` tell which signal ended a program. `fa run` can't say yet that a program crashed.
- Look for the few bytes that differ between stages 1 and 2.
- Push the branch `ci/bootstrap`, which builds the compiler with itself on GitHub, and read its first run. A push that changes a workflow needs a token with the `workflow` scope. How to rebuild after a broken change is already [documented](../../compiler/README.md#building-the-compiler-with-itself).
