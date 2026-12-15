---
status: todo
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, generics, types, references, iteration, javascript, native]
---

# Recheck declarations and bindings in specialized key loops

When checking a [concrete key](../../documentation/types/fields.md#implementation-details), the bindings visible on entry must agree with the facts used to check and emit its body. A summary leaves declarations in the lexical scope. Erasing only their types and calls lets ordinary declarations conflict with themselves and makes hoisted ones appear complete despite missing body facts. Reopen local declarations for each real instance. Preserve enclosing visibility, stable symbol identity, captures, shadowing, and per-instance snapshots.

The [valid local function](../reviews/repros/alpha-keys/local.fa) passes `fa check` at `1a904fba1` but the JavaScript generator lacks call metadata (`AN001`) and native lowering sees an unset type. It should print 1 and 12. The [wrong type](../reviews/repros/alpha-keys/local-type.fa) also passes the standalone check. It should report `TF011` with `E-TYPE-1` as it does in a closure or directly in the loop. Moving a worker or pool creation into a called local function also loses the wasm diagnostic even when quiet checking leaves the diagnostic key available.

Analyze the nested function body for the concrete key even if a prior summary visited its declaration. Supply its types, resolved calls and diagnostics for the actual instance. Check repeated and different keys, called and uncalled functions, recursive bindings, imports and empty applications against the [key loop rules](../../documentation/types/fields.md#implementation-details).

The same omission affects [a type default](../reviews/repros/alpha-keys/type-in-loop.fa) and [a namespace member](../reviews/repros/alpha-keys/namespace-in-loop.fa). The standalone checker accepts a string where an integer is required. The type example prints 1 and then x on Bun. Outside the loop both cases give `E-TYPE-1`. The [valid default](../reviews/repros/alpha-keys/type-valid.fa) prints 1 and 12 on Bun but native lowering sees an unset type.

Check every hoisted declaration under the actual key, including functions, types and namespaces. A wrong type in a concrete instance must give `TF011` with its cause, key and caller. Empty instances must stay quiet. [Namespace generation](Initialize%20namespace%20values%20on%20JavaScript.md) also fails outside key loops and has its own action.

[An ordinary loop](../reviews/repros/alpha-keys/iteration.fa) inside a key loop gives `TF011` with `E-DECL-2` at the only declaration of `number` in a standalone check at `1a904fba1`. Replacing `for` with `for parallel` gives the same self-conflict on native. Both work outside a key loop.

Resolve bindings independently for each [key specialization](../../documentation/types/fields.md#implementation-details). Preserve detection of genuine duplicate declarations. Check captured iterations, several keys and both ordinary and parallel iteration. The ordinary example should print 1, 1 and 2.

On the same base [range iteration](../reviews/repros/alpha-keys/range.fa), [while let](../reviews/repros/alpha-keys/while.fa), [a pattern](../reviews/repros/alpha-keys/when.fa) and [tuple destructuring](../reviews/repros/alpha-keys/destructure.fa) all conflict with their own bindings. A single [reference alias](../reviews/repros/alpha-keys/use.fa) gives `REF003` for redeclaring a live alias. The direct controls all pass. Preserve genuine redeclaration and alias conflicts. For each instance print the key's value 1 first, then 0 and 1 for the range, 4 and 5 for the tuple and 1 for each of the others.
