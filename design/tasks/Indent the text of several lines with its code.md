---
status: backlog
priority: P4
milestone: beta
area: Language
tags: [language, strings, syntax]
ids: []
depends-on: []
---

# Indent the text of several lines with its code

A text keeps all that is between its quotes, [the indentation of the source too](../../documentation/values/strings.md). A function that writes code has to leave the indentation of its own body:

```fa
function definition = (name: String): String => {
	"define {name} {{
	ret void
}}"
}
console.log(definition("a")) -- the last two lines keep their tabs
```

The generators written in Fa put such lines against the left margin, inside indented code, or join short texts one by one. It costs nothing when the program runs, only for the reader. JavaScript has the same defect, and its developers know it.

A text that holds code also doubles each of its braces, since `{` opens a value.

## To decide

- **Remove the common indentation** of a text whose first line ends right after the quote, as in Java or Swift: the column of the closing quote gives what to remove. A text on one line does not change, and neither does one that starts on the line of its quote.
- **Keep the rule**, with a function of the library that removes the common indentation. It runs at each call, unless the compiler computes it.

The braces are another question: a second form of text, with another mark for its values, has to be worth one more syntax.

## Acceptance

- The rule is in [strings](../../documentation/values/strings.md), with what the formatter does to such a text.
- One text of the generator in Fa is rewritten with it, as an example.
