---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, generics, modules, javascript, native]
---

# Resolve the methods of a generic instance that no code spells

The methods of an instance of a generic type are those of its declaration, whether or not the program spells that instance. Substitution can produce `Token<Integer>` from `Choice<Integer>.Full` without any application of `Token<Integer>` in the file. An unused alias must have no effect on a call, the destructor selected or the values initialized.

Review 2 of [implicit destructors](Initialize%20module%20values%20used%20by%20implicit%20destructors.md) found missing uses. Review 3 found wrong callees and incomplete owners in the attempted repair at `bdea60c47`. Repair the three parts together at [method lookup](../../packages/analyzer/src/check/type_decls.rs). Start with the actual [symbol key](../../packages/analyzer/src/check/modules.rs) of the declaring type. Preserve the written origins of the owner's arguments and the methods selected for its constraints. Carry the corresponding argument origin through a [method result](../../packages/analyzer/src/check/structural.rs).

Run each package with both analysis paths and compare Bun and native. The refusal markers describe today's `fa check`. Update them as the diagnostics change. The [native generic finalizer](Run%20generic%20resource%20finalizers%20once%20per%20instance.md) is separate. Check initialization order even where native omits the final call.

## Resolve the declaring type

The [three-line example](../reviews/repros/alpha-drops/substituted-method.foreign.fa), [basic](../reviews/repros/alpha-drops/generic-instances/basic/) and [record-bare](../reviews/repros/alpha-drops/generic-instances/record-bare/) currently get `E-OBJ-5` on `value.token.get()`. Accept the call and infer `Integer`. Both packages should print `42`, like [record-spelled](../reviews/repros/alpha-drops/generic-instances/record-spelled/).

| Program | Today | Required |
| --- | --- | --- |
| [payload-simple](../reviews/repros/alpha-drops/generic-instances/payload-simple/) | Bun prints `drop undefined` | Print `init` before `Choice.Full { code = 42 }`, then `drop 37`, as in [payload-alias](../reviews/repros/alpha-drops/generic-instances/payload-alias/). |
| [payload-array](../reviews/repros/alpha-drops/generic-instances/payload-array/) | Bun fails reading the array length | Print `init`, the value and `drop 3`. Exit successfully. |
| [payload-owner](../reviews/repros/alpha-drops/generic-instances/payload-owner/) | Only the owner is initialized | Print `init` before `owner`, then the value and `drop 37`. |
| [cycle-param-normal](../reviews/repros/alpha-drops/generic-instances/cycle-param-normal/) | Prints `4` | Report `MOD007` on the exported initializer, as in [cycle-param-alias](../reviews/repros/alpha-drops/generic-instances/cycle-param-alias/). |
| [payload-empty](../reviews/repros/alpha-drops/generic-instances/payload-empty/), [payload-alias-empty](../reviews/repros/alpha-drops/generic-instances/payload-alias-empty/), [cycle-param-empty](../reviews/repros/alpha-drops/generic-instances/cycle-param-empty/) | No token produced | Keep just `Choice.Empty` for the first two and `4` for the last. |
| [true-plain](../reviews/repros/alpha-drops/generic-instances/true-plain/), [true-cycle](../reviews/repros/alpha-drops/generic-instances/true-cycle/) | Print `4` | Report `MOD007` through `box.Token.destroy`. Keep [true-empty](../reviews/repros/alpha-drops/generic-instances/true-empty/) printing only `4`. |
| [true-init](../reviews/repros/alpha-drops/generic-instances/true-init/), [separate-bare](../reviews/repros/alpha-drops/generic-instances/separate-bare/) | Skip the offset initializer | Run `init` before `4` or the displayed value respectively. The destructors read `37`. Keep [separate-empty](../reviews/repros/alpha-drops/generic-instances/separate-empty/) printing only `Choice.Empty`. |

A nominal key can omit a namespace or function scope and can count names differently from a symbol key. In [false-cycle](../reviews/repros/alpha-drops/generic-instances/false-cycle/) and [extra-init](../reviews/repros/alpha-drops/generic-instances/extra-init/) the unused alias `Token` names `Other`. Selecting its destructor instead of the empty destructor of `box.Token` introduced a false `MOD007` or an extra `init`. Both must print only `4`, just like [no-cycle](../reviews/repros/alpha-drops/generic-instances/no-cycle/) and [no-extra](../reviews/repros/alpha-drops/generic-instances/no-extra/).

The local type in [shadow-private-outer](../reviews/repros/alpha-drops/generic-instances/shadow-private-outer/) has a private field and no `get`. Keep `E-OBJ-5`, as in [shadow-private-other](../reviews/repros/alpha-drops/generic-instances/shadow-private-other/) and [shadow-private-none](../reviews/repros/alpha-drops/generic-instances/shadow-private-none/). The outer method must never supply `91`. Keep `E-OBJ-5` for [read-shadow-string](../reviews/repros/alpha-drops/generic-instances/read-shadow-string/) and `GN013` for [constraint-shadow-method](../reviews/repros/alpha-drops/generic-instances/constraint-shadow-method/) and [constraint-shadow-string](../reviews/repros/alpha-drops/generic-instances/constraint-shadow-string/).

## Preserve the owner's bound methods

In [bound-cat-bare](../reviews/repros/alpha-drops/generic-instances/bound-cat-bare/) the call is refused with `E-OBJ-5`. The attempted repair accepted it but left both backends without `Cat.score` for `self.code.score()`. The unused alias in [bound-cat-spelled](../reviews/repros/alpha-drops/generic-instances/bound-cat-spelled/) already lets analysis pass and emission fail today. Both should print `22`, as [bound-cat-typed](../reviews/repros/alpha-drops/generic-instances/bound-cat-typed/), [bound-cat-record](../reviews/repros/alpha-drops/generic-instances/bound-cat-record/) and [bound-cat-direct](../reviews/repros/alpha-drops/generic-instances/bound-cat-direct/) do. The field-only constraint in [bound-cat-derived](../reviews/repros/alpha-drops/generic-instances/bound-cat-derived/) should give `2`. Keep `GN013` when [bound-cat-omit](../reviews/repros/alpha-drops/generic-instances/bound-cat-omit/) supplies no `score`. It also gets a secondary `E-OBJ-5` on `get` today.

## Preserve the owner's argument in a method result

In [argument-cat](../reviews/repros/alpha-drops/generic-instances/argument-cat/) the result of `get()` is a `Cat`. Selecting `Dog.score` instead gave `12` in the attempted repair. Expect `22` regardless of declaration order ([argument-swap](../reviews/repros/alpha-drops/generic-instances/argument-swap/)) or a result annotation ([argument-annotation](../reviews/repros/alpha-drops/generic-instances/argument-annotation/)). In [argument-missing](../reviews/repros/alpha-drops/generic-instances/argument-missing/) report `E-OBJ-5` on `score`. All four currently fail earlier on `get`. With resource receivers, [args-resource-both](../reviews/repros/alpha-drops/generic-instances/args-resource-both/) and [args-resource-display](../reviews/repros/alpha-drops/generic-instances/args-resource-display/) also fail on `get`. Expect `11 22` and `dog cat` respectively.

The same downstream error already occurs with a directly written receiver. [argument-direct](../reviews/repros/alpha-drops/generic-instances/argument-direct/) and [argument-direct-missing](../reviews/repros/alpha-drops/generic-instances/argument-direct-missing/) both print `12` today. Expect `22` for the former and `E-OBJ-5` on `score` for the latter.

A method rename and undo through an unchanged type belong to [incremental rechecking](Recheck%20calls%20through%20unchanged%20forwarders%20after%20a%20method%20edit.md).
