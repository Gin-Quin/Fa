---
status: done
priority: P2
milestone: alpha
area: Checker
depends-on: ["[[Implement language level 1]]"]
tags: [checker, lowering, levels]
---

# Check and lower sized and ranged integers

Slice 1 of [level 1](Implement%20language%20level%201.md). The contract is [section 5.1 of the checker](../checker.md#51-sized-and-ranged-integers).

- `fa-checker`: the integer types with their ranges in the checked program, the rules of section 5.1, the four diagnostics, with case files for each rule and each refusal that stays.
- `fa-lowering`: each local gets the range of its type, each check the name of the type of its expression. Programs beside their expected IR.
- `conformance/level-1/integers/`: programs that the interpreter runs through the driver. Bun runs them when the [JavaScript side](Write%20integers%20narrower%20than%20Int53%20in%20JavaScript.md) is done.

## Result

The checker knows the nine sized types and `Integer<min, max>` ([section 5.1](../checker.md#51-sized-and-ranged-integers)), the lowering gives each local the range of its type, and the programs of `conformance/level-1/integers/` run on both engines.

A review by another model found twelve defects, each shown by a program. Two went with the [facts](../checker.md#6-facts-and-contracts) (a check kept after a guard, a decided condition without a warning), one was a column counted in bytes, and the nine others are fixed with one case each: a literal branch anywhere in an `else if` chain, a dropped value, parentheses in a type, the depth of a chain, the bound of JavaScript and two messages.
