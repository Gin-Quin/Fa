---
status: todo
priority: Non classée
milestone: alpha
area: Distribution
tags:
  - tooling
  - native
  - distribution
---

# Resolve bundled tools relative to the installation

Resolve bundled tools relative to the installation. Keep the existing helper lookup for development builds. Test that `fa version` and `fa check` work without the helper and that LLVM targets find the packaged `fa-native` outside the `PATH`.

[Distribution decision for the first public alpha](../decisions.md#compiler-distribution)

On Linux x86-64 at `1a904fba1` with only the installation's `bin` on the user path, commands that need the bundled Bun fail with `CLI005` and native compilation cannot find `libexec/fa-native` (`CLI009`). With a statically linked helper alongside `fa` as a control, the JIT runs. Native linking, freestanding linking and WebAssembly still use the build machine's LLVM prefix. Placing the same tools under that prefix in an isolated host makes all three builds pass.

Exercise the archive after moving it. Keep the public command usable alone. Cover helper lookup and the toolchain used by development, minification, tests, native libraries and executables.

The public command and helper must agree on the installation, even when `libexec` is a link to a sibling directory in the same tree. A directory with unrelated programs beside a developer's `bin` is insufficient evidence of an installation. In a real bundle, one missing private tool must not send commands to unrelated programs on the user path. When private Bun is missing, diagnose the missing runtime for WebAssembly run, test and preview, including the supported explicit override. Keep the existing preview diagnostic code.

Test the actual linker selected by the C driver. On Linux a directory name containing a colon can be interpreted as several search paths by GCC. A different linker can run even when the expected private file exists and the program prints the correct answer. Verify which tool ran, including after relocation and when building libraries.

Use the real layout for both executables. For this archive, either private entry point (`fa-native` or `bun`) identifies the installation alongside `bin/fa` even if the other tool is absent. Distinguish a missing WebAssembly loader from a missing runtime, and keep explicit runtime selection available.

On `b01e0a700` in the clean host a sibling link to the tools directory loses all three linkers. Removing just Bun gives three misleading runtime diagnostics. Both developer commands fail with an unrelated `libexec`. Test with a competing compiler prefix as well as a competing user path, and check the private linker's actual invocation for every hosted link mode.

Keep directory identity when `libexec/fa-native` points to a versioned executable in that same private directory. On `49fa3fc15` this still runs the public command but loses private LLVM tools for hosted, freestanding and WebAssembly linking. This happens with an ordinary tools directory and with a linked sibling. If the build prefix happens to exist, the WebAssembly run may succeed using an unrelated Node. Check which runtime and linker run.

Recognizing the private directory is insufficient on its own. In a developer prefix, link `libexec` to `bin`, keep only the public command there, and provide both tools separately on the user path. On `dbfa5a31d` both runs fail with `CLI005` and `CLI009`. Linking to another unrelated directory or using `49fa3fc15` succeeds. Test the presence of the installation entries consistently even when directory names alias one another.

Use the same evidence in both processes. On `dbfa5a31d`, a linked `bin` directory or a versioned target of `bin/fa` sends the public preview to a different runtime from the helper. Conversely a developer pair in `debug` with `libexec` pointing there and no public entry loses the developer runtime. Test all three and the valid shared-directory layout, where both public and private entries exist. Identify the running executable by resolving the entries in the common tree, independently of the tool requested.
