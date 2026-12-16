---
status: blocked
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, incremental, modules, tests]
depends-on: ["[[Reuse unchanged generic parameters on reanalysis]]"]
---

# Restore evicted source trees before rechecking readers

Analyze a package with `export = 37` in `application/b.fa`. Use the following entry in `application/main.fa`.

```fa
let result: Integer = b
export function = () => console.log(result)
```

Call [Session::forget_tree](../../packages/analyzer/src/session.rs) on the entry. Change only `b.fa` to `export = "abc"`. Update the resolver, call [Session::update](../../packages/analyzer/src/program.rs) for `application/b`, analyze the package again on the same session, then undo the change in the same way.

Expect one `E-TYPE-1` on the changed type and no errors after undo, with two initializer keys in both states. On `5e54b9bd3` the reused session gives `MOD005` and an empty initialization order in both states. Starting with the string gives the same error after either edit. Evicting both trees also fails. Evicting only the edited file or keeping both trees agrees with fresh runs.

Use the [retained interface](../parallel-pipeline.md) for assembly and restore the current source for operations that need its syntax. Verify unchanged readers, rechecked transitive readers, edited evicted sources and repeated evictions. Keep file identities, current spans, diagnostics and initializer order in agreement with clean sessions. Avoid reparsing independent files.

Also check the same entry with the string input and no edit. Before eviction the sole error is `E-TYPE-1`. After evicting the reader and reassembling from the retained interfaces, `Program::has_errors` returns false on the parent. The two initializer keys remain present but the source text and rendered error are missing. Repeated eviction and assembly must preserve the text and all file diagnostics without another syntax walk.

Check a call across files after changing only a compile-time flag. In `application/settings.fa` export a namespace with `static enabled = false`. In `application/answer.fa` use `export function = (): Integer => 37`. Use this entry.

```fa
export function = () => {
    @if settings.enabled {
        static result = @answer()
        console.log(result)
    } @else {
        console.log(0)
    }
}
```

Evict the called file, flip the flag to true, undo and repeat. On `11a49e852` a warm check reports `AN001` on the call. A fresh check passes. Now add `console.log(37)` before returning 37 in the provider. In the entry add `function choose = (useAnswer: Boolean): Integer => { if useAnswer { return answer() } 0 }` with the final expression on its own line. Replace `@answer()` with `@choose(false)`. Require the fresh `META002` on the now active compile-time evaluation. The warm check accepts the program. With both files evicted the parent reports `MOD005`, masking both outcomes. Restoring only the reader leaves the two discrepancies. Check both cases with the provider alone evicted, the reader alone, both, neither and an explicit provider reset. A constant export stays usable from its interface.

Repeat with one more function between the entry and the definition. Evicting only that innermost file suffices. Starting with the flag enabled can hide the problem by caching the answer. Preserve valid cached results and the active evaluation when lowering needs checked syntax from an evicted file. Check [compile-time function calls](../../documentation/advanced/metaprogramming.md#compile-time-function-calls), globals, callbacks and generic arguments through shared providers. Require the exact current source even after the resolver changes. Preserve interface-only reads. A changed input without eviction belongs to [invalidation](Refresh%20compile-time%20calls%20when%20their%20inputs%20change.md).

Verify the actual computed result alongside diagnostics. A callback returning 37 and a computed global of 37 must still yield 37. A shared definition returning 37 reached on both sides of an addition must yield 74. Recheck bound calls, default arguments and hidden owner arguments. Repeat after two consecutive evictions. Keep recursive evaluation bounded and preserve multiple errors without duplication or loss.

Use `export function = <count: Integer>(): Integer => count` in the provider and `@answer<37>()` in the reader. Once checked, repeat reader reset and analysis with provider eviction 128 times. Require 37 at the call node, stable published identity and bounded retained type information. A trial restoration returns 37 but grows from 52 types to 180, one fresh parameter per restoration. Keeping the same provider live stays at 52. Check cached and uncached functions, hidden arguments, genuinely replaced declarations and ordinary resets separately.

Cold calls matter too. Export a namespace containing 32 functions of the form `function read0 = <count: Integer>(): Integer => count`. Give each function its own reader calling `@answer.read0<37>()`. Analyze the provider once, then each reader in turn, then reset and recheck each reader. Compare keeping the provider live with discarding its tree before each demand. The same trial adds 3 types then 0 with a live provider, 1,027 then 1,024 with eviction. Replacing the functions with ordinary functions returning 37 and adding one unused generic identity function still adds 66 types on the first evicted pass instead of 2. Test distinct calls, repeated calls, unrelated declarations and both variants together. Check the exact call results, stable interfaces and retained type counts.
