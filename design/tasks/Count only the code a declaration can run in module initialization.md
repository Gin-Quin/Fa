---
status: todo
priority: P3
milestone: beta
area: Modules
tags: [modules, initialization, ownership, tests]
---

# Count only the code a declaration can run in module initialization

A declaration uses what its evaluated code uses. Unevaluated operands and unreachable code contribute no [initialization dependencies](../../documentation/architecture/modules.md#module-level-values-and-initialization). A nested declaration counts when called or passed. A parameter or field default counts when the call or construction omits that argument or field. Apply this equally to explicit reads and [implicit destructors](Initialize%20module%20values%20used%20by%20implicit%20destructors.md).

## False cycles

Both package analyses currently report `MOD007` for the following programs. Remove their `-- refused: MOD007` markers when they pass. Check that the initializer runs without evaluating the unused code.

| Unused code | Implicit destructor | Explicit read |
| --- | --- | --- |
| Operand of `Type` | [cycle-reflect](../reviews/repros/alpha-drops/evaluated-uses/cycle-reflect/) | [reflect](../reviews/repros/alpha-drops/evaluated-uses/explicit/reflect/) |
| After a return | [cycle-dead-code](../reviews/repros/alpha-drops/evaluated-uses/cycle-dead-code/) | [dead](../reviews/repros/alpha-drops/evaluated-uses/explicit/dead/) |
| Branch with a false condition | [cycle-branch](../reviews/repros/alpha-drops/evaluated-uses/cycle-branch/) | |
| Local function | [cycle-unused](../reviews/repros/alpha-drops/evaluated-uses/cycle-unused/) | [unused](../reviews/repros/alpha-drops/evaluated-uses/explicit/unused/) |
| Local closure | [closure-unused](../reviews/repros/alpha-drops/evaluated-uses/closure-unused/) | [closure-unused](../reviews/repros/alpha-drops/evaluated-uses/explicit/closure-unused/) |
| Overridden parameter default | [cycle-default](../reviews/repros/alpha-drops/evaluated-uses/cycle-default/) | [default](../reviews/repros/alpha-drops/evaluated-uses/explicit/default/) |
| Overridden field default | [cycle-field](../reviews/repros/alpha-drops/evaluated-uses/cycle-field/) | |
| Unused local type | [cycle-type-unused](../reviews/repros/alpha-drops/evaluated-uses/cycle-type-unused/) | |

The [original unused function example](../reviews/repros/alpha-drops/evaluated-uses/closure-unused-output/) checks successfully but prints `init` before `start` and `live`. Only the last two lines should print. The closure row above gives the cyclic variant.

## Constructions in unevaluated code

An omitted field default follows the same rule as a direct read at the construction. Both columns should print only `42`. The first three rows currently give `MOD007` and the last prints `init` before `42`.

| Context | Omitted field | Direct read |
| --- | --- | --- |
| Caller supplies the parameter | [self-param](../reviews/repros/alpha-defaults/self-param/) | [self-param-direct](../reviews/repros/alpha-defaults/self-param-direct/) |
| False branch | [dead](../reviews/repros/alpha-defaults/dead/) | [dead-direct](../reviews/repros/alpha-defaults/dead-direct/) |
| Uncalled local function | [unused](../reviews/repros/alpha-defaults/unused/) | [unused-direct](../reviews/repros/alpha-defaults/unused-direct/) |
| Overridden parameter with a side effect | [parameter-given](../reviews/repros/alpha-defaults/parameter-given/) | [parameter-given-direct](../reviews/repros/alpha-defaults/parameter-given-direct/) |

## Real cycles

Keep `MOD007` and its marker when the [local function runs](../reviews/repros/alpha-drops/evaluated-uses/cycle-local-needed/) or the [call needs the default](../reviews/repros/alpha-drops/evaluated-uses/cycle-default-needed/). Check both package analysis paths.
