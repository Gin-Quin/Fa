---
status: backlog
priority: Non classée
milestone: alpha
area: Runtime
tags:
  - types
  - unions
  - patterns
  - runtime
  - native
  - javascript
---

# Adapt numeric literal patterns to union members

**A number literal pattern doesn't adapt through a union (number-literal-union, reviews 1 and 2, 2026-12-11).**
`2 =>` against a `Float32 | String`, `BigInt?` or `Float?` subject is `E-WHEN-3` ("never matches"), and `value is 2` is `E-WHEN-3` too (`E-CMP-1` until is-literal-pattern), while a value adapts there since number-literal-union (`let f: Float? = 3`). The analyzer could give the pattern the member's type (`check_when_pattern` and `pattern_test` give no expected type for a union subject), but native and wasm build a pattern's constant from its text (`when_test` in `codegen-llvm/src/lower/patterns.rs`: an `I64` or `F64` constant, no `BigInt`): with the member's type, a `Float32` member never matched and a `BigInt?` crashed natively; `otherBig is 2` with `3n` was true on every engine. Fix: the engines build the constant from the pattern's analyzed type, then drop the two filters. Programs: `design/reviews/repros/number-literal-union/pattern-float32-union.fa`, `design/reviews/repros/number-literal-union/pattern-optional-bigint.fa`, `design/reviews/repros/number-literal-union/is-literal.fa`.

**Integer patterns in unions.**
Native and wasm miss `5` in an `Int32 | String` holding that number. Use the actual member for both `when` and `is`. Expect `five other` and `true true true` in `design/reviews/repros/native-union-one-path-3c/pattern-int32.fa` and `design/reviews/repros/is-literal-pattern/is-int32-union.fa`. Cover `Int8` equality too.

**Int64 equality and matching.** For `Int64(5)` inside a union, `c == 5` and `c is 5` should both succeed. Bun prints `false true` and native and wasm print `true false`. Also compare against an `Int32` variable. See `design/reviews/repros/native-union-one-path-3c/int64-literal.fa`. For the JavaScript comparison, check [wide-integer equality](Compare%20optional%20wide%20integers%20on%20JavaScript.md) across Number and BigInt representations.
