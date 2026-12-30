---
status: backlog
priority: P3
milestone: beta
area: Compiler
tags: [compiler, metaprogramming, library, incremental, blood]
ids: []
depends-on:
  - "[[Evaluate code at compile time]]"
  - "[[Read and write JSON]]"
---

# Let libraries generate code for a type

[JSON](../derived-code.md) already gets ordinary Fa functions written for the shape of a type. Let the author of another library express such a derivation in Fa without adding a compiler operation for every library.

## Acceptance

- Use the existing [compile-time facilities](../../documentation/advanced/metaprogramming.md) to prototype a generator for command-line options. Show a record with defaults and optional fields, and a diagnostic for an unsupported field. Document any missing general operation before extending the language.
- Specify name resolution, access to private data, recursive types and the limits on generated work. Check generated declarations for types, effects and ownership through the ordinary pipeline. Point a failure back to the requested derivation and the offending field.
- Exercise a second library, such as a client and router derived from a shared HTTP description. Show which parts of the existing JSON implementation could use the same mechanism.
- Compare generated results across all three engines for target-independent examples. Edit a field and the generator separately and compare incremental builds with clean builds.

[Blood · Generating code with @derive](https://github.com/anomalyco/blood/blob/dev/README.md)
