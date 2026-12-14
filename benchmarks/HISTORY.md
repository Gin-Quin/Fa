# Benchmark history

These observations describe the revisions measured at the time. See the [benchmark guide](README.md) for current commands and comparison rules.

## Goose ports

The [continuation results](results/2026-11-16-ports-2.md) record all twelve
new mains and controls, with [raw samples and profiles](results/2026-11-16-ports-2.json).
In the first 21-round CPU-5 series, unreserved `sum` and `blur` meet the 1.10×
Goose goal. `particles`, `respond`, `words` and `lru` remain **not resolved**
because their same-binary controls fail; favorable point estimates do not pass
that gate. Of the retained variants, `sum-reserved` passes and
`respond-interpolation` is behind with a passing control; the other four are
unresolved. These are source and pairing corrections, without a demonstrated
speedup over the preserved forms. Profiles identify String field appends/returns
in `respond`, checked explicit-table operations in `lru-open`, and short-key
hash/probe/compare in standard Map as follow-ups. No compiler changes are included.
The historical [trunk baseline](README.md#trunk-baseline--2026-11-16) remains unchanged.

### What the ports found missing or wrong in Fa

Found with `target/release/fa` at the commit of the [trunk baseline](README.md#trunk-baseline--2026-11-16). The programs use the workaround named, and stay idiomatic otherwise.

Wrong results:

- **`c is ")"` on a `Character` (or `Character?`) is true for any character**, natively and on Bun: it compiles to a type test (`typeof x === "string"` in JavaScript) instead of comparing the value. `calc` and `sexp` use `==`.

Not implemented:

- ~~**String slicing on the LLVM targets**~~: `text[a..b]` builds natively since the fifth native shift; `sexp` and `calc` keep their loops (they were written without it, and stay comparable with the earlier runs).
- **`while let`**: `while let vertex = queue.get(head) { … }` gives `AN001: while let is not supported yet by the analyzer` (`graph` uses `while head < queue.length`).
- **A tuple type written `(UInt64, Integer)`** as a return type gives `AN001`; `Tuple(UInt64, Integer)` works.

Rejected although the documentation allows it:

- **A `while` guard is forgotten when the array grows in the loop**: `while head < queue.length { let v = queue[head]; head += 1; queue.push(x) }` gives ``E-ERR-3: `queue[head]` can fail with `IndexError` `` (without the `push`, it is accepted). `graph` writes `try queue[head]`.
- **`throws IndexError | DivisionByZero`**: a `try` of either error gives `E-ERR-4` ("doesn't declare … `IndexError.IndexError | DivisionByZero.DivisionByZero`"). `calc` catches the division error where it happens.
- **Narrowing**: `c == " "` with `c: Character?` gives `E-CMP-1` even after `if c is none { return }`; a field is not narrowed by `if node.key < 0 { break }` (then `walk.wrappingAdd(node.key)` gives `E-NUM-14`; copied to a local first); `is not "+" | "-"` doesn't narrow a `Character` to the remaining literals.
- **`if p { aString } else { aCharacter }`** gives `E-IF-2` (a `String` and a `Character` "don't make a valid union").

Misleading diagnostics:

- `W-NUM-1` on `Integer(value).bitXor(pass)` (`value: Int32`) says the conversion "does nothing", but without it `value.bitXor(pass)` fails with `E-NUM-14` (`pass` doesn't fit in an `Int32`).
- `W-ERR-1` says a string slice "can't fail", while the documentation says it throws `IndexError`.

~~Missing in the library: **a cheap way to read a character's code or a string's bytes**~~: `text.bytes()` (`design/decisions.md`, "Strings: byte access"), read in place when only indexed, measured or iterated.

Slow (the [comparison](README.md#trunk-baseline--2026-11-16) has the numbers), and what the fifth native shift did about it (`design/decisions.md`, "Simple strings" and the entries after it):

- **Indexing a string natively was linear**: it is constant time on an ASCII string (the `SIMPLE` flag of the capacity word), and a character of an ASCII string is one of 128 static strings, so `text.characters()` no longer allocates per character either. The parsers still read `text.characters()` once, as written.
- **Appending one character at a time** (`text += letters[…]`): no allocation for the character nor the template any more, an inlined append into the block (`strlist` 3.05 s → 0.56 s of CPU).
- **`blur`**: the common path of a check is `0 <= i < length`, which LLVM's range check elimination takes out of the main loop, the destination's header is no longer reloaded (scalar TBAA), and the byte sums are 16-bit lanes: it vectorizes, as fast as Rust.
- **`tree`**: the box of a `Node?` field is allocated before its value is computed, so the tree is laid out in the order the walk visits it (the Rust version allocates parents first too; allocating after the children makes it 3x slower).
- **On Bun**, the `UInt64` generator is a `BigInt` (exact, as documented, but it dominates the Goose-suite programs there), and `particles` creates an object for every vector `add` (the likely cause of its time there, not profiled).

## Push checkpoint

The [2026-11-16 push checkpoint](results/2026-11-16-ports.md)
([raw samples and provenance](results/2026-11-16-ports.json)) measures both forms
with the compiler from that run. Main push is 1.119 / 1.143 [1.024, 1.196] times Goose
CPU at 32 million items, with a passing control; audit instructions at 3.2 million
items are 155.50 M versus Goose 121.47 M. Its GrowingArray scan stays scalar
(25.60 M instructions versus 12.00 M for Goose's vectorized scan), and append
reloads/writes cursor and length metadata. The separate push-array CPU series
fails its control and is **not resolved** under this task's stricter rule; its
generated table uses `--require-control`, preserving raw phase verdicts in JSON.
The direct paired GrowingArray/Array estimates straddle equality (1.078 / 0.995),
so they establish no CPU direction. The historical [trunk baseline](README.md#trunk-baseline--2026-11-16) is
unchanged. No compiler optimization is included in this port checkpoint.

## Compiler measurements

The historical compiler tables below compare Fa before/after pipeline changes.
`packages/benchmark-typescript`'s 77-line TS6 API fixture is a separate experiment,
not an equivalent TypeScript version of the generated Fa package.

### Compiler baseline

Measured on 2026-11-02 at `fc9f174` (before any step of the parallel pipeline) with `just bench-compiler` (seed 1, 500 lines per file, a 4,000 MB cap), on the 6-core virtual machine of the [Rust baseline](README.md#rust-baseline). The machine was busy (load average 9 to 12 on 6 cores), so the wall times are about twice what an idle machine gives, and the CPU column shows the time `fa` waited for a core rather than any parallelism: `fa` runs on one thread. The **CPU time** (user + system) and the **peak RSS** are the stable figures: an earlier run at a load of 9 gave walls of 3.16 s and 29.7 s for `fa check` at 100 and 1,000 files, for CPU times within 10% of these and the same RSS.

| Package | Command | Status | Wall | CPU | CPU time | Peak RSS | Phases (CPU time of the phase, roughly) |
| --- | --- | --- | ---: | ---: | ---: | ---: | --- |
| 100 files (1.9 MB) | `fa check` | ok | 7.08 s | 0.29 cores | 2.07 s | 152 MB | parse 0.41 s, analysis 6.43 s (×2 targets) |
| | `fa build --target=bun` | ok | 4.75 s | 0.36 cores | 1.70 s | 259 MB | parse 0.33 s, analysis 2.46 s, generation 1.73 s, write 0.04 s |
| 1,000 files (19.3 MB) | `fa check` | ok | 60.67 s | 0.38 cores | 22.97 s | 1,454 MB | parse 4.71 s, analysis 54.69 s (×2 targets) |
| | `fa build --target=bun` | **out of memory** | 42.61 s | 0.53 cores | 22.48 s | > 4,045 MB | failed during generation |
| 2,000 files (38.5 MB) | `fa check` | **out of memory** | 68.44 s | 0.45 cores | 30.72 s | > 2,551 MB | the second target's analysis can't reserve the 1 GiB stack of the compile-time thread |
| | `fa build --target=bun` | **out of memory** | 82.10 s | 0.43 cores | 35.04 s | > 3,927 MB | |
| all | `fa build --target=native` | unsupported | | | | | the LLVM backend compiled one standalone file then (see "After step 6") |

What `--timings` reports at 1,000 files: 1,005 units (files), the largest 4,000 nodes; 193,438 types in the store; 3.9 M nodes, so **466.8 MB of trees** (64 B per node, 16 B per span, the sources) and 78 MB of per-node side tables, retained until the end.

Findings:

- **One core.** Every phase is sequential; CPU time grows linearly with the files (2.1 s, 23 s).
- **Memory grows with the project**, at about 0.7 MB per file of 500 lines for one analysis: `fa check --target-share 0` (no file reads `std.build.target`) on 1,000 files takes 10.7 s of CPU and 741 MB. The trees and side tables are 545 MB of it.
- **`fa check` analyzes the whole package again for each target** as soon as one file reads `std.build.target` (5% of the files here): it doubles the CPU time and, since both analyses stay alive, the memory (§4 #19 of the plan).
- **JavaScript generation costs more memory than the analysis**: 259 MB against 152 MB at 100 files, and above 4 GB at 1,000 files, where `fa check` needs 1.45 GB (the per-file copies of §4 #13–14).
- Two analyzer bugs found while writing the generator, worked around in it: a cycle between three files that export namespaces gives `E-DECL-1` (a member of a namespace whose analysis is in progress is not found), and two object types of the same structure declared in different files lose the methods of one of them (`E-OBJ-5`). The JavaScript of a package whose namespaces declare types or `static`s doesn't run (`"m0001$Item" is not declared in this file`, from `fa run`). (All three are fixed since step 2; the generator no longer works around them.)

### After steps 1 to 5

Measured on 2026-11-02 at the end of step 5, same machine and cap (load average 9 to 15 on 6 cores: the CPU column is what `fa` got, not what it could use). The packages come from the then-current generator (no workaround of the bugs: fewer distinct types than the baseline's).

| Package | Command | Wall | CPU | CPU time | Peak RSS | Baseline (CPU time, peak RSS) |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| 100 files | `fa check` | 0.73 s | 1.26 cores | 0.92 s | 96 MB | 2.25 s, 197 MB |
| | `fa build --target=bun` | 0.76 s | 1.61 cores | 1.22 s | 98 MB | 1.91 s, 304 MB |
| 1,000 files | `fa check` | 5.53 s | 2.31 cores | 12.8 s | 182 MB | 24.3 s, 1,498 MB |
| | `fa build --target=bun` | 5.82 s | 2.65 cores | 15.4 s | 184 MB | out of memory |
| 2,000 files | `fa check` | 14.8 s | 2.49 cores | 36.7 s | 185 MB | out of memory |
| | `fa build --target=bun` | 18.1 s | 2.59 cores | 47.0 s | 187 MB | out of memory |

The peak memory no longer grows with the package (182 MB at 1,000 files, 185 MB at 2,000). mimalloc (P8) was tried and dropped: its peaks were higher (194 to 370 MB at 2,000 files, depending on its purge delay) than glibc's. `cargo test --release -p fa --test memory -- --ignored` checks 2,000 generated files in process under 512 MB.

- **`--timings` of a package**: `parse` is reading, parsing and scanning every file; `analysis` the wall time of the units; `generation` the code generation fused into the units, summed over the threads (so it can exceed the wall time).
- **Every core**: files are read, parsed and scanned in parallel; the units (strongly connected components of the module graph) are analyzed on the worker pool as soon as the units they read are published, the longest chain of dependents first; each module's JavaScript is generated and written by the thread that analyzed it. `--timings` reports up to 6 units in flight.
- **Memory**: a unit's trees, side tables and local types are dropped once its diagnostics and code are produced; what stays is the interfaces (the global type store: 45 k types at 1,000 files, 90 k at 2,000) and the diagnostics. Trees parsed by the scan are kept within a 128 MB budget, the others parsed again by their unit (711 of 1,000).
- **Other targets** (`fa check`): only the units whose files read `std.build.target`, and the units reading an interface that changed, are analyzed again (the baseline analyzed the whole package again).
- **Determinism**: `cargo test -p fa-codegen-js --test main pipeline::` runs a package with 1, 2 and 8 threads under several `FA_SCHEDULE_SEED`s: the diagnostics and every JavaScript module are byte-identical to the sequential analysis. `FA_PIPELINE=0` runs `fa check` and `fa build` on the sequential analysis (one session, every file kept), to compare.

### After step 7 (the language server, `fa run`, `fa test`)

Measured on 2026-11-02 on a package of `generate.ts --files 1000 --lines 500 --tests 50` (19.3 MB, 50 test files of 3 tests), release build, same machine (busy).

| What | Wall | CPU time | Peak RSS | Sequential analysis (`FA_PIPELINE=0`) |
| --- | ---: | ---: | ---: | --- |
| `fa test` (150 tests, Bun included) | 9.8 s | 32.1 s | 137 MB | 19.4 s, 806 MB |
| Language server: load (first document opened) | 6.6 s | | | |
| Language server: 5 open documents | | | 113 MB RSS, 137 MB peak | (every tree kept) |
| Edit of a leaf module (its interface changes, read by none) | 167 ms | | | |
| Edit of a core module's body (its interface hash is the same) | 129 ms | | | |
| Edit of a core module's interface (its readers analyzed again) | 311 ms | | | |

The language server keeps the trees of the 5 open documents' units only: the other files are interfaces. An edit is an incremental run of the pipeline: the edited module is analyzed again, then the units reading a module whose interface hash changed, in parallel; a body edit costs the module's analysis plus about 100 ms of scheduling and program checks over the 1,000 interfaces. `FA_LS_PACKAGE=<package> cargo test --release -p fa-language-server --test package -- --ignored --nocapture` measures it (a 60-file version runs by default).

### After step 6 (native builds per unit)

Measured on 2026-11-04 with `/usr/bin/time -v` under `ulimit -v 8000000`, release build, same 6-core machine, busy (load average 7 to 14 from other jobs: read the walls as ±30%). "Before" is the `fa` of `395f54c`, which compiled a package as one LLVM module from the sequential analysis; it couldn't build the generated packages (a generic function of a module file failed, fixed since), so its rows are on the same packages with the calls of the generic functions removed.

| What | Wall | CPU | CPU time | Peak RSS | Before (wall, CPU time, peak RSS) |
| --- | ---: | ---: | ---: | ---: | --- |
| 100 files: `fa build --target=native` (ThinLTO) | 16.5 s | 3.2 cores | 52 s | 134 MB | 64 s, 41 s, 289 MB |
| 1,000 files: `fa build --target=native` (ThinLTO) | 2 min 54 s | 3.2 cores | 555 s | 314 MB | 9 min 14 s, 509 s, 2,293 MB |
| 1,000 files: `fa run --target=native`, empty object cache | 7 min 30 s | 3.2 cores | 1,440 s | 253 MB | |
| 1,000 files: `fa run --target=native`, cached objects | 9.3 s | 1.9 cores | 18 s | 223 MB | |
| A file of 50,000 lines of top-level code (`fa build`) | 48 s | 1 core | 47 s | 324 MB | 58.5 s, 54 s, 1,557 MB |

- **Memory** no longer grows with the program: `fa-native` peaks at 290 MB on 1,000 files (the pipeline's interfaces and units in flight, and at most 5 LLVM jobs at once: `FA_LLVM_MEMORY`, 512 MB by default, / 96 MB), and the peak RSS is the largest of a process (`ld.lld` included). The 50,000-line file is split into functions of about 16 KB of source (`lower/chunks.rs`): LLVM no longer compiles a function of hundreds of thousands of instructions.
- **CPU time**: a release build optimizes each unit (`thinlto-pre-link<O3>`), then the link optimizes again what `main` reaches, with the functions it imports: about the CPU time of one module, on every core. A development build (`fa run`) compiles every function of every unit at `-O3` (no unit knows what the others don't call): the generated package, where `main` reaches about 1% of the functions, makes it 2.6 times the release build's cold, and 9 s once the objects are cached (only the analysis runs again, and the units whose sources or read interfaces changed are compiled).
- **Size** of a 100-file program (the generated package, its entry reading `arguments` so that the program isn't folded at compile time): one module 1.13 MB, ThinLTO 592 KB, `FA_LTO=full` 447 KB. ThinLTO's default import limit (100 instructions) imported the runtime's allocator slow paths into every unit, where they were inlined: 1.32 MB; the link imports functions up to 40 instructions (`IMPORT_LIMIT` in `link.rs`).
- **The benchmarks** are single files, compiled as one module as before: their native and wasm executables are byte-identical to `395f54c`'s.
- **Determinism**: the objects of the 100-file package (`fa run`, 1 and 6 threads, two seeds) and its executable and `.wasm` module (`fa build`) are byte-identical.

### After the follow-ups of step 6 (what the entry reaches, asynchronous packages)

Measured on 2026-11-04 like the section above (the machine busier: load average 9 to 23), against `eff9d33` (step 6 merged). Units are compiled once the analysis is over, only for what the entry reaches (the call graph of the interfaces), each analyzed again.

| What | Before (`eff9d33`) | After |
| --- | --- | --- |
| 1,000 files, `fa build --target=native` | 4 min 7 s, 534 s CPU, 319 MB | 1 min 27 s, 197 s CPU, 208 MB |
| 1,000 files, `fa run --target=native`, empty cache | 14 min 15 s, 1,453 s CPU, 229 MB | 1 min 36 s, 185 s CPU, 231 MB |
| 1,000 files, `fa run --target=native`, cached objects | | 8.1 s, 13 s CPU, 203 MB |
| 100 files, `fa build` | | 10.1 s, 19 s CPU, 111 MB |
| 100 files (entry reading `arguments`): ThinLTO / `FA_LTO=full` | 592 KB / 447 KB | 579 KB / 437 KB |

- A cold `fa run` now costs about what `fa build` costs: neither compiles what the entry doesn't reach (99% of the generated package).
- The size gap with full LTO stays at 32%: it isn't dead code (ThinLTO already dropped it) but what full LTO does across modules, inlining the functions called once and folding through them; importing the units' functions into their callers (`FA_IMPORT_LIMIT` up to 3,000) doesn't close it. The runtime's functions above 40 instructions are no longer imported (`noinline`), so the units import its small ones at the default limit's price.
- Asynchronous packages, generic functions of another unit called from inside an instance and module values owning a resource are compiled per unit; no package of the end-to-end corpus falls back to one module.
- The benchmarks' native and wasm executables are byte-identical to `eff9d33`'s; the objects (`fa run`) and executables (`fa build`) of the 100-file package are byte-identical with 1 and 6 threads.

### Full LTO when it fits the memory budget

Measured on 2026-11-04 (load average 9 to 13), `fa build --target=native` choosing by itself (full LTO for all three under the 512 MB budget) against `FA_LTO=thin`. "50,000 lines" is a package of 10 files of 620 functions (49,640 lines; a standalone file is one module either way).

| Program | Full LTO (chosen): wall, CPU, peak RSS, size | ThinLTO: wall, CPU, peak RSS, size | Estimate |
| --- | --- | --- | ---: |
| 100 files (entry reading `arguments`) | 19.3 s, 17 s, 115 MB, 444 KB | 13.1 s, 24 s, 121 MB, 625 KB | 114 MB |
| 50,000 lines of functions | 10.2 s, 7 s, 175 MB, 312 KB | 14.7 s, 20 s, 250 MB, 937 KB | 111 MB |
| 1,000 files | 3 min 31 s, 185 s, 374 MB, 3.78 MB | 1 min 28 s, 239 s, 204 MB, 6.13 MB | 362 MB |

Full LTO gives the smallest executables (29 to 67% smaller) and less CPU, and its link is one thread: the 1,000-file build takes 2.4 times the wall time of ThinLTO's, within the memory budget. The executables print the same; they are byte-identical with 1 and 6 threads.

### Native compilation audit of 2026-12-13

On a checkout that includes the native [compiler benchmark](README.md#compiler) suite, run `just bench-compiler --suite native --files 100 --lines 500 --seed 1` to reproduce the 50,781-line case. Check the findings on representative applications before generalizing.
