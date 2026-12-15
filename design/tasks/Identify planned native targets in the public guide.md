---
status: todo
priority: P2
milestone: alpha
area: Distribution
tags: [documentation, distribution, native, targets]
---

# Identify planned native targets in the public guide

Follow the [package examples](../../documentation/architecture/packages.md#cross-compilation) with the [Linux archive](../decisions.md#compiler-distribution) on `5a3e6fb6c`. In a fresh package, `fa build --target=native` writes `build/native/main`. The two commands under cross-compilation fail with `CLI002`. The result is the same for Linux, Windows and macOS with no suffix, `-x64` or `-arm64`. Both analysis paths report three `E-TYPE-1` errors on the three advertised targets in the package configuration.

Distinguish the alpha commands a reader can use today from the planned cross-compilation syntax. Keep [configuration](../../documentation/architecture/configuration.md), [introduction](../../documentation/getting-started/introduction.md), [installation](../../documentation/getting-started/installation.md) and packages consistent. Preserve the target design and give working local build and configuration examples. This task concerns user instructions only.
