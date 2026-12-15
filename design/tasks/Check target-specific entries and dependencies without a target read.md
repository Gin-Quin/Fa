---
status: todo
priority: P1
milestone: alpha
area: CLI
tags: [cli, checks, modules, dependencies, native]
---

# Check target-specific entries and dependencies without a target read

For a package with `targets = ["bun", "native"]`, set `overrides = { native = { entry = "application/other.fa" } }`. Put `export function = (count: Integer) => console.log(count)` in that file and use an ordinary no-argument entry printing 1 for Bun. On `1a904fba1` both pipelines accept the package. Changing the Bun entry to also print `std.build.target` makes both report `MOD015` for native.

Independently, have the default entry print a value exported from a local dependency supporting only Bun. Without the target read, the same check succeeds. With it, both pipelines report `DEP009` for native. A dependency supporting only native already gives the expected error on Bun.

Validate the [merged configuration](../../documentation/architecture/configuration.md) for every selected target. A change to the entry or to dependency availability matters even when no source reads the target. Preserve reuse when checks genuinely have the same inputs. Cover valid and invalid overrides, target order, workspace settings and diagnostics in both pipelines.
