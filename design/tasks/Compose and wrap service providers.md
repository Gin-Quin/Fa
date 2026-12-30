---
status: backlog
priority: P3
milestone: beta
area: Library
tags: [library, requirements, effects, tests, blood]
ids: []
depends-on:
  - "[[Check required and provided values]]"
---

# Compose and wrap service providers

A client needs a transport. A logging transport needs the previous transport and a logger. Let a program assemble these once and let a test replace the underlying transport without rewriting the client.

## Acceptance

- Demonstrate a group of providers with shared dependencies, a default chosen at the application entry and two wrappers around one service. Specify the order in which the wrappers see a call.
- Use ordinary [Fa values and scoped providers](../../documentation/advanced/requirements.md#services) wherever they suffice. Record any missing language rule with a minimal example. Account for two service types with the same public shape.
- Report a missing dependency or a cycle with the chain that led to it. Verify that a wrapper delegates to the previous provider without calling itself.
- Construct a shared resource once per scope. Verify cleanup in reverse dependency order on success, failed setup and cancellation. Show that an inner replacement leaves the outer group intact.

[Blood · Services and providers](https://github.com/anomalyco/blood/blob/dev/docs/guide/effects.md)
