---
status: todo
priority: P1
milestone: alpha
area: Formatting
tags: [tooling, formatting, tests]
---

# Keep call arguments split around wrapped arguments

Format `outer(f(Item { text = "…", o = yes }), [2])` on one line, replacing the ellipsis with 81 lowercase ASCII a characters. At `c823d22e8` the first invocation of `fa format -` splits the outer call after the opening parenthesis. The second pulls the first argument up and changes the inner layout. Keep the standard split on the first pass. Check a wrapped record directly in the first position and a second record in the final position too.

Keep the existing compact forms when the first argument is a block lambda or a nested call can stay against the parenthesis. Check a lambda calling `show(message, [1])` before a second argument `[2]` with an 81-character string in place of `message`. Both a short list and an initially vertical list must keep their first formatted layout.

Check the [single-pass rule](../decisions.md#formatting-must-reach-a-fixed-point-in-one-pass) with and without rewrites. Preserve syntax, comments and required separators. Repeat at nearby widths and inside an [expression body](Make%20formatting%20expression%20bodies%20idempotent.md). The extra level of indentation there makes this a prerequisite for the alpha corpus correction.

Exercise both ends of a call. Format `run(() => { 1 }, () => f(message, [2]))` after `let result = `, with a quoted string of 86 lowercase x characters in place of `message`. This form is stable on `c823d22e8`. A split in the last argument must not change the first argument's placement on the next pass. Also try a single-parameter block lambda followed by a conditional containing a quoted 75-character string.

In `let result = combine(join(count([1]), message, [2]), [2])`, start a new line after `combine(` and put breaks around the item in the first list. Use a quoted string of 88 lowercase x characters. The first list already forces a break. Check the remaining arguments against their actual columns, including separators and closing punctuation. A second break fits the whole call within 100 columns. Check the same case in a call chain and a first argument containing a sum with another call on its right.

Include `let result = combine(run((x) => { x }, count([1])), [2])` with a break on either side of the first list item. Also put `if ok { message.length } else { 0 }` inside the first vertical list in `combine(count([1]), [2])`, with 76 lowercase x characters in the string literal. Both can change on reformatting even when the longest output line fits. A nested layout must not introduce a new break that changes the surrounding call on the next pass.

Check `let result = join(count([1]), message, [2])` with the same vertical first list and 90, 91 and 92 characters in the string. Check `let result = run((x) => { x }, message).toString()` with 82, 83 and 84. Keep the compact layout through 100 columns. Include following punctuation and accesses in the width check. Once the compact layout fails, use the split call and allow its arguments to choose their own layouts.

Also put the required break before the body of the selected argument. In the following call, let `count` take a list, `check` take an integer and a list, and `outer` take the selected integer. Preserve the break after the opening bracket of the first list.

```fa
let result = outer(when check(count([
	1
]), [2]) is { true => 1, else => 2 })
```

On `c823d22e8` a related case already changes on the second pass. Use a single list of two strings in the subject, the first with 84 lowercase a characters and the second with the word `text`. A lambda with its parameter type written as a record of ten integer fields also changes on pass two. Test each both directly and inside another call. After splitting around an argument, a line break in its subject or signature must not cause the enclosing call to rejoin on the next pass. Preserve intentional short inline forms, comments and required separators.

Preserve a written opening break when the subject or signature itself needs a line break. Repeat with three nested subjects and comments. A break confined to a block body can still allow a short call to rejoin. Check both written and inline forms at 99, 100 and 101 columns.
