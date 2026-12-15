---
status: backlog
priority: Non classée
milestone: beta
area: Generics
tags: [generics, modules, types, checks]
---

# Resolve generic types re-exported by namespace use

From a library file `Dummy.fa`, [export a namespace](../../documentation/architecture/modules.md) containing `use Alias = local.Box`. Declare `type Box<T> = { x: T }` inside `namespace local`. Check `library.Dummy.Alias<Integer> { x = 1 }` from an application. Repeat with a type in a sibling file. A direct namespace member must retain the target's ordered parameters. At `ed4fae1fc` a re-export of a generic record gives `AN001` even with a valid argument.

Check ordinary arguments, bounds and wrong arity. If a method copies an array of the owner's parameter type, applying a task argument must preserve the [copy refusal](Retain%20generic%20owner%20parameters%20in%20imported%20copy%20checks.md). This case requires no [generic type nested in a record](Resolve%20generic%20applications%20of%20types%20nested%20in%20records.md).
