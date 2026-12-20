# Conformance programs

Fa programs with their expected behavior. Every engine must run an admitted program with the same result, and the checker must report exactly the diagnostics a program announces.

## Layout

| Folder | Content |
| --- | --- |
| `level-N/` | The programs admitted at language level N. All of them pass on every active engine. |
| `ir/level-N/` | Programs written in the [text form of the intermediate representation](../design/intermediate-representation.md#27-text-form). Every engine runs them, so that an engine is tested without the stages before it. |
| `legacy/` | The programs of the previous implementation, not sorted and not run. |

The [compiler architecture](../design/compiler-architecture.md#language-levels) lists the levels. A level folder appears when work on its level begins.

## Admitting a legacy program

A program can leave `legacy/` once work on its level begins. Read it, check its expectations against the [documentation](../documentation/README.md), then move it to its level folder. A program that describes a behavior the documentation does not support is corrected or deleted, never admitted as it is.

`legacy/` keeps the four original collections apart, because their expectations were written for different harnesses.

| Folder | Origin | Expectations |
| --- | --- | --- |
| `legacy/analyzer-cases/` | Checker cases | Diagnostics and types on the lines that produce them, sometimes printed output |
| `legacy/programs/` | Programs run on Bun, Node.js and the web | Printed output, exit status, standard error |
| `legacy/native-programs/` | Programs run natively and on WebAssembly | Printed output, exit status, signal |
| `legacy/repros/` | Reproductions written during reviews | Mostly none: a first line `-- refused: CODE` for the refused ones |

## Expectations

An expectation is a `--` comment whose first word is a key followed by a colon.

| Comment | Meaning |
| --- | --- |
| `-- prints: text` | One line of standard output. Lines are compared in order and exactly. |
| `-- exit: N` | The exit status. It is 0 when the comment is absent. |
| `-- stderr: text` | One line of standard error. Lines are compared in order and exactly, so a stop announces its two lines. |
| `code -- error: CODE` | The checker reports this diagnostic on this line. |
| `code -- warning: CODE` | The checker reports this warning on this line. |

A program without `-- error:` must check without errors. In a program of `ir/`, an expectation is a comment alone on its line. A `--` inside a string is not a comment.

The legacy collections use more keys (`-- file:`, `-- pending:`, `-- skip-target:`, `-- type name: Type` and others). Each one is added to this table when a level needs it.
