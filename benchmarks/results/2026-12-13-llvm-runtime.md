# A separate runtime at -O0, 2026-12-13

Keep whole-module compilation for the fixtures. After a runtime edit, separating the runtime with today's cache keys took **1.21 s versus 1.07 s** for six programs on three targets (sum of target medians). A narrower application key brought that to 0.82 s in one controlled experiment. The prototype also failed to link a valid freestanding program. Neither experiment changes the compiler or its gates.

## What can benefit

[Eligible packages](../../packages/cli/src/streaming.rs) already compile per unit with a cached [runtime](../../packages/codegen-llvm/src/units.rs), a plain object in development and ThinLTO bitcode for optimized LTO builds. The unit key includes both the [backend fingerprint](../../packages/codegen-llvm/fingerprint.rs) and runtime bitcode. A runtime edit can invalidate even a separate unit. Standalone files and fallbacks [lower one module](../../packages/codegen-llvm/src/compile.rs) with reachable runtime definitions. The whole-module object cache is off by default. When enabled it hashes verified bitcode and includes the runtime bytes in the options key. Even a hit pays for lowering, verification and linking.

The [programs harness](../../packages/codegen-llvm/tests/programs.rs) enables that cache and leak checking. Counting calls immediately before whole-module compilation, after target exclusions but before compiler refusals, gave 23 of 1,614 at -O0 on native, 22 of 1,574 on native-freestanding and 23 of 1,595 on wasm. That is **68 of 4,783 attempts**. The others default to -O3. A further per-unit check can follow for 241 package inputs across targets. [Both levels](../../packages/codegen-llvm/tests/both_levels.rs) separately compiles 50 fixtures per target at each level without that cache.

## Six builds after an edit

Each row sums six consecutive builds in one process. Columns show independent medians of nine rounds. Times are milliseconds. Total includes linking, with minimum and maximum in parentheses. Writes count logical bytes of temporary objects, new cache entries, final executables or modules and wasm loaders. They exclude filesystem overhead and linker scratch space. Peak is the compiler process's Linux VmHWM in MiB, excluding child processes.

| Target | Build | Application hits | Compile | Link | Total (range) | Bytes written | Peak |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Native | Whole -O0 | 0/6 | 293 | 72 | 366 (360–377) | 1,578,136 | 77.7 |
| Native | Separate -O0 | 0/6 | 355 | 74 | 428 (421–457) | 1,732,680 | 88.0 |
| Native | Narrow key -O0 | 6/6 | 219 | 74 | 293 (285–308) | 1,411,072 | 86.9 |
| Native | Whole -O3 | 0/6 | 2,397 | 72 | 2,468 (2,438–2,614) | 987,168 | 88.6 |
| Freestanding | Whole -O0 | 0/6 | 311 | 50 | 361 (346–391) | 1,599,584 | 78.7 |
| Freestanding | Separate -O0 | 0/6 | 345 | 51 | 396 (391–450) | 1,707,688 | 88.9 |
| Freestanding | Narrow key -O0 | 6/6 | 211 | 50 | 261 (259–294) | 1,382,976 | 87.7 |
| Freestanding | Whole -O3 | 0/6 | 2,835 | 49 | 2,884 (2,849–2,978) | 1,092,176 | 91.7 |
| Wasm | Whole -O0 | 0/6 | 296 | 51 | 347 (341–383) | 2,078,209 | 98.0 |
| Wasm | Separate -O0 | 0/6 | 332 | 55 | 385 (379–403) | 1,728,722 | 136.5 |
| Wasm | Narrow key -O0 | 6/6 | 207 | 56 | 261 (258–283) | 1,406,240 | 134.8 |
| Wasm | Whole -O3 | 0/6 | 2,383 | 53 | 2,437 (2,428–2,651) | 1,055,043 | 97.0 |

Both separate variants built one runtime per target and hit it five times. Its first lookup and compilation cost 157, 156 and 149 ms respectively with the existing key. Repeating unchanged in fresh processes hit all six application entries and all separate runtimes, with zero cache bytes added. Median totals for native, freestanding and wasm were 150/132/130 ms whole -O0, 133/108/113 ms separate -O0, 132/108/111 ms with the narrower key and 148/128/130 ms whole -O3.

**Estimate for the programs harness.** After the first program the five remaining builds averaged 63/61/59 ms each whole and 44/39/38 ms separate at -O0 (medians of round means). Applying each target's measured first build and subsequent mean to its 23/22/23 attempts gives about 4.1 s whole and 3.2 s separate. The potential saving of **0.9 s of serial work** assumes one runtime miss per target, similar fixture costs and successful links. Suite wall time also depends on concurrent misses, refusals, additional suites and process lifetimes. The 4,715 -O3 attempts benefit by zero under an -O0-only change.

## Method and correctness

Use a scratch archive of `d0903037d`, LLVM and clang 18.1.8 on x86-64 Linux, Core i3-14100F. Build `cargo test --release --no-run -p fa-codegen-llvm --test both_levels --test programs`. Use the first-listed order in `both_levels` for `decimal-templates`, `derived-arguments`, `async-borrowed-callbacks`, `iterator-map-taken`, `generic-instance-callbacks` and `while-let-head-temporaries`. Enable a private object cache as in `programs`. Time `compile_file` through return, subtracting its link timer for compile time. Include runtime preparation in compile time. Execute every result outside the timer with the original leak, status, stdout and stderr checks.

For separate -O0, load `declarations_module` with the machine's triple and data layout, set `declaring_only`, retain stack probes and export coroutine and box dispatch hooks in place of runtime internalization and materialization. Link the application and cached `runtime_object` through `link_objects` without LTO. The narrow experiment also omitted the runtime bytes from the verified application key only. It models an edit with unchanged declarations. ABI, representation flags and lowering assumptions would need a separate validity argument before sharing keys generally.

Seed each target and variant with the original compiler. Capitalize the initial letter of the `integer overflow: the value` message in `fa_overflow_unknown`, run [generate.sh](../../packages/codegen-llvm/runtime/generate.sh) and rebuild. Only that byte changed in each generated IR file. Restore each seed before each round, run the edited build twice, and shuffle target and variant pairs per round (Python seed 437). Pin to logical CPU 7. One-minute load ranged from 1.95 to 3.95. The ignored local archive `benchmarks/build/p2-2026-12-13.tar.gz` contains the exact scratch edits, commands (`bash replay.sh` in a fresh directory under `target/`) and raw samples.

All 1,296 measured runs and 72 seed runs passed. With application caching disabled, the edited whole path also passed all 150 -O0 cases of `both_levels`. The prototype stopped at [static-patterns.fa](../../packages/cli/tests/programs/static-patterns.fa) on freestanding both before and after the edit. The linked runtime retained `append_double`, requiring unavailable `snprintf` and `strtod` even though the fixture prints only integers and booleans. A future proposal must preserve this program and the full -O0/-O3 leak checks.
