---
status: backlog
priority: P2
milestone: alpha
area: Library
tags: [library, requirements, effects, files, network, time, blood]
ids: []
depends-on:
  - "[[Check required and provided values]]"
  - "[[Read files and use the network]]"
---

# Require services for files, HTTP and time

A caller of [File.readText](../../packages/std/library/fs/File.fa) sees the possible errors. It cannot tell from the signature that the call reads the host disk. Express access to the machine through [requirements](../../documentation/advanced/requirements.md) so the same function can run with a different provider in a test.

## Acceptance

- Define separate services for files, HTTP requests, listening for requests, and time. Show how an application supplies the live implementations at its entry. Document how existing callers migrate and which services each target offers.
- Keep the [platform calls](../platform.md) behind the live providers. Preserve typed errors, cancellation, blocking restrictions and the distinction between reading the clock and waiting for a duration.
- Check a missing provider through a helper in another module. Check that a nested replacement is used by a started task and that leaving its scope restores the outer service. Respect the lifetime rules for stored callbacks and detached tasks.
- Run a small program with live services on Bun and native and with test providers that record every call. Check that a page still cannot open a listening socket. Describe the limits of these declarations for foreign code.

[Blood · Services and providers](https://github.com/anomalyco/blood/blob/dev/docs/guide/effects.md)
