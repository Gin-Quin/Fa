---
status: todo
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, printing]
ids: []
---

# Compare and print every value natively

Compare and print records, tuples, tagged members and unions with one [type function](../native-code.md#type-functions) per operation and type.

## Scope

- Equality across two types, by [shared kinds](../intermediate-representation.md#25-values) and by field names
- The text of every aggregate, with quoted strings inside
- Failed assertions and an error that leaves the program
- The steps through a [shared field](../../conformance/ir/level-1/shared-fields.ir)
