# architect-locals: the programs of the report `architect-locals-unions-conditionals.md`

Fable, 2026-12-11, on `integrate/bo` (`757a51b4`), debug build. `run.sh <file>…` prints what Bun
(`fa run`) and native (`fa run --target=native`, `FA_JIT=0`) print, equal lines counted;
`proto.sh <file>…` builds for Bun, runs, patches the built runtime with rule A1 (`patch-js.py`:
`FaDerivedNode.owner`, `faTrack` following an owned derived value's reads) and runs again.
"101×" is a hundred and one equal lines, then `stop: the watch blocks kept changing what they
read: stopped after 100 rounds`, exit 101.

## A. Reactive locals

| Program | Bun today | Native today | Bun patched (A1) | Decided, every engine |
|---|---|---|---|---|
| `derived-local-unchanged.fa` | `positive true`, `big false`, `end` | both lines twice, `end` | both lines twice, `end` | both lines twice, `end` |
| `derived-local-recomputed.fa` | `d 10 a 2`, `d 10 a 10`, `end` | `d 10 a 2`, `end` | as Bun today | as Bun today |
| `callee-state-local.fa` | 101× `g 3 0` | `g 3 0`, `g 3 1`, `end` | as Bun today | as Bun today |
| `rea-local-state.fa` (the `state` local in the block itself) | 101× `local 3 0` | `local 3 0`, `local 3 1`, `end` | as Bun today (no `derived` value: the patch changes nothing) | as Bun today |
| `derived-over-local-state.fa` | 101× `g 12 0` | `g 12 0`, `g 12 1`, `end` | as Bun today | as Bun today |
| `derived-local-chain.fa` | `inner 1`, `sign 1`, `inner -1`, `sign -1`, `end` | `inner 1`, `sign 1`, `inner 1`, `sign 1`, `inner -1`, `sign -1`, `end` | as native today | as native today |
| `outer-derived-reads-local.fa` | `outer 10`, `outer -10`, `end` | the same | the same | the same |
| `11-reactivity/derived-dropped-readers.fa` (fixture) | its `-- prints:` | the same | the same | the same |
| `rea-module-derived.fa` (a module `derived` value read, what it reads written: a `REA003` gap) | `d 10 a 2`, `d 10 a 10`, `end` | the same | the same | the same (follow-up: `REA003`) |
| `local-object-state-field.fa` | 101× `g 3 0` | 101× `g 3 0`; **on `fix/state-field-source-release` as built at 10:57: `g 3 0`, `g 3 1`, `end`** | not run (no `derived` value) | 101× `g 3 0` |
| `task-in-watch.fa` | `block ran` twice, `end` (the task never runs, `x` is not the block's) | the same | | unchanged |

## B. Unions

`unknown-branches.fa`, line by line (each line alone, same header):

| Line | Bun today | Native today | Decided |
|---|---|---|---|
| `console.log(Integer.parse("12") catch _ => "none", Integer.parse("x") catch _ => "none")` | `12 none` | `12 none` | the same |
| `console.log(Integer.parse("12") catch _ => 1.5, Integer.parse("x") catch _ => 1.5)` | `12 1.5` | `12 1.5` | `E-IF-2`, as with a name |
| `console.log(if flag { 1 } else { "one" }, if flag { "one" } else { 1 })` | `1 one` | refused by the backend ("printing a value of type `Void`") | `1 one` |
| `console.log(if flag { 2 } else { 2.5 }, if flag { 2.5 } else { 2 })` | `2 2.5` | refused by the backend | `E-IF-2` |
| `console.log(when count is { 3 => "three", else => 0 })` | `0` | refused by the backend ("this `when`") | `0` |
| `console.log(if flag { big } else { "small" }, Integer.parse("x") catch _ => big)` | `9007199254740993 9007199254740993` | refused by the backend | as Bun today |

- `unknown-percent.fa`: Bun prints `0.5 0.5` for `if flag { 50% } else { 0.5 }, …` (a `Percentage`
  prints `50%`: wrong), `0.5 50% 2 2` for `Integer.parse("x") catch _ => 50%, 50%, 2.0, 2` (wrong:
  the first is `50%`), `0.10000000149011612 0.1 0.1` for the `Float32` line (wrong: `0.1`); native
  refuses the file (the `if`). Decided: `E-IF-2` where the named form has it.
- `unknown-empty-array.fa`: Bun `[] [] [4]`, `[]`; native refuses line 5 (the `if`).
- `named-sides.fa` (the same conditionals with a name): `12 1 0 9007199254740993 9007199254740993 []`
  on both. `named-sides-refused.fa`: `E-IF-2` on lines 5, 6, 7. `union-branches-named.fa`: `1 0 none` on both.
- `kind7.fa`, `kind7b.fa`: `GN010` (a union doesn't satisfy a union constraint), both engines.
  The IR of `3.11-generics-angle-brackets/numeric-union-nested-function.fa` at -O0 has
  `@fa.grow.0(i64)`, `@fa.grow.1(double)`, `@fa.quadruple.3(double)`, `@fa.quadruple.6(i64)` and no box in `main`.

## C. Conditionals

`returned-through-forms.fa`: `[1, 2, 3] [4, 5] [6, 7]`, `[8, 9] [11] [10] [12]` on Bun, native, and
the `build` example with `--leak-check` at -O0 and -O3.
