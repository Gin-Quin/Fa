---
status: done
priority: P2
milestone: alpha
area: CLI
tags: [cli, level-2, modules, tests, configuration]
ids: []
depends-on: ["[[Resolve declarations across Fa files]]", "[[Initialize module values in dependency order]]", "[[Resolve namespace members and aliases]]"]
---

# Run packages, scripts and tests

## Acceptance

Select an application entry and support arguments and exit status. Check package configuration and test discovery across workspaces. Exercise a test helper in a namespace and a neighbouring module.

## Result

`5c5a367c6` · `54f5bb2a0` · `87c52c1d4` · `78522c29a` · `984047cab` · `bbb7902bd`

[Command tests](../../packages/cli/tests/command.rs) exercise application arguments and status, workspace selection, scripts, local dependencies, test discovery and namespace helpers. [Configuration checks](../../packages/driver/tests/configuration.rs) preserve omitted settings even when a typed object passes through another file, a helper, a spread or a pattern. [Test entries](../../packages/driver/tests/tests.rs) start with fresh state and see no runner arguments.

The current target is Bun. [Dependency paths](../../documentation/architecture/dependencies.md#sibling-packages) resolve local libraries under the same workspace.
