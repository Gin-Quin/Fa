---
status: done
priority: P1
milestone: alpha
area: Distribution
tags: [distribution, native, tooling, tests]
depends-on: ["[[Link the native helper with static LLVM]]"]
---

# Keep LLVM out of the public command

The [distribution decision](../decisions.md#compiler-distribution) requires the same release build to produce a public command independent of LLVM and a private helper with LLVM linked statically. At `8405775c7`, build with `FA_LLVM_LINK=static cargo build -p fa --release --bin fa`. In unstripped `fa`, `nm -C` finds 4,997 LLVM text symbols even though no shared LLVM appears in `ldd`. Standalone `version` and `check` still work. Archive members providing the CLI's shared types and utilities can pull in LLVM objects with process initializers before unused sections are discarded.

Keep the CLI driver and its types usable without referencing the implementation crate. Preserve the existing package build, both commands, backend registration, cache invalidation and diagnostics. Check symbols as well as dynamic dependencies on the same pair of unstripped executables before packaging. Require live LLVM and JIT evidence in the helper. Exercise native execution, JS, preview, test isolation and both dynamic and LLVM-free developer builds.
