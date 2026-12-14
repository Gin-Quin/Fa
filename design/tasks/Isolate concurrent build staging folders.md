---
status: backlog
priority: Non classée
milestone: alpha
area: CLI
tags:
  - concurrency
  - tooling
  - cli
ids:
- W2
---

# Isolate concurrent build staging folders

Concurrent builds share `<output>.partial`. Give each build its own staging directory.

Cover this finding with a CLI test. See the [tooling audit](../reviews/tooling-2026-11-17.md#findings-in-detail), W2.

Verified on `1a904fba1` with a fresh `fa new package hello`. In its folder run four concurrent `fa build --target=bun` commands, four times. In one run 4 of 16 default builds failed, 4 of 16 with `FA_PIPELINE=0` and 5 of 16 with `FA_PIPELINE=1`. With `--minify=false` the old pipeline still failed 7 of 16 times. All 32 default and explicit new-pipeline builds without minification succeeded.

Private staging has to cover the full build, including [minification](../../packages/cli/src/build.rs). The [streaming path](../../packages/cli/src/streaming.rs) already includes a process identifier in the staging path, yet the two pipelines share temporary names such as `build/bun/main.min.js`. An isolated build with minification deletes a pre-existing control file at that path. The old pipeline also discards a control file under `build/bun.partial` even without minification.

Use unique scratch space per invocation. Clean up only the build's own scratch on success and failure. Test both pipelines with minification enabled and disabled, concurrent writers, preservation of unrelated files, and execution of the resulting program.
