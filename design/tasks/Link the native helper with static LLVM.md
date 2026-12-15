---
status: done
priority: P1
milestone: alpha
area: Distribution
tags:
  - native
  - distribution
  - tooling
  - tests
---

# Link the native helper with static LLVM

On Linux x86-64 at `1a904fba1`, with LLVM 18 and its system link dependencies available, `FA_LLVM_LINK=static cargo build -p fa --release` fails linking `fa-native`. The unresolved ORC JIT functions include `LLVMOrcCreateLLJIT` and `LLVMOrcLLJITLookup`. The [build script](../../packages/codegen-llvm/build.rs) requests the execution engine but omits the ORC JIT component.

Verify the [distribution decision](../decisions.md#compiler-distribution) with a static build. Neither binary may load a shared LLVM library. Check a native JIT run, linked native executable and WebAssembly build. Preserve dynamic developer builds and the LLVM-free CLI.

[Static archives can still enter the public command](Keep%20LLVM%20out%20of%20the%20public%20command.md) even when the helper links and both commands start. Check that independence separately before packaging.
