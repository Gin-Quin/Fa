---
status: backlog
priority: Non classée
milestone: beta
area: CLI
tags:
  - tests
  - tooling
  - cli
  - native
  - webassembly
ids:
- WP13
- WP4
---

# Test the command and project shape matrix

Test `check`, `build`, `run`, `test`, `develop` and `preview` on every target that supports them for standalone files, packages and workspaces. Make intentional target refusals explicit.

- Check native and WebAssembly workspace package lookup by name. Cover sibling, Git and remote dependencies on native, WebAssembly and web.
- Exercise per-unit packages and whole builds in the native and WebAssembly test harnesses, including `build.link` and `libraryPaths`.
- Include standalone tests, watch mode and whole-workspace development and preview.

Run the eleven groups of native and WebAssembly combinations in the [tooling audit](../reviews/tooling-2026-11-17.md#native-and-wasm-combinations-a-run-with-llvm-must-verify) with `fa-native`. Cover each finding with a CLI test.

Also check the target in the diagnostic of an LLVM-disabled development build. On `ba0902c60`, `fa test --target=wasm` on a package exits 1 with the right setup guidance but names `native`. Compare `test`, `build` and `run` for both targets. Preserve the refusal and the setup instructions.
