---
status: done
priority: P4
milestone: beta
area: Language
tags: [language, strings, syntax, formatter]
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

## Decision

The owner chose the closing quote on 2027-01-02, over a function of the library: [a closing quote alone on its line gives the margin](../decisions.md#a-closing-quote-alone-on-its-line-gives-the-margin-of-a-text), as in Swift and C#. The braces keep their rule: a second form of text would have to be worth one more syntax.

## Acceptance

- [x] The rule is in [strings](../../documentation/values/strings.md#texts-of-several-lines), with what the formatter does to such a text.
- [x] One text of the generator in Fa is rewritten with it, as an example.

## Result

`7ba3e472b` · `6cfe7dbe9`

- One module of the parser, [in Rust](../../packages/parser/src/margin.rs) and [in Fa](../../compiler/packages/parser/library/margin.fa), finds the margin and skips it on each line. The stages after the parser see the final text, so the rule holds for values, [literal types and patterns](../../conformance/level-1/literal-types/texts-with-a-margin.fa), [keys](../../conformance/level-2/tables/keys-with-a-margin.fa), [properties](../../conformance/level-6/components/texts-with-a-margin.fa) and [compile time](../../conformance/level-7/compile-time/texts-with-a-margin.fa).
- `E-STR-14` shows the first line of a text that lacks the margin. Its tests are [those of the parser](../../packages/parser/src/tests/margin.rs): a case file can't announce it, because what follows the code on that line is a part of the text.
- The formatter gives the lines and the closing quote the indentation of the line where the text begins. [A test](../../packages/formatter/tests/corpus.rs) puts margins in every string of the documentation, and checks that the code means the same and that a second pass changes nothing.
- The code between the braces of an interpolation stays as it is written, as in every string. So it keeps its old indentation when its text moves.
- Of the 7,287 programs compared, only those written for the rule changed. The 13 texts of `compiler/` that already had this form were tests, and one expected value got its two line breaks back.
- [The functions written by the JavaScript generator](../../compiler/packages/codegen-js/library/helpers.fa), [those that stand before the runtime](../../compiler/packages/codegen-native/library/runtime.fa) and the programs of six files of tests have a margin. They write the same bytes.
