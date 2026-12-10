# Implementation decisions

Points the documentation left open or contradictory, and how the compiler resolves them. Each entry says where the question came from. When a decision changes what a user writes, the documentation is updated to match.
## Links, step 1a (2026-11-16)

The lead adopts Option A of [Pool links](pool-links.md), including its ten proposed answers and the decision reproduced there. `link` is a contextual field modifier; ordinary reference fields remain relations. Links target whole elements of GrowingPool/GrowingArray inside a complete declared owner. The collection chooses UInt8/16/32/64 Index (default UInt32), without silent widening; index exhaustion stops before publication. GrowingPool iteration is insertion order. InlineArray is a general bounded initialized-prefix list, with CapacityError on possibly-full push. Copies/moves preserve a complete owner's internal links; detached holders and incomplete owners are refused. Print/equality/hash omit links, JSON requires an explicit data projection, workers receive complete closed owners only. Stable dense pages and fixed-stride union slots are the initial native layout. Proven deletion, owning edges, packed variable-sized nodes and lru changes are deferred.

Implementation sequence: reject hidden reference fields; preserve reference function owner paths; InlineArray independently; then containment/effects, engines, complete-owner copies and boundaries. Unsupported link storage remains rejected while these slices land. Reference contracts belong to callable interfaces and must survive method/parameter substitution, imports and function values; freshness crosses direct calls only, with every reachable reference result fresh.


Reference-return implementation: keep the ordinary item TypeId for data/layout and store symbolic reference contracts separately in ParamSig/FnSig (including interface merging/hashing); this avoids losing owner identity through equal structural layouts. Alias declarations publish a reference-containing summary before erased types can hide unsupported field storage. Reference parameters use the existing reference-state engine for collection provenance; declared effects may name the parameter or its containing owner path, with narrow inference (see the review decision below). Native results return borrowed addresses with the same error ABI; split object caches gain a version suffix. JavaScript passes object references directly and forwards cached slot cells for primitive and mixed-union places, including through erased generic code; ordinary stores copy the designated data. This introduces no public handle type and changes no link-field hot-read representation. Methods used as values follow the existing explicit form `Model.add`, with the owner passed as their first argument; no implicit instance capture is added. Self owner contracts normalize to the first parameter so explicit function types agree with unbound methods. Nested recursive element types retain enclosing generic arguments; relation field markers survive substitution. Reference-containing aliases and generic defaults are rejected at their declaration before their owned type can erase the reference. Native columnar results and parameters retain their row locator, and JavaScript primitive pool cells retain their slot for deletion.

## Programs and the command line

- **Arguments of a standalone file**: the top level of a standalone file or script sees an implicit `arguments: Array<String>` holding only the user arguments: index `0` is the first one, as for an exported entry function (modules page). The guides' `arguments.get(1)` becomes `get(0)`. Everything after the file in `fa run file.fa a b` goes to the program; a `--` right after the file is accepted and dropped. (advanced brief D4, D5)
- **`fa run`** compiles the file for `bun` and runs it; the compile-time interpreter is only used at compile time. Bun is a dependency of the toolchain (`PATH` or `~/.bun/bin`). (advanced brief D6, D35)
- **`fa build` output**: `fa build <file.fa | package> --target=<target> [--output=<directory>]`; the default directory is `build/<target>/`. `native` writes an executable, `wasm` a `.wasm` file and a JavaScript loader, `bun`/`node`/`web` a `.js` module. (benchmarks)

## Standard library

- **Parsing a number** is `Integer.parse(text)` (`throws ParseError`), as on the type conversion page. `Integer.fromString` in the guides was stale and is renamed. (benchmarks)

## Proofs

- **Index proofs**: a loop `for i in a..b` proves `a <= i < b`; with `b` being `array.length` (or `array.length - k`) and `a >= 0` provable, `array[i]` (and `array[i + k]` within bounds) needs no check. A `while i < array.length` guard proves the same inside the loop body until `i` or the array is mutated. (benchmarks)

## Native and WebAssembly

- **Binding**: inkwell on LLVM 18, linked dynamically to `libLLVM.so` during development (`FA_LLVM_LINK=static` for release builds of the compiler). (LLVM proof of concept, see `design/archive/llvm-backend-plan.md`)
- **Runtime**: the core runtime (output, exit, stops, allocation) is LLVM IR generated by the compiler into each module, only for what the program uses. Larger parts (Unicode tables, float formatting) are written in Fa, or in C compiled by clang 18 to bitcode when Fa can't express them yet.
- **WebAssembly target**: `wasm32-unknown-unknown` with a few imports (`fa.write`, `fa.exit`, …) provided by a generated JavaScript loader; not WASI.
- **Float to integer conversion** (`Integer(x)` on a `Float`): a NaN or out-of-range value stops the program, like an overflow; the analyzer removes the check when the range of `x` is known.
- **Freestanding Linux target**: kept as an option of the `native` target for the smallest binaries (no libc, raw system calls); the default links against the C library.
- **Tier 1 runtime in C, shipped as IR**: printing, strings, stops and errors are `packages/codegen-llvm/runtime/fa_runtime.c`, compiled by clang 18 to LLVM IR for 64-bit targets and for wasm32; the IR is checked in (`runtime/generate.sh` regenerates it), so building the compiler needs LLVM but not clang. Each program links it and makes it `internal`: what it doesn't use disappears. (LLVM backend M1)
- **Float printing**: the shortest round-trip digits come from the C library on `native` (`snprintf` then `strtod`, the shortest precision that reads back), and from the JavaScript loader on `wasm` (`String(x)`, the very function of the JavaScript backend); the layout of `Number::toString` is the runtime's. The freestanding target has no float printing yet: the compiler reports it. A C-library-free shortest algorithm (Ryu-like, small tables) replaces both later. (LLVM backend M1)
- **Errors** (native and wasm): a function that throws returns `{ result, ptr error }` (the error alone without a result), null when it succeeded; a raised error goes to the innermost `catch` of the function, else to the caller, else (top level) prints `error: <toString>` and exits with 1. No unwinding, no landing pads. An error, like every value of a named union, is a pointer to a box `{ i64 member id, data }`; the built-in errors have the fixed ids of the runtime. (LLVM backend M1b)
> **Historical layout/copy ABI.** The implicit collection-copy policy and aggregate-parameter convention in this paragraph are superseded by the ownership/borrowed-parameter decisions of November 7/15/16; the current specification is memory-management.

- **Value layouts** (native and wasm, first version): an object or a tuple is a struct of its fields (in the order of the shape, sorted by name) passed by value; an anonymous union of different kinds and a named union are boxes; an array is a pointer to a header `{ items, length, capacity }`, copied when a binding or a store reads it from a place (arrays are values), shared by parameters; a function value is `{ function, environment }`, the environment a copy of the captured locals. Generic functions are monomorphized per representation of their type arguments. (LLVM backend M1b; memory: the next entry)
- **Memory management** (native and wasm, LLVM backend M2): every owning value has one owner (a local, a field, an item, a box, an environment, a table entry, or the statement that computed it). A string is `{ ptr, length, capacity }`: capacity 0 is a literal or an argument (never freed, copied for free), `usize::MAX` a view of another string's bytes (the variable of a `for` over characters; copied when stored); `split`, `characters`, `trim` and the other slices allocate. Drops and copies are generated per shape; a scope drops its owned locals in reverse order at every exit (end, `break`, `continue`, `return`, a raised error), a statement its temporaries. No drop flags: a moved-from local is zeroed, and every drop accepts a zero value. A copy becomes a move for a temporary, for the analyzer's `MOVE` flag, and for a local's last textual read outside a loop or a lambda that its declaration is outside of (or the last read in the value of an assignment to the local itself, `head = Link { next = head }`). Module-level values are dropped at the normal end of the program. A recursive edge to an object is a heap block owned by its parent (a named union is a box already); its drop and copy follow the last edge in a loop, so a long list never recurses deeply.
- **Allocator** (wasm and freestanding): size classes (multiples of 16 up to 128 bytes, then four per power of two up to 8 KiB) over 64 KiB pages whose header names the class, so a block is freed from its address alone (`fa_free` ignores its size); larger blocks take runs of pages, returned to an address-ordered list of free runs merged with their neighbors. Memory comes from `memory.grow` / `mmap` 1 MiB at a time and is never returned to the system. Native uses it too, over `aligned_alloc` pages (binary-trees: 1.28 s with `malloc`, 0.61 s with it); a leak-checked native build keeps `malloc`, to poison freed blocks.
> **Superseded ownership wording.** Structural views borrow; this historical copy-in/writeback description does not authorize hidden structure copies under the November 16 policy.

- **Parameters a function changes** (`mutates` / `invalidates` roots, `self` included) are passed by pointer to the caller's place; a structural view of another object type is copied in and written back after the call (equivalent under the alias rule). `use` / `mutable use` / `reuse` are pointers into places (a `mutable use` keeps its address in a slot); a `for` variable over an array or a table points at the item. Requirements are hidden pointer parameters after the regular ones, in the order of `FnSig::requires`; `provide` binds a place, or a temporary owned by its block. A closure that doesn't escape (`Analysis::escapes`) holds pointers to the captured variables (local functions included); an escaping one owns heap copies, its environment starting with its drop and its copy. (LLVM backend M2)
- **Maps and sets** (native and wasm): a pointer to an insertion-ordered table of the runtime (entries `{ hash, live, key, value }` in order, an open-addressing index; a deleted entry stays dead until the entries are compacted, when full). Keys are hashed and compared by functions generated per shape: Fa `==`, floats with SameValueZero, like the JavaScript runtime's `FaHashMap`; an existing key keeps its place and its first spelling. The `key` option was removed on 2026-11-17; this part is superseded by “Set standard hashing and equality (2026-11-17)” below. (LLVM backend M2)
- **Leak checks**: `Options::leak_check` counts the live blocks; at the normal end of the program a nonzero count prints `leak: <n> blocks` and exits with 102 (and natively, freed blocks are filled with `0xAB`). Every end-to-end program of the native, wasm and freestanding tests runs with it. (LLVM backend M2)
- **Stack overflow** (values brief D-26): on `native`, `main` installs a `SIGSEGV` handler on an alternate stack that prints `stop: stack overflow` and exits with 101; the wasm loader converts the engine's `RangeError`. Not handled yet when freestanding. (LLVM backend M1)
- **Output buffering**: the standard output is buffered by the runtime (8 KiB) and flushed when full, before anything is written to the standard error, at exit and at a stop. (LLVM backend M1)
- **Pools** (native and wasm, `src/lower/pools.rs`): a slab as `collections/pools.md` describes it: chunks of a power of two of 64 KiB pages, aligned on their size (the chunk of an element is its address with the low bits cleared), an occupancy bitmap and a free list per chunk, a table of chunks with a bitset of those with room (`add` fills the first), an emptied chunk kept as the spare or freed, no compaction. A reference into a pool is the element's address; `use x = pool.find(…)` may be null and reads as an optional. The read-only methods (`some`, `reduce`…) and printing run on a bytewise view of the elements. `add` stores a value built first (no construction in place yet). `GrowingPool` is the same pool. (third native shift)
- **Columnars by columns** (native and wasm, `src/lower/columns.rs`, fourth native shift): a `Columnar` or `GrowingColumnar` of objects is a pool of the runtime whose slots are 4 bytes (the free list), followed in each chunk by one run per field (aligned on 64 bytes, all of the chunk's capacity: a power of two, the widest field filling about 64 KiB). A reference is the **address of the element's slot**, not a `u32` index as the implementation notes say: as unique and stable, and the chunk (address with the low bits cleared) and the slot index (offset / 4) give every field's address, so pools and columnars share the reference machinery; a field is one address computation away, a whole element is gathered (read) or scattered (written). `for` over a pool or a columnar walks the chunks and their occupancy words in generated code, and `for { a, b } in columnar` binds the fields straight to their runs. An element type with relation sides stays in rows (the runtime updates sides at byte offsets); `OrderedColumnar` is still an array of rows. Measured (1 M elements of 10 fields, 200 sums of one `Float` field): 1.4–2.1 s by columns against 3.3–5.2 s by rows, on a shared machine.
- **Relations** (native and wasm, `src/lower/relations.rs`, fourth native shift): a side holding one element is the target's address (null for `none`), read as an optional view of the target; a many-to-many side and a `Pool` reverse side point at a set of addresses of the runtime (`FaLinks`: insertion order, an index once it holds more than 8), null while empty. Writes (`relation_writes`) and unlinks (`relation_unlinks`, `clear` unlinks every element before dropping any) are runtime calls given the byte offsets of both sides (`fa_relate_one`, `fa_relate_add`…, `fa_unlink`), as the JavaScript helpers. A copy of an element empties its sides (D18), `take` too; a copy of an owner of related pools maps every element to its copy and relinks the sides and the owner fields through the map (a link to an element outside the owner is left out). Printing, `==` and hashing skip the sides (D21). A local that a `use` designates a part of (`use ana = town.people.add(…)`) is never moved by its last textual read.
- **Iterators** (native and wasm, `src/lower/iterators.rs`): never a runtime value. The chain (`values()`/`keys()`, then `filter`, `map`, `firstValues`) is read back from the syntax, through the locals that name it, and fused into the loop of its consumer (`find`, `reduce`, `every`, `some`, `toArray`, `for`): each element goes through every stage before the next is read, in the order of a lazy iterator. A local naming an iterator lowers to nothing, and its callbacks are evaluated where it is consumed. Without a `map`, the variable of a `for` designates the element.
- **Compile-time values** (native and wasm, `src/lower/constants.rs`): arrays, tuples, objects and optionals of `Analysis::constant` are built at run time from the interpreter's value (an item of a union of literal types is boxed as the member it matches); `@for` lowers its body once per item of `Analysis::unrolled`. Maps and sets are built entry by entry, members of enumerations are their index, members of named unions and errors their box (with their data), ranges a constant (fourth native shift).
- **Strings grow in place**: `text += suffix` appends into the block of an owned string, which grows geometrically (capacity doubles), so a loop of appends is linear; `split`, `replace`, `includes` and `indexOf` find their matches in one pass over the grapheme boundaries. (string-building: 141x Rust at the quick size, 0.67x at the default size)
- **Simple strings** (native and wasm, fifth native shift): the top bit of a string's capacity word, `SIMPLE`, says that every byte is ASCII other than `'\r'`, so every byte is a grapheme cluster and a position is a byte offset (`'\r'` is excluded so that the flag survives concatenation: `"\r" + "\n"` is one cluster). The other bits keep their meaning (0 static, all ones a view, else the owned capacity). Literals and arguments get it at compile time or creation, copies and slices keep it, appends keep it while the suffix is simple; it may be missing from a simple string (any producer that doesn't compute it is correct, only slower), never set on another. With it, `length`, `text[i]`, `get`, slices, `indexOf`, `includes`, `split`, `characters()` and `codePoints()` take constant time per character, and a character of a simple text is one of 128 static one-byte strings (no allocation: `letters[i]`, `characters()`). No cached grapheme offsets nor small-string optimization yet: measured, the remaining string costs are allocations of whole words and arrays, which inline strings of 23 bytes would remove, at the price of a branch on every access (left for later).
- **String slicing** `text[a..b]` (native and wasm): the bounds of `faSliceBounds` in grapheme clusters, `IndexError` outside; a slice of a static string is a view of it (static), others are copies.
- **Bounds checks in loops** (native and wasm): an index check is `0 <= i < length` on the common path, and a negative index (counted from the end) goes through an out-of-line `fa_index_from_end`, so that LLVM's inductive range check elimination (`irce`, run with `licm`, `reassociate` and a second vectorization after `default<O2/O3>`) splits a loop whose indices are the loop variable plus invariants into a check-free main loop between two short checked ones. `blur` vectorizes (16 bytes per step) and runs as fast as Rust (0.09 s).
- **Scalar TBAA** (native and wasm): loads and stores of program values are tagged by their scalar type (`fa i8`, `fa i64`, `fa ptr`, `fa double`…, children of `fa value`; an aggregate access is `fa value`), since a Fa value is never read as another scalar type: a store into an `Array<UInt8>` doesn't invalidate the place holding another array.
- **Narrow arithmetic** (native and wasm): an integer `+`, `-`, `*` (and `//`, `%%` of non-negative values by a positive divisor) whose every step is bounded by the *storage* of its operands (never by the analyzer's facts, which a wrapping build may break) is computed in 16 or 32 bits, then extended: sums of bytes vectorize like Rust's `u16`.
- **Early boxes** (native and wasm): the box of a recursive field (`left: Node?`) given a call or an object literal of the target type is allocated before the value is computed, so that a tree built recursively is laid out in the order a walk visits it (`tree`: 1.43 s → 0.37 s; Rust 0.38 s; Rust allocating after the children takes 1.14 s).
- **Filtering a temporary array** moves the kept items and drops the others (`text.split(" ").filter(…)`), when the callback is a lambda without `try` or `throw`.
- **`text += "{…}"`** builds the template in the runtime's text builder and appends it from there, without a string of its own.
- **The wasm loader** keeps only the host functions the module imports (`// @import <name>` … `// @end` sections of `host/loader.mjs`): no float formatting nor argument copying in a loader that doesn't need them.
- **Moves in exclusive branches**: a local read in one branch of an `if` or a `when` is its last read when the later reads are in the other branches (`if kind < 5 { Add { left, right } } else { Multiply { left, right } }` moves `left` and `right` instead of copying the subtrees: `interp` spent a third of its time copying).
- **No teardown**: the drops at the end of `main` only free memory unless the program has a drop with an effect (a `destroy` of foreign code, a thread-safe value, a `watch`), so they are skipped then (behind a constant decided at the end of lowering), as the system takes the memory back; a leak-checked build always drops.
- **`destroy` and moved-out locals** (native): a local holding a resource of foreign code has a drop flag, cleared when it moves out (`let second = first`, a returned value), so `destroy` runs once, on the value's last owner.
- **Allocator classes in steps of 8 bytes** up to 128 (were 16): a block is aligned on 16 only when its size is a multiple of 16, which the 128-bit integers and the items of arrays ask for; boxes take the size of their type (`interp`'s 24-byte nodes no longer take 32). Its free-list pop is inlined, the rest out of line.
- **Small arrays in one block**: up to 96 bytes of items live right after the header, in its block (a marker word after the header says so), so `codePoints()`, short splits and literals allocate once.
- **Code points without arrays**: `for c in text.codePoints()` decodes in place, and a `let codes = text.codePoints()` that is only indexed, read with `get` and measured, on a text that can't change meanwhile, is never built (`strlist`).
- **Strings, more**: the hash of a string reads 8 bytes at a time (tables are insertion-ordered: the hash is not observable); copies of up to 16 bytes are inlined; `text += …` has an inlined common path (a simple suffix into a block with room).
- **`Integer.truncate(x)`** is a `fptosi` after the range check, without the C library's `trunc` (the x86-64 baseline has no SSE 4.1).
- **Pipeline**: the `instcombine` runs added after `default<O3>` use `no-verify-fixpoint` (LLVM 18 aborts the compiler otherwise when one round doesn't reach a fixpoint).
- **Counted push loops**: before `for i in a..b` whose body pushes onto a local array at its top level, mentions the array nowhere else and has no `break`, `return`, `throw` or `try`, the array reserves room for every round, and the pushes skip the capacity check. Natively, the runtime's copies of the 128-bit builtins are left out: the C compiler's support library provides them.

## Advanced features and architecture

The decisions D1 to D51 of `design/archive/implementation/advanced-and-architecture.md` are accepted, with one change to its tiering: the `wasm` target is built together with `native` (tier 1 of the native backend), since the LLVM backend produces both.

## Types, functions and collections

The decisions D1 to D63 of `design/archive/implementation/types-functions-collections.md` are accepted. Note that the two briefs number their decisions independently: cite them as "types brief D2" or "advanced brief D4".

## Values and control flow

The decisions D-1 to D-105 of `design/archive/implementation/values-and-control-flow.md` (cited as "values brief D-n") are accepted, except where they conflict with another brief:

- **`Float32` and `Float`** (values brief D-19 vs types brief D11): a `Float32` is accepted where a `Float` is expected (exact widening, like integer ranges), but arithmetic, comparisons and equality never mix the two: write `Float(x)` or `Float32(x)`, since `Float32` rounds after every operation and the mix must be visible. `Float` to `Float32` is always the explicit `Float32(x)`.
- **`Integer` and `Int64`** (values brief D-8, types brief D2): the two briefs agree; two types with the same range, assignable as scalars, not interchangeable inside collections.
- **`ArithmeticError`** carries `{ message: String }`, like the other built-in errors of types brief D50 (over values brief D-25).
- **Collections of integers with different storages** (values brief D-8 over types brief D54): `Array<Int8>` is never accepted as `Array<Integer>`, even read-only, since the layouts differ; convert with `map`. Collections whose element types differ only by range and share a storage (`Array<Integer<min = 0>>` for `Array<Integer>`) are accepted by parameters that are not mutated.
- **JavaScript property order** (values brief D-81 over types brief D57): objects are built with the field order of their type's declaration (for an anonymous object type, the order of the literal that the type was inferred from), the same at every construction and copy, so one type is one hidden class and `JSON.stringify` follows the declaration, as a JavaScript developer expects.

## Parser

The parser decisions listed in the parser rework (see the "Parser Package Notes" of `AGENTS.md`) are accepted. The ones users see:

- A lone `}` in a string is an error (`}}` writes a brace); `\{` and `\}` are unknown escapes; `\x` covers `00` to `7F`.
- `%` applies to a number literal or a parenthesized expression only: `fifty%` is an error, write `(fifty)%`.
- `when` branches are separated by newlines or commas, so a tuple value in a branch needs parentheses.
- `while let` binds a name, not a pattern.
- `a == b == c` and `x += y += z` are errors.
- A `-` directly before a digit is part of the literal unless it follows an operand: `a-1` is a subtraction.
- `else` on the line after `}` is a diagnostic, but still attached to the `if`.
- A documentation comment is the run of comment lines directly above a declaration, with no blank line in between.
- Integer literals up to 128 bits are kept exactly; whether one fits its type is the checker's job.

## Analyzer

- **Type mismatch code**: `E-TYPE-1` is the canonical code of a value that doesn't satisfy the expected type; `TY002` is its alias. An integer whose range isn't proven to fit keeps the more precise `E-NUM-14`.
- **Imported brief cases** that pass only because their feature isn't analyzed yet keep their `pending` header until the milestone that implements the feature.
- **Number API**: `Math` holds only `Math.max` and `Math.min` (the documented ones); the other math functions are methods of the values (`x.sqrt()`, `x.round()`). Methods of integers are shared by every integer type and return the receiver's storage type. The float to integer conversions `Integer.round/floor/ceil/truncate(x)` exist on `Integer` only, accept a `Float32`, and can't fail on a literal that fits. `minValue`/`maxValue` of an integer type have the literal type of the bound in that storage (`Int8.minValue` is `-128` as an `Int8`); `Float.nan` and the other float constants are plain `Float`s (also on `Float32`). `Float.parse(text)` throws `ParseError`.
- **Shifts**: an amount proven in `[0, width)` can't fail, one proven outside is `E-NUM-20`, any other `throws ArithmeticError` (values brief D-50); the amount's facts are the proof.
- **Tuples are not ordered** (`values/tuples.md`): `<` on tuples is `E-CMP-2`, so the `ORDERED` flag of tuple types is gone.
- **Index proofs over a `mutable` array**: `for i in a..c.length` (and `while i < c.length`) also proves `c[i]` when `c` is `mutable`, as long as the loop only reads, writes or measures the items of `c` (`c[…]`, `c.length`): its length can't change there. Changing `c` (a method like `push`, an assignment) drops the relations to it. (sieve benchmark)
- **`for` over a `Range` value** (not a literal): the variable is an `Integer` without facts; a range without start stops the program, as iterating past `Integer.maxValue` does.
- **Destructuring**: object, array and tuple patterns in `let`/`mutable`, `for` and parameters (`use` patterns wait for references, but `E-DST-1`/`E-DST-4` are reported). An array pattern can fail with `IndexError` unless the length is proven: a literal, a length fact, or a test `if values.length >= 2` (comparisons with `c.length` now narrow the length fact of `c`). A destructured parameter is an anonymous parameter (named by its pattern's text) whose pattern is bound in the body.
- **Parse diagnostics have codes**: `fa_parser::Diagnostic::code` holds the code of the rule a syntax error breaks (`E-STR-1`, `E-NUM-3`, `E-TUP-4`, `E-DST-6/8/9`, `E-DECL-8`, `E-ERR-6`, `E-OBJ-13`, `E-CMP-3`, `E-LEX-*`); the analyzer reports it as is, `AN002` without a code. A unit test checks that every code of the parser is registered.
- **Brief corrections**: T-DST-8 gives each failing call its own `catch` (a `catch` covers its left operand only); the split cases T-NUM-53-b/73-b/80-b/82-b/84-b and T-TUP-22-b repeat the declarations of their first half; T-NUM-88 (`E-NUM-19`) is a JavaScript-backend case.

## JavaScript runtime

- **`none`** is `undefined` (values brief D-7, `optionals.md`), never `null`; an absent optional field and a field set to `none` are equal.
- **Named union members** carry their tag in a `$t` property (types brief §3.5.3); printing and equality skip every `$` property.
- **Errors** are classes extending `FaError` (not `Error`: no stack capture on the success-free path); `throw`/`try` are plain JavaScript; `catch` keeps only `FaError` values and rethrows stops and foreign exceptions. A stop throws `FaStop` (an `Error`, for the stack in browser consoles); the entry wrapper prints `stop: <reason>` with the location and exits with `101`, or `error: <error>` and `1` for an escaped error.
- **Printing**: maps print like their literal `[("a", 1)]`, sets like arrays.
- **Union tags** are the qualified names of the members (`$t: "Shape.Circle"`), so that printing and `when` need no table and two unions never share a tag; a member whose data is not an object is `{ $t, $v }` (`$v`, not `v`: a data object may have a field `v`), a member without data a frozen module-level `Shape$Point`, a literal member the literal. Printing recognizes a tagged object by its `$t`; the runtime collections by their `Symbol.toStringTag` (`fa:HashMap`, `fa:Set`, `fa:Range`) and errors by their static `faName`, so that printing and the entry point don't bring these classes into programs that don't use them.
- **Enumeration members** are their underlying numbers; a module-level table `Color$names` prints them, `Color$members` lists them.

## JavaScript backend (first shift)

- **Output**: one ES module; the runtime helpers it uses are inlined at its start, without their documentation comments. Functions and types' functions (`Point$sum(self, …)`) are module-level function declarations; the top-level statements of a standalone file are the body of a `main` function run by `faRun(main)`; a top-level value read by a function is a module-level `let` assigned in `main`.
- **Names** keep their Fa spelling; a JavaScript reserved word or global (`class`, `Math`, `undefined`…) or a runtime helper name gets a `$` suffix, and a name shadowing a visible one gets `$1` (JavaScript would see a temporal dead zone). Temporaries are `$t0`, `$t1`…: Fa names never contain `$`.
- **Checks** are exactly the analyzer's bits: an `OVERFLOW_JS` (number) or `OVERFLOW_NATIVE` (bigint) n-ary node checks the steps whose interval, recomputed from the operands' facts, may leave the range; `SINK_CHECK` checks against `coercions[n]`. Each check passes the `file:line:column` of its node, the path as given on the command line.
> **Superseded copy policy (2026-11-16).** Ordinary value optimizations below remain historical implementation context; a structure (collection, recursive value or owner) requires explicit `copy` unless it moves. Borrowed parameters/callbacks do not copy, and unique values cannot duplicate.

- **Copies**: a composite value read from a place is copied when stored into a `mutable` binding, an assignment, a field, an item or a literal, or bound by `let` from a mutable place; fresh values (literals, calls) never are. A conditional value (`if`, `when`, `catch`, `??`) with a branch read from a place is copied like a place; a function returns a copy of a value read from a place it doesn't own (a parameter, a loop variable, a field of one, a module value, a `let` bound to a place), so a call result is always fresh: its own `mutable` locals and `let`s bound to fresh values are returned as they are. The copy is `slice()` for an array of primitives, a generated `copy$Point` for an object type (fields in declaration order), `faCopy` otherwise.
- **Error members** are module-level classes `ApiError$Timeout extends FaError` with `static faName = "ApiError.Timeout"` and a constructor taking the fields in declaration order; `catch` is `try { … } catch ($e) { const error = faCaught($e); … }` with both sides generated into the destination of the `catch`; `when error is` and `is` test with `instanceof`.
- **`?.`**: the parser keeps a chain `a?.b?.c` in one node without saying which members follow `?.`, so every member is read with `?.` (the same result, since the chain stops at its first `none`).
- **`fa build`** writes `main.js` (and `main.d.ts` with `--declarations`, and a `package.json` declaring an ES module for `node`) into `build/<target>/` next to the file; `fa run` writes `<file>.mjs` into `$XDG_CACHE_HOME/fa/run/<hash of the path>/` and runs it with Bun.
- **End-to-end tests** live in `packages/cli/tests/programs/` (the CLI is what they exercise) and also run every analyzer case that says what it prints.
- **`Integer.parse`** accepts an optional sign and ASCII digits; a number-represented `Integer` beyond ±(2^53−1) throws `ParseError`.
- **Duplicate codes**: `TEST001` is an alias of `E-BOOL-1`, `TY009` of `E-DECL-2`, `FN001` of `E-DECL-6`, `FN014` of `E-DO-2`, `TY070` of `E-DECL-9`.
- **Functions**: an inferred return type is widened like a binding (`() => 42` returns an `Integer`); using a block-local function before its declaration is `E-DECL-1`; `=` on a parameter is `EFF006`. `let f = (x) => x` parses, and the analyzer reports `E-DECL-6` (the parser never rejects a semantic rule).
- **Widening** only turns literal types into their base type: an annotated `Integer<min = 0>` stays ranged.
- **Integer literals at a sink**: a literal out of the sink's range is `E-NUM-6`; `E-NUM-10` is for computed values certain to overflow. `W-NUM-2` (condition always true or false) fires only when the declared types decide it, never from facts; `W-BOOL-1` only on a literal `true`/`false` condition.
- **Check bits for the backends**: `SINK_CHECK` and `coercions[n]` sit on the arithmetic root (parentheses skipped); an n-ary sum like `a + b + c` is one node and `OVERFLOW_*` on it means "check every step". A sink check is only set when a value that passes the node's own overflow check can still miss the sink. `CONVERSION_CHECK` from an integer or `BigInt` sets `CAN_FAIL` (`ArithmeticError`); from a float it is a stop.
- **More duplicate codes** (object codes of the types brief map to the values brief): `TY005`, `TY011`, `TY014`–`TY019`, `TY022`, `TY024` and `WTY001` are aliases of the `E-OBJ-*`/`W-OBJ-1` codes, `TY020` of `E-OPT-1`, `TY023` of `E-DECL-4`; `E-CMP-9` of `TY057`, `TY085` of `E-CMP-2`, `CL001` of `E-DECL-11`.
- **`as` on a union member** whose data is not an object binds the data itself (`UserId.User as id`).
- **Object types** show their declared name in messages, while staying structural.
- **Generics**: an instance of a generic object type is shown as `Point<Float>`; `sort()` without a comparator binds `Order` to `Integer`. A function value given for a collection callback may leave out its trailing `index` (`FnSig::ignorable`); the native backend adapts the call.
- **Structural typing codes** (advanced brief §10 against the other briefs): `STR002` is an alias of `E-OBJ-1`, `STR008` of `E-OBJ-12`, `STR006` of `CL010`, `STR009` of `E-TYPE-1` (the types brief calls a nominal mismatch `TY002`); `STR003` is canonical with the alias `TY026` (an existing value without an optional field). A value without a required field is `STR001`, also for an argument that misses a field of an object constraint at a call (a type application keeps `GN010`).
- **Collections**: the methods of `GrowingSet`/`GrowingMap` resolve to the `Set#…`/`Map#…` built-ins; `C.from(…)` where the context already gives the type, with a list literal and no option, is `WCL001` even in the imported advanced-brief cases. A map read `map[key]` is flagged `INDEX_CHECK | CAN_FAIL` (`KeyNotFound`) until the presence proofs of types brief D32 (flow analysis) remove it.
- **Recursive types** keep one id per declaration: two declarations with the same unfolding (`Node`, `Link`) are assignable both ways (coinductive), not the same `TypeId`. A recursive reference is a `TypeKind::Rec` edge, boxed natively.
- **Methods of structural types** resolve on the type written for the receiver (its annotation, or the type of the literal it was built with), as advanced brief §10.1 says; a value without a written type uses the first declaration of its shape.
- **`Type<parameter>`** is an implicit generic parameter only when written in the signature; the other triggers of types brief §3.11.7 (an unannotated copy of the parameter, a single-expression body returning it) are not inferred yet.
- **`W-OBJ-1`** (type written twice) needs the same spelling: `let r: Round = Shape.Circle { … }`, with `Round = Shape - Shape.Point`, is not a repetition.
- **Narrowing**: declarations keep their declared type and only assignments narrow; verdicts about whether two types are compatible at all (`E-CMP-7`, `W-CMP-1`, equality typing) use declared types; verdicts about whether a value can be `none` at this point (`?.` `E-OPT-3`, `??` `E-OPT-6`, the second `??` of a chain included) use the narrowed type, since that is exactly what a narrowing states (lead, 2026-11-04), and name what narrowed it. Length facts hold until a mutating method or an assignment of the collection. A narrowed local in a place position (a method's receiver, the root of a field or item write, `op=`, a `mutates` argument, `use`) designates its payload, in the optional's or union's own slot (`NARROWED` in `analysis.rs`; native: `payload_place`, the slot itself for a nullable optional, its field 1 otherwise, the data of a union's box); the root of a field place has the narrowed type (`p.score = 1` after `if p is not none`). Natively, `use x = map.get(key)` is a nullable reference to the slot of the value (`map_get_reference`), and `is none` on a value narrowed already is false.
- **`catch`**: the handler's value takes the left operand's type as a hint only and the result is the union of both (values brief D-98); a `try` inside a `catch` operand is `E-ERR-6` and its errors go to that `catch`.
- **Codes**: `TY006` is an alias of `E-IF-2`, `TY025` of `E-CMP-4`.
- **Float printing**: a `Float` with an integral value prints without a fractional part (`20`, as JavaScript does), on every target (values brief D-5).
- **Enumeration members print** as their name only (`red`), as `Color.red.toString()` returns, on every target.

## JavaScript backend (second shift)

- Named union members are objects with `$t: "Shape.Circle"` (the qualified member name); data that isn't an object goes in `$v`, so it can't collide with a field. Private fields `#x` become `$p_x`; methods become `Type$name(self, …)`.
- `fa build` writes `build/<target>/main.js` next to the source (plus a `package.json` for `node`); `fa run` builds into `~/.cache/fa/run/<hash>/` and runs it with Bun.
- An explicit `none` given to an optional parameter that has a default must stay `none` (JavaScript default parameters can't express this: the backend must not use them for such parameters).
- **Optional parameters with a default** (JavaScript backend, second shift): such a parameter is a plain JavaScript parameter; its default applies when the argument is left out (`arguments.length`, so that a JavaScript caller omitting it gets the default) or is the runtime's `faOmitted` symbol, which a Fa call passes when it omits it before a given argument. Other defaults stay JavaScript default parameters.
- **Overflow checks off** on JavaScript: number operations are plain (precision is lost beyond 2^53), and the bigint-represented types (`Int64`…) are not wrapped either: they grow beyond their width, the cheapest choice; `wrappingAdd`… wrap explicitly. Divisor, index, shift and conversion checks stay.
- **Tuples** are JavaScript arrays (`(1, "a")` is `[1, "a"]`, what a TypeScript developer expects); since printing can't tell them from arrays, a value whose JavaScript representation doesn't say how it prints (tuples, enumeration members, `Float32`, percentages, and the arrays, optionals, maps and objects holding them) prints through a formatter generated from its static type, a module-level constant.
- **Ranges** are `FaRange` objects, copied like other composites (`copy$Range`); `for i in range` over a value iterates `faRangeValues`, which stops on a range without start.
- **Sets and maps**: a JavaScript `Set`/`Map` when the elements (keys) are primitives (SameValueZero is Fa's `==` there, and `NaN` is one element, as the case se-9 expects), the runtime's `FaSet`/`FaHashMap` otherwise. The former set `key` function was removed on 2026-11-17; this part is superseded by “Set standard hashing and equality (2026-11-17)” below. `Array.from`, `Set.from` and `Map.from` take any collection, a range or a string.
- **Structural typing**: a value stored as another object type (`coercions`) is copied with the target's fields only (`copy$Human`); `==` on an object type compares that type's fields (`equals$Human`).
- **Generic functions are erased** (one JavaScript function); a compile-time value parameter and a method required by a constraint are *hidden leading parameters* (`repeatText(times, text)`, `describeAll($Item$describe, items)`), given by each call from its instantiation and forwarded by an enclosing generic function. The analyzer doesn't type arithmetic on an `Integer | Float` parameter yet (`E-NUM-18`), so there is no per-member code.
- **Hot loops**: `a // b` and `a %% b` with a dividend proven `>= 0` and a divisor proven `> 0` are `a % b`, `(a / b) | 0` within 32 bits and `(a - a % b) / b` beyond; writes through a local array and index read them directly (no temporaries); a module value with a literal value is a module-level `const`. Inlining `faIndex` (`i >>> 0 < a.length ? a[i] : …`) was measured and gained nothing on Bun: the helper stays.
- **Minification** (`build.minify`, reviewer, 2026-11-02): `fa build --minify` minifies the module with `bun build --minify` (imports external, exports kept), about half the size (the 48 CLI programs: 284 KB to 146 KB, same output). It is opt-in for now: the configuration page gives `minify = true` as the default, while the architecture asks for readable output; the lead decides the default. Array locals: `local = place` for a `mutable` array of primitives that no loop iterates and no nested function reads copies into the local's own array (`faCopyInto`, fannkuch-redux). Re-measured: an inlined bound check (`i < a.length && i >= 0 ? a[i] : faIndex(a, i)`) is still slower than the `faIndex` call on Bun 1.4.

## Overflow checks (user request, 2026-11-02)

- **Default (user decision)**: like Rust, possible overflows are checked in development (`fa run`, `fa test`, `fa develop`) and NOT in release builds (`fa build`), where they wrap. `overflowChecks: Boolean?` in the build options and `--overflow-checks=true|false` override the default. The entry below describes the option itself.

- The user asked for a way to disable the overflow checks, by a compiler option or an `UncheckedInteger` type, at the lead's choice. **Decision: a build option**, `build.overflowChecks: Boolean = true` in the package configuration and `--overflow-checks=false` for `fa build`, `fa run` and `fa test` (standalone files). It applies to the code of the package being built, not to its dependencies. When off, the backends ignore `OVERFLOW_NATIVE`, `OVERFLOW_JS` and `SINK_CHECK`: native and wasm wrap in two's complement (plain `add`, never `nsw`, so no undefined behavior), JavaScript keeps plain number operations. Certain overflows stay compile errors; divisor, index, shift and conversion checks stay.
- **Why not `UncheckedInteger`**: a type would need its own arithmetic, conversions to and from every integer type, and would spread through signatures, while the explicit `wrappingAdd`/`wrappingMul`… methods already cover the per-operation need; the option has no syntax, keeps one way to write arithmetic, and is what a user reaches for when benchmarking.

## Analyzer (continued)

- **Facts of immutable module-level values** (amends design decision A11): a function body sees the facts established by the declaration of a module-level `let` value (its exact literal, its length, its range), since such a value can never change and is initialized before any function runs; it still sees no narrowing of captured places, and nothing about `mutable` module-level values. (Needed by the sort-objects benchmark: `syllables.length >= 1` inside a method.)
- **`Math`** holds only `max` and `min`, as documented; the other operations are methods of the numbers (`x.sqrt()`). Integer type constants like `Int8.minValue` have the literal type of the bound. Tuples are not ordered (`<` on tuples is `E-CMP-2`). A comparison like `c.length >= n` narrows the length of `c`. Iterating a `Range` with no start stops the program.
- **Parser diagnostics carry their code** (`fa_parser::Diagnostic::code`), so the analyzer no longer matches messages.

## Analyzer: flow, effects and references (E2, second shift)

- **Loops end with their bound**: after the widened fixpoint, up to two descending rounds walk the body again from the entry joined with the ends of the body (no widening); each such head is still a post-fixpoint, so the last round's diagnostics and bits are sound. `while i < 10 { i += 1 }` leaves `i == 10`. The value of a `loop` has the hull of its `break` values. `break`/`continue` in a lambda or a local function inside a loop is `E-LOOP-13`. A name of a `catch` handler hiding its error is `E-ERR-9`.
- **Effect codes**: the advanced brief's codes are canonical. `EF040`–`EF043` are aliases of `EFF008`, `EF044` of `EFF009`, `WEF001` of `EFF011`, `EF016` of `REQ001`, `FN070` of `REF021`. Where the types brief says `EF001` for a body changing a path of a root that has a declared, non-covering path (ef-2, ef-11), the code is `EFF004`. A temporary given to a mutated parameter drops the effect (advanced brief §3.5), so `EF012` is never reported (superseded: an object literal is `EF012` since 466d71d0, every literal since "Every literal given to a `mutates` parameter is `EF012`").
- **Who declares effects**: a named function (or method) with a block body, or with written `mutates`/`invalidates`, must cover every effect of its body (`EFF001`–`EFF004`); a single-expression body without written effects, a lambda, a test and the top level infer theirs. `EFF011` is not reported when the body already has an uncovered effect. `mutates` of a whole module-level primitive is allowed (`EFF005` is for parameters).
- **Closures and effects**: a lambda's type carries only the effects written on it; its effects on the places it captures (and on module-level values) are effects of the code that creates it, applied where it ends (it runs inside the call it is given to). A local `function`'s are applied at each of its calls, and where it is given to a callee. A closure escapes when given to a method that stores it (`push`, `insert`, `set`, `add`), assigned to a place, or returned (an object literal field: not yet); an escaping closure writing a capture is `REF021`.
- **`mutates P` drops the facts at and below `P`** (advanced brief §5.5), the lengths of the collections there included; the facts above `P` stay (a write of an element keeps its array's length). The design's "length facts at or above" is superseded.
- **Array lengths**: `push`/`insert` add one to a local array's length fact, `pop` removes one (not below 0), `delete`/`take` one, `clear` sets 0; a call to a function that `mutates` the array forgets it.
- **Iterated collections**: an index below the length of the collection a `for` iterates (`for x, i in c { c[i] = … }`) is proven, since the iteration rule (`REF012`) keeps its length while the loop runs.
- **The alias rule** (`REF013`) compares each changed place with the other arguments' places; reading a `.length` or `.size` is never an overlap (`numbers.push(numbers.length)` is valid).
- **Writes through `for` variables**: a variable over an immutable collection can't be written: `E-DECL-3` as a whole, `E-DECL-4` below (values brief T-LOOP-43); `REF014` stays for read-only elements (set elements, map keys) and `REF015` for a `use` of an immutable place.
- **Brief corrections**: adv-5.13-02 and adv-5.13-27 write `try` before indices the analyzer can't prove (`people[0].pets[0]`); adv-5.13-29 calls its `main`; adv-4.5-02 also expects `W-BOOL-1` (`if true`); printed strings of the types brief cases lose their quotes (`console.log` prints the text).
- **`Analysis::arith` / `Analysis::intervals`** store interned `IntervalId`s (`Analysis::interval_values`); `Analysis::arith(n)` returns an `ArithInfo` by value, so the backends read them unchanged.
- **Requirements**: a key is the requirement's type (object types are structural, so two named types with the same fields are one key); a signature's requirements are sorted by the stable hash of their keys, the order of the hidden parameters. A `provide` is visible from its statement to the end of its block; a lambda sees the ones visible where it is written, a named function none (it declares or infers its requirements). A single-expression named function infers the requirements of its calls; a lambda passes them to the code around it. A mutated requirement needs a mutable provider (`REQ004`). `use first = list.get(0)` (and `map.get(key)`, `getOrInsert`, `find`, a pool's `add`) designates the element (advanced brief §5.3). Brief corrections: adv-9.9-02/03/08/09 repeat the declarations of the section's previous tests.
- **Moves** (advanced brief §6.2): the `MOVE` flag marks the read of a `let`/`mutable` local that is its last use and is a copy (the value of a declaration or an assignment, a returned value, an item given to `push`/`insert`/`add`/`set`), at the loop and function depth of the declaration, for an object, a collection, a string, a tuple or a union holding them. A read through a `use` alias, and a call of a local function capturing the local, are uses. Not yet: items of array literals and fields of object literals.

## Multi-file programs (analyzer E3, third shift)

- **Scan** (`fa-codebase-parser`, `Codebase`): one name table per folder, `(group)` folders merged, test files never names, `MOD001`–`MOD003` on the entries (a folder's on its first file). A standalone file's folder is its root; its own name and the invalid names of unused siblings are never reported. A package counts its top-level `.fa` files (configuration), `library/`, `application/` and `scripts/`.
- **Lookup through proxies**: before the walk, each name written in a file that the module system resolves gets a *proxy* symbol in an imports scope, the parent of the module scope: locals shadow it, it shadows the prelude (§15.3), and every lookup of the walk sees an ordinary symbol of the right kind. At the end of the walk, resolutions to proxies become `Resolution::External(module, declaration node)` (the `export` node for a file's export; stable across re-analyses) or `Resolution::Folder`; `Session::external` gives the file and symbol. `Resolution::Module(ModuleId, Sym)` is gone.
- **The file's export** is a symbol of the module scope named after the file, declared by the `export` statement and analyzed by the `let`/`function`/`type`/`namespace` handlers; a declaration with the file's name is `MOD004`. `MOD013` is an alias of `W-DECL-1` (the same warning). `arguments` stays the program's own implicit value.
- **Cycles between files**: a file whose analysis is in progress is read through the interface it published (each declaration done, then the whole file at its end); a declaration not published yet reads as `UNKNOWN` and marks the reader *deferred*; `analyze_program`/`analyze_package` walk every file again (at most 4 rounds) while one is deferred, each round reading the previous one's interfaces. Value cycles are `MOD007`, from the module-level graph (every value of the program is checked, through the functions it calls; only the values the entry, a script or the tests reach are initialized).
- **`Program`** is owned (no session borrow): `files` (dependencies first), `entry`, `init_order` (`(file, declaration)`), `tests`, `configurations`. `Session::analyze_program(module)` runs a standalone file or a script, `Session::analyze_package(entry)` analyzes every file of a package (D42); `Session::update(module, text)` re-analyzes the file, then its readers when its interface hash changed.
- **Configuration files** (D37) are evaluated, not walked: `fa_analyzer::configuration` checks the literal against the configuration types (`STR002` with the closest field, `E-TYPE-1`, `STR001`), `CFG007` for anything computed, and merges workspace and package per target (`PackageConfiguration::from_value` applies the defaults last). The CLI reads `entry` and `build.output` from it.
- **JavaScript** (§15.7, amends D10): one ES module per Fa file at its module path, the runtime helpers of the whole program in `$runtime.js`, and `main.js`, which calls each value's exported `$init<node>()` in `init_order`, then `$main()` (a program's top-level statements) and the exported entry function with the arguments. A declaration other files use is exported as its path joined with `$` (`counter$count`); namespace members are module-level declarations with that name; `#private` members aren't exported. Other files read an `export mutable` value through its live binding and **write it through an exported accessor** `people$ref.v` (the backend writes assignable places, which a setter call can't be). A standalone file that uses no other file and exports nothing keeps the single-module output.
- **`fa test`** (§18): `main.js` imports each test file's `tests` list and runs `faRunTests(tests, init)`: `init` re-runs the initializers before each test (D33); a false `assert` (a stop whose reason starts with `assertion failed`) fails the test, another stop also marks the rest of its file not run; all files run in one Bun process for now. `TEST004` with `only` on CI or the default branch (D34).
- **Calls across files**: a direct call of another file's function is `Callee::Value` (backends call the imported function), but its arguments are bound with the callee's parameter names and defaults (`Argument::Default` for an omitted one). A function of a type declared in another file is found as its method (`Session::type_origin`): a call `value.method(…)` is `Callee::Value` whose first argument is `Argument::Receiver`, the callee's last member resolved `External` to the function; JavaScript exports the functions of types as `Type$name`.
- **Not yet**: the native and wasm targets compile one standalone file (the CLI says so; `fa_codegen_llvm::compile` takes the `Program` later); the effects of the entry function (D51) wait for the effect checker (workspaces, `fa new workspace` and the process per test file of `fa test`: see "Workspaces, dependencies and development mode").

- **Entry function effects** (advanced brief D51): the function exported by a program file (a standalone file, a script) infers its effects like a single expression; a function of a namespace mutating a `mutable` member declares it (`mutates count`).

## Backends (after the backend review)

- **Minification**: `build.minify` keeps its documented default (`true` for `fa build` on JavaScript and WebAssembly); the generated code is readable before minification, and `minify = false` (or `--minify=false`) keeps it so. The CLI flag `--minify` from the review becomes `--minify=true|false`.
- **Unchecked overflow of sized integers**: with overflow checks off, integers of 32 bits or fewer (`Int8`…`Int32`, `UInt8`…`UInt32`, ranged types stored in them) wrap in two's complement on every target, JavaScript included (`(x << 24) >> 24`, `x >>> 0`, `x | 0`: cheap), so `Int8` 100 + 100 is −56 everywhere. `Integer` keeps plain number operations on JavaScript (precision is lost beyond 2^53) and the 64- and 128-bit `BigInt`-represented types are not wrapped on JavaScript.
- **Shared lowering**: logic both backends need (index normalization, which steps of an operator chain need a check, copy decisions, `when` bindings, argument evaluation order) moves into the analyzer's `lower/` helpers as backends are touched, so the two targets can't diverge.

## Analyzer: collections and relations (E1, third shift)

- **`Array#join(separator)`** exists on arrays of strings (and of string literals or characters); on other items it is `E-OBJ-5` with the `map(…toString())` fix, as `sum` on non-numbers is `CL024`. The documented string API was otherwise complete.
- **Iterators** (types brief §5.0.6): `values()` of every collection and `keys()` of maps give `Iterator(T)` (also writable as a type); `filter`, `map`, `firstValues(count = 1)` give iterators, `find`, `reduce`, `every`, `some`, `toArray()` consume them, callbacks receive the item only. A local holding an iterator is a reference into its collection (`REF001` after a change of it); a `for` over an iterator iterates its collection (`REF012`), and its variable designates the element when the chain has no `map`. `CL030` for an iterator type in a field, a collection element or a function result. On JavaScript, iterators are the engine's iterator helpers (`firstValues` is `take`), and `for x in array.values()` loops over the array.
- **`item, index`** on a collection without positions (a set, a map, a pool, an iterator) is `CL032`.
- **Effects by the receiver's kind**: a growing collection's methods share the paths of their counterpart (`Array#push`), and their effects come from the receiver's type: `GrowingArray.push` is `mutates self.length` and keeps references (ga-1).
- **Pools and columnars**: paths `Pool#…` (also `GrowingPool`), `Columnar#…` (also `GrowingColumnar`), `OrderedColumnar#…` (positional, the `Array` API with `add`); `from` exists for every collection kind (options per D59, `FN023` otherwise). `delete`/`take(element)` taking an element of another collection is the advanced brief's `REF020` (the parameter is `element: T in self`): `CL050` becomes its alias. A reference from `find` is `Existing(t)`, distinct from the fresh references of later `add`s (po-5). The alias rule also covers a callback reading a reference into the changed collection (po-12). `WCL002` for `let x = pool.add(…)`; `CL021` for a columnar of non-objects.
- **Proven negative indices**: a proven index that may be negative counts from the end on both backends (`at()` on JavaScript, `index + length` natively), as an unproven one does.
- **Map key presence** (D32): a literal map bound to a local proves its literal keys until the map changes; `if m.includes(k)` proves `k` (a literal or an immutable local) in its true branch; `m[k] = v` is `mutates m[k], m.size` (`REF012` in a loop over `m`), and writing a value through `for (key, value) in m` keeps the keys (ma-9 loses its `catch`). String keys have their own identity, so `delete("bao")` keeps a reference to `get("ana")` (ma-6).
- **Nested types**: a `type` declared inside an object type is hoisted in the type's scope (`type Town = { people: Pool<Person> = [], type Person = { … } }`); it is not one of the type's functions.
- **Relations** (advanced brief §8): a direct side is typed `T?`, a reverse one-to-one or symmetric side `T?`, a many-to-many direct side `Collection<RelationPool(0), T>` (writable: `add`/`delete` return whether something changed, `clear`), a reverse pool `Collection<RelationPool(1), T>` (read-only, `REL010`). Relation fields are left out of literals (a new element starts unlinked). `T in c` as a type elsewhere (a parameter) is `T`, and the parameter is a reference. Pairing happens at the end of the file; `REL001` is not reported for a direct side whose reverse side was already reported (`REL007`, `REL009`); `REL003`/`REL019` are reported on the direct side only. `Analysis::relations`, `relation_fields`, `relation_writes` and `relation_unlinks` give the backends the relations, the written sides and the removals to unlink (see `analysis.rs`).
- **Not yet** (relations): owner-path substitution in reference types (`(T in o.C)?`), `use` of a relation field designating the target, the linked list of the relations page (adv-8.10-15: references returned by a function, `invalidates` of a reference parameter). The native backend lowers pools and columnars since its third shift, relations since its fourth. Implied effects: see "Implied effects of relations" below; relations across files and reactivity: "Relations across files and reactivity".
- **Brief corrections**: po-2/3/4, cm-3/5, ma-7, adv-8.10-02/09/10/11/12 repeat the declarations of the cases they continue; ar-17 and the 5.5/5.6 cases lose the quotes and the comments of their `prints`.
## Compile-time evaluation (interpreter, advanced brief §12)

- **The crate**: `fa-interpreter` (`packages/interpreter`) knows nothing of the analyzer: it evaluates *lowered* code (`ir::Expr`, functions named by opaque keys) through a `Host` trait. The analyzer lowers its checked tree (`comptime/lower.rs`: slots, globals, calls in parameter order, arithmetic carrying the range of its result under the target) and is the host, so `fa-analyzer` depends on the interpreter and every analysis can evaluate (no host to install). Values are copy-on-write (`Arc` + `make_mut`), `Send`, plain data the backends embed.
- **Evaluation happens in the walk**, once per construct: a `static` when its declaration is analyzed (on demand when hoisted), an `@` call after its call is checked, an `@if` condition, an `@for` iterable, an `@test` body after it is checked; the functions they call are analyzed by then (on demand) and lowered lazily (memoized per session). A function whose analysis is still in progress (a cycle through compile-time code) can't run: `AN001`.
- **Bounds** (D26): one step per evaluated lowered expression, 100 million per evaluation; nested calls are bounded at 10 000 (`META003`, like the steps); 256 nested type-function applications (`META004`). Fa calls use explicit heap frames, so the configured call-depth limit is independent of the native stack and address-space limit. The 256 MB heap budget also counts execution nodes, continuations and call frames.
- **Explicit interpreter continuations** (2026-11-06, review finding 42): checked IR is indexed once per reached function, retaining evaluation order and expression identities. Calls, defaults, closures, control flow and built-ins with callbacks suspend into an explicit continuation stack; a callback recursively using `map`, a predicate or a comparator never grows the Rust call stack. Preparation and resumption consume no evaluation steps. Only a loop, function or thrown-error handler intercepts its corresponding control flow, and a failed callback leaves a mutated collection unchanged. The reusable evaluation pool keeps a 64 MiB stack for host/lowering operations, with allocation fallback, but never lowers the Fa depth limit. Tests reach 9 000 non-tail calls on a 256 KiB thread stack and retain the exact depth, step, heap and diagnostic limits.
- **Purity** (`META002`) is checked statically before running: the lowered code and every function it may reach (transitively, memoized) must not contain an impure primitive: `console`, a module-level `mutable` (read or written), a requirement, `arguments`, `provide`. Throwing is allowed: an uncaught error is `META005` with the error's `toString()`; a stop (a failed `assert`) is `META005` too; an integer overflow is `META013` (D49: on a JavaScript target an `Integer` is bounded by ±(2^53 − 1), `Int64` and wider by their width).
- **What is known at compile time** (`META001`): in a `static` value, the arguments of an `@` call, an `@if` condition or an `@for` iterable: literals, statics, `target`, `configuration`, `@` operations, and the locals declared inside the expression itself (a `do` block, a lambda's parameters). Module-level `let` values are not (the brief's `let count = readInput(); @add(count, 4)` is `META001`), but a function called at compile time may read immutable module-level values (evaluated once, their initializer pure). A call without `@` inside a `static` value is evaluated too (the `@` marks where evaluation starts, and the whole value is compile-time already). In a `static` value an error is a compile error, so no `try` is needed there.
- **The type of a static** is its annotation, else the exact type of its value (`comptime::exact_type`: literal scalars, objects of exact fields, arrays of the union of their items, widened beyond 8 distinct items), except a value of a named type (an object type with a name, a union, an enumeration), which keeps it so its functions apply. A static holding a function is `AN001` for now.
- **`@if` / `@for`** (D22): only the kept branch of `@if` is analyzed; `@for` is analyzed **once** with the variable typed by the items' type, and unrolled by the backends (`Analysis::unrolled`). Per-item analysis (an `@if` or an `@readFile` on the loop variable inside the body) is not supported yet. An `@for` over a range bounded by a compile-time parameter of a generic function stays a loop (the parameter is known per instantiation; the generic body is checked once).
- **Per-target analysis** (D22): a session analyzes for one target (`Session::set_target`, `bun` by default; `fa build --target=…` and the LLVM backend set theirs, `native-freestanding` is `native`). `fa check` analyzes again for each other target of the configuration (`web`, `bun`, `native` for a standalone file) only when a file read `target` or `configuration` (`Analysis::reads_target`), and adds the diagnostics not already reported, with the target named.
- **`configuration`** is the configuration merged for the target over the defaults of `PackageConfiguration` (`configuration::defaults`), typed exactly (an optional field that isn't written is absent from its type); a standalone file sees the defaults.
- **Build inputs**: `@readFile`/`@readDirectory` paths are relative to the reading file's folder and stay inside the root (`META008`; absolute paths and `..` beyond the root), missing is `META009`; the module resolver reads them (`ModuleResolver::read_input`/`list_input`, in-memory files for tests); the paths read are `Analysis::build_inputs`. A `@readDirectory` entry's `path` is the argument joined with its name (D28).
- **`@typeToString(T)`** is the spelling at the use site (D49, `check/spelling.rs`): a name as written with its arguments (`UserId`, `Point(Integer)`), an anonymous type in the order it is written, a type built by a spread (directly, or a type function of one applied) as its fields in spread order; the rest as displayed. The brackets of type applications come from `types::display::ARGUMENT_BRACKETS` (the `<…>` flag day changes that constant); **`@typeToSchema(T)`** builds the `Schema` value of `types/types-at-runtime` (`Schema.Named`, `Schema.Object`…), but `Schema` is not a prelude type yet: its static type is unknown, and `TypeFromSchema` is not implemented.
- **Type functions with logic**: `if` on a value parameter, `when` on a type parameter (`is`: the whole type satisfies the pattern) and `do` (its last expression) are checked generically at the declaration and *selected* at each application, the condition evaluated with the value parameters bound.
- **`@test`** runs while checking a test file (`fa check`, `fa test`); a failure is `TEST003` at the test.
- **Computed configuration files** (replaces `CFG007` of D37): when the literal evaluator finds a computed export, the file is walked like a program (it sees `Target` and its own `let`s and functions) and its export is evaluated on the interpreter, then checked against its configuration type as before; only a value a configuration can't hold (a function, a map) is an error.
- **Backends**: JavaScript emits constants (scalars, strings, arrays, tuples, objects, primitive sets and maps; members and ranges not yet), nothing for a `static`, the kept branch of `@if`, and the body of `@for` once per item in a block binding a `const`. LLVM (minimal hook while it is reworked): scalar and string constants, `static` declarations and `@if`; `@for` and composite constants are unsupported there.
- **Brief corrections**: adv-12.8-12 names its function `spin` (`loop` is a keyword); adv-12.8-03 stays pending (`std.time` isn't in the prelude); adv-16.5-02 now computes its configuration (no `CFG007`). Spreads in array literals (`[...targets, "bun"]`) are analyzed (needed by the configuration guide).

## Formatter (`fa format`)

The formatter is `fa-formatter` (`packages/formatter`): it parses a file and prints the tree back, with every comment of the source. It refuses a file with a syntax error. `fa format [<file or folder>...] [--check]` formats the given files, every `.fa` file of the given folders (without the hidden folders, `build`, `node_modules` and `target`), or, without a path, the workspace or package of the current folder; `-` formats the standard input. The language server answers `textDocument/formatting` with it (one edit of the part that changes; the editor's tab size is ignored).

- **Width**: 100 columns, a tab counting for 4 (like the TypeScript code of the repository). Lines are indented with tabs. A line stays longer when it can't be broken (a string, a `-` chain, a trailing comment, which never counts in the width).
- **Breaking**: a call, a parameter list, a list, an object (literal or type) or a pattern is written on one line if it fits, otherwise with one item per line and no commas (syntax basics: newlines separate items). The one exception: an item starting with `.` (an implicit member) or with `in` keeps a comma before it, since such a line would continue the previous one.
- **Written over several lines**: an object, an object type, a list, an object pattern, a block of one statement and a chain of calls written over several lines stay over several lines; written on one line, they stay on one line when they fit. Calls, parameters and operations only follow the width. So both `let point = { x = 1, y = 2 }` and the broken form are formatted, as the syntax basics page allows ("pick one style per literal").
- **Blocks** are written over several lines, except a block of a single statement written on one line (`if valid { level } else { 0 }`), and likewise a `when` of a single branch written on one line (`when V is { String => Integer }`). An empty block, object or list is `{}`, `[]` (the documentation used `{ }` and `{}`).
- **Operations** break before their operators (a line starting with an operator continues the previous one): `isAdmin` then `or isOwner` on the next line, like the chains of calls. A subtraction never breaks (a line can't start with `-`), nor `..`, `->` and the `in` of a reference type; a union breaks only as the value of a type declaration, the arguments of a type (`Map<String, Integer>`) never. An operation with an operand that holds a block (`a + do {`) keeps its operators on their lines.
- **Signatures**: a return type and the `throws`, `requires`, `mutates`, `invalidates` clauses written on one line stay on one line; when the signature doesn't fit, its parameters break first (`(` / `request: Context` / `): { ...Context, ...Logged } => {`), as Prettier keeps a return type whole. A list, an object or a lambda written over several lines as the last argument hugs the parentheses (`Task.all([` … `])`).
- **Chains of calls** (`users.filter(…).map(…)`) with two calls or more break before each `.` when they don't fit (or were written so).
- **Lambdas**: a lambda with a block, an object or a list as the last argument of a call hugs its parentheses (`items.map((item) => {`), as a lambda with a block as the first argument (`setTimer((item) => {`, `}, 30)`). A body after `=>` (of a lambda, a `catch`, a `when` branch) that doesn't fit goes to the next line, indented, unless it opens a block.
- **Comments** are never dropped. A comment keeps its place: on its own line before a statement or an item, at the end of the line of the code before it, after an opening bracket (`for item in items { -- error: …`). One written where no line can end (`let a = -- note` then `5`) moves to the end of the statement (`let a = 5 -- note`). The lines of a block comment are re-indented with the code. A trailing comment follows the code after one space, and the comments ending consecutive lines are aligned in a column (lead's arbitration below).
- **Blank lines**: at most one between two statements, items or comments, none at the start or the end of a block or of the file; a file ends with one new line. The blank line between a comment and a declaration is kept, since it decides whether the comment documents the declaration.
- **Literals** are kept as written: the digits of numbers (`0xFF`, `1_000`, `1.5e9`), the escapes of strings, the lines of a multi-line string. `\r\n` becomes `\n`, in strings too (strings page). Parentheses are kept as written.
- **Canonical rewrites** asked by the documentation (`Options::rewrites`): `Percentage(width + margin)` is `(width + margin)%` and `Percentage(50)` is `50%` (numbers page); `score is in 0..60` is `score is 0..60` (ranges page); `-2.4.abs()` is `(-2.4).abs()` (numbers page); `({ name, greeting }: { name: String, greeting: String })` is `({ name: String, greeting: String })` when the pattern lists the fields of the type without renaming them (defining functions); `let point: Point = Point { … }` is `let point: Point = { … }` when the two types are written the same (declaring types); `when` branches separated by commas go on their own lines; `a-1` is `a - 1`.
- **Field shorthand**: `{ id = id }` is written `{ id }` in object literals (not in types), since the objects page makes the shorthand the way to write it.
- **Not done**: `Array.from(…)` where the context gives the type (arrays page) needs the types of the analyzer, which the formatter doesn't run.

## JavaScript backend (third shift)

- **References** (`codegen-js/src/generate/references.rs`, advanced brief §6.6): `use x = place` of an object or a collection (optional or not) is `const x = place` (the JavaScript reference); `mutable use` is a `let` that `reuse` reassigns. A primitive place (numbers, strings, unions, enumerations) is never boxed: the container and the key are evaluated once (a local name stays a name, since reading it again reads the same Fa place; an unproven index is checked and normalized once), each use of `x` is the place (`player.score`, `items[$t0]`, `counts.get($t1)`, written with `counts.set`); a `mutable use` of one is a pair of `let`s `x$o`, `x$k` that `reuse` reassigns (`reuse x = none` empties `x$o`). References returned by `map.get`, `map.getOrInsert` and `array.get` are places too; other calls returning a reference to a primitive (`find` on an array of numbers, user functions) are `AN001` for now. A `mutable use` of a whole primitive local is `AN001` (JavaScript can't designate a local). A module-level reference read by functions keeps its pair in module-level `let`s, prepared before the functions are generated.
- **In-place writes (D60)**: a whole write of an object or a collection through an object reference, or into a place whose root a `use`/`mutable use`/`reuse`/`provide` of the file designates, is `faAssign(place, value)` (fields assigned, nested objects of the same kind kept, collections' contents replaced); other places, union and optional places, and values of maps are replaced. The roots are computed once per file (conservative: no flow); a `for` variable doesn't make its collection a root (a whole write of an item of the collection a `for` iterates, while the variable is live, is the one case left).
- **Map values as places**: `map[key] op= value` reads the value (`KeyNotFound` when not proven present) and writes it with `map.set` (it wrote a JavaScript property of the `Map` object before: a silent bug).
- **Requirements**: hidden trailing parameters in `FnSig::requires` order (the body's `Requirement { index }` symbols take their names; an inferred requirement gets the requirement's name). A call passes `Analysis::requirement_args`: a `provide` of a composite value or of a computed one is a `const <key>$p` evaluated once at the statement; a `provide` of a primitive place is read again at each call (an alias, so a later write of the place is seen); `Own(key)` is the innermost enclosing function's hidden parameter of that key (lambdas see it as a JavaScript closure). With hidden arguments every regular slot is passed (an omitted argument as `undefined` or `faOmitted`). With a variadic parameter, the hidden arguments follow the variadic ones and the function takes them off the end of its rest parameter (`const [logger] = names.splice(names.length - 1)`).
- **Escaping closures** (`Analysis::escapes`): before the closure, each capture that may change after its creation (a `mutable` local, a `for` variable over a collection, a reference) is copied into a `const name$copy` (the generated copy function for a composite), which the closure reads. Top-level values of a standalone file are module values, never captured: an escaping closure sees their later writes.
- **Moves** (`MOVE`, D15): a read flagged `MOVE` is never copied (bindings, assignments, returns, items given to `push`/`add`), and doesn't go through `faCopyInto`.
- **Pools and columnars**: a `Pool`, `GrowingPool`, `Columnar` or `GrowingColumnar` of objects is a JavaScript `Set` of these objects (as `collections/pools.md` says for pools): a reference is the object, `add` is `faAdd` (stores and returns the element, a copy of a value read from a place), `delete(element)` and `take(element)` go by identity, iteration is insertion order (the slot order of a fresh columnar), a copy copies each element. An `OrderedColumnar` is an array of objects with the array's methods (`add` appends). The column layout of `collections/columnars.md` (typed arrays per field, slot indices as references) is not implemented: the `Set` gives the same observable semantics, at the cost of the single-field loops' speed. Pools and columnars of primitive values are `AN001`. Brief correction: po-7 adds the three humans its comment says the pool holds.
- **`for (key, value) in map`** is `for (const [key, value] of map)` (`Map` and `FaHashMap` both iterate entries); a value written through the loop variable (ma-9) is an alias of `map.get(key)`, written with `map.set(key, …)`.
- **Relations** (advanced brief §8.8, `codegen-js/src/generate/relations.rs`): the sides are properties of the elements: a direct side, a reverse one-to-one side, a symmetric side and an owner field hold the object or `undefined`; a many-to-many direct side and the `Pool` reverse sides a `Set` (`new Set<>` in every new element). A write in `Analysis::relation_writes` is `faRelateOne(holder, direct, reverse, target, many)` (one-to-many, one-to-one, symmetric) or `faRelateAdd`/`faRelateDelete`/`faRelateClear`; an owner field is a plain write; a literal given to `add` that sets direct sides is linked right after `faAdd`. A removal in `Analysis::relation_unlinks` calls `faUnlink(element, table, owner)` first, the table (a module-level constant) giving per relation its kind and the role of the removed element (holder or target: the relation's collections are matched with the receiver by field name or module declaration); `clear` unlinks every element, `deleteWhere` each one its predicate keeps out. A relation side given in a literal is a reference, never copied, and so are the items of a many-to-many side's list (`friends = [ana]`, D19: `new Set<[ana]>`, then linked). A copy of an element resets its sides (no links, D18), including a `let` of an element read from a place, which the D15 rule would otherwise share; `faUnlink` empties the sides of the element it unlinks, so `take` returns an element without links; a copy of a type owning related elements is `faCopyGraph` (every object copied once, links relinked to the copies, §8.5). Printing and `==` skip the sides (D21): such a type always gets a typed formatter. Brief correction: adv-8.10-12 moves its comment off the `prints:` line.
- **`fa build` minifies by default** (decision above): `--minify=true|false` (a bare `--minify` is a usage error that names both), the package's `build.minify` otherwise, every module of a program minified separately (imports external). Without Bun, the default build stays readable and says so; an explicit `--minify=true` fails.
- **Wrapping without overflow checks**: a value the analyzer range-checks at a sink (`SINK_CHECK`) of 32 bits or fewer wraps there (`(x << 24) >> 24`, `x & 255`, `x | 0`, `x >>> 0`), like native code truncating its `i64` result; a two-operand product wrapped to 32 bits is `Math.imul` (exact beyond 2^53); compound assignments wrap their result. Tested by `overflow-wrapping.fa`, which also runs natively.
- **Size**: `faFormatError` prints the fields of an error with `faQuote` and `String` only (the runtime's errors hold numbers and strings), so throwing or reporting an error no longer brings the whole printer: one `Integer.parse` program goes from 7.4 KB to 4.8 KB (3.7 KB to 2.5 KB minified). A generated error class with composite fields overrides `toString` with `faFormatErrorFields` (the generic printer). `a // b` and `a %% b` with a divisor proven non-zero call `faFloorQuotient`/`faFloorRemainder` (and the bigint ones), without the zero test nor `DivisionByZero`. Removed, never emitted: `faLog`, `faLogError` (`console.js`), `Cancelled` (no program can build one yet). `faAssign` is now emitted (D60) and tested.
- **JavaScript `when` of 64 arms or more**: an `else if` chain is a nested statement for the JavaScript parsers, and Bun overflowed its stack on 20,000 arms. From 64 arms (`FLAT_WHEN_ARMS`), a `when` is a `switch` on the subject when every test compares it with a constant (a literal, an enumeration member, `none`) and no arm has a `break` (which would leave the `switch`), otherwise a labeled block of `if`s, each arm ending with `break $label`. Shorter `when`s keep the `if` chain.
- **JavaScript 64-bit integers stay bigints** (checked for the Goose suite): the `UInt64` values of its xorshift generator, of FNV-1a and of the seeds use the whole 64-bit range (the analyzer's intervals are the full type), so no rule "a sized integer whose interval fits ±(2^53 − 1) is a number" applies to them, and none was implemented. Cheaper bigint code instead: a shift by a proven amount is inline (`BigInt.asUintN(64, v << 13n)`, `v >> 7n`, `13n` for a literal amount; it built a `BigInt` of the amount and went through `faBitwiseResult`), `bitNot` too, and `a %% b` / `a // b` with `a >= 0` and `b >= 1` proven are `a % b` and `a / b`. Each bigint operation still allocates on the heap (about 1 µs per xorshift step on Bun): a representation of 64-bit values as two 32-bit numbers would be about 4 times faster, but changes every place a 64-bit value crosses.
- **Bun memory of `push` and `sieve`**: `sieve` keeps its `Uint8Array` (123 MB peak RSS at the default size; its failure was the memory of the parallel run). `push` still fails under a 4 GB address-space cap: its 32 million items alone take 1.56 GB, but the generator's dead bigints (about 9 per item) make the heap grow past the cap before a collection; the items' representation is not the cause (a class or a literal take the same 50 bytes per item).
- **Shared lowering, first helpers** (`fa_analyzer::lower`): `index` (`IndexAccess::{Checked, FromEnd, Direct}`, and the interval of an index), `copies` (place roots, conditional values, `MOVE`, the D15 decision, given whether the type owns memory on the target), `calls` (the written position of each argument value: the order of evaluation), `when::arm_bindings` (the names an `as` binds, paired with fields by name: the JavaScript backend paired them by position and scanned every symbol per arm). The JavaScript backend uses all four; the LLVM backend can adopt them as it is touched. A proven index that may be negative is now read with `items.at(i)` (it went through `faIndex`).

## JavaScript backend (performance)

Measured on Bun 1.4 against the benchmarks of `benchmarks/` (medians, A/B in the same session); each rule keeps the observable semantics and has a golden test (`codegen-js/tests/golden/performance.fa`) and an end-to-end program (`cli/tests/programs/fast-paths.fa`).

- **Byte arrays** (`generate/typed_arrays.rs`): a `mutable` local `Array<Boolean>` declared empty (`[]` or `Array.from([], capacity = …)`) and filled by the next statement, `for 0..n { flags.push(<literal>) }`, is a `Uint8Array` (`new Uint8Array(Math.max(n, 0)).fill(1)`; `Math.max` left out when `n` is proven non-negative) when every other use, in the function that declares it, is an item read, an item write (`flags[i] = value`) or `flags.length`: no method, loop over it, copy, argument, return, print, capture by a nested function, reference, compound or whole write. A read is `flags[i] === 1` (a `Boolean` again), a write stores `true`/`false` as `1`/`0`, and the index checks (`faIndex`, `faIndexSet`, `at`) work on typed arrays: nothing outside the function sees the typed array. The sieve's 100,000,001 flags take 100 MB instead of 800 (1.6 GB of peak memory with the growth copies): from 4.2 to 1.2 times Rust's time. Other typed arrays are not used: JavaScriptCore already stores an array of `Float`s unboxed, and an array given to a function (nbody, spectral-norm) would need an interprocedural rule; the columnar layout of `collections/columnars.md` stays unimplemented for the same reason.
- **Quotients by a power of two**: `a // 2^k` (a constant divisor, `k` ≤ 52) with a dividend that may be negative is `Math.floor(a / 2^k)`, exact since the division only changes the exponent (spectral-norm: from 3.0 to 1.5 times Rust's time); the non-negative case keeps `(a / b) | 0` and `(a - a % b) / b`.
- **Sorting**: `faArraySortInPlace` (and `sort`, which copies first) is a stable merge sort written in JavaScript (insertion-sorted runs of 16, then merges), no longer `Array.prototype.sort` through `faComparator`: Bun calls a comparator from C++ while it inlines it into JavaScript, 25 % faster on sort-objects' million records (with the other changes, from 5.7 to 4.6 times Rust's time: the rest is the cache misses of a million objects and their strings). The comparator's sign decides (a number or a bigint, NaN equal); the items are sorted in a copy written back at the end, so a comparator that throws leaves the array unchanged. The natural order of number-represented integers is `faSortIntegers` (a `Float64Array` sort copied back, without comparator calls: 450 ms to 30 ms for a million; equal integers are indistinguishable, `-0` is the integer `0`), of floats `faSortFloats` (`a - b`, which is `faCompare` on numbers, NaN included), of strings `faSortStrings` (the merge sort with `faStringCompare`).
- **Strings**: `faStringCompare` walks the code units and reads code points only when the first difference is between a surrogate and a unit above `U+D7FF` (it ran two regular expressions per comparison); `faIsSimpleText` tests a text of 256 units or more with `TextEncoder.encodeInto` by chunks of 16 KiB (ASCII when each unit took one byte, then no `\r`), fifteen times faster than the regular expression; `faStringSplit` of a simple text is JavaScript's `split` (every position is a boundary); `padStart`/`padEnd` are JavaScript's methods when the receiver and the filler are proven simple (ASCII literals without `\r` or `\`, numbers and booleans converted by `toString()` or interpolated, templates of them). string-building: from 2.0 to 1.65 times Rust's time.
- **Measured without gain, not done**: `map.getOrInsert` with one lookup fewer (word-count's time is JavaScriptCore's `Map`: hashing fresh rope keys and the cache misses of a 100,000-entry map, 300 ns per access against 40 ns for an array); indexed loops instead of `for…of` over arrays of objects (nbody); `faArraySortInPlace` without `faComparator` but still native (9 %, below the merge sort's 25 %). fib, mandelbrot and nbody are plain number code already: what remains is the engine's (boxed fields of objects, calls).

## Formatter (lead's arbitration)

- **Trailing comments are aligned** in a column over a run of consecutive lines that all end with a comment (like `gofmt`), as the documentation writes them; a blank line, a line without a trailing comment or a change of indentation ends the run (lead's decision: like `gofmt` within a block, so the alignment never depends on the width of a tab). (Overrides the first version of the formatter, which didn't align them.) Done after printing (`document::align_trailing_comments`): the comments don't count in the width, so the layout doesn't change.
- **Empty braces** are written `{}`; `{ id = id }` becomes `{ id }`. Examples meant to show a warning are formatted like any code.
- `=> { ...request, auth = "t" }` is a block (the reference: a lambda body `=> { … }` is a block), not an object literal: write `=> Request { ...request, auth = "t" }`.

## Reactivity

- A function that receives a reactive place gets one extra JavaScript instance `name$r`, taking a source per parameter (`null` for a plain argument), not one instance per combination (advanced brief D24). A watch's cleanup copies the reactive values it reads. Writing a map entry notifies the map's size only when the size changed.
- **Natively** (`src/lower/reactivity.rs`, the "reactivity" section of `fa_runtime.c`, fourth native shift): the same push-pull algorithm. A `reactive` value's source is in a global (top level) or an alloca; a `reactive` field's source is kept by the runtime per object address. `derived` and `watch` bodies are functions of their observer, reading the locals around them through an environment of pointers, or of copies for `mutable` locals not read for their reactive fields that can be copied (made when the observer is declared; a unique one is referred to: native-double-destroy); a derived value keeps its value in a block of its observer. A function given reactive places is **one** function, not two instances: its callers set the sources of its parameters in the runtime right before the call (null for a plain argument) and it reads them as it starts. A `watch` outside the module's top level is disposed by a cleanup of its block. Sources and observers are freed at the end of the program only (a disposed watch block stops running; a loop creating watch blocks keeps their memory until then). The 100-round stop prints the JavaScript message.
- **Disjoint references** (native, `src/lower/aliasing.rs`): `for body, i in items { for j in i + k..… { use other = items[j] … } }` (a literal `1 ≤ k ≤ Int64.maxValue - LENGTH_MAX`, `items` a local not assigned in the loop) gives the loads and stores through `body` and through `other` two alias scopes that exclude each other, declared again at each round of the outer loop (`llvm.experimental.noalias.scope.decl`): LLVM keeps `body`'s fields in registers across the inner loop (nbody). The upper bound uses the implementation limit `LENGTH_MAX = 2^48`: `i + k` must not wrap before its index is normalized, even when overflow checks are off (2026-11-06).

## Workspaces, dependencies and development mode

- **Selection** (D44): `check`, `build`, `test`, `develop`, `preview` (and `run`) take a `.fa` file, a folder, or the `name` of a package of the closest workspace (`CLI004` lists the packages). Without one, the closest `package.fa` or `workspace.fa` above the current folder decides: a package alone, or every package of the workspace that implements the command (`check`/`format` all, `build`/`develop`/`preview` those whose entry file exists, `test` those with a `*.test.fa` in `library/` or `application/`); each one is announced on stderr (`fa check: package `api` (packages/api)`), and the command fails with the first failing code. Package names must be unique (`CFG004`); a `package.fa` inside a package is `CFG006`. `fa new workspace [<name>]` writes `workspace.fa`, `dependencies.fa` and `packages/` (D46).
- **Dependencies as mounts**: the CLI resolves the dependencies, then gives the analyzer a `fa_analyzer::mounts::MountedResolver`: the package's own files, then its keys, each dependency mounted under the module prefix `$dependencies/<id>/` (`shared`, `farm@4.2.1`, `<file>-<hash>` for remote code), with its own keys. A key resolves to the `library/` folder of a package or repository, the export of a remote file, or the root of a remote folder; the dependencies of a dependency are only visible in its files. The JavaScript backend writes the dependencies' modules under `$dependencies/` next to the others. A key that is a root entry name is `DEP005`; a dependency whose `package.fa` doesn't list the target is `DEP009`.
- **Sources**: `"../x"` must be a package of the workspace (`DEP008`); outside a workspace, a folder holding a package (below). Git: `github:o/r@range`, `gitlab:o/r@range`, `git+<url>@range` (the `@` of a user name is not a range); remote: `https://`, `http://`, and `file://` (for tests and local mirrors). `DEP004` for an unversioned Git source or URL (a URL is versioned when it holds `1.2`, `@1` or `v1`). A `DependencySource` object with `generate`, and a computed `dependencies.fa`: see "`DependencySource.generate`" below.
- **Resolution** (§17.2): all the packages of a workspace are resolved together (one lockfile at its root, one version per repository and major for the whole workspace); a package outside a workspace has its own lockfile. A locked version is kept while it satisfies every range of its major; otherwise, and for `fa update`, the mirror's tags are read (the mirror is fetched again when no tag fits). `fa update <key>` re-resolves the repositories and URLs that key names (every major of a repository). Unused entries leave the lockfile. Tags `4.2.1` and `v4.2.1`; a tag whose `package.fa` has another `version` is `DEP003`.
- **Lockfile and cache** (D45): `dependencies.lock` is written only when it changes (never created for a program without remote sources), sorted by source then version. The cache is `$FA_CACHE`, else `$XDG_CACHE_HOME/fa`, else `~/.cache/fa` (`~/Library/Caches/fa`, `%LOCALAPPDATA%\fa`): `git/<hash of the URL>.git` mirrors (`git clone --mirror`, `git fetch`), and `sources/<sha256>/` the content (Git: `package.fa`, `dependencies.fa`, `library/` of the commit, read with `git ls-tree` and `git cat-file`; a remote file: its bytes; a remote folder: `manifest.fa` and its files), written to a new folder and renamed. Every command checks the cached content against the lockfile's hash (a damaged entry is fetched again); content fetched again that differs is `DEP001`, named by its key. Remote URLs are fetched with `curl`. SHA-256 is implemented in the CLI (`sha256.rs`) to avoid a dependency. `FA_GITHUB_BASE` / `FA_GITLAB_BASE` replace the hosts (tests).
- **Development mode**: `fa develop` polls the files (150 ms, `FA_WATCH_INTERVAL_MS`) of the package, of the workspace packages it depends on and the root files of its workspace; an edit of its own sources goes through `Session::update` (the file, then its readers), anything else (a file added or removed, a configuration file or the lockfile, another package) reloads the package. Without errors, the changed modules are swapped in the running program when possible (hot reloading, below), else it is compiled again and **restarted**, with the reason; with errors, they are printed and the running program is kept. `--target=web` and `--target=native`: below. `fa test --watch` reuses the watcher and runs every test of the package again (not only the affected ones). `FA_DEVELOP_RUNS=<n>` ends the command after `n` runs (tests).
- **Hot reloading by module swap** (D43, `src/hot.rs`): `fa develop` generates a development build (`fa_codegen_js::Options::hot`): every module reads the declarations of the other modules through a registry entry per module (`import * as $h$m from "./greet.js"; const $h = faHotModule("library/greet.js", $h$m)`, uses `$h.ns.greet(…)`: two property reads per use, development builds only; ES live bindings can't be repointed), and `main.js` registers the modules with values and connects to the channel of `fa develop` (`faHotListen`): a local TCP socket on 127.0.0.1 whose port `fa develop` gives in `FA_HOT_CHANNEL`, the same mechanism on every system (no signal, so Windows works; the program's stdin stays its own; the socket is `unref`'d and doesn't keep the program alive); a request is the line `swap`, its answer a line of JSON. While the program runs, an edit of the package's own sources (no file added or removed, no configuration, lockfile or other package: those restart as before) is analyzed incrementally and the whole program generated again; the modules whose code changed are swapped when (1) they are all edited files: a change that reaches the code of another module (renamed or removed export, other union tags…) is an interface change, (2) the type declarations of the edited files have the same text: values of the old shape may be kept elsewhere, (3) the program has the same modules and the same runtime helpers (`$runtime.js` is not swapped), (4) it has no worker, (5) no swapped module has `watch` blocks (they would run next to the old version's). Otherwise it restarts and says why (`restarting (a type of `library/greet.fa` changed)`). A swap writes the new modules next to the old ones (`greet.hot<N>.js`) and `$hot.json`, asks Bun on the channel, which imports them, points the registry entries to them and calls, in initialization order, the initializers of every value of a swapped module, of the values whose initializers read one of those (`Session::initializer_reads`), and of the values new to the program; the other values keep theirs. A failure (an initializer that throws, a module that doesn't load) or no answer in 10 s restarts. Code already running in an old module (a loop of the entry function, a closure) keeps its version: only the calls through the registry reach the new code. `develop.hotReload = false` restarts. **Reactive state** survives by declaration path (`<module path>#<name>`): the source of a module-level `reactive` value is kept (`faHotKeep`: its observers stay subscribed), and the initializer of a swapped module's `reactive` value takes the value of the previous version (`faHotValue`) instead of running. **Tests**: after a swap, or a restart or new run caused by edits of the package's own sources, the test files that read an edited module (directly or through other files, `Session::readers`; an edited test file itself) are compiled and run, each in a Bun process (`run_test_processes`), while the program goes on; the granularity is the test file, not the declaration. Fixed on the way: a module-level `reactive` or `derived` value was not in the interface (`check/interface.rs`), so the initialization order skipped it and a function of its module read it uninitialized in a program of several files.
- **`fa develop --target=web`**: the hot web build is written into the cache and served by a development server (`src/develop_server.js`, run by Bun) on `develop.port`, with no-store headers: `/` is the build's `index.html`, else a page loading `/main.js`. The pages connect to the WebSocket `/$fa-hot` (`faHotListen` in a browser), and the server connects to the channel of `fa develop`: a `swap` is sent to every page (each runs `faHotSwap`, the manifest fetched), the first page's answer is relayed (with no page open, the swap counts as done, the next page loads the new modules); when a swap isn't possible, the new build replaces the old one in the served folder and the server asks the pages to reload (`reloading the pages (…)`); the server stays up and exits when `fa develop` does. `develop.open` opens the page in a browser when the server starts (`xdg-open`, `open`, `start`, or the command `FA_OPEN_COMMAND` names; the URL is printed when none can run).
- **`fa develop --target=native`**: `fa` hands the command to `fa-native`; each start builds the executable with `build_native` in development mode into a cache folder per package (`develop-native-<hash>`), so the units whose code didn't change come from the object cache, then starts it; it prints `built for native in <n> ms`. No hot reloading natively: every change rebuilds and restarts. Measured (release build, a generated package of 100 files and 20,557 lines, `benchmarks/compiler/generate.ts --files 100 --lines 200`, 6 cores): the first build from an empty cache 11 s; then, after an edit of a body never compiled before, 1.1 s for a leaf file and 1.2 s for a file 90 files read (0.7 to 1.0 s in a session whose cache already holds the program); with nothing changed 0.7 s.
- **Object cache keys of development builds per unit** (lead, fine-grained): a unit's key no longer hashes the whole-program facts. Its lowering records every fact it consults (`facts::FactLog`: the kind, the key and the answer, through `ProgramFacts::consulted`: dense maps, maps deleted while iterated, the failed proof claims), written next to the object (`<key>.facts`, sorted, so deterministic); the object is reused only while every recorded fact has the same answer (`cached_unit`), so a change of a fact rebuilds only the units that read it. One object per key: a unit whose fact changes back is compiled again. The runtime object's key holds no fact either (it reads none): it was compiled again (6 to 7 s) at every change of the facts. `FA_SPLIT_TRACE=1` prints the units compiled and the time of the units, the instance waves, and the entry and the link. Tested by `codegen-llvm/tests/object_cache.rs`.
- **`@import` in remote files and folders**: the files a remote source fetched are scanned for `@import`s, resolved as the dependencies of that library (a remote file still sees no other dependency). A Git repository only such an import asks for is chosen on demand, for that request alone (not unified with the ranges of the rest of the program). A dependency folder used whole (`use { openapi } = @import("github:…")`, `use { cows } = farm`) now reaches every module of the folder (`ModuleResolver::modules_in`, so the JavaScript build writes them).
- **Tooling review (CLI)**: every unknown option says `see fa help <command>`, a second path says to give one; `fa help develop`, `test` and `update` describe the targets of `develop`, the process per test file and `@import` sources; `fa update` outside a package says where to run it. Checked: usage errors exit with 1, the program's code for `run`/`preview`.
- **Interface hash**: the hash of a file's interface includes the node of each exported declaration: the files using it name it by its node, so a body edit that renumbers the nodes re-analyzes them (`Session::update`).
- **`fa preview`**: runs `<package>/<build.output>/<target>/` of the first configured target among `native`, `bun`, `node`, `wasm`, `web` whose build exists and whose runtime is installed; `web` is served by a small Bun server on `develop.port` (an `index.html` of the build, else a page loading `main.js`). Nothing to run is `CLI006`.
- **Path dependencies outside a workspace** (lead): a package outside any workspace may depend on a local folder that holds a package (`shared = "../shared"`), like npm's `file:` dependencies; it is locked by the SHA-256 of its content like any other source. Inside a workspace, a path must name a package of the workspace (`DEP008` otherwise). Implemented: the entry of the lockfile is the path from the lockfile's folder (`../shared`, also for the path dependencies of a path dependency, resolved transitively with their Git dependencies), its hash the D45 hash of `package.fa`, `dependencies.fa` and `library/`; the files are read from the folder itself (not copied into the cache), and a change is `DEP001` until `fa update <key>`.
- **Language server and dependencies**: a package's dependencies are resolved by `fa::editor_session` like `fa check` does (the cache filled, the network used when something isn't cached), except that the lockfile is never written. An error of the resolution is the only diagnostic of the package's open documents, at their first character, with its code (`DEP002`…), as `fa check` prints only it; the package is still analyzed without its dependencies for hover and completion. The warnings (`DEP004`) go to `dependencies.fa` when it is open. The resolution is read again when the editor saves a configuration file (`package.fa`, `dependencies.fa`, `workspace.fa`, `dependencies.lock`: every loaded package below its folder is loaded again), not at each keystroke (a source typed character by character would reach the network each time); a lockfile written by `fa` outside the editor is read at the next load of the package.
- **`fa test` runs each test file in a process** (the tooling line of the to-do list): `main.js` of the tests lists the tests by module (`faRunTests([[module, tests]…], $init, runAsync, argv)`); with `--fa-test-file=<module>` it runs that file's tests only (a `test only` of any file still hides the others: the focus is computed over every file) and ends its output with a line `\u0001fa-test-summary <passed> <failed> <skipped> <not run>`. `fa test` starts one Bun process per test file (processes rather than Bun workers: each one's stdout and stderr are captured whole, and a crash ends only its file), as many at once as cores (`FA_TEST_WORKERS` overrides), prints each file's output in the order of the files as soon as it and the files before it are done, then the counts added up in the format of `faRunTests`. A process that ends without its counts counts as one failure (`✗ <file>: its tests didn't finish (exit code N)`). One test file runs in place, as before. Module-level values are still initialized again before each test; `--watch` goes through the same runner. Without the argument, `bun main.js` runs every file in one process, as before.
- **`DependencySource.generate`**: a `dependencies.fa` whose export is computed (functions, values), or holds `{ source, generate }` objects, is analyzed alone (with a placeholder `package.fa`) and its export evaluated on the interpreter (`fa_analyzer::comptime::host::dependency_sources`); in the package's own analysis, the `generate` functions are left out of the configuration value (`configuration::from_value_without_functions`). The `source` must be the URL of a remote file (`https://`, `http://`, `file://`; a folder or a Git repository is an error naming the expected form): it is fetched, cached and locked like a remote file (its entry in the lockfile, `DEP001` when it changed), then `generate` runs on its UTF-8 content (`run_generate`, the bounds of compile-time evaluation; it must return a `String`). The Fa source returned is the module of the key, stored in the cache by its D45 hash as `<key>.fa` (mounted as `$dependencies/<key>-<hash>/`, shown as `<url> (generated)/<key>.fa`); it is generated again at each resolution (not cached by the source's hash: the function may change with `dependencies.fa`), and isn't in the lockfile (the source is). A failure of `generate` is `DEP010` ("the `generate` of `stripe` failed: …"). With `@import` (below), the function can come from a library, as in the documentation's `openapi` example.
- **`@import`** (architecture/dependencies.md, "Inline imports"): `fa` finds the `@import("…")` calls with a string literal in the files of a package (its configuration files, `library/`, `application/`, `scripts/`), of the workspace's `dependencies.fa`, of the Git libraries and of the path packages, and resolves their sources like those of `dependencies.fa` (Git, remote file or folder; locked in the same lockfile, `DEP004`/`DEP001` alike) under the key `@import <source>` (`fa_analyzer::scan::import_name`: no written name can be it). The analyzer's scan reads the call as that name (used whole), so `use weather = @import("…")` is a name alias of the module (D14) and `use { openapi } = @import("…")` aliases its members; the backends generate nothing for them. The `@import`s of a `dependencies.fa` are resolved and mounted before the file is evaluated (`Bootstrap` in `dependencies.rs`, nested up to 4 levels), so the documentation's `openapi` example works, its entries joining the lockfile. `@import` elsewhere than in a `use` (as a value), a source that isn't a string literal, a local path (`./x`, `../x`: `fa` reports it before the analysis), or a source `fa` didn't resolve (a remote file or folder importing: not resolved yet, a lone analysis) is `META010` with the reason. `fa update <source>` re-resolves an `@import` (it has no key). Untouched: `@extern` (foreign code).
## Foreign code

- **No `rust` target (user decision 2026-11-02)**: Fa compiles with LLVM (`native`, `wasm`) and to JavaScript (`web`, `bun`, `node`), never to Rust source. Rust code is used like any C library: a crate exposing `#[unsafe(no_mangle)] pub extern "C"` functions, built as a `staticlib` or `cdylib`, bound in a `*.foreign.fa` file with `@extern` (or with `fa bind` on a `cbindgen` header), and linked with `build.link` and `build.libraryPaths`. `targets = ["rust"]` in a `package.fa` is an error (`E-TYPE-1`, like any unknown target; `overrides.rust` too) whose message suggests `native` and the C ABI.
- **No `deno` target (user decision 2026-11-02)**: the Deno runtime is considered abandoned, so Fa doesn't compile for it. The targets are `native`, `wasm`, `web`, `bun` and `node`; the server JavaScript runtimes are Bun (the default) and Node.js. Foreign code on JavaScript goes through `bun:ffi` only (the `Deno.dlopen` lowering is removed). `targets = ["deno"]` in a `package.fa` is an error (`E-TYPE-1`, like any unknown target; `overrides.deno` too) whose message suggests `bun` or `node`, and `fa build --target=deno` says the same.
- **A foreign file** is a module whose path ends with `.foreign` (`*.foreign.fa`); a standalone `*.foreign.fa` file is a program, so a single file can bind and use C. A standalone program with a foreign file is checked for `bun` and `native` only (not `web`).
- **`std.c`** is a built-in alias target: `use c = std.c` declares `c`, and `c.Int`, `c.SizeT`… are the integer types of the target's C (LP64 on native and JavaScript hosts, ILP32 on wasm); `c.Float`/`c.Double` are `Float32`/`Float`. `Float64` is accepted as a type name (the table of C types writes it).
- **`CStruct`** is a nominal object type whose fields keep their declaration order (`TypeStore::object_in_order`): the backends lay it out like C without a mapping. `CArray<T, n>` values (2026-11-05) are written as an array literal of exactly `n` items (no spread, `E-TYPE-1`), indexed like an array (counted from the end when negative; `IndexError` unless the index's range is within `-n..n`), written in place, iterated (with an index), `length` (`CArray#length`), copied, compared and printed like arrays. On JavaScript a `CArray` is an array (copied with `slice`); natively it is laid out as a tuple of `n` items (C's layout of `T[n]`), indexed through memory, and a `for` loop runs over an array of its items written back to its place.
- **The passing rules** apply to the calls of `@extern` functions only (`Analysis::extern_calls`, `Analysis::foreign_args`). A callback may take `Pointer<T>` where the C type says `Pointer<Void>` (C converts `void *`), so a `qsort` comparator reads `Int32`s directly. A `mutates` pointer parameter accepts a parameter of the caller too (its effect is then checked like any other).
- **Function types** accept `throws E` and `mutates p` (a whole parameter, by name); other clauses in function types stay unsupported.
- **Move-only**: a type with `destroy` is a `NominalKind::Resource`; a copy of a local holding one moves it (`MEM002` on a later use, like a stopped `Subscription`). `destroy` runs when the native backend drops the value. On JavaScript, a `let` or `mutable` local of a type with `destroy` that no read moves out (`MOVE`: `let second = first`, a returned value) is destroyed at the end of its block (`try`/`finally`, the end of `main` at the top level); a local moved on some paths only, a resource inside another value or a collection, and the old value of a replaced local are not destroyed there (gap).
- **Native ABI**: scalars directly (`signext`/`zeroext` below 32 bits), `CStruct` by value classified for x86-64 System V (≤ 16 bytes in one or two eightbytes, else `byval`/`sret`); other targets reject a `CStruct` by value. A `String` for a `CString` is copied into a zero-terminated block of the runtime allocator for the call (no stack buffer yet).
- **JavaScript**: an `@extern` function binds its symbol on its first call (`faFfiBind`), searching `build.link` (resolved in `build.libraryPaths`) then the C library and `libm`, through `bun:ffi`.
- **`fa bind`** parses headers by hand (no libclang, no C compiler): see the limits in the documentation.
- **Types declared inside a type (2026-11-05)**: `Self.Name` and `Type.Name` (also through a module path, `library.Farm.Error`) reach a type declared in a type's body, in types and values (members, typed literals, patterns, functions, `members`); `Interface::nested_types` publishes them to other files. `type Error = …` is accepted (the token after `type` and before `=` is a name), the word alone stays the prelude's `Error`. A nested type is keyed under its outer types (`Farm.Error`: the C header's `farm_FarmError`); it prints with its own name (`Error.Empty`). JavaScript: the functions of nested types are module functions named `Farm$Animal$make` (also their export names), and a generated error class is tested by its qualified name (`?.constructor?.faName`) instead of `instanceof`, since each module declares the classes it uses (errors thrown by another module were never matched before).
- **C libraries (`build.cLibrary`, 2026-11-05)**, decided where the documentation is silent (simplest behavior consistent with it):
  - *Outputs*: `fa build --target=native` of a package with `build.cLibrary` writes `lib<prefix>.a`, `lib<prefix>.so` (`.dylib` on macOS) and the header into `<build.output>/native/`, and no executable. The API file is the program's entry (no entry function: `MOD015` is skipped for it); every declaration of it is reached. Only `native` builds one: `wasm` and `native-freestanding` are refused by the backend (gap: exports of a wasm module).
  - *The API*: the functions of the exported namespace, in declaration order (its other members are ignored); `<prefix>_<snake_case>` (`parseHTTPRequest` → `parse_http_request`). At the boundary: integers of a fixed width (not `Integer`, nor 128 bits), `Boolean`, `Float32`/`Float64`, `CString`, `CString?`, `Pointer<T>`, `Pointer<T>?` (any `T`) and `CStruct`s by value; not callbacks, `CArray` by value, generic functions (`FFI014`, a new code of the advanced brief, also for an export that isn't a namespace and for errors of several types). `requires` is `REQ006`; a module-level `mutable` value that isn't thread-safe, reached through the calls, is `FFI012` (the program's check of worker code, `worker_diagnostics`); `FFI013` on a JavaScript target only when it is among the package's `targets` (the API file is analyzed per target).
  - *Header*: `<stdint.h>` exact-width types (`c.Int` is an `int32_t`, the same type everywhere Fa runs), `bool`, `const char *` for `CString`; a `CStruct` defined with its fields in order (`typedef struct farm_Point { … } farm_Point;`), an empty one or a Fa value behind a pointer opaque (`typedef struct farm_Farm farm_Farm;`); type names are `prefix_` and the type's name path joined (`Farm.Error` → `farm_FarmError`); a pointer to a type without a name is refused. An `Errors` type is `typedef enum farm_FarmError { FARM_FARM_ERROR_EMPTY = 1, … }`. `extern "C"` guards for C++.
  - *Errors*: a function's `throws` is the members of one `Errors` type; it returns an `int`, 0 on success, else the member's position from 1; its result goes through a last pointer parameter `result` (skipped when `NULL`; a function without a result has none). The message (the error as `console.log` shows it) is copied into a thread-local buffer of 1024 bytes, cut at a character (nothing to free, any thread); `<prefix>_last_error_message()` returns it, `""` before the first error, and a success doesn't reset it (like `errno`).
  - *Load and unload*: `llvm.global_ctors`/`llvm.global_dtors` (`.init_array`/`.fini_array`: target machines are created with `UseInitArray`, through the C++ shim, since `ld.lld` ignores `.ctors`). The constructor initializes the module values in the program's order and runs the API file's top level; the destructor drops them when a drop does more than free memory (`destroy`) or the build is leak-checked (then reports the leaks: `leak: <n> blocks`, 102), and flushes. No stack guard (the host's `SIGSEGV` handler is left alone).
  - *Calls*: the wrappers are `ccc`, external with default visibility, structs by the target's C ABI (the classification of `@extern` calls, shared: `c_function_type`). The library runs in synchronous mode: an `async` function is exported as its blocking version, a started task runs to its end. Each call ends with the flush of `console` (its output keeps its order with C's) and the release of the thread's text builder (a C thread may end after any call).
  - *Visibility*: the shared library exports only the API (a version script); the static library is one relocatable object (`ld.lld -r`, LTO applied there) whose other symbols are made local (`llvm-objcopy --keep-global-symbol`); it leaves `-lm -pthread` and the libraries of `build.link` to the program linking it. The thread-local variables (the runtime's are `initial-exec`) use the general dynamic model in a library, so that `dlopen` (Python's `ctypes`) loads it.
  - *Builds*: per unit (ThinLTO or full LTO for `fa build`, plain objects at `-O0`; the wrappers live in the API file's unit, `UnitSymbols::c_exports`; the entry object defines the constructor and destructor), or as one module (`FA_SPLIT=0`, the fallback). `pointer.value` of a Fa value in a block of `Pointer.allocate` is now a place natively (a method's receiver: `farm.value.countAnimals()`).

## Concurrency without async (advanced brief §14, D23, D31)

- **`std.concurrency`**: `use { Mutex } = std.concurrency` is checked (each name must be a member: `AtomicInteger`, `AtomicBoolean`, `Mutex`, `Channel`, `Ordering`, `ChannelClosed`); the names are known like the prelude's, the `use` is not required yet. `ChannelClosed` is a built-in error (native id 7). Named arguments are accepted for the `ordering` parameter of the built-in methods.
- **Targets**: `for parallel` is `CONC001` on JavaScript and `wasm`. On `native-freestanding` (no C library, no threads) it compiles and runs its iterations in order; a wait that no other thread can end (`lock` of a held mutex, `receive` on an empty open channel, `send` on a full one) stops the program (`stop: deadlock: …`). Thread-safe types work on every target, with one-thread semantics on JavaScript and `wasm`; their waiting methods (`lock`, `send`, `receive`) are `CONC010` there.
- **Writes in a parallel body**: the variable of a `for parallel i in a..b` counts as the iteration's position, like an index binding: `results[i] = …` is the iteration's own place. Reads of a collection written by index are only `T[i]` and `T.length` (`CONC013` otherwise). A call changing a module-level value it reaches by itself is `CONC012`; one changing a value it is given (`results.push(…)`) is `CONC002`.
- **Index proofs**: a copy of a local has the local's length (`mutable results = numbers`), and `index < numbers.length` with `numbers` no longer than `results` proves `results[index]`.
- **Native pool**: one thread per processor but one (`sysconf`), started at the first parallel loop; the calling thread takes part; iterations are taken in chunks of `count / (threads × 16)`; a nested parallel loop, or one started while another runs, runs on its own thread. `parallel(threads = n)` caps the threads of the loop. `pthread_*` are weak references: without them (freestanding) everything runs on one thread.
- **Native runtime state**: the text builder and the small-block free lists of the allocator are thread-local (`initial-exec` TLS, made plain globals on the freestanding target); the output buffer and the free spans are guarded by spin locks; leak counts are atomic.
- **Atomics** are always sequentially consistent natively: the `ordering` argument is accepted and evaluated never weaker. `AtomicInteger` arithmetic wraps (no overflow check).
- **Guards**: natively, a guard holds a handle of its mutex and unlocks at its drop. On JavaScript, a guard declared in a block is released at the end of the block (`try`/`finally`); a guard used as a temporary (`m.tryLock()?.value`, `m.tryLock() == none`, `(await m.lock()).value`, or a positional or named argument) is kept in a temporary and released after its statement, in a `finally` that also handles exceptions.
- **Workers** (D31, blocking calls only): natively, a worker is its state and its calls run on the calling thread, which waits for them anyway; two threads can't call a method changing its state at once (`CONC002`), and the other methods only read it. Its own thread (and the copy of arguments across threads) comes with `start` and `await`. `let other = worker` moves the handle (`MEM002` after); a field read is `CONC008`, a method named `stop` is `CONC008`; creating a worker on another target than `native` is `CONC010`.
- **`for parallel`** (2026-11-05) also iterates growing arrays (each item found with `fa_segmented_at`), pools and columnars (the addresses of their elements taken before the loop, in slot order); the values given with `provide` and the requirements of the function around are passed to the outlined body in its environment, like the locals it uses.
- **`parallel()` views** (2026-11-05): `collection.parallel()` is the collection itself, typed as it, which must be the target of one of `map`, `filter`, `reduce`, `some`, `every`, `sum` at once (else `CONC001`; `CONC001` off `native`; a relation side isn't supported yet, `AN001`; a map has `map`, `filter`, `some` and `every`, over its entries in its order: a function of a key and a value can't combine partial results, so `reduce` is `CONC001` there). The lambdas given to the operation follow the rules of a parallel body (a `ParallelFrame` marked `callback`, whose `return` is its own). Natively, the callbacks run on the threads of `fa_parallel_for` over an array of the items (a view of a growing array, a pool, a columnar or a set), each writing its slot of a result (zeroed first, so that an error drops only what was written); `filter`, `some` and `every` read flags in order afterwards (the copies of `filter` made in order, in the collection's kind); `reduce` folds up to 256 chunks of items from their first item in parallel, then combines the partial results in order from the initial value, so its accumulator is of the items' type (`E-TYPE-1`); `sum` adds in order. On `native-freestanding` the same functions run in order on one thread.

## Compile-time evaluation bounds (memory audit)

- Each compile-time evaluation has a memory budget of 256 MB (less when the address space of the compiler is limited); going over it is `META003`, like the step limit. Text values over 64 KB get the type `String` instead of their exact literal type, and compile-time arrays don't create one type per item.

## Standard library modules, implied effects, compile-time schemas (analyzer gaps)

- **Names of `std`**: the members of `std.concurrency`, `std.time`, `std.fs` and `std.json` are not in the prelude: a file sees them through `use { … } = std.<module>` (its `use`s are scanned once, so a type declared above the `use` sees them too) or names them in full (`std.time.now()`, `std.concurrency.Mutex(Integer)`). A member keeps its registry path (`Mutex#lock`, `File.read`), which the backends match on. Without the `use`, the name is `E-DECL-1` saying which `use` brings it; a user type of the same name hides nothing.
- **`std.time.now(): Integer`** (milliseconds), **`std.fs.File.read(path): String throws FileError`** (`FileError { path, message }`, UTF-8, `node:fs` on Bun/Node/Deno), **`std.json`**: `Json.parse(text)` returns the expected type (`E-DECL-11` without one), checked and converted while read (`JsonError { message }` names the path: `the value.age should be at least 0, not -3`); `Json.stringify(value)`. JSON types: booleans, numbers (an integer is checked against its range), strings, `none` (`null`, or an absent field), objects (extra fields ignored; a missing field takes its default value, a new one for each value read, else `none` when optional, else it is an error; the default of a type declared in another file is the constant its file evaluated, `Analysis::json_defaults`), arrays, maps with `String` keys, anonymous unions (the first member that fits), named unions of the `Union` kind (tagged by `"type"`, "JSON form of named union members": schema `N` of `faJsonParse` and `fa_runtime.c`, `Json.stringify` writes the same form). Enumerations are their pinned values, else their names (schema `E`); `Errors` values use the named union form (built by their classes on JavaScript). Fields are written in declaration order, an object written inline as a member's data too (`Analysis::inline_field_orders`); on JavaScript `faJsonStringify` writes by the schema of the value's type. `now` and `File.read` are impure (`META002`, `REA002`); `File.read` on `web` is `AN004`. Natively, the three modules are not lowered yet (the e2e program says `-- skip-target: native wasm native-freestanding`).
- **Implied effects of relations** (advanced brief §8.6, D47): writing a direct side records `mutates C[..].r` (one-to-one also `H[..].f`, symmetric `C[..].f`), removing elements of a related collection records the sides pointing at them and the owner fields into it, a literal given to `add` records the sides it sets; at a call, the substituted effects of the callee are expanded the same way (a collection received alone is instantiated with its owner at the call, D47). They count for the iteration rule (`REF012`, a message naming the other side) and the alias rule (`REF013`, an argument that is an element of `C` is allowed); they are flat, so they invalidate no reference, and they are covered by the effect they come from (not accumulated). Reactivity: see "Relations across files and reactivity".
- **`@for` per item**: an `@for` whose body reads its variable at compile time (an `@if` condition or an `@` call argument naming it) is analyzed once per item, the variable known to compile-time code; the kept branches and `@` values of each item are in `Analysis::unrolled_items`, which both backends read before `comptime_branches`/`constants` while emitting that item.
- **`Schema`** is a prelude named union (with `SchemaProperty`, `SchemaMember`, `SchemaFlag`), the type of `@typeToSchema`. `signed` of `Schema.Integer` is `Boolean = true` as the page says (the defaults of built-in object types: `builtins::schema::field_defaults`, filled in like the constant defaults of another file's types; `@typeToSchema` always writes it); enumeration members get their position as `value`. **`TypeFromSchema<schema>`** builds booleans, numbers, strings, literals, objects, unions, tuples, collections and `Named` (named for messages); `TF040`–`TF043` as the types brief says; named unions and enumerations (a nominal type named by its `Schema.Named`, else by the applying declaration; its identity is the applying declaration, a hash of the schema and the name: `schema_key`), functions (no effects), recursive references (`TypeKind::Rec` of that identity, or the named union itself) are built; `Fields` is `AN001` (no `Fields` type yet). A pinned value of an enumeration is its member's literal payload (`type_decls.rs`, `TypeFromSchema`), which `@typeToSchema`, the JavaScript backend and other files read. As the value of a generic type function (or a result of its logic), `TypeFromSchema` is built per application like type logic (`type_logic.rs`): its `@` calls are not evaluated at the declaration, and each application evaluates them with `@typeToSchema` of the bound types; an error the code throws is `TF004` at the application, with its `message`. Elsewhere in a generic type it stays `AN001`. `@typeToSchema` of a named union or enumeration with all its members is a `Schema.Named` (its declaration's name), and of a function type a `Schema.Function` (parameters named `parameter1`…). The JavaScript backend writes compile-time named union members (`{ $t, …fields }`).
- **Goose-port fixes**: a string literal pattern keeps its literal type, so `c is ")"` compares the character; `while let` (scalar optionals only natively); a parenthesized tuple type before `=>` (`(): (UInt64, Integer) => …`, which the parser reads as parameters); `push`/`insert` keep `i < c.length` guards; a named union is accepted by a union of its members (`throws IndexError | DivisionByZero`); an optional compares with a value of its base type; tests narrow integer fields (`if node.key < 0 { break }`) and string-literal tests narrow text locals (`is not "+" | "-"`); a `Character` joined with a `String` is a `String`; `W-NUM-1` is not given for a conversion that changes the storage of a receiver or an operand.
- **Borrows of a task end with its block** (lead, after the second analyzer review, case `adversarial/async-02`): a task bound in a block is cancelled and waited for when the block ends (structured tasks), so the values it borrows are free again after the block — the next iteration of a loop may write them. The analyzer must end a task's borrows at the exit of the block that owns it (the documentation wins over the earlier simplification of the analyzer).

## CLI (lead, after the tooling review)

- `fa build` of a package without `--target` builds every target of its configuration (`targets`), as the documentation says.
- `--output=<dir>` writes into `<dir>/<target>/`, like `build.output`.
- Usage errors exit with `1`, like every other failure: the commands exit with `0` or `1` only (and `run`/`preview` forward the program's code).
- `fa format` without a path formats the closest package (or the workspace when run outside any package), like every other command.

## Strings: byte access (lead, after the fifth native shift)

- **`text.bytes(): Array<Byte>`** gives the UTF-8 bytes of a string, next to `characters()` and `codePoints()`. It is the one way to read bytes: no `byteAt`/`charCodeAt`-like method. When the result is only indexed, measured or iterated (`text.bytes()[i]`, `text.bytes().length`, `for byte in text.bytes()`, a local only read), the compiler reads the string's bytes in place without building the array (natively a view of the UTF-8 bytes; on JavaScript `charCodeAt` for a string known to be ASCII, otherwise one `TextEncoder` encoding). The documentation's string pages list it.
- Implemented (sixth native shift): natively, `text.bytes()[i]`, `.get(i)`, `.length`, `for byte in text.bytes()` and a `let` local only indexed read the string's bytes (`arrays.rs`, as `codePoints()`); a kept array is one copy of the bytes. On JavaScript, `faStringBytes` reads an ASCII text with `charCodeAt` and encodes any other one with `TextEncoder`; a `text.bytes()` only indexed, measured or iterated where it is called keeps the bytes of the last text (`faStringBytesView`), so a loop over one text encodes it once. The interpreter evaluates it at compile time. The Goose ports read bytes where Goose does (`calc` and `sexp` parse `self.text.bytes()` instead of an `Array<Character>`; `respond`, `strlist`, `words`, `records`).
- **Implementation**: without `--target`, `fa build` reads `targets` (the package's configuration merged with its workspace's, without analyzing the package), builds each target in turn (`fa build: target `web``), then reports each outcome (``fa build: `web` built, `native` failed``); it exits with `1` when one fails. A standalone file without `--target` builds the default targets (`web`, `bun`, `native`; `bun` and `native` when its program uses a foreign file, which needs one analysis first); a script builds its package's `targets` (see below). Every command finds its project with one function, `fa_codebase_parser::discover` (the closest `package.fa` and `workspace.fa`; `Discovered::closest` says which one a command without a path works on), used by the CLI and the language server.
- **`fa` doesn't link LLVM** (startup time): loading `libLLVM.so` cost every command ~25–30 ms (`fa version` took ~25 ms, now ~2 ms; `fa check small.fa` ~26 ms, now ~4 ms). The LLVM backend is in a second binary of the `fa` package, `fa-native` (`packages/cli/src/native_main.rs`): the same command line as `fa`, run with the backend registered (`fa::native::main_with_backend`, the trait `fa::native::Backend`). `fa build` and `fa run` for `native`, `native-freestanding` and `wasm` run `fa-native build|run …` with the options of the backend, `--output`, `--asynchronous` and `-v` (its output and exit code are the command's); `fa` looks for it next to its own executable, then on the `PATH` (`CLI009` when it isn't found). The `fa` binary and the language server use the plain data of `fa-codegen-llvm` (targets, options) and link none of its LLVM code, so `libLLVM` isn't loaded (checked with `readelf -d`). The other options were more work for less: a `cdylib` plugin loaded with `libloading` needs a stable ABI between two Rust crates (the analyzer's `Session` crosses it), and static linking (`FA_LLVM_LINK=static`, not measured for `fa`) would still put LLVM in every command's binary, for nothing once the commands without LLVM start in ~2 ms. A native build pays one more process start (~2 ms).
- **Diagnostics** stay structured until printed (`packages/cli/src/report.rs`): `fa check` adds the diagnostics found only for another target (the same code, span and message is the same diagnostic), marked `(for the target `web`)`. `fa check --format=json` prints one JSON object per line on stdout: `file`, `range` (`start` and `end`, 1-based `line` and `column` in characters, the end excluded), `severity`, `code`, `message`, and `target` for a diagnostic of another target only; a dependency warning (`DEP004`) has `file` and `range` `null`.
- **Language server**: a standalone document on the disk is analyzed in a session of its own over its folder (like `fa check <file>`), with the open documents of the folder in place of the disk's texts; an edit of one re-analyzes the open documents of the folder that loaded it. A document not on the disk keeps the shared session without siblings.
- `fa new package <name>`: the name (the last component of the path) must be an identifier, the rule of file names (`CLI008`), since it is written into `package.fa` and names the package as a dependency.
- **A standalone file built without `--target`** builds the default targets (`web`, `bun`, `native`), like a package without `targets`: one rule for both (lead, after the tooling follow-ups).
- **Default targets, details** (lead): a script (`scripts/x.fa`) built without `--target` uses its package's `targets`; a standalone program that contains a foreign file leaves out the targets that can't call C from its defaults (so `bun` and `native`), as `fa check` already does.

## Minimal representations (user decisions, 2026-11-03)

- **Text is bytes, characters are views.** A `String` stores UTF-8 bytes (like Rust and Goose). `characters()` gives a view over those bytes, not an array of 24-byte values: a `Character` is a small value (the bytes of one grapheme cluster, inline when short, else a slice of its string), and an `Array<Character>` that a program builds explicitly stores compact characters. Programs that walk text work on the bytes (`bytes()`, views), never on a copied array of characters.
- **Small strings never touch the heap.** Strings up to 23 bytes live inline in the 24-byte string value (the documented layout). Local strings that don't escape, up to 64 bytes, live in stack buffers; a string goes to the heap only when it is longer or escapes.
- **Capacity is managed by the programmer when it matters.** Strings and every collection (`Array`, `GrowingArray`, `Set`, `Map`, `Pool`, `Columnar`, growing variants) take `capacity` in `from(…, capacity = n)`, expose a read-only `capacity` property and a `reserve(additional)` method. On JavaScript, `reserve` does nothing and `capacity` equals `length` (or `size`).
- **Parameters are never copied.** Every parameter is passed by reference (a pointer natively), mutated or not; only scalars that fit in a register are passed by value, which is the same thing for them. A copy happens only when the callee stores the value (an escaping use) and the analyzer can't move it. **Superseded for structure/unique storage** by the ownership decisions of November 7/15/16: a borrowed structure needs explicit `copy` to store; a resource cannot be copied. Task-consuming parameters transfer rather than borrow.
- **Module-level `let` values with known values are constants** (folded, in read-only data), never reloaded in loops; other immutable module values are invariant loads.
- **Small optimizations are inlined**: the allocator's fast path, string appends with known capacity, hashing of short keys, getters, `current()`-like helpers — whatever removes a call in a hot path without growing code much.
- **`WorkerPool` state** (lead, question of the async engineer): a pool's options take `state: T`, the initial state of each worker, copied into every worker of the pool (`WorkerPool<DataProcessor> { count = 4, state = DataProcessor { factor = 2 } }`); it may be left out when every field of `T` has a default (then `T {}`). A worker restarted after a `timeout` starts again from a fresh copy of `state`. The concurrency page gets the field in its options example on resume.
- **Implemented: analyzer, JavaScript, documentation** (the native side is the LLVM engineers'):
  - **`reserve` effects**: `mutates self` where a growth may move the elements or the bytes (`Array`, `Set`, `OrderedColumnar`, `String`), like `push`/`add`/`+=`; `mutates self.capacity` on the collections whose elements never move (`GrowingArray`, `Map`, `GrowingMap`, `GrowingSet`, `Pool`, `GrowingPool`, `Columnar`, `GrowingColumnar`). `capacity` is a new path step (`PathStep::Capacity`, `flow::Step::Capacity`, written `mutates self.capacity` in a signature): distinct from the elements, `length` and `size`, so it invalidates no reference and keeps the facts on the length (index proofs survive a `reserve`); a `reserve` of a collection being iterated is still `REF012`; it is not a reactive write. Rejected: `mutates self.size` (drops the length facts, and says something false).
  - **`String.from(text, capacity = n)`**, the shape of every collection's `from(source, capacity = n)` (`capacity` named only). Rejected: `String(capacity = 64)`, which reads as a conversion and has no source. Every collection's `from` now takes `capacity` (the growing ones and `OrderedColumnar` too): its call has the arguments `(source, capacity)`, `(source, key, capacity)` for sets.
  - **`capacity`** is a read-only `Integer(min = 0)` property (`Array#capacity`… `String#capacity`, in bytes for a string); assigning it is `E-OBJ-11`. JavaScript: the `length` or `size` (the grapheme `length` for a string); the interpreter: the length, in bytes for a string. `reserve(additional: Integer(min = 0))` needs a mutable receiver (`EFF007`); on JavaScript it compiles to nothing but its argument when that has effects, and `String.from` to its text.
  - **`characters()` keeps the type `Array(Character)`**: the view is a representation, chosen by the native backend from the syntax when the array is only read (as for `bytes()` and `codePoints()`), and an array the program keeps and changes is built of compact characters. Rejected: a `Characters` view type, which every API taking an `Array(Character)` would have to convert, for no semantic difference. JavaScript keeps its array of strings (same semantics: nothing can change the string while it is read).
  - **Stack strings**: `Analysis::is_non_escaping(symbol)` lists the `let`/`mutable` locals of blocks and functions whose value never leaves the frame (`check/locals.rs`, conservative): never returned, thrown, the value of a used block, an item or a field of a literal, stored by a built-in (`push`, `add`…), assigned to a field, an element or a module-level value, moved into a detached `start`, nor moved into a local that escapes (a fixed point). Arguments of user functions don't escape (parameters are references), nor do captures (an escaping closure copies them).
  - **Module constants**: `Analysis::module_constant(symbol)` gives the value of a module-level `let` (or `export =`) whose value is a constant expression (literals, templates, arithmetic, comparisons, lists, tuples and objects of constants, other constants and statics), evaluated once by the interpreter, silently. A separate table from `constants`: the JavaScript output keeps `const name = value` and its reads.
  - Not done natively yet: the analyzer case `collections/capacity.fa` skips the native targets until `capacity`, `reserve` and `String.from` are lowered.
  - **`WorkerPool` in the analyzer** (it had none): `WorkerPool(T)` (`T` must be a worker type, `E-TYPE-1`), its literal `{ count, state, maxQueueSize, timeout }` (integers, and `state: T`; `count` is required, as no default is documented), `submit` typed `(task: async (worker: T) => R) => Task(R) throws WorkerTimeout` (always `WorkerTimeout`: the type doesn't say whether the pool has a `timeout`; the task's own errors are not accepted yet), `shutdown()`, `WorkerTimeout` in `std.concurrency` (the concurrency page's example now imports it). A literal of the worker type given as `state` builds the object, not a worker. `CONC010` off `native`, like workers. Gap: the defaults of a type declared in another file are not known to a typed literal (`Counter { }` of an imported type with defaults is `E-OBJ-2`, an older gap), so `state` can be left out only when every field of the worker type is optional (`?`) for now.

## Native representations (`perf/native-goose`, reviewed 2026-11-04)

What the merged Goose work decided for the native backend (details and conditions: `design/archive/llvm-backend-plan.md`, "Native representations of the Goose work"):

- **Optimizations are generic.** A representation or a shortcut is chosen from types, proven uses and the target; never from a program's name, an input size or an expected output. A check (bounds, keys, divisors, conversions) stays until the analyzer proves it away.
- **One region mechanism: root arenas.** Recursive values built by their builders live in page-aligned chunks owned by the root (`trees.rs`), under a closed, conservative proof; any other shape keeps the general ownership path. The sixth shift's statement regions were measured on top of it, gained nothing, and were not merged.
- **Small unions are inline, up to 3 machine words of payload** (the size of a string value). Larger payloads stay boxed: inlining a 40-byte payload widened `Array(Event)` and slowed `records` by 40 %. The next step is variable-size payloads in collection buffers, not a larger budget.
- **An optional pointer is a nullable pointer** (recursive edges, boxed unions, arrays), and collection slots store recursive objects directly: an edge is boxed only where the layout would otherwise be infinite.
- **Direct calls borrow aggregates** by address (the "Parameters are never copied" decision above, for synchronous direct calls; indirect calls and coroutines to follow).
- **Huge pages on native Linux**: 2 MiB spans advised `MADV_HUGEPAGE`, with an ordinary fallback; a larger RSS for small programs is accepted for the faster address translation of large heaps.
- **Packed arrays** (2026-11-05, memory shift; `src/lower/packed.rs`, the runtime's `FaPacked`): the "variable-size payloads in collection buffers" step above. An `Array` of a boxed named union (not generic, not recursive, at most 256 members, every member's data made of integers of 8 to 64 bits, booleans, floats, enumerations, strings and objects of those) is packed when, over every file of the program lowered as one module, every node holding such an array is a declaration whose value is an empty literal (or that literal, or a part of its annotation, or a path of a `mutates` clause), or a name of a local that is the iterable of a `for`, the receiver of `push` or of `length`, outside any closure; an array of a type parameter used otherwise anywhere packs none. Each item is its member's index (a byte) then its data without padding, a string as one byte of length and `SIMPLE` flag (a 0xFF and a word above 126 bytes) then its bytes; `length` counts the items. A `for` decodes each item into a box on the stack whose strings are views of the block (a copy of the item owns its text), a member built as the argument of the push is a box on the stack (the push copies it). `records`: 4 M events take 38 MB like Goose's instead of 125 MB, no box per event.
- **Large blocks have a mapping of their own** (2026-11-05, native Linux; `fa_heap_grow`, `fa_grow`, `fa_os_map`/`fa_os_remap`/`fa_os_unmap` of `src/runtime.rs`): a block of 1 MiB or more is an anonymous mapping aligned on 64 KiB (class `MAPPED_CLASS`), given back with `munmap` when freed, and grown by `mremap` to an aligned reservation: arrays, packed arrays and strings that grow beyond 1 MiB move their pages instead of copying their bytes and faulting new ones (`records`: 9.4 k page faults instead of 25.5 k; Goose's `realloc` does the same). No huge-page advice on them: with `defrag` set to `madvise`, advised faults compacted memory synchronously and cost `sexp` and `strlist` more system time than the faults saved. Other targets, and leak checks (`realloc`), keep copying.
- **Small arrays moved into a value are compacted** (`fa_array_compact`, `compact_moved_array`): an owned array stored from a local into a field of a literal or the data of a member (built by pushes, then wrapped: `Sexp.List { items }`) moves its items, up to 512 bytes, into one block with its header, of their exact size: one block per list instead of two, without the slack of its growth (`sexp`: 0.6 M fewer last-level misses at the default size for 2.6 % more instructions).
- **Sibling recursive fields share an arena allocation**: the early boxes of two or more recursive fields of one literal of the same type in a root's arena are one bump, side by side (`binary-trees`: 1.45 G → 1.27 G instructions, the children of a node on one cache line).
- **String keys compare in the runtime** (`STRING_KEY`): the probe of a `Map`/`Set` of strings compares a stored key in place (three words when both are inline, their padding being zero; else lengths and bytes), with no call through the equality function and no copy of an inline key to the stack.

## Async scheduler: wakes before yields (lead, after the B2 benchmarks)

- The `starve` benchmark missed its target (timer lateness p99 25 ms for 2 ms): a timer-woken task queued behind 1,000 always-ready tasks that each spend their whole budget. The executor keeps two FIFO queues: **woken** (timers, I/O readiness, remote wakes, a finished task waking its waiter) and **yielded** (a task that spent its coop budget, `Task.yield`, a back-edge yield). Each tick runs the woken queue first, then the yielded queue; when both are non-empty, woken turns take at most half of the tick's 61 turns, so a flood of events can't starve the tasks that yielded either. A task that waited for an event was not using the thread, so serving it first is the fair order; FIFO holds inside each queue.
- **Timers checked inside a tick** (lead, after the second `starve` run: p99 17–19 ms, because a tick of 61 full-budget turns lasts ~5 ms): the executor reads the clock every 8 turns of a tick and moves expired timers to the woken queue then, so a timer is late by at most a few turns.
- **`WorkerPool.submit` is async** (it waits while `maxQueueSize` calls are queued) and gives the task: `pending.push(await pool.submit(f))`. Fa is colorless: a plain `pool.submit(f)` is a blocking call (it waits for room on the calling thread), allowed wherever blocking is (native); it is `CONC010` only on targets that can't block, like any other async-only primitive.

## Async follow-ups on JavaScript (S1, J2, after J1/W1)

- **Workers exist on JavaScript (J2)**: a worker is a `worker_threads` `Worker` on Bun and Node, a Web Worker on the web, running `$worker.js` (written next to `main.js` when a module uses workers: it runs the `$init` functions of the program, so the thread has its own copies of the module-level values, then serves the calls). `CONC010` for creating a worker or a pool is now only for the targets without workers (`wasm`, `native-freestanding`: `builtins::concurrency::has_workers`); a **blocking** call of a worker's method is `CONC010` off `native` (only threads of `native` can wait), so JavaScript awaits or starts them, and `submit` is awaited there (it already was `CONC010` blocking). The submitted function runs on the main thread on JavaScript (a closure can't cross threads); its calls of the worker run on the worker's thread, and the rules of worker code still apply to it (below), so the program means the same on every target. Values cross by structured clone (copies); Fa errors are rebuilt with the classes the method may throw; a pool's `timeout` terminates the worker's thread and replaces it. **Atomics and mutexes given to a JavaScript worker are shared** (follow-up): before a message leaves, they move into a `SharedArrayBuffer` (an atomic's value a cell updated with `Atomics`, a mutex's lock a word taken with `compareExchange` and its value JSON text read by whoever holds it; the web needs cross-origin isolation for it); the receiving side gives them their class back. A worker's method that awaits runs its Promise API on the worker's thread. **A `Channel` given to a worker is shared the same way** (2026-11-04): its queue moves into a `SharedArrayBuffer` (a lock word, a closed flag, the length of the queue's JSON text and a version word, then the text); a waiting task waits for the version (a mutex: its lock word) with `Atomics.waitAsync`, woken by the `Atomics.notify` of every send, receive and unlock (a timer whose delay doubles from 1 to 16 ms where `waitAsync` is missing: Firefox), a worker's blocking wait with `Atomics.wait`. On Bun, a ping-pong round trip between the main thread and a worker went from 1.8 ms (polling every millisecond) to 0.18 ms, and a task idle 3 s on a channel from about 0.3 s to 0.1 s of CPU (the start of Bun included). Not a `MessagePort`: a port has one end per side, a Fa channel any number of senders and receivers on any thread. Without shared memory (a web page that isn't cross-origin isolated, which the analyzer can't know), giving an atomic, a mutex or a channel to a worker is a run-time stop that names the two headers to send; Bun and Node always have it.
- **The work given to `submit` follows the rules of worker code** (`CONC008`): no module-level `mutable` value that isn't thread-safe; a requirement it needs from outside is `REQ007` already (the work is stored). Only the work's own body is checked, not the functions it calls.
- **Loop back-edges of the top level and of tests yield** (the todo of A2): the backends spend the coop budget there too. The analysis forgets at those back-edges only the module-level `mutable` values that **other code** may change: those named in a function, lambda, `start do` block or test of a file that starts tasks (`start`, `submit`); the top level's own variables (named nowhere else, not exported) keep their narrowing — no other task can change them while the top level yields. The names are matched by text, which only makes the analysis forget more.
- **`std.net` on Node**: Node binds a listener asynchronously, so `listener.port` of `port = 0` is `0` until the listener listens (after the first wait); Bun binds at once. Hosts stay IPv4 addresses or `localhost` (no name resolution), as natively.
- **`fa test` awaits**: a test whose summary `suspends` (in an asynchronous test program, the mode the analyzer resolves for the tests) is an async function run as a task (`faTestTask`); the runner waits for it and for the detached tasks it started before the next test. Natively there is no `fa test` yet.
- **Two async divergences between native and JavaScript** (lead; revised 2026-11-05 after the backends review): (1) a detached task copies its arguments and the local values it captures, but module-level values (a standalone file's top-level values included) are shared, not copied: "it doesn't reserve the module-level values it modifies: other code sees its changes after each `await`" (concurrency page, tasks); the first version of this entry, which copied them, contradicted that sentence. (2) `await f()` where `f` only starts tasks is a plain call: its tasks start in order, when the caller suspends; a blocking call `f()` (no `await`, single instance) still runs them at once, by the blocking-call rule. The same program prints the same thing on every target.
- **A mutation of a narrowed payload keeps the narrowing** (lead, after the narrowed-places fix): `if items is not none { items.push(1); items.push(2) }` is valid. The narrowing is a fact about the optional's (or union's) tag, and a call that mutates the payload (`mutates self` on the narrowed `items`) changes what is at and below the payload, never the tag: by the fine-grained rule (`mutates P` drops facts at and below `P` only), the tag fact stays. An assignment of the whole place (`items = none`, `items = other`) or a call that mutates the optional itself (a `mutates` parameter typed `Array?`, or a module value through its own effect) still ends it. The narrowing page is updated to say "an assignment of the place, or a call that may replace it".
  Implemented (`kept_narrowings` in `check/effects.rs`): the receiver of a built-in method and the argument of a `mutates` parameter (or `self`) whose declared type is not a union keep their narrowing, and only theirs: an optional or a union below them may still be replaced, so a reference through it is invalidated (`mutation_invalidates` doesn't read `kept_narrowings`: the effect's type at the argument is not a union; narrowed-optional-reference, 2026-12-09); the closures' captured effects and module values written by a callee don't. A `use` alias keeps its narrowing when the effect is strictly below the place it designates, or is such a payload mutation of it (`invalidate_references`).
- **`E-OPT-3` on a narrowed value** (lead, 2026-11-04): `?.` on a value narrowed to a non-optional type is `E-OPT-3`, decided on the narrowed type (a narrowing changes the type; D-22, one way to write it). When the value is optional by declaration, the message says it is narrowed and where (`zoe` is never `none` here: it was narrowed at line N), with a related span on what narrowed it: each narrowing fact records its site (`Fact::narrowed_at`: the test, or the assignment; a join keeps the first site in the file). `E-OPT-6` (`??`) followed (lead): decided on the narrowed type, with the same message and related span.
- **Narrowing of optional fields** (lead, implementing the narrowing page): a path of fields of a place (`h.items`, `self.owner.name`, not a relation side, not through an index or a call) is narrowed by `is none`/`is not none`/`is Type` tests, early exits, `and`/`or`, and the assignment of a value (`h.items = [1]`); the fact lives on the field's flow place (`Fact::narrowed`). A narrowed read flags the member node `NARROWED` with the narrowed type (also inside a longer access, `h.counter.count`), revalidated at each visit like a local's (`revalidate_fields`); the last member of a written place keeps its declared type, except as the target of `op=` (its payload, narrowed again after the write). The backends treat a `NARROWED` member like a narrowed local: its payload's value or place (`payload_place`). An assignment of the field or of a prefix, a call that may replace it (a `mutates` of a prefix) and the other rules of locals end it.
- **JavaScript copies of collection elements** (lead): a built-in returning elements as stored (`get`, `find` of arrays, maps, sets, pools and columnars; `filter`, `values`, `keys`, `sort`, `reverse`, set operations, `Iterator` `toArray`/`firstValues`) reads its receiver's place for the D15 rule (`lower::copies::element_view`): `mutable c = map.get(k)` is a copy, and a new collection of composite elements is copied when stored into a `mutable` destination or read from a mutable place. Native code already copied them.
- **Native builds per unit, follow-ups of step 6** (lead, 2026-11-04): ThinLTO stays the default of release package builds (parallel, bounded memory); `FA_LTO=full` stays an environment switch for measurements, not a CLI flag. The size gap with full LTO (592 KB against 447 KB on 100 files) and the cold `fa run` cost come from code nobody calls: each unit lowers only the declarations the entry reaches, computed from the call graph that the units' interfaces record (a declaration's reachable callees, generic instances included), before any LLVM work. Goal: ThinLTO within 10% of full LTO, cold `fa run` CPU no more than `fa build`'s. The fallbacks to one module are to remove in this order: asynchronous programs (most programs are), generic calls from inside instances, module values with non-trivial cleanup. A C++ compiler is required to build `fa-native` with LLVM (the ThinLTO bitcode shim); the `fa` binary still needs none.
- **Benchmark ports keep the source's integer widths** (lead, 2026-11-04): the Rust and Goose versions of `lru` store `i32`/`u32` fields, the Fa port `Integer` ones: that compares 32-byte nodes with 16-byte ones, a difference of program, not of compiler. A Fa port uses the Fa type of the same width and range as the Rust/Goose source (`Int32`, `UInt32`, `Byte`…) wherever those use one; where they use 64 bits or `usize`, the port keeps `Integer`. Inferring narrower field layouts from ranges stays a compiler goal (it helps programs written with `Integer`), but the benchmarks don't wait for it.

## Exact declared effects (user, 2026-11-06)

The user explicitly chose exactness by variant, not only by Errors family: for `E = Errors { Bad, Other }`, a body that can propagate only `E.Bad` must declare `throws E.Bad`. Declaring the whole E would overdeclare Other and is an error. A family with one member is equivalent to that member.

Overdeclaring `throws` or `mutates` is an error everywhere a function body is defined, including expression bodies and annotated declarations. Every declared error must be able to escape the body; every declared mutation path must cover an actual effect. The existing covering rules for mutation paths remain valid (`mutates player` may cover a write of `player.score`). This supersedes the earlier warning policy, including EFF011/WEF001 and W-ERR-3.

A callback parameter explicitly typed `() => T throws E` follows normal error handling inside the receiving function: it can catch E. An absorbed error is absent from that function's own signature; a manual rethrow includes it again. Additional errors supplied to a non-stored callback parameter declared without `throws` still pass through transparently and cannot be intercepted there, as decided for user callbacks on 2026-11-05.

Function types used as constraints retain fewer-effects assignability: an existing value that throws or mutates less satisfies a broader function type. That does not authorize a function definition to advertise effects its body does not have.

## Generics with angle brackets (user, 2026-11-04)

The user decided that generic lists are written with `<` and `>`, as in TypeScript; the documentation is rewritten by another agent. Detection rules (user's):

1. `<` followed by whitespace (space, tab or line break) is the comparison operator. Any other `<` opens a generic list, whatever comes before it.
2. Inside an open generic list, `>` always closes it. Outside one, `>` is the comparison operator.
3. A comparison inside a generic list goes in parentheses: `Storage<(size > 255)>` (Rust needs `{ }` for complex const generic arguments).
4. `<=`, `>=` and `=>` are separate tokens, so they are never generic brackets.

Lead's resolutions, to align with the rewritten pages when they land:

- **Scope**: every list written in parentheses today because it is generic moves to `<>`: the parameter lists of type declarations (`type Pair<Left, Right> = …`, defaults `<T = Integer>`, constraints `<Value: Integer | Float>`), and every application of a type, built-in or user, generic type or type function (`Array<Integer>`, `Map<String, Array<User>>`, `Integer<min = 0, max = 200>`, `Matrix<Float, 4, 4>`, `Omit<Entity, { password }>`, `TypeFromSchema<schema>`), in type positions and in expressions (a typed literal `Pair<Right, Left> { … }`, explicit arguments of a generic function `first<Integer>(items)`). Ordinary calls, compile-time ones included, keep parentheses.
- **Tokenizer**: the decision is lexical. The tokenizer keeps a stack of open brackets; `<` not followed by whitespace pushes a generic list and is `TokenKind::GenericOpen`, `>` with a generic list on top of the stack pops it and is `TokenKind::GenericClose`; inside `(`, `[` or `{` opened within a generic list, `>` is a comparison again (rule 3). `>>` is always two tokens (`Map<String, Array<Integer>>`). `GenericOpen` is an opening token and `GenericClose` a closing one for the line continuation rules. `<=`, `>=`, `=>`, `->` keep priority (rule 4): `Box<T>= …` is a comparison `>=`, and the diagnostic says to write `Box<T> = …`.
- **Diagnostics**: an unclosed generic list (`a <b` meant as a comparison, `1<2`) is reported where it opens, saying to put a space after `<` for a comparison; a `<` with whitespace where a generic list was expected (`Array< Integer>`) says to remove the space.
- **Syntax tree**: a generic application is its own node (not a `Call`), and declarations keep their generic parameter list; the formatter prints `<…>` with no inner padding.
- **Migration**: during the transition the analyzer accepts both spellings (a call of a type is the old application); a migration tool rewrites the repository's Fa code from the analysis (it knows which calls are type applications), in one commit at a moment no engineer has pending Fa code; then the old spelling becomes an error whose message gives the new one, and printed types (diagnostics, hover, `@typeToString`) use `<>`.
- **Full LTO when it fits the memory budget** (lead, 2026-11-04): ThinLTO stays 32% bigger than full LTO on 100 files (579 KB against 437 KB) because it can't inline across modules what is called once; that breaks the minimal-output principle. A release `fa build` therefore links with full LTO when its estimated memory (from the units' bitcode size, measured) fits the LLVM memory budget (`FA_LLVM_MEMORY`), and with ThinLTO above it; `fa run` keeps plain objects. The choice is printed with `--verbose`, and the output stays deterministic for a given program and budget.
- **Generic functions carry their list on the function value** (user, 2026-11-04): `function first = <Item>(items: Array<Item>): Item? => …`, not `function first<Item> = …`. The list belongs to the function expression, so lambdas use the same syntax (`<T>(value: T) => value`), methods too (`function map = <Output>(self, transform: (Item) => Output) => …`), and function types can be generic: `type Identity = <T>(value: T) => T`, then `function f: Identity = <T>(value: T): T => value`. Lead's resolutions: an annotated function satisfies its type when, for every argument its type accepts, the function accepts it (annotations are constraints): `<T: SomeConstraint>` implements `<T: Other>` only when `Other` satisfies `SomeConstraint`, so a constraint can't be narrower than the type's (`E-` code chosen by the analyzer engineer). Explicit arguments at a call stay `first<Integer>(items)`. Phase 1 (syntax and today's semantics): a generic function declaration means what `function first(Item) = …` means today. Phase 2 (new semantics): generic lambdas and generic function types as values (a parameter typed `<T>(value: T) => T` called at several types). Natively, a generic function value is passed with the instances its receiver needs, which the whole-program analysis knows (the receiver's uses, per instance of the receiver), with no boxing; on JavaScript it is a plain function.
  - **Phase 2, done** (2026-11-04): a generic function type binds its own parameters (`FnSig::generics`), not free in the types around it. A generic lambda checks its body with its parameters rigid; an expected generic function type gives its parameter types (renamed to the lambda's). Each call of a generic value instantiates its parameters (inferred like a generic call, or explicit, `f<Integer>(1)`); given where a function type that isn't generic is expected, the value is instantiated (recorded on the value node). A generic `function` declaration given where a generic type is expected is a generic value. `function f: Identity = <T>(…) => …` is called as its type says. Codes: `E-GEN-1` (another number of parameters, or a constraint narrower than the type's), `E-GEN-2` (a function that isn't generic where a generic type is expected). `let f = <T>(…) => …` stays `E-DECL-6` (a function is declared with `function`); generic values are stored in fields, collections and other `let`s, and returned. Natively (design in `design/archive/llvm-backend-plan.md`, "Generic function values"): the usual function pair whose first word is a constant table of the instances its type's class is called at in the program, filled at the end of the lowering; a class that keeps growing is a polymorphic recursion error naming its first types; per-unit builds compile such a program as one module. JavaScript: plain functions.
- **Flag day of the generics migration** (lead, 2026-11-04): in two steps. Step 1, when the running engineers have merged (no new shift starts before it): `fa migrate-generics --write` over the repository's Fa code (not `documentation/`), the Fa embedded in Rust tests reviewed by hand (tests of the old spelling stay, the others move), printed types (`ARGUMENT_BRACKETS`, diagnostics, hover, `@typeToString`) and `fa bind`'s output switch to `<>`. Step 2, after the rewritten documentation lands: the old spelling becomes an analyzer error whose message gives the new one (and a `fa migrate-generics` hint), the old declaration lists (`type Pair(Left, Right)`, `function first(Item) =`) become parser errors, and the transition code is removed. The engineers' decisions of the parser work are accepted: a generic list ends only at its `>` or an enclosing bracket, `<` before a line break is a comparison (so generic lists stay on one line), a top-level comparison inside a list is an error, `Array< Integer>` is diagnosed only when the `<` touches a capitalized name and a `>` follows on the line.
- **Dense maps: entries that move when no reference can see them** (lead, 2026-11-04; native): the entries of a `Map` live in stable chunks so that a reference into a value survives insertions. When the whole program is lowered in one module and nothing in it can keep such a reference for maps of a given type, their entries are one contiguous array that moves when it grows (the chunk directory keeps the live bits and the free list): a lookup reads the index slot, then the entry, without the directory. The fact, per map type, syntactic and conservative over every file (`program::unsafe_maps`): no node of that type appears in the value of a `use`, `mutable use`, `reuse` or `provide`; in an argument of a call of a function of the program other than as the whole argument (parameters are references: `f(map[key])` points into a value); or in a lambda (a callback may run while its caller holds a value). Refined 2026-11-05: a `use` whose block, after it, calls no function of the program, creates no closure and changes no map (no built-in method of a map but its reads, no assignment of a map item) dies before any entry can move: it doesn't count (`facts::short_reference`; `words`' `use count = counts.getOrInsert(word, 0)`). `GrowingMap`, whose type promises stable values, and sets keep their chunks; programs compiled per unit too (each unit would have to agree). Rejected for now: keys and values in the probe array itself (the entries would move at every deletion's backward shift, and the generated code reads an entry after the index lets go of it); measured gain of the dense entries on `lru`: 34.0 M → 32.1 M instructions.
- **Field defaults across files**: a typed literal of a type declared in another file fills in the fields it omits with the defaults that file evaluated at compile time (`Interface::field_defaults`, `FieldValue::Constant`, emitted like a compile-time value: a fresh value per literal). A default that isn't a constant expression (`at: Integer = now()`) must be given by the literals of other files (`E-OBJ-2`, saying why): evaluating it would need the other file's scope at run time.
- **`WorkerPool.submit` errors** (lead's shift): the task of `pool.submit(work)` fails with the errors of `work` (the callback's `throws` is a parameter `Errors` of `submit`, bound by unification: `unify` now binds the errors of function types when they hold a parameter) and with `WorkerTimeout` unless the pool is known to have no `timeout`: a local of a function (not a module-level value, a field or a parameter), declared with a `WorkerPool(T) { … }` literal without `timeout`, whose name (by its text) the file never assigns with anything else nor aliases with `use`. JavaScript runs the work on the main thread (its errors settle the task); natively, a job's raw result is the work's `{ value, error }`, and a task that can't fail stores the value alone. The `FnInfo::throws` of a lambda is the effective one (inferred from a single-expression body), which native code follows.
- **Fewer errors satisfy more** (lead, 2026-11-04): a value whose type throws fewer errors satisfies a type that throws more — `Task(T)` is a `Task(T) throws E`, `(x) => T` is a `(x) => T throws E` — wherever the analyzer accepts it, on every target. Natively: a task's promise always has room for an error (`{ value, error }`, the error alone for a task without value; null when it can't fail), so the conversion keeps the same frame (`promise_type`, `to_promise_raw`/`load_promise_raw` in `tasks.rs`: what a function returns is stored with a null error, and a reader that can't fail never reads the slot). A function value's convention differs (a value, or a value and an error): it becomes a closure of an adapter whose environment holds a copy of it (`adapt_function_value` in `closures.rs`); a function or lambda value is typed with its own function type, and converted to the type it is given to. Also: `await` consumes the task of any place (a field, an item: the place gives it up), and the task of a parameter is left to its caller, which owns its frame (it was freed twice).
- **Tasks and worker handles move** (lead, from `concurrency.md`: a task can't be copied): passing one to a function (a direct call or a function value), storing it in a field of a literal, capturing it in a lambda, assigning, returning, pushing it or giving it to `Task.all` moves it; a later use of the local or parameter is `MEM002` (on every path: a move on one branch, in a loop). The callee owns a task parameter: natively the caller gives the task up (its place becomes null, which drops skip), the callee drops it at its end unless it moves it on (returned, stored, awaited: `give_task`), and a task read from a field of a temporary object moves out of it. JavaScript has no frees: only the analyzer's errors apply.

- **Small map entries in the probe array** (lead, 2026-11-04; native): a dense map whose key is an integer of 8, 16 or 32 bits and whose value is at most 32 bits (`Map<Int32, UInt32>`) keeps its entries in the probe array: a slot is the low 32 bits of the hash (0: empty; a hash whose low bits are 0 is stored as 2^31, same home slot) followed by the entry, so a lookup reads one array. A position is a slot. `fa_table_remove` only finds the entry; the backward shift happens when the generated code releases it, after reading it (the lowering order the shift needs). Positions change at a release and at growth only, which no generated code holds across. Excluded: map types some `deleteWhere` iterates over (a shift during the iteration would move entries it has yet to visit; `program::no_inline_maps`), wide tables (more than 2^31 slots: out of memory). Measured: `lru` 30.9 M → 28.6 M instructions, CPU 1.43x Goose.
- **Dense maps across units (design, not implemented)**: per-unit builds keep stable chunks today (`with_whole_program`). To let them use dense and inline entries, each unit's interface records, per map type its code mentions, whether the unit has a reference use of its values (the `unsafe_maps` fact) or a `deleteWhere` over it; the driver unions the records of every unit of the program (the reachability walk already visits every interface) before lowering any unit, and passes the two sets to each unit, so that every unit computes the same layout for a type. A unit lowered alone (`fa check`, the language server) never needs the layout. Found when starting it (2026-11-04): the root session of `compile_package` holds the interfaces, not the bodies (each unit is analyzed again in its own session, `compile_units`), and `TypeId`s differ between those sessions; so the fact has to be produced by each unit's analysis and published in its interface (keyed by the type's display name: two types sharing a name merge their facts, which only makes the layout more conservative), the union passed to every unit and hashed into each unit's object cache key (a change anywhere recompiles the units whose map layouts it changes).
- **Index proofs for fields (implemented 2026-11-05 for programs lowered as one module from one file, now `fa_analyzer::proofs::index_facts`, read by both backends; per unit: to publish through `facts.rs`)**: `lru`'s `unlink`/`linkFront` check indices read from fields. The fact, per field `T.f` of an integer type and per array place `X` (a module-level or local array of `T`, named by its declaration): "`T.f` holds an index of `X`" when every store to `T.f` in the program (literals of `T`, assignments, compound assignments) is a constant in `0..k` with `X.length >= k` at every use (the sentinels, `X` initialized with `k` items), a read of `T.f` of an item of `X`, a read of another fact-carrying place (the values of a map whose every store is such an index, the items of an `Array<UInt32>` free list idem), or `X.length - 1` right after a push to `X`; and `X` never shrinks (no `pop`, `delete`, `take`, `clear`, `deleteWhere`, assignment of another array, nor a call that may do so, on `X`). Parameters: `nodes[index]` with `index: UInt32` a parameter carries the fact when every call passes a fact-carrying value and `nodes` is `X` at every call. A greatest fixpoint over these places (assume all hold, remove the violated ones). The analyzer would expose it as a range fact on the reads (`INDEX_CHECK` cleared), so both backends benefit.
- **Never-negative places** (2026-11-05, native shift; now `fa_analyzer::proofs`, read by both backends): the claims of the index proofs with another goal, "never negative", so that `get(self.position)` and `x[i]` don't count a negative index from the end (`calc`'s `current()`, `sexp`). A place (field, items, map values, local, parameter, result) holds when every store is: a value whose interval or type is non-negative, a read of a place that holds, and, with overflow checks, a sum or product of such values; without overflow checks (a wrap is defined), a stored value must be at most 2^32 and a compound assignment only `+=` of 0 or 1 (each place then holds at most 2^32 plus the number of steps executed, far from 2^63): `position += 2` proves nothing in a release build. Every claim also fails when its place may be changed under another name: the value of a `mutable use`, `reuse` or `provide`, an argument whose parameter the callee `mutates`, or (for fields) a write through a deeper chain (`a.b.f`) or `.=`; a parameter's claim fails when its function is used as a value (its calls are not seen; this also closed a hole of the index proofs). A program parsing JSON proves nothing. Builds per unit (`fa build` of a package): each unit publishes its part of the claims through `facts::PROOF_CLAIMS` (`proofs::unit_claims`: per goal, `goal|place|dependencies` or `goal|place|!`, the fields, items and map values keyed by stable type names, the locals, parameters and results by module and node; a parameter of a function other files can call, or a value they can write (`export mutable`), fails), the driver resolves the merged edges into the failed places (`FactKind::finish`, `proofs::resolve_claims`, a deterministic propagation, hashed into every object's cache key), and each unit proves its roots against them. The index proofs themselves (the array family, the initial length) stay whole-program and single-file: per unit they would need the identity of the array across units (its uniqueness per type, the parameters of other units receiving it); a design note is in "Index proofs per unit" below.
- **Index proofs per unit (design, not implemented)**: publish, per unit, the array types of objects it mentions (`a|Array<T>|unit`) and the places it stores to (`s|place|unit`); an array type mentioned by one unit only can be proven inside that unit (its family and its uses are all there), provided every place of the proof is stored only in that unit too. Arrays shared between units need the array's identity (its declaration key) in the claims and the families of every unit merged; not needed by the benchmarks (single files).
- **A type holding a task is move-only** (lead, 2026-11-04): the documentation already states it for resources ("a type with `destroy`, and every type that contains one, is move-only, like a `Task`", foreign code page), and the same holds for tasks and worker handles: an object, tuple, union or collection that contains one moves when assigned or passed, so `(holder: Holder) => holder.task` receives `holder` by move and owns it. Moving a field out of an owned value leaves the value unusable until the field is assigned again (`MEM002` otherwise); its drop skips the moved field. Moving a field out of a value the function doesn't own (a `use` alias, `self` of a non-consuming method) is `MEM002` with a message saying to move the whole value.
> **Historical backend ownership ABI.** Resource and built-in unique-handle parameters now borrow (lead, November 15/16); only Task-consuming parameters transfer. Counted public Worker/socket/Guard/Subscription handles are revoked. Do not port the consuming/RC conventions below as current semantics.

  Implemented (one rule for tasks, worker handles and resources: `TypeStore::is_move_only`; `owns_unique` without the worker handles, which natively share a counted block): `check/foreign.rs` `consume_local` moves a whole local or parameter, or a field of one (`FlowState::moved_fields`, `MEM002` on a later use of the field or of the whole until the field is assigned: `restore_moved_fields`), and reports a field moved out of a `use`, a loop variable or `self`. The backends get the moving reads in `Analysis::moved_reads`: natively the place gives the value up, and a move-only parameter is passed by value and owned by its function (`self` stays borrowed). An item can't move out of a collection (`MEM002`: take it out with `take`), nor a field out of a resource (its `destroy` uses every field).
  Moved resources are tracked by drop flags, never by a zero left in the place (decided): a zero is a valid sentinel only where it is never a valid value (a task's or a worker handle's pointer), while a C resource may be all zero (a file descriptor 0, a handle index 0). Natively (`ownership.rs`), a local or an owned parameter holding a resource has a one-bit drop flag on the stack (LLVM folds it away where the moves are static: only a move on some paths keeps one, checked by `tests/checks.rs` `only_a_move_on_some_paths_keeps_a_drop_flag`), cleared where it moves out; a field moved out of it has its own flag (`field_flags`, the paths of `moved_reads`), set again when the field is assigned (`drop_replaced`), and the drop walks the fields to skip the moved ones (`drop_place`). A move-only field read out of a temporary drops its other fields at once (`drop_all_but`). On JavaScript (`codegen-js/src/generate/resources.rs`), the same points: a generated drop function per type holding a resource (`drop$Holder`: `destroy`, then the fields, items, keys, values), a local or a parameter dropped at the end of its block (`finally`) with a drop flag when it moves out somewhere, a moved field left `undefined` (never a resource, which is an object), a replaced value dropped before the assignment, a discarded new value dropped at once. A resource type of another file is destroyed by its imported `destroy` (`Type$destroy`, the interface's `type_functions`); a named union by the tag of its members; a union of objects by a field the other members lack or a literal discriminant (the analyzer's rule for telling them apart); a recursive type by drop functions declared before their bodies; a new value read by a field access or a method call is dropped at the end of its statement (`guarded`, but a field moving out of it), like natively. Natively, the `destroy` of a resource type of another unit of a split build is declared by its symbol (`remote_destroy`: the type is reached, so its unit defines it).

- **Generic function tables per unit: the driver defines them after the instance waves** (lead, 2026-11-05; option B of the generics engineer): units reference the tables and the instance indices as external hidden symbols and report the instances they need; the last instance waves make the missing ones, and the driver's entry object defines the tables and the indices as constants. Exact (the same instances as one module), one discovery (no second copy that could disagree), deterministic. The indices fold under full LTO (the default within the memory budget) and ThinLTO imports read-only globals; the facts mechanism may still fix the order of the instances the analysis knows.
- **Integer instances of numeric-union parameters on JavaScript** (lead, 2026-11-05): a generic function whose arithmetic depends on a parameter constrained by `Integer | Float` gets an integer variant on JavaScript when some call instantiates it with an integer type, so overflow checks and integer division follow the instance as natively; other generic functions stay one function.
- **Built-in higher-order methods throw what their callback throws** (lead, 2026-11-05; the documentation's examples rely on it, `try items.map(capitalizeLiterals)` in tf-19 and rt-4): `map`, `filter`, `reduce`, `find`, `forEach`, `sort` with a comparator, `deleteWhere` and every other built-in that calls a callback accept a callback that throws, and the call then throws the callback's errors (so it needs `try` or `catch`); with a callback that can't fail, nothing changes. Natively the error leaves the iteration at once, dropping what was built; a callback that throws can't be fused into a non-throwing loop shape. User functions keep declaring the `throws` of their function-typed parameters.
  Implemented: the analyzer gives a built-in's call the errors of its callbacks (`calls.rs`, `callback_throws`: the expected function type takes the callback's errors, through an optional for `sort`'s comparator). Natively, a callback call of a loop that builds something runs under a fix-up (`closures.rs`, `callback_with_fixup`: an error drops what was built, or closes the gap of `deleteWhere`, then leaves), the iterator consumers own what they build while they run, and a comparator that throws keeps its error in the sort's context (the sort then ends comparing everything as equal) for the sort to throw. On JavaScript the callbacks' exceptions leave the loops; `deleteWhere` deletes what its predicate matched before the error, everywhere.
- **JSON form of named union members** (lead, 2026-11-05): a member is identified by a `"type"` property holding its member name, as TypeScript's discriminated unions are written: an object member is its fields plus `"type"` (`{ "type": "Circle", "radius": 1 }`); a member without data is `{ "type": "Empty" }`; a member whose data isn't an object, or whose object has its own `type` field, is `{ "type": "Member", "value": data }`; a member defined by a literal stays the literal itself (types-at-runtime page). The form is decided by the type, so `Json.parse` knows which one to read; an unknown `"type"` is a parse error naming the accepted members. Anonymous unions keep their untagged JSON (the members are distinguishable by their shape).
- **Never-negative counters in release builds** (lead, 2026-11-05): a place that starts non-negative and only grows by `+= 1` (or `+= 0`) stays non-negative even where overflow wraps: wrapping needs 2^63 increments, about 292 years at one per nanosecond, so the fact is sound in practice and is kept in release builds. Larger constant steps prove nothing without overflow checks, as implemented.
- **`calc`'s edit uses string slices** (lead, 2026-11-05): slices are documented (strings page, "Slices"; natively a pointer and a byte length), so range indexing of strings must be lowered natively, and the port writes the edit the idiomatic way, `text[..index] + replacement + text[index + 1..]`, as its comment anticipates. When the result replaces a uniquely owned text and the replacement has the replaced bytes' length, the native code edits in place.
  - Implemented (`src/lower/edits.rs`): `place = place[..a] + replacement + place[b..]` and `place = place[..n]`, the same local or field chain on both sides, the replacement a literal or a local that doesn't read the place, the bounds and the place pure (names, literals, fields, `length`, arithmetic: the general path evaluates them again). In place when the string is simple and owns its block, `0 <= a <= b <= length`, and the replacement is simple with `b - a` bytes (or `n <= length`); otherwise the assignment as written. The port damages `Generator.text` with a method (`mutates self`: a `String` parameter can't be mutated, EFF005). `calc`: 159.1 M → 141.5 M instructions (1.29x Goose).
- **Index proofs per unit: later** (lead, 2026-11-05): the cross-unit version (which array a claim refers to across units) waits until after the Goose gaps; packages are the real use case, so it stays on the to-do list rather than being dropped.
- **Type functions over a generic function's own parameters are evaluated at each call** (lead, 2026-11-05; gn-22, gn-23): `select = <Entity, keys: Keys<Entity>>(…): Pick<Entity, keys>` keeps the application unevaluated in the signature and evaluates it with each call's arguments, like type functions with logic.
- **Writes into a copy typed `Type<parameter>`** (gn-24, 2026-11-05): a function returning `Type<human>` that writes a field of a value of that type (`mutable duplicate = human; duplicate.name = name`) writes the argument's type: at each call, including calls from another file, the argument's field must have exactly the written type (`EF004`, like `STR004` for a write through the parameter). The writes are noted while the bodies are walked (`Walker::implicit_writes`) and the calls checked once the whole file is walked (`finish_implicit_writes`), so a call before the body or a recursive one sees them. Interfaces retain the reachable hidden parameters' write paths and types; imported calls use the same check, and wrappers propagate those writes to the rigid parameters they pass onward before any local call is validated.
- **`@typeToString` of a function name stays `TY008`** (lead, 2026-11-05; rt-5): the metaprogramming page's rule wins ("use `Type(value)` to get the type of a value"): a function is a value, so `@typeToString(Type<getDigitCount>)`; the rt-5 example is noted for the rewritten docs.
- **JSON of enumerations and `Errors`, field order** (lead, 2026-11-05): an enumeration member is written as its pinned value when the enumeration pins values, else as its member name (a string); an `Errors` value is written like a named union member (`"type"` form). Fields are always written in declaration order, inline member types included.
- **Compositions of values known at run time, natively** (2026-11-05): when a step of `f then g` is not a known function without captures (a parameter, a lambda, a local function capturing locals, the result of a call), the composition is a closure of its own function (`fa.compose.runtime.<node>`, `codegen-llvm/src/lower/compose.rs`) whose environment owns each step's closure (the temporary itself, or a copy) and whose drop and copy drop and copy them; it calls them in turn like the static composition (an error returned at once, each result lent to the next step and dropped after). The steps are evaluated once, when the composition is made, and a composition holds its steps: the analyzer counts them as escaping (`check_compose` calls `escape`), so a captured lambda copies its captures. Not yet natively: `async` steps and generic function values as steps (unsupported). Divergence to settle: JavaScript (`codegen-js` `composition`) evaluates each step expression at every call (`(...a) => g(f(...a))`), so a step that is a call (`labeller(prefix)`) or a reassigned variable is evaluated again; the native form evaluates it once, as a value.

## Relations across files and reactivity (relations page, reactivity page)

- **Both sides of a relation are declared in one file**, the file that declares the element types (the sides are their fields). The collection may be another file's module-level value (`people.fa` + `Person.fa`, the page's second form): the relation names it **by key** (`CollectionRef::External`), built from the file's module and name without analyzing it, since that file reads this one for the type of its elements. A reverse side over such a collection is typed by the type of this file that declares the direct side it names (its own type for a symmetric side); none is `REL008` ("both sides of a relation are declared in the same file").
- **The collection's own file checks it**: it imports the relation, and reports `REL003` (elements that move) and `REL004` (another element type) on its declaration. `REL019` (not `mutable`) stays on the relation's file, from the kind the other file's scan gives. A `reactive` collection is mutable (`REL019` accepts it).
- **Published, then imported by type**: each file publishes its relations in its interface (`Interface::relations`: the object types of the sides, the collections by key or by owner type, `CollectionRef::ExternalField`), merged and hashed with the interface. A file imports the relations of the files that declared a type when it first looks for a side of it, and at the end of its walk those of every file it may read that declares relations (`FileScan::has_relations`): its values may be of their types (literals, copies, printing). A file of the same cycle whose walk is in progress makes the reader walk again. `Relation` now carries the object types (`holder_type`, `target_type`), `Analysis::relations` lists the file's relations then the imported ones, and `Analysis::relation_sides` gives the backends every side by (object type, field).
- **Effects on another file's export**: `mutates people` of a function of another file is accepted (`EFF008` before; ef-10, adv-15.9-07), and such writes are tracked (see the lead's decision "Effects on another file's values are tracked"): recorded like the file's own, declared (`EFF001`, `EFF003`, `EFF011`), published in signatures, substituted at the callers (a hidden proxy of the value where the caller doesn't name it), whose facts about the written path are dropped. `mutates library.people` names a value through namespaces; the package's entry function infers its effects (D51). A value reached through namespaces (`library.people`) now has a place: `use dan = library.people.add(…)` works, and both backends reach it as a receiver.
- **Builds per unit** (native): a relation side is laid out as the target's address or a set of links, not as a copy, so every unit must agree on it. Every unit already imports the relations of the files it reads; an instance emitted by a module that doesn't read the relation's file takes the sides from the program's facts (`facts::RELATION_SIDES`, `<stable type name>\u{1f}<field>`), the representation following from the field's type.
- **JavaScript, erased generic code**: an element of a type with sides carries `[faSides]` (a constant array of their names, `Symbol.for("fa.sides")`), so that `faCopy` copies it without links (D18), and `faFormatObject`, `faDeepEquals` and `faHash` leave its sides out (D21). A relation pool field no longer makes its type an "owner of related elements" (copies of elements went through `faCopyGraph` and kept their links). An empty pool, set or map given as the default of a field of another file's type is built as such (it was an array on JavaScript and unsupported natively).
- **Reactivity: a relation side is a source of its object**, like a `reactive` field, when it is read below a reactive place, or through a parameter (a function's, a callback's: `people.find((person) => person.bestFriendOf.size == 0)`). A write of a direct side there notifies exactly the sides it changes, on each object: the holder's direct side, the reverse side of the previous and of the new target, the direct side of the target's previous holder (one-to-one), the previous partners (symmetric); a removal the sides of the elements that pointed at the removed one. No collection source is notified: relation sides are not data (D21), so a reader of `people.size` or of another element's sides doesn't run again (`Analysis::relation_notifies`; `faNotifyField` given to the JavaScript helpers; a `notify` flag of `fa_relate_*` and `fa_unlink` natively, the sources of sides keyed by their byte offset with bit 62 set in `fa_field_source`). The static may-write sets include the implied sides (§8.6): a `watch` that writes `ana.bestFriend` and reads `bao.bestFriendOf` is `REA003`.
- **Writes notify by what they write, not by their file** (lead, 2026-11-05): when the program declares reactivity anywhere (a whole-program fact from the scans, `Session::program_has_reactivity`), every file is instrumented for the sources of objects (relation sides, `reactive` fields, a write through a parameter notifies its targets); a file that declares no reactivity gets no reactive instances of its functions. A program without reactivity is generated as before. A call of another file's function from the outermost code is followed by a flush, and the package's entry function is outermost code like a program's.
- **Erased generic code** (JavaScript) stores a value of a type parameter read from a place through `faUnlinked`: a linked element (`[faSides]`) is copied without its links, any other value is itself.
- **Fixed on the way** (native, per unit): a module-level `reactive` value was neither initialized nor reachable from the other units (`reactive count = 1` read 0); `mutates count` of a `reactive` value is an effect path.

## `Fields` types and key sets (types brief §3.9, 2026-11-05)

- **Identity**: a `Fields` type is the interned ordered flag tree that `Keys<T>` already built (`TypeKind::Fields`: a leaf is a string literal, a group a tuple of its name and its own tree), not a list of dotted leaf paths: the two are equivalent (names are unique per level and a group's leaves are contiguous), and the tree is what `Keys`, `Pick` and printing need. `type A = Fields { … }` names the type for messages; two declarations with the same tree are one type (the first name is shown).
- **Values are compile-time constants**: `T { … }`, `T.flag`, `T.group`, a key set `{ … }` where a `Fields` type (or an optional of one) is expected, and `+`/`-` of constant operands get their bits in `Analysis::constants` (an `Integer`); the backends emit the number. A value lists flags and groups; `group {}` lists nothing (allowed in a value, `TY090` in a declaration). Unknown names are `TY092`, also for a `static` typed `Keys<T>` (it is a plain `Fields` type then); `TF010` only for a key set given as a compile-time argument or to a key-taking type function.
- **Operations**: `+`, `-`, `+=`, `-=` (both sides of the same `Fields` type, `E-TYPE-1` otherwise, also for any other arithmetic operator), `is in` / `is not in`, `==`, `Integer(s)` and the other integer conversions when the target holds every value of the set (`E-NUM-16` otherwise, suggesting `UInt128`), `toStringArray()`. A set prints as a key set, `{ read, nested { a } }` (`{}` when empty), also nested in composites. **JSON** (lead's choice, readable): a set is the array of the dotted paths of its flags, as `toStringArray()` (`["foo","nested.baz2"]`); reading accepts a flag or a group's name (all its flags), duplicates included; another name is a `JsonError` listing the accepted names (natively the array is checked as an enumeration of the names, the same message on every target). **`when`**: an arm whose pattern is a value of the subject's `Fields` type (`T { … }`, `T.flag`, a key set) matches an equal set; such arms cover no type, so the other sets need an `else` (`E-WHEN-1`). `is` and `is not` use the same exact-value patterns and their alternatives (2026-11-06): matching an optional set proves presence, while the other branch can hold another set or `none`. Both backends compare the bits; compile-time evaluation uses the same values.
- **Representations**: JavaScript, a number up to 32 flags (bit operations, `>>> 0` at exactly 32 flags), a `bigint` above; natively an unsigned integer of 8, 16, 32, 64 or 128 bits (`Repr::Int`, unsigned; at most 128 flags, so no array of words is needed). Printing and `toStringArray` are unrolled over the flags natively, table-driven on JavaScript (`runtime/fields.js`) and in the interpreter.
- **`Keys<T>` order**: the declaration order of `T` (its `type` declaration, else the order the anonymous object type was first written in, else the shape's order).
- **Key-set compile-time parameters** (`<Value, keys: DeepKeys<Value>>`): the argument is checked against the keys of the subject's type argument (`TF010`, the subject must come first) and bound to `Tuple(Fields type, bits literal)` (`Analysis::key_set_params`). In the body the parameter is the iterable of `@for` and the keys of `pick`/`omit` (`AN001` elsewhere). `Pick<Entity, keys>` / `Omit<…>` in the signature and `pick(entity, keys)` / `omit(…)` in the body, over a type parameter and a key-set parameter of the same function (gn-22, gn-23), are one hidden *derived* generic parameter per subject, keys and kind (`Analysis::derived_params`), rigid in the body and bound at each call (`finish_bindings`) to `pick_or_omit` of the subject's argument and the bound keys; so each key set is its own instance natively, and the instantiation lists carry it. On JavaScript the value is built by `faPick` / `faOmit` from the hidden parameter's paths. Types built by `Pick`/`Omit` print in their subject's order (`Analysis::inline_field_orders`, both backends). Interfaces retain the key-set signatures, derived parameters and complete instantiation order, so imported calls evaluate the same results. Hidden derived and implicit binders cannot be supplied explicitly (`GN007`): a caller cannot replace the result type the body actually builds.
- **`@for key in keys` over a key set** (a key-set parameter, a `static` key set): `key` is the dotted path of a key (a `String`); the body is checked once per key after unrolling (lead, superseding a first single generic check), `value[key]` at that key's field type: over a `static` key set at once, over a parameter for each application of the file once the module is walked, in the context saved at the loop (the function's own walk of the body is quiet). An error there is `TF011`, naming the key (and noting the application); the same error for several keys is reported once. The target must be a value of the key set's subject type, or for a `static` key set hold every key (`TF011`). Each check leaves a snapshot of the file's analysis (`Analysis::key_loop_bodies`) that the backends lower the key's body with. Natively the loop is unrolled per instance; on JavaScript it is a `for…of` over the keys when every key (of every application) gives the same code (`value[key]` read with `faFieldAt`), else unrolled (fields read directly; for a parameter, a `switch` on the application's index, its hidden value: `Analysis::key_set_instances`). Applications from other files are published through the interface and checked per key after callers are known (2026-11-06); JavaScript dispatches nonuniform bodies with stable subject/key tags.
- **Effects on another file's values are tracked** (lead, 2026-11-05): a function that writes a module-level value of another file (directly, through a call, or a relation side) has that effect in its signature as seen by callers, through the interfaces, exactly like an effect on its own file's values: facts about that value are invalidated after the call (fine-grained: the written path and below only), and an undeclared write is reported as for local values. Until now these writes weren't tracked, so `mutates people` on an import was never checked (`EFF011`) and callers kept stale facts.
- **Native executables stay position-independent** (lead, 2026-11-05): PIE (address randomization of the main binary) is kept; its cost must go instead: every symbol of the program and the runtime that isn't exported is `dso_local` with hidden visibility, so it is addressed relative to the instruction pointer without the GOT and without holding addresses in callee-saved registers.
- **Fields never written after construction** (2026-11-05, native; `fa_analyzer::proofs::written_fields`, `src/lower/frozen.rs`): a field `T.f` none of whose stores is anything but the literal that builds its object. Each unit lists its writes (`facts::WRITTEN_FIELDS`, a union): `field:T.f` for an assignment or compound assignment of the field, a reference to it that a `mutable use`, `reuse`, `provide` or a callee's changed parameter may write, and a built-in method changing it as its receiver (`a.f.push(…)`); `field:*.f` when the owner is not known (`a.b.f = …`); `whole:T` for the store of a whole value that may hold a `T` (an assignment to a local, a field or an item of a type containing `T`, `.=`, a built-in method moving or replacing the items of a collection of them, all but `push`, `reserve`, `add` and `getOrInsert`); `whole:*` for a destructuring store, a type parameter or a type without a stable name. A program lowered as one module computes the same set over its files. With the fact, a method reads each such field of `self` that its body (with the methods it calls on `self`, a read in a loop counting twice) reads at least twice, once at its entry: scalars and strings, a string with its bytes and length past the inline-or-heap test (`string_parts` returns them for that value). A call `self.m(…)` of a small method (at most 48 nodes, scalar parameters and result, no `return`, `throw`, `try`, closure, task, reference, nor call of anything but built-ins and methods of its own `self`; not generic, asynchronous nor recursive) is expanded at the Fa level into a method that reads fields of the same object once, its `self` standing for the caller's: LLVM's inlining alone reloaded the field after every call the caller made. `calc`'s parser: 139.2 M → 130.7 M instructions (its per-byte test of `self.text` gone; the parser now runs as many instructions as Goose's); `sexp` 94.8 M → 91.0 M.
- **Dependency security** (lead, 2026-11-05, after the tooling review): a lockfile hash is accepted only as `sha256:` followed by 64 hexadecimal digits; the tools delete only inside the cache folder, after resolving the path; every external command gets `--` before user-controlled arguments (`git clone -- <url> <dir>`); `file://` sources and path dependencies are allowed only in the root package and the workspace's packages, never in a dependency fetched from Git or a remote source (`DEP` error naming the dependency); paths from manifests and Git trees are normalized and rejected when absolute, when they hold `..`, a backslash, a drive letter or a NUL, on every OS; symbolic links are not followed out of the folder being scanned, and loops are detected.
- **After the backends review** (lead, 2026-11-05): (1) correctness before speed: the holes found in the native proofs (index proofs, dense maps, destination passing, never-negative under wrapping) are fixed first, each with its repro as a test; then the proofs move to the analyzer as facts both backends read (one implementation, JavaScript drops the same checks). (2) Release builds wrap 64-bit integers on every target (`BigInt.asIntN`/`asUintN` on JavaScript), as natively and as Rust does; the unit test asserting the opposite is wrong. (3) The LLVM programs harness keeps an explicit list of expected skips; any other unsupported construct or compile error fails. (4) A native segmentation fault is reported as a stack overflow only when the fault address is in the guard page; otherwise it is a crash with the address (a bug of the compiler). (5) JavaScript names: every field and value name is mangled when it collides with an `Object.prototype` property or a global the runtime uses; errors are recognized by a symbol, never by a field. (6) Native case conversion uses the full Unicode tables (generated, like the grapheme tables).
  - Implemented (soundness, 2026-11-05): the proofs moved to `fa_analyzer::proofs` (`index_facts`: the index proofs and the never-negative places; natively `lower/index_proofs.rs`, on JavaScript `index_access` for a synchronous single-file program; per unit natively through `facts::PROOF_CLAIMS`). A field claim covers every literal of a type with all of the owner's fields (a wider object, an instance of a generic type) and fails for an owner that isn't a known object type; the items or values of a collection type fail when a node of a type holding it comes from anything but a literal, a non-generic function of the program, a member or a built-in selecting among its receiver's values (`map`, `Map.from`, `split`…), or from a conversion, and stores through generic collections must be proven; the fixpoint runs until no new claim appears (a claim found while checking another was never checked: the generic-literal hole); reading a C pointer or letting C code write a non-integer value is opaque like JSON. Without overflow checks, the proofs ignore the analysis's intervals of integer types narrower than 64 bits (they assume a checked overflow), and steps and wrapping conversions into them. Per unit, the claims of generic code are `field:*.f`, `items:*`, `values:*`, and each unit publishes the field names of its types, so a wider type's failed field fails the narrower one. Dense maps: any store of a map item (whatever names the map) and any insertion but the reference's own `getOrInsert` end a short reference. Destination passing: the body reads no outer value that may change and names no function. Written fields: an owner that isn't a known object type is `field:*.f`; relation sides and values C code writes count. A segmentation fault outside the guard below the main stack prints `crash: segmentation fault at 0x…` and ends by the signal. The LLVM programs harness lists the expected skips per target (`codegen-llvm/tests/expected-skips/`). Open: the analysis's intervals (and the `INDEX_CHECK` it clears with them) assume that an overflow stops the program, which release builds don't do.
- **After the analyzer review** (lead, 2026-11-05): unsound acceptances are fixed first, each repro becoming a case; cross-file effects go with the relations engineer's effects work. Lambdas: a write inside a lambda drops the enclosing facts it may invalidate at the lambda's creation and at each call site that may run it (fine-grained: the written paths only); a lambda's own facts are those valid at every call. Deep call chains: the analysis must not depend on the main thread's stack (run it on a thread with the same stack as the pipeline's workers, or make the recursion iterative). Union normalization must be near-linear (sorted, deduplicated member lists; literal unions as sets). The `fa` binaries use mimalloc, as `design/parallel-pipeline.md` requires (not the compiled programs, whose allocator is the runtime's). The passes per file drifted from the single-walk design to about nine: fusing them is scheduled after the soundness fixes, measured by time and memory on the 1,000-file package.
- **`then` evaluates its steps once** (lead, 2026-11-05): "composing calls nothing: it only builds a new function" (function composition page), from the values the steps have when it is built: `f then g` evaluates `f` and `g` once, at the composition, on every target (value semantics: a later change of a variable holding `g` doesn't change the composition). JavaScript is aligned on native.
- **Compressed links for arena-allocated recursive values** (lead, 2026-11-05): on 64-bit native targets, a recursive type whose nodes live in an arena links them with 32-bit offsets scaled by the node alignment, inside one reserved virtual range per arena (32 GiB at 8-byte alignment): `binary-trees` nodes drop from 16 to 8 bytes, as Goose's. Exceeding the range is the runtime's out-of-memory stop (named, documented in the implementation section). wasm32 already has 32-bit pointers. Values that leave the arena (copied out) use ordinary pointers.
  - Implemented (2026-11-05, `src/lower/trees.rs`, the runtime's `take_arena_page`), with two departures from the text above, to the lead to confirm: (1) **one range for every arena**, not one per arena, and **its base is address 0**: a link is the node's address divided by 8, and the runtime reserves the arena pages from 2 GiB to 32 GiB (`MAP_FIXED_NOREPLACE`, `PROT_NONE`, committed 1 MiB at a time; the largest power-of-two part of it the system grants, at least 64 MiB, under an address-space limit such as the tests' `ulimit -v`). A per-arena base (or a `base + offset` decode from a global) cost a load or a register per decode, and short-lived trees (one arena per `bottomUp` of `binary-trees`) can't each reserve 32 GiB; decoding is now one shift, often folded into the addressing mode. (2) **Roots hold links too**: every value of a compressed type, in the arena or not, is the same struct of 32-bit links, so a method like `itemCount(self)` reads its receiver one way and needs no second instance; values copied out of an arena are copied into another arena (as before), so every node is in the range. Link 0 (address 0) is the absent edge. Off for wasm (already 32-bit), per-unit builds and non-Linux hosts; `FA_COMPRESSED_LINKS=0` turns it off to measure. A full range prints `stop: out of memory (the range of the arenas of recursive values is full)` and exits with 101. New nodes are addressed through their link (an opaque identity in `through_links`), so the builder keeps one 32-bit value alive across its recursive calls. `binary-trees` (audit size 14): 133.9 M instructions without compressed links, 139.4 M with them (Goose 128.1 M); D1 misses at size 17 halved (3.5 M to 1.7 M, Goose's 1.7 M); peak RSS 11.1 to 9.2 MB (20: 67 to 33 MB); CPU at 17 about 10 % lower than without.
- **No huge-page advice for the heap by default** (lead, 2026-11-05): `MADV_HUGEPAGE` made system time swing from 0.04 s to 0.57 s between runs of `sexp` on a `defrag=madvise` machine; the runtime gives no huge-page advice, for predictable times. Revisit only with a consistent measured gain.
- **Async and generic steps of `then`** (2026-11-05, native): a following step whose type is generic is instantiated by the result it receives (`check/compose.rs`, `instantiate_step`: the step node records the arguments and has the instance's type, `GN010` for a constraint the result doesn't satisfy), so `double then identity` and `shout then wrap` compose; a generic *first* step still needs its arguments (`identity<Integer> then …`; a composition that is itself generic, co-14/co-15, is not done). An `async` composition calls its steps' synchronous entries in turn natively (a step value's tagged table of entries is read for its synchronous one), as JavaScript calls them in turn: it has no async entry of its own yet, so awaiting it runs it blocking.

## Native `BigInt` (2026-11-05)

- **Representation**: one `i64` word (`Repr::BigInt`, `lower/big_integers.rs`). An odd word is an inline value, the word shifted right by one (−2^62 to 2^62 − 1): no allocation while a value fits in 63 bits, as the numbers page says. An even word is the address of a block (`FaBig` in `fa_runtime.c`: length, capacity, sign, then 32-bit limbs, least significant first). The form is canonical (a value that fits is never a block), so equal values have equal words when one is inline, and hashing reads the canonical form. The word 0 is no value (a moved-from slot): its drop does nothing. A literal beyond 63 bits is a constant block of the program (capacity 0: never freed, shared by copies). Rejected: a `{ small, pointer }` pair (16 bytes per value, two registers) and reference-counted blocks (copies are rare since parameters are references, and a count would need atomics across workers).
- **Operations**: the runtime borrows its operands and returns an owned value, a temporary of the statement like a built string; a block is copied deeply. Limbs of 32 bits keep every product and division in 64 bits (wasm32 and the freestanding target have no 128-bit routines); division is Knuth's algorithm D. `//` and `%%` round towards −∞ and `**` takes a non-negative exponent, checked in the generated code with the analyzer's `DIVISOR_CHECK` and `EXPONENT_CHECK` flags (`DivisionByZero`, `ArithmeticError`), as on JavaScript. `Float(big)` rounds to nearest, ties to even (`Number(big)`), `Integer(big)` and the sized conversions go through 128 bits with the range check of the target (`ArithmeticError { message = "<value> doesn't fit in <type>" }`), and `==` with an integer converts the integer. Printing divides by 10^9 per chunk.
- **Bounds stay memory-safe in release builds** (lead, 2026-11-05): with overflow checks off (`fa build`'s default), an integer operation that may overflow wraps, so the analyzer's intervals must not assume an overflow stops the program when they are used to remove an `INDEX_CHECK` (or any check guarding memory): an operation that can overflow yields its type's full range in unchecked builds. The only exception is the documented 64-bit counter argument (a non-negative place that only grows by `+= 1` can't wrap in practice). Like Rust: overflow wraps in release, out-of-bounds accesses never happen.
- **JavaScript package builds use the program's proofs like native per-unit builds** (lead, 2026-11-05): `fa build` of a package keeps its streaming memory bound: each unit publishes its claims in its interface while analyzed, the driver resolves the whole-program facts once every unit is analyzed, and each unit's JavaScript is generated after that, from a re-analysis of the unit (`pipeline::Report::reanalyzer`, as the native per-unit builds do) — never by keeping every file's analysis in memory. Async programs get the proofs natively too, with soundness tests where a task interleaving could invalidate a claim.
  - Implemented (2026-11-05, `packages/cli/src/streaming.rs`): the build's sink collects each unit's claims of the one goal the build reads (`proofs::unit_claims_of_goal`: `n` with overflow checks, `w` without) and writes at once every module whose JavaScript can't depend on them (`fa_codegen_js::reads_program_claims`: no item index counting from the end that the proofs would make direct with no claim failed; failed claims only take proofs away). The other units are generated after the last one: claims resolved, each unit analyzed again on the worker pool and dropped once written. `FA_DEFER_UNITS=1` defers every unit (the test that the modules are the same). On JavaScript the never-negative places only turn a `FromEnd` index direct, and the analysis clears an index's check only when it knows its sign, so no module of the 1,000-file package is deferred: `fa build --target=bun` goes from 22 s to 25 s of user time (the claims), peak RSS 140–165 MB before and after; with every unit deferred, 37 s, same peak. Async natively: the early return of `compute_index_facts` on asynchronous programs came with the first index proofs (734d5d5) without a reason and is gone: the claims are flow-insensitive, a proven array never shrinks anywhere, and the analysis drops the intervals of the values others may write at each `await`. Tests on both harnesses: `cli/tests/programs/proofs-async.fa`, `proofs-parallel.fa`, `proofs-worker.fa`. Open: the index proofs (the ones that matter on JavaScript) stay single-file; packages need a per-unit fact naming the modules that store to each place (see the proofs engineer's report).
- **Collection lengths are at most 2^48** (lead, 2026-11-05; an implementation limit, documented in the implementation sections): no machine addresses more, so the analyzer starts every collection length, index and count from `0..=2^48`; arithmetic on values derived from them is then computed exactly within 64 bits, and the wrap rule of unchecked builds removes nothing that this bound proves (the sieve's `isPrime[multiple]` stays proven). This replaces the "trap assumption" kept for 64-bit values derived from lengths and counters: a sound bound instead of an assumption.
- **Callbacks that throw, in user functions** (lead, 2026-11-05; analyzer review item 22): a function-typed parameter declared without `throws` accepts a callback that throws when the parameter is only called by the function (not stored, returned or captured by an escaping closure); the call then throws the callback's errors, like the built-ins. Natively a function value's calls already return through the error convention of its type; the callee instance for a throwing callback is a separate instance (monomorphized by the error set), so a non-throwing call pays nothing.

## Private array index proofs in packages (2026-11-06)

The per-unit design above is implemented in `fa_analyzer::proofs`: each file publishes the module of every field or collection place that it may supply, and of every array-of-objects type it mentions (`unit` lines). Reads count too, conservatively. The merged facts mark shared places (`i`), propagating wider object shapes and generic or unknown-owner stores. The index fixpoint stays local: a private array whose type no other file mentions, only passed to private functions whose calls are all seen, can use a field/collection invariant only when no other file supplies that place. Exported arrays and parameters of exported functions keep their checks. Arrays actually shared between files remain checked.

JavaScript streaming builds now defer a module when these proofs could remove an `INDEX_CHECK`, as well as when they remove counting from the end. Native builds use the same facts both per unit and when several files are lowered into one module. The native proof cache belongs to a file's `FileState`, because node indices are local to each file; a cycle of modules must never reuse another file's facts. Object fields supplied from a spread, an omitted optional, or an imported constant default are published too; when their values cannot be proven from local expressions, their never-negative claims fail conservatively. Regression programs cover wider/generic literals, imported defaults and a same-node-position module cycle, on all targets.

Measured with the release `fa` on the generated 1,000-file package (504,979 lines, 19.2 MB, `--target-share 0`, four threads, JavaScript build without minification): 8.54 s elapsed, 17.31 s user CPU, 154,556 KiB peak RSS (151 MiB), on the shared machine. With one thread and another schedule seed: 17.58 s user CPU, 133,676 KiB peak RSS; all 1,006 output files are byte-identical. Trees and analyses are still released per unit. The native object cache version is advanced to `split-4`: an object built with the old cross-file proof cache must not survive the correction merely because its first file's consulted facts stayed unchanged.

**Key-loop snapshots are opaque to these proofs.** An `@for` over a key set lowers the same nodes under a different analysis for each key. The first key's facts must not be cached for later keys, and one snapshot's stores do not describe the stores of every key. Repro: keys whose fields have the literal types `0` and `1000000`, indexing a private one-element array in their common body, printed the first item then produced a JavaScript `TypeError` instead of the caught `IndexError`. The main analysis now publishes `opaque` when it has key-loop snapshots; both backends consult that main analysis even while lowering a snapshot and keep these whole-program proofs disabled for the file. A precise merged summary of every snapshot's stores can recover this optimization later; ordinary analyzer flow proofs still apply. The regression also keeps a bad value pushed by an earlier key, then indexes through its field after the last key.

## Recursive integer returns and empty arena leaves (2026-11-06)

- **An optional recursive sum keeps its tail call visible to LLVM** (`src/optimize.rs`). After the speed pipeline at O2/O3, a return block of at most eight instructions, beginning with phis and ending with integer arithmetic and a return, is duplicated onto its incoming edges when one predecessor calls the function itself. At most four predecessors, no memory operations, calls, floating-point operations or values used outside the block; a conditional predecessor gets a separate return edge. `tailcallelim` then makes an accumulator loop: `1 + (self.left?.count() ?? 0) + (self.right?.count() ?? 0)` recurses down the left edge and loops down the right. Effects and arguments before the suffix still run once, in their original order. The module is verified after the CFG change. Applies to whole-module and per-unit builds; size and development pipelines keep their previous behavior.
- **An empty arena node is a call-free base case** (`lower/inlining.rs`). The existing recursive scalar base-case shortcut accepts either arm of an `if`, and an arena object's literal whose fields are all absent optionals (including explicit `none`). It is still a direct self-call with scalar parameters, no lambda, error convention, defaults or asynchronous frame; the guard only uses scalar operations and those parameters. Other object payloads and computed defaults keep the call. The leaf's temporary transfers its ownership to the merged result, so its cleanup never escapes the branch where it was created. No node-shape correlation is assumed: a missing left edge never proves the right one absent.
- **Measurement** (audit size 14, LLVM 18, identical stdout to Rust): `binary-trees` falls from 139,390,371 to 112,713,221 dynamic instructions; Goose uses 128,147,370 (Fa/Goose 0.88). The 15 alternating CPU runs at size 17 on CPU 1 gave medians 121 ms for Fa and 113 ms for Goose while another workspace suite was active: fewer instructions do not yet establish a CPU-time win. The report and IR are retained under ignored `benchmarks/audit/build/before/` (`binary-loops.json`); `/tmp/fa-native-perf-next/binary-trees-actual-cpu.json` records the default-size samples.
- **Generics migration, step 2** (2026-11-06): the user confirmed that the documentation rewritten in the shared checkout is the expected angle-bracket delivery. It is merged into the compiler worktree while preserving later compiler documentation. Parenthesized generic declaration lists are parser errors and old applications are analyzer errors (`GN031`), with the new spelling and a `fa migrate-generics` hint. Recovery still records the old nodes for the migration command; `--verify` ignores only its own `GN031` diagnostics. Ordinary calls, conversions and compile-time operations keep parentheses. The generic-argument spelling no longer changes which valid form a call means.

## Platform completion: AArch64, wasm libraries and tests (2026-11-06)

- **Linux AArch64 runtime**: the shared C source is compiled to its own checked-in IR, alongside x86-64 and wasm32. Selection, runtime declarations and the object-cache key include the target triple; no x86-specific intrinsics enter AArch64 modules. Native uses the host C ABI and libc, freestanding has AArch64 startup, Linux system calls and memory routines. The baseline CPU is generic. Regression tests always generate AArch64 ELF and representative programs run under QEMU (C structs, tasks, workers, timers, networking, compressed links and big integers). `FA_NATIVE_RUNNER` is a test-harness executable, not part of the user command line.
- **Wasm C library lifecycle**: `build.cLibrary` emits `lib<prefix>.wasm`, the C header and an importable `.mjs` factory on Node.js/Bun. Each factory call creates independent memory and runtime state, initializes module values and exposes the raw C API without per-call wrappers. `dispose()` runs the module destructors once; callers first destroy API-owned objects and then stop using the instance. The raw module exports `$fa.initialize`, `$fa.finalize`, `$fa.allocate` and `$fa.free` for other hosts; ordinary C identifiers cannot collide with them. Temporary argument/result buffers use `allocate(size, alignment=1)` and matching `free`; memory views must be recreated after growth. There is no misleading static archive for this target. Host imports can be supplied to the factory or through the existing `env.mjs` convention.
- **Resources imported from foreign namespaces**: destruction resolves the published method from its exact self type when a nested resource has no matching nominal interface key. A module-level resource's ownership flag lives in a global, so its constructor and finalizer do not share a stack allocation. Both have regressions across the relevant backends.
- **Wasm tests**: `fa test --target=wasm` compiles the test entry once, selects each body through `fa.testIndex` and starts a fresh instance in a fresh host process. Native and wasm enforce the runner timeout, mark the remaining tests of a stopped file as not run and continue other files. Watch mode preserves the chosen target and asynchronous setting. Async proof fixtures use a handshake between reader and writer; their result no longer depends on an emulator completing work inside a millisecond deadline.

## Generic metadata across files (2026-11-06)

`Interface` publishes a function's complete generic parameter order and its semantic runtime requirements (`GenericRequirement`: compile-time values and constraint methods; backends choose their representations). JavaScript uses the same requirement-to-argument helper for local calls and imported calls, including explicit applications used as values. Method implementations can themselves come from another file's interface. The summaries are remapped into the global type store and hashed by declaration identities and type contents; only metadata reached by exported signatures is retained.

A foreign key-set application publishes its parameter, concrete subject, bound keys and source module/span, without retaining the caller's tree or analysis. Once the callers are known, the analyzer revisits only units declaring key-loop bodies, checking each key with its own field type and reporting `TF011` with the key and application. The same mechanism feeds whole-program sessions, incremental edits, native instance waves and the streaming pipeline's re-analyzer. JavaScript's hidden key-set value carries paths and a stable subject/key tag instead of a file-local instance number: `pick`/`omit` read its paths and a nonuniform unrolled loop dispatches on the tag. Instances are ordered by stable concrete type hashes, independent of publication order. The pipeline passes a specialized unit's checked analysis to the JavaScript sink before dropping it, so checking and generating its bodies do not require separate re-analyses. Other files keep the existing streaming path and memory bound.

The native driver uses the complete published generic order as well: a compile-time value used only in the body (not in parameter or return types), or a derived binder with its own index zero, must not disappear from instance requests or be bound by that local index. Explicit imported applications used as values build the same unboxed closure pair as local applications. The native object cache advances to `split-5` so previous objects for those unchanged Fa sources cannot survive the corrected instantiation ABI.

Native generic field accesses resolve the declared field's name in the concrete owner layout. The ordinal in `Resolution::Field` belongs to the contract shape, which may omit fields before or after the selected one. The same translation handles extracted values, composite places, row fields, ownership paths, frozen reads, reactive field sources and hoisted collection accesses. The regression uses different field types before and after the selected field, a temporary, a nested copy/write and an array push loop; the imported `Type<human>` copying case also keeps all three string fields and changes the requested one.

JavaScript treats an erased type parameter as potentially owning a composite value at copy sites. A mutable destination, a returned borrowed value and a stored element use the existing structural `faCopy` helper, which preserves the concrete object's complete shape and copies nested values; primitive instantiations pass through unchanged. An array of parameterized elements cannot use the primitive-only shallow `slice` path.

## Native reservation bounds (2026-11-06)

A reservation must reject an unrepresentable byte count before narrowing it to a target
word or entering unchecked append stores. On wasm32, string reservations saturate at the
layout limit before conversion to usize; a counted item loop checks its byte multiplication
in i64 first. Array length plus reservation uses a saturating signed sum, so overflow cannot
turn a request into a no-op.

Map capacity growth checks signed addition, doubling, next-power-of-two construction and
allocation-size multiplication before performing them. Dense entry widths remain u64 until
the size check, rather than truncating a wide entry to wasm's size_t. Counts that cannot fit
stop with the existing out-of-memory exit; ordinary negative/empty cases keep their behavior.

## Compact integer map slots and reserved inline appends (2026-11-06)

A native inline map with a 32-bit integer key and a value of at most 32 bits uses an 8-byte
key/value slot. Key zero has one extra slot and an explicit presence bit; every other key
is its own empty-slot marker. Copies, growth and backward-shift deletion preserve that
representation. Other integer widths retain their existing layouts and hash protocol.

A counted character/digit append loop may keep a dynamically short result inline. Its
reservation checks the actual prefix plus the rounds; a separate mode bit is invariant on
the one-byte path and refreshed after a longer suffix. Loop unswitching moves that choice
out of a character loop when it is invariant. The inline path updates only the final tag
byte: its capacity word also contains payload, so replacing that word from an earlier
snapshot would corrupt native bytes 17–23 or wasm bytes 9–11. The slow path re-reserves all
remaining rounds, including after multibyte suffixes or multi-digit integers.


## Explicit copies, shared resources and written type unions (user decisions, 2026-11-07)

> **Current specification:** [memory management](../documentation/advanced/memory-management.md), reconciled in "Ownership specification and copy syntax (2026-11-16)" below. Resource sharing in the historical paragraphs below is revoked; String/Bytes and all storage-site rules follow the newer section.

Task and composites owning a Task are noncopyable and transfer ownership. This
revokes the intermediate universal-copyability decision; no Task reference count
is introduced. Collections and ordinary objects owning collections require
`copy value` to keep both values usable. An implicit last-use move invalidates
the source, including its aliases. Other ordinary objects retain value semantics.

> **Superseded for resources declaring `destroy`** by [Lead decisions (2026-11-15)](#lead-decisions-2026-11-15), "Ownership landing". The counted-Resource policy below, including the Resource-sharing premise of the following paragraph, is historical; the new decision preserves explicit synchronization-handle sharing.

Foreign resources and synchronization handles share their instance and state
through counted local handles. The last owner finalizes a resource. A resource
containing a collection is a sharing boundary: copying its handle does not copy
that collection. A resource containing a Task remains noncopyable.

Across workers, ordinary values require an independent copy or an exclusive move
that invalidates the source and aliases. Mutable shared state requires a common
Mutex. A Resource handle retains shared state, so it crosses this boundary only
under that Mutex or by exclusive transfer. Old unprotected aliases and handles
copied from Guard.value must not escape the protection; Task stays with its own
executor. This extends the existing thread-safety rule, without hidden automatic
field locking. Frontend cell/loan proofs and backend ownership support are in progress.

The JavaScript backend will generate copy/read/write/drop operations during
`fa build` from analyzed types. Erased generics receive concrete TypeInfo
operations, including Task ownership. The Fa Codec runtime supplies binary
primitives and fromFunctions(write,read); it neither compiles functions nor
interprets schemas while the program runs.

A conditional joining written Person and Greeting types with different methods
or destructors has type Person | Greeting, even if their fields are structurally
identical. The actual union member selects its method or destructor. A `with`
application uses names in the visible function signature, including the signature
of a function-valued parameter or field.

## Closed root-region proofs across units (2026-11-06)

- **The analyzer owns the semantic proof** (`fa_analyzer::regions`). Each checked unit publishes stable type and builder identities, constructors, forbidden uses and array ownership roles. The first module publishes the sorted manifest of the scanned graph once; every unit names that manifest and contributes its modules. Resolution requires the complete, exact graph. Missing facts, a deferred body or an analysis error disable every region. Whole-module and per-unit lowering consume the same resolved facts (`regions.roots`), and every consulted answer enters the object-cache dependency log. Objects predating this contract are invalidated by `split-regions-1`.
- **The initial proof is conservative.** Recursive objects retain optional self edges and finite fields without ownership. Named unions admit direct self edges, child `Array<Root>` edges and finite passive owned payloads. Arrays outside a builder own independent roots; the proof identifies child arrays by their stable builder and array type. Every constructor belongs to a named, synchronous builder returning that root family. Captures, outgoing references, mutations of the recursive graph, arbitrary containers, returned child arrays and data records escaping outside their union member reject the root. A pattern may borrow a child array only from its actual parameter place; an unrelated root parameter does not justify matching a temporary.
- **Unknown ownership is never passive.** A generic or unknown field, a resource, task, function or unsupported recursive container fails the shape check; this does not depend solely on cached type flags. Until concrete generic instances and all their uses can contribute a complete proof, generic function bodies and key-loop snapshots make the graph opaque. Foreign declarations/calls and C-library entries disable regions too. Native lowering keeps its target-dependent layout and page-size guards; a positive semantic fact alone does not select a physical representation.
- **Ownership remains per root.** Nested builders join the current region; a copied root leaving that region acquires an independent owner. Child-array cleanup releases its buffer without recursively releasing nodes owned by the parent region. A copy into an ordinary root array must preserve independent element ownership. The backend must implement these roles before admitting array-bearing layouts; it may conservatively reject a shape. The accepted single-address-band invariant of compressed links remains unchanged, and compressed recursive-object links remain disabled in per-unit builds until their ABI is shared by every unit.

## Short strings in the function frame (2026-11-06)

The approved 64-byte budget applies from initialization to a non-escaping mutable that may
outgrow inline storage, including an empty initializer. Immutable runtime values keep the
ordinary inline form up to 23 bytes on 64-bit targets or 11 on wasm32; immutable literals keep
permanent storage, and syntax-proven small mutable maxima stay inline. Larger runtime values
fall back to a heap block. A previously explicit heap reservation above the budget may move
unchanged. Clearing a mutable keeps its current reservation.

A buffer belongs to one declaration in one function frame. Copying or moving a frame value
copies bytes into the destination's own buffer, including a declaration reused by a loop.
Normal ownership transfers detach the bytes before a header can reach another kind of owner.
Read-only parameters borrow as before; a callee keeping the value copies it. The language
rejects replacing or declaring a mutating primitive String parameter (EFF005/EFF006).

The three-word String ABI is unchanged. The low capacity bit tags a writable, non-owning
64-byte buffer, with the inline bit taking precedence. All heap capacities are even (large
exact byte counts round up by at most one byte); this leaves wasm's high capacity bits and
size limit available. Capacity checks strip the frame bit, updates retain it, and no drop or
grow operation frees or reallocates a frame pointer. A buffer live across suspension becomes
part of its coroutine's frame. This is an implementation choice under the existing
`Analysis::non_escaping` proof; it does not relax the proof or any language check.

## Unobserved capacities of region arrays (2026-11-07)

The closed ROOT_REGIONS proof also publishes `capacity-unobserved` for an admitted `Array<Root>` when no module observes that family's array capacity. A capacity read on either an ordinary root array or a child array removes this permission for both; reads through aliases, a function value and chained or pattern-bound fields count too. This is an additional positive fact, never an assumption from a missing negative claim: incomplete manifests, foreign code, deferred bodies and unsupported member-only arrays keep their conservative rejection. It reuses the existing semantic walk and fact dependency log. Native lowering may freeze a child array at its exact length only after consulting this fact; an absent fact preserves its original capacity.

## Recursive aggregates: exact empty-field reservations (2026-11-16)

The first isolated `scene` change removes the geometric slack of the existing
counted append-loop reservation, without changing recursive ownership. The
analyzer publishes a separate closed `arrays.capacities` permission when **no
module reads any Array capacity**. This deliberately global rule covers aliases,
widened element types, patterns and function values. An exact scanned-module
manifest is required in whole-module and per-unit builds; missing/deferred/error
contributions, generic bodies, key-loop snapshots and foreign declarations/calls
reject it. C-library lowering also rejects it. The manifest implementation is
shared with the unchanged root-region proof. Consultations invalidate cached
objects when an observer appears in another unit.

Only the already-proven counted append to an empty array field uses the permission:
reserve its nonnegative trip count with `fa_array_reserve` rather than geometrically
rounding it with `fa_array_room`. Keep the header's address, ordinary ownership and
every push's capacity check. Calls through aliases and later structural mutations
remain valid, and errors still destroy the constructed prefix. Nonempty fields and
local arrays keep the previous path (locals need geometric amortization over
repeated loops). This does not claim that the array is frozen after construction.

`scene`'s 112-byte inline child objects previously reserved four slots even for one,
two or three children. Its current object/array shape with mutable passive fields
is outside the existing root-region proof. Region coallocation and smaller headers
require a further structural-mutation/lifetime proof; they are not inferred from
this capacity permission. No traversal is reordered: floating-point folds,
exceptions and observable effects prevent a blanket allocation-order rewrite.

At audit size 9, `scene` falls from 9,538,351 to 9,479,696 instructions
(−0.615%; Fa/Goose 1.208 → 1.201). All 28 other audit rows remain within
+0.0122%, below the +1% limit. At default depth 12, Fa falls from 147,351,353
to 146,392,565 instructions; modeled LL data read misses 658,815 → 1,022,
total LL data misses 776,875 → 96,420 (Goose 76,194). Exact child slots remove
2,731,568 raw bytes before allocator rounding. GNU-time peak RSS is 7,552 KiB
versus the baseline 9,984 KiB and Goose 6,656 KiB.

The first 21-round CPU series interleaves the preserved compiler's original
executable, the candidate, an identical candidate control, Goose and Rust.
Point ratios are old/Goose 2.805 and candidate/Goose 1.483; candidate/old
0.529 (paired median 0.532 [0.490, 0.603]). The control is 0.9635/0.9638,
which fails strict 3%: **CPU improvement not resolved**. Retain that primary
series; a longer 63-round supplemental series gives 1.540 / 1.467 [1.334, 1.674]
against Goose and 0.555 / 0.539 [0.518, 0.599] against the original Fa. Its
control also fails (0.9328/0.9111), so CPU remains not resolved. Both are retained
in the generated aggregate JSON. The remaining layout/traversal work and measurements
are in `benchmarks/results/2026-11-16-aggregates.json` and
`/home/castor/fa-lead/reports/perf-aggregates.md`.

## Compact payloads in proven root regions (2026-11-07)

The analyzer's portable, closed root-region proof is shared by all compilation units.
It admits immutable recursive unions with fresh local child arrays, rejects escaping
views, references, captures and node mutations, and requires the contribution of every
module. Missing information keeps the ordinary owning representation. Root arrays own
independent regions; child arrays inside a builder borrow its region and release only
their separately allocated buffers. Moving a frame-local child-array header into a node
detaches the header before the builder returns.

A one-field String or Array payload can share the node's allocation. Reading it reconstructs
the normal borrowed String or Array ABI; keeping the value copies its contents. Long
payloads retain an ordinary external owner with an idempotent region cleanup record.
Copies or returned subtrees get an independent root region. A positive, separately logged
`capacity-unobserved` fact allows a frozen child array to use its exact length as capacity;
any capacity read in any unit removes that fact without removing the region proof.

In a whole Linux 64-bit module with a reserved arena address range, recursive union arrays
can store 32-bit links. Selected member payloads use a marked 16-bit header when the type
store's complete nominal-member count bounds all ids below the marker. Other members,
anonymous unions, errors, C boundaries, split modules and unsupported targets retain their
ordinary ABI. Larger layouts and incomplete proofs fall back conservatively. Region
chunks are suballocated from heap pages, with a shared page bitmap preventing a neighboring
root's release from returning a page still in use.

Bounded nonnegative integer appends with at most five digits write pairs from a static
decimal table. The branch proving the digit count also proves the narrowing to 32 bits;
the two-byte stores explicitly have alignment one. Larger and negative values keep the
general conversion.

The selected region chunk is 1 KiB, suballocated from heap pages when compressed links
are disabled and drawn from the existing common reserved range otherwise. Compared with
4 KiB, default-size sexp reduces CPU and peak RSS substantially, while binary-trees pays
about 3.3% CPU in the same sampling run. This tradeoff remains visible; instruction counts
alone do not establish a CPU win over Goose. The heap page size and compressed address
range are unchanged.

## Fused nonempty splits and late ids (2026-11-07)

A temporary split immediately filtered by a one-parameter lambda whose body is exactly
`not part.isEmpty()` can omit empty parts while constructing the array. The callback
contains no other read, call, effect, index dependency or capture. The source and separator
are evaluated once in their original order. The array retains the raw split's capacity,
including geometric growth on wasm and multi-byte separators; all other filters keep
their ordinary behavior. An empty separator still produces characters. The existing
split-view ownership proof remains responsible for detaching bytes at an escape.

Compact ids are reserved below bit 15 during preparation. Ordinary named and anonymous ids
use monotonic checked counters that skip that bit, so late interning cannot make an
ordinary box resemble a compact member. Anonymous ids retain their separate high domain;
errors and stable split-unit ids keep their existing protocol.

Only String/Character arrays can have the negative-capacity compact representation.
When a statically different element width is passed to ordinary array assignment or copy,
the runtime does not inspect or materialize that form. Equal-sized non-String layouts
conservatively retain the check.

## Interpreter scope and JIT for native tests (user decisions, 2026-11-14)

- **The interpreter stays a compile-time tool**: a `fa run` without Bun and a REPL are not goals. `fa-interpreter` keeps evaluating `static`, `@` calls and configuration files, and gets no runtime of its own (I/O, tasks, workers, foreign code). This confirms the `fa run` entry at the top of this file; a full runtime would be a third implementation of the semantics after JavaScript and LLVM.
- **`fa test --target=native` runs through LLVM's JIT by default**: the test module is compiled in memory by ORC in `fa-native`, instead of being written as an object and linked into an executable (`compile_tests_linking`). It is the same lowering, the same passes and the same code generator as a native build, without the object file and the link. The runner's guarantees stay: fresh module-level values per test, a stop ends only its test, the timeout.
- **Isolation of the tests**: the module is compiled once, then the runner forks one child per test. The linked executable stays the path where `fork` is missing, and where the JIT can't load the program.
- **Profile**: `dev` (`-O0`, FastISel), with the overflow checks of development.
- **`fa run --target=native`** goes through the same JIT.
- **Implementation** (`packages/codegen-llvm/src/jit.rs`, `tests/jit.rs` of the `fa` command): the module is emitted as an object in memory and added to an `LLJIT` (`LLVMOrcLLJITAddObjectFile`), which links it in the process of `fa-native` against the C library the compiler uses; the lookup of `main` links everything before the program starts. The JIT is an in-memory linker here: nothing is compiled lazily. Choices:
  - *Thread-local variables are emulated* (`TargetOptions::EmulatedTLS`, set by the shim): a JIT has no thread-local storage segment, and ORC's native support needs its own runtime library. Each access is a call of `__emutls_get_address` (libgcc, already in the process), so the allocator's thread-local size classes are slower than in a linked executable: acceptable for runs and tests, and the reason `fa build` never uses these objects.
  - *`exit` is replaced* by a function that flushes the C streams and calls `_exit`: the program must not run the exit handlers and static destructors of the compiler, least of all in a forked child.
  - *`fa run`* calls `main` in the process of `fa-native`, on its main thread, with `SIGPIPE` back to its default (Rust ignores it); the analysis is dropped first. The optimization level stays what `fa run` used (`-O3` unless an option says otherwise): only the tests take the dev profile.
  - *A package compiled per unit* (`SplitOptions::in_memory`) keeps its cached objects, compiled with emulated thread-local variables and kept apart in the cache; the JIT loads the units, the entry and the runtime object instead of linking them.
  - *`fa test`* compiles at `-O0` (also when linked), builds the arguments before `fork`, and reads the child's standard error with `poll` until the deadline (`FA_TEST_TIMEOUT`).
  - *The linked executable stays* for `FA_JIT=0`, a program that links C libraries (`build.link`), `--emit-ir`, `--size`, another triple (`FA_NATIVE_TRIPLE`), the `native-freestanding` and `wasm` targets, `fa develop --target=native`, systems without `fork`, and a program the JIT fails to load (`Error::Jit`). `FA_JIT_TRACE=1` says which one runs.
  - *`fa` itself still doesn't load LLVM*: it handles a loaded program as a `fa_codegen_llvm::LoadedProgram` trait object, implemented in the LLVM code that only `fa-native` reaches (`tests/jit.rs` checks the dynamic section of `fa`).
  - *Checked*: the 145 programs of `packages/codegen-llvm/tests/programs` give the same output, standard error and exit code loaded and linked at `-O0` (but a duration and an address in two messages).
  - *Measured* (release build, 15 runs, median, on a shared machine under load, against `FA_JIT=0` with the same options): `fa run hello.fa -O0` 145 ms against 234 ms; at the default `-O3`, 239 against 305; `fa run` of the `modules` fixture with cached objects, 217 against 340; `fa test` of `modules` (6 tests run), 307 against 418; of `tasks` (3 tests), 308 against 370. The JIT's own link takes about 1 ms for one object.
- **Not chosen**: a tiered, profiling JIT (Fa is statically typed and monomorphized, so there is nothing to speculate on; profile-guided optimization covers the rest), and Cranelift or copy-and-patch (a second lowering, as for the `dev` profile in `design/compilation-with-llvm.md`).

## Generic angle brackets (user decision, 2026-11-04)

- **Generics use `<` and `>`**, for types and functions alike, declarations and uses: `type Pair<Left, Right> = …`, `function first = <Item>(items: Array<Item>): Item? => …`, `Array<Integer>`, `Integer<min = 0, max = 200>`, `first<Float>([1, 2])`. Parentheses are only calls and conversions (`Int8(x)`), so `f(a)(b)` is always two calls, even when `f` is generic and returns a function. This supersedes the rule telling a generic application from a call (spec review T4, types brief D18), which was ambiguous with defaults and `static` literal types, and unreadable without the declaration. Considered and not chosen: binding generic arguments with `with` (`(f with (Value = Float))(x)`, too heavy), and forbidding explicit arguments like Swift (compile-time value parameters could no longer be given).
- **A function's generic parameters start its signature** (after `=`), not its name: they are part of its type. So a lambda can declare them (`<Value>(value: Value) => value`), and a function type can have them (`(transform: <Value>(value: Value) => Value) => …`). A value of a generic function type must be known at compile time (a named function or a lambda given directly; `GN030` otherwise), and the function receiving it is instantiated per function argument, so nothing is boxed natively; on JavaScript it is erased. Generic function types are never inferred: an unannotated lambda is generic only when its expected type is.
- **Tokenization, no lookahead**: (1) `<` followed by whitespace (space, tab, line break) is the comparison; any other `<` opens a generic list. (2) Inside an open generic list, `>` closes it; outside, it is the comparison. (3) Parentheses, brackets and braces suspend the list, so a comparison inside it is parenthesized: `Choose<(count > 255), UInt16, UInt8>`. (4) `<=`, `>=`, `=>` and `->` are longer tokens, never brackets (`Pool<people->bestFriend>`). Consequences: `a<b` is a syntax error (write `a < b`); a generic list starts on the line of its `<`; `>>` closes two lists (no shift operator).
- **Exports**: `export type<First, Second> = …`, `export function = <Item>(…) => …`.
- **Status**: implemented in the parser, the analyzer, the formatter, both backends' fixtures and the documentation (commits `48c2e330`..`c25b6b5d`). Left to implement, from the decisions below (also in `design/todo.md`): the narrower `GN030` (parameters of lambdas and of function types, the argument check) and the message wording of `E-DECL-6` on `let f = <T>(…) => …` (the single diagnostic is implemented); the error message of `<Item> async (…)`; the formatter's breaking of long generic lists; the re-reading of an unclosed `<` as a comparison, and the message of an unclosed list after a type.

### Open points of the implementation (decided by Fable for the user, 2026-11-15)

- **A generic function type is written only as the type of a parameter of a `function` declaration** (named functions and methods). Its argument is a named generic function, a lambda written as the argument, or the caller's own parameter of a generic function type (forwarding: `function applyTwice = (transform: <Value>(value: Value) => Value, …) => applyToBoth(transform, …)`, instantiated transitively). Everywhere else it is `GN030`: `let`, `static` and `mutable` declarations (`let alias: <Value>(value: Value) => Value = identity`), return types, fields, collection elements, and parameters of lambdas or of function types (`run: (transform: <Value>(value: Value) => Value) => Integer`, accepted today). Reasons: one way to name a function (an alias adds nothing over `identity`, and `E-DECL-6` already refuses lambdas in declarations); native generic function parameters use instance tables, which need no compile-time evaluation of bindings, returns or fields, and never box; a lambda or a function type with such a parameter would itself be a value that must be known at compile time, a second level nobody asked for. The rule can be widened later without breaking code (first candidate: a generic method requirement in a constraint, `{ map: <Result>(self, …) => … }`, resolved statically like any method).
- **`let f = <T>(…) => …` is `E-DECL-6` only**, with the fix `function f = <T>(…) => …`; the second error reported today (`GN015`) is dropped. `let g = identity` stays `GN015` (annotate with a function type that isn't generic, which binds the parameters: `let g: (value: Integer) => Integer = identity`).
- **`async` comes before the generic parameters**: `async <Item>(item: Item) => …`, for lambdas and function types, as implemented. It mirrors the declaration (`async function name = <Item>(…) => …`: `async`, then the signature, which starts with its generic parameters) and TypeScript (`async <T>(x: T) => x`), so there is one order and it doesn't surprise JavaScript developers. `<Item> async (…) => …` is a syntax error whose message gives the right order. `async` is the only prefix of a lambda: effects (`throws`, `mutates`, `requires`…) follow the return type, unchanged by generic parameters.
- **Long generic lists (formatter)**: rule 1 of the tokenizer stays (a `<` followed by a line break is a comparison), so the first item always stays on the line of `<`. A line break is never a separator inside a generic list (it ends an unclosed list, which is what makes the recovery below possible): items are separated by commas. The formatter breaks, in this order: (1) what follows the list (the parameters, the body), (2) a last item written between braces or parentheses, as today (`Map<String, {` … `}>`), (3) the list itself: a line break after each comma, the following items indented once, no trailing comma, and `>` on its own line at the indentation of the statement:
  ```fa
  type Registry<Key: String | Integer,
  	Entry: { id: Key, name: String },
  	Fallback: { name: String } = Entry
  > = { … }
  ```
  A list is either on one line or one item per line. This form already parses, for declarations and applications. Not chosen: never breaking (lines without a limit), and allowing a line break after `<` (it would bring back lookahead to tell `a <` at the end of a line from a list).
- **Recovery of an unclosed generic list** (`if count<limit { … }`): when the explicit generic parameters written after an expression aren't closed by `>` (the parser meets the end of the line, the end of the file, or a token that can't continue the list), the parser reports the error once, goes back to the `<`, and reads it as the comparison operator, in the expression context it had: the condition stops at `{`, the block is the block of the `if`, and no other error comes from the mistake. The nodes and diagnostics produced inside the abandoned list are dropped. The message depends on what precedes `<`: a capitalized name (`Array<Integer = []`) gets "this generic list is never closed: add `>`", anything else the comparison message of today (`write count < limit`). A list of a declaration (`type Pair<Left = …`, `function f = <Item(…)`) is only reported as unclosed. A list that does close by accident (`if a<b and c > d { … }`) is not re-read: no rule without lookahead tells it from a real list.
- **Noted while deciding, no change**: `>=` right after a list (`Array<Integer>= []`) is the comparison token (rule 4), reported as such; the formatter always writes ` = `. There is no shift operator (`>>` closes two lists; integers have shift methods).

## Strings: UTF-16 semantics, UTF-8 storage (user decision, 2026-11-15; details decided by Fable)

Supersedes the grapheme rules of strings ("Strings decision" of the spec review, V21 and V22; the entries "Simple strings" and "String slicing" above, as far as they count grapheme clusters) and the `Character` view of "Minimal representations" (2026-11-03). The documentation (`values/strings`, `operations/string`, `values/bytes`) is the source of truth; the work left is in `design/todo.md`.

- **Semantics: a `String` is a JavaScript string on every target**, a sequence of UTF-16 code units. `length`, `text[i]`, slicing, the positions of `indexOf` and the order of `<` are exactly JavaScript's, natively, on wasm, on JavaScript and in the compile-time interpreter. Fa's own rules stay: an unproven index `throws IndexError`, `indexOf` returns `Integer?`, negative indices, no implicit conversion to a string.
- **Why, against the alternatives.** A JavaScript string can't carry a cache, so any other unit is emulated at `O(n)` per `length` on JavaScript (grapheme clusters: a regular expression test per call, and a segmentation that follows the engine's Unicode version, not the compiler's; UTF-8 bytes: a count per call, plus a conversion of every index that crosses a JavaScript API). Natively we own the runtime: a flag, a cached length and breadcrumbs live in the string. So the JavaScript meaning is the only one that is free on JavaScript, identical everywhere, and cheap to emulate natively. Not chosen: a target-dependent `length` (shared code disagrees between the browser and the server), UTF-8 bytes everywhere, grapheme clusters (the previous spec), and UTF-16 or Latin-1/UTF-16 storage natively (every string operation in several widths, transcoding at every file, socket and C boundary, an 11-unit inline string).
- **Native storage stays UTF-8**, in the 24-byte layout: pointer, byte length, capacity with flags; inline up to 23 bytes; literals in read-only data. With the ASCII flag, a code unit is a byte and everything is as before. Without it, a heap string caches its UTF-16 length (non-continuation bytes plus four-byte sequences) and builds breadcrumbs (the byte offset of every 64th code unit); the scheme is the one that was specified for grapheme clusters, with a cheaper unit and no Unicode table. The ASCII flag (`SIMPLE`) no longer excludes `'\r'`.
- **Lone surrogates are allowed, as in JavaScript.** An index or a slice may cut a surrogate pair; the result is stored as WTF-8 (the three bytes of the surrogate; a pair is always the four bytes of its code point, so equal strings have equal bytes), and a "surrogates" flag marks the strings that may hold one. Concatenation joins a lone high and a lone low surrogate. Literals can't contain one (`\u{D800}` stays an error), decoding never creates one, and `toUtf8()` and every output write `U+FFFD` for each. `isWellFormed()` tests it.
- **`<` is the UTF-16 code unit order**: free on JavaScript; natively the byte comparison, corrected at the first differing byte (a four-byte lead against `EE`/`EF`).
- **`for character in text` yields the code points**, each as a `String` of one or two code units, like `for…of`; the index is the code unit position of the code point (it advances by 2 after a pair), so it stays a valid index.
- **`Character` is removed.** `text[i]` is a `String` of one code unit, the loop variable a `String` of one code point; a string literal is always a `String`. `characters()` stays, as the explicit grapheme API, and returns `Array<String>`; it is the only operation that uses the UAX #29 tables (linked natively only when it is called) and `Intl.Segmenter`.
- **`Bytes`** is a new prelude type: a fixed-length sequence of bytes, a `Uint8Array` on JavaScript, the layout of `Array<Byte>` natively. `text.toUtf8()` encodes, `String.fromUtf8(bytes)` decodes and `throws Utf8Error`, `String.fromUtf8Lossy(bytes)` replaces invalid sequences. `bytes.toString()` prints the bytes like an array and never decodes. Natively both conversions move the block when the source is dead: no copy, no transcoding.
- **Input and output are bytes first**: reading gives `Bytes`, writing takes `Bytes`, and the text variants are named with `Text` (`File.readText`, `File.writeText`) or `text()` (HTTP bodies). Parsers of text formats (`Json.parse`) accept `Bytes` directly.
- **No ropes natively**: a uniquely held `mutable` string appends in place with a geometric capacity; ropes would add a branch to every read. They are not observable, so the question can be reopened by a measurement.

### Decided by Fable (asked by the user, or needed to write the pages)

- **`utf8Length()` exists, as a method.** It is the length of `toUtf8()` without building it: what a file, a database column in bytes or a protocol counts, and what shared validation code needs to agree between the browser and the server. *Name*: `utf8Length`, in the family of `toUtf8`/`fromUtf8`; `byteLength` would suggest the size of the string in memory (two bytes per unit for a JavaScript developer) and is the name of another notion on `ArrayBuffer`. *Form*: a method, because it is `O(n)` on JavaScript (`Buffer.byteLength` on Bun and Node, a `charCodeAt` loop on `web`), while Fa's properties are `O(1)`; natively it is the stored byte length, `O(1)` (a lone surrogate is three bytes, like the `U+FFFD` that replaces it). **No `utf16Length`**: it is `length`, and a second name would suggest that `length` is something else. **No code point count method**: `text.codePoints().length` is recognized and counts without building the array; it is rarely needed (a `VARCHAR(n)` of PostgreSQL), and a third length would blur which one is "the" length.
- **`codeUnitAt(index): UInt16`** (JavaScript's `charCodeAt`), for lexers that compare numbers; same bound rules as `text[index]`. Comparing `text[i]` with a literal compiles to a code unit comparison on both backends, so it is a convenience, not the fast path.
- **`bytes(): Array<Byte>` is removed** in favour of `toUtf8(): Bytes` (one way to get the bytes); iterating `text.toUtf8()` without keeping it doesn't build it.
- **`Bytes` has a fixed length** (no `push`), like `Uint8Array`: a growing `Bytes` would need a wrapper object on JavaScript. Bytes of unknown length are built in an `Array<Byte>` and converted with `Bytes.from(array)` (a move natively). Constructors: `Bytes.from(items)` and `Bytes.filled(length, value = 0)`; `toArray()` goes back.
- **`Utf8Error { position: Integer }`** is a new built-in error (the index of the first invalid byte); `ParseError` holds its input as a `String`, which invalid bytes can't be.
- **`String.fromUtf8` keeps a byte order mark** (as `U+FEFF`), so that decoding then encoding gives the same bytes on every target (`TextDecoder` needs `ignoreBOM: true`).
- **The lossy decoding is a second function**, `String.fromUtf8Lossy`, not an option of `fromUtf8`: whether a function throws can't depend on an argument. `File.readText` is strict (a `FileError`); `request.text()` and `response.text()` are lossy, as `fetch` is.
- **`split("")` splits into code units**, and searches match code units (a search can match half of a surrogate pair or a part of a grapheme cluster), as in JavaScript.
- **Literal replacements (decided by the lead, 2026-11-16).** `String#replace` and `String#replaceAll` insert the replacement as is: `$` has no special meaning (`$$`, `$&`, `` $` `` and `$'` are ordinary text), on every target and at compile time. The search is a string, so there are no captures; interpreting replacement data as a mini-language would silently change its meaning. JavaScript emits a literal without `$` unchanged, doubles `$` in a replacement literal, and uses a function returning a once-evaluated dynamic replacement. "JavaScript semantics" for strings means the UTF-16 model (lengths, positions, order, what a search matches), not every quirk of a JavaScript method; a quirk applies only when a page states it.
- **Well-formed literal types (decided by the lead, 2026-11-16).** A string literal type always holds well-formed text, stored as UTF-8. A compile-time string value with a lone surrogate has type `String`, without an exact literal type. Turning it into a literal type, including `Schema.StringLiteral`, `TypeFromSchema` or a `static` used as a type, is an error: "a literal type cannot hold a lone surrogate"; use `String`, or make the value well-formed. Source escapes already require Unicode scalar values and cannot introduce lone surrogates. The runtime string value itself remains valid Fa data.
- **Locale comparison is runtime only (decided by the lead, 2026-11-16).** `String.compareLocale` depends on the locale data of the machine running the program and is refused during compile-time evaluation with the usual `META002` diagnostic. This supersedes step 1's blanket CT eligibility for pure string methods. The native implementation currently ignores locale and compares code units; proper collation is a standard library follow-up, not part of this analyzer correction.
- **Slice views cannot be replaced (decided by the lead, 2026-11-16).** A reference to a slice is a view of a range of items; assignment of the whole view is an error, even when the lengths match. Assign its items through a mutable view (a range-copy loop can become one block copy), or reseat a `mutable use` with `reuse`. This applies to Bytes, arrays (whose page previously specified only copied slices and was silent on whole assignment through a reference), and string slices. Ordinary mutable slice copies and whole-owner aliases remain assignable. The analyzer reports `REF016` at the assignment target and does not record a write effect for the rejected replacement.
- **`Schema.Character` becomes `Schema.Bytes`.**
- **The place step `Characters(range)`** of the analyzer (string slices) keeps its name; its bounds are code unit positions.

### What survives of "Minimal representations" (2026-11-03)

- **Survive unchanged**: text stored as UTF-8 bytes; inline strings up to 23 bytes and stack buffers up to 64 bytes; `capacity`, `reserve` and `from(…, capacity = n)` on strings (a storage hint in bytes natively, nothing on JavaScript) and on collections; parameters never copied; folded module constants; inlined small helpers; "programs that walk text work on the bytes, never on a copied array of characters" (now: on the string itself, by index, `codeUnitAt` or iteration).
- **Superseded**: "characters are views" and the compact `Array<Character>`: there is no `Character`; a one-unit string is an inline string, and a comparison with a literal doesn't build it. `bytes()` is `toUtf8()`.


## GrowingArray native layout (decided by Fable for the user, 2026-11-15)

The question: Goose's growable arrays (`T[>..]`) are contiguous and never move, each on a "data stack" (2 GiB of reserved address space, pages committed as it grows, stacks assigned statically). Fa's `GrowingArray` is a segmented list. Should Fa change its native layout? Nothing below was measured for this decision: the measurements of the string-building benchmark (`GrowingArray<Byte>` against `Array<Byte>`, `String` and Goose) were not available, so the last point is conditional.

- **Decision: `GrowingArray` stays a segmented list on every native target**, with the optimizations in progress (cached cursor and end pointer, block copies per segment, index checks hoisted, `x = []` reusing the segments). A contiguous array on reserved address space is **not** the layout of the type; it may only come back as the first segment of some arrays (last point).
- **Why not one reservation per array** (option 2). Goose can afford it because its compiler assigns every growable array to one of at most 1024 stacks. A Fa `GrowingArray` is a value: a field of an object, an item of a collection, a local of a task, a copy sent to a worker. Their number is not bounded statically, and each reservation costs:
	- at least one 4 KiB page and two system calls, against a 64-byte block from the allocator: 64 times the memory of a small array, and an array per object is a normal program;
	- two mappings: Linux allows 65,530 per process by default (`vm.max_map_count`), so about 32,000 live arrays, and reserved space counts against `ulimit -v` and container limits (a test of the interpreter already fails under one);
	- a maximal size fixed at creation: items can't move, so an array that outgrows its reservation needs another block anyway, which is a segmented list again;
	- two layouts for one type, since wasm32 can't reserve address space, and a page allocator of its own on the freestanding target.
- **Why not regions shared by several arrays** (option 4 as Goose does it). Only the last array of a region can grow in place, so a region is one array at a time, or a stack discipline. Tasks break it: a `GrowingArray` held across an `await` lives in a task whose lifetime is not nested in the others', and a server holds one per request. Workers and `for parallel` multiply the regions by the number of threads. What is left is the set of arrays that the compiler can prove alone and long-lived, which is the conditional point below, not a layout.
- **Why not a hybrid that switches** (option 3). No scheme makes an array contiguous after the fact without moving its items: the first items already have their addresses in allocator blocks. Two ways keep the references valid, and neither is worth it:
	- the reserved region becomes the *last* segment (items below the threshold stay where they are): the array is still not contiguous, methods that want a flat array still copy, and indexing pays a compare instead of a `clz`. Memory gains nothing: the untouched pages of a large segment are not committed by the system either;
	- mapping the pages of the old segments a second time inside the region (`memfd`, `mremap`): the old addresses and the contiguous ones then designate the same memory, but it needs page-aligned segments from the first item (the 4 KiB minimum again), is specific to each system, and is impossible on wasm32.
- **What segments really cost, and how each cost is removed without changing the layout**:
	- `push`: nothing once the cursor is cached (one compare, one store, one increment, as in a contiguous array);
	- iteration and copies: one loop or one block copy per segment, about `log2(length)` of them;
	- `array[index]` with an unknown index: a shift, a `clz`, a subtraction and the load of the segment pointer, a few cycles that a loop can't hoist. It matters little for this type, whose point is to hold references, which are plain pointers;
	- **the views are the real cost today**: every read-only method except indexing, `length`, `isEmpty`, `get` and `for` copies the whole array into a temporary one (`fa_segmented_flatten`), `O(length)` per call. They must run on the segments instead (see `design/todo.md`); a flat copy stays only where an `Array` is really produced (`toArray`, a move into an `Array`);
	- the header: 400 bytes (48 segment pointers), 6 times the first segment. To shrink.
- **Contiguity is asked with a capacity, not with address space.** Following "capacity is managed by the programmer when it matters" (2026-11-03): the size of the first segment becomes a property of each array instead of its item type (`k` stored in the header, read once before a loop). `GrowingArray.from(items, capacity = n)` and a `reserve` on an empty array make a first segment of at least `n` items, so an array that stays within its capacity is one contiguous block, indexed by a single compare and an addition; past it, the next segments double as usual, with no limit and no failure. It is the same layout and the same code on native, wasm32 and freestanding. `reserve` on a non-empty array allocates the next segments ahead.
- **Trade-off accepted**: an array whose size is not announced keeps a `clz` per unknown index and `log2(length)` blocks instead of one; whole-array operations run per segment. In exchange every `GrowingArray` costs 64 bytes plus its header, works the same on every target, and never fails for lack of address space.
- **Conditional: a reserved first segment chosen by the compiler.** With `k` per array, a reserved region is nothing more than a very large first segment whose pages are committed on demand: no second layout, and a fallback to an ordinary first segment when the reservation is refused. It is implemented only if the measurements ask for it:
	- *Benchmarks*: `benchmarks/string-building` with a `GrowingArray<Byte>` (in progress), plus a new `benchmarks/growing-index` (random reads and writes by index in a `GrowingArray<Integer>` of 16 and of 1,000,000 items, against `Array<Integer>` and Goose's `T[>..]`). *Metric*: CPU time, release builds, synchronous mode, median of the usual runs.
	- *Closed* if, with the optimizations in progress, `GrowingArray` is at most 1.10 times the time of `Array` on both benchmarks and not slower than Goose on string-building.
	- *Otherwise, profile first.* A gap in `push`, iteration or copies is a bug of the segmented code (nothing structural explains it) and is fixed there. A gap in the views is fixed by running the methods on the segments.
	- *Reserved first segment* only if, after that, a benchmark stays more than 10% slower than Goose **and** more than half of the gap is the segment lookup of indexing. Then: on 64-bit native targets only (never wasm32), for the arrays the compiler sees as alone and long-lived (module-level, or a local of a function that is not `async` and not called in a `for parallel` body, filled in a loop, without a capacity); 1 GiB reserved each, at most 64 live at once per process, an ordinary first segment when the budget is used or the system refuses.
- **No `clear()` (user decision).** `GrowingArray` and every growing collection keep having no `clear()`: a method of a growing collection never invalidates a reference. Emptying one is an assignment of an empty collection, `x = []`, which replaces the value and so invalidates the references into it like any assignment. Natively, when the collection is held by a `mutable` variable or field, `x = []` drops the items and keeps the storage (the segments, pages and index), so the next elements reuse it; the memory is returned when the collection is destroyed.

- **Amendment after the first measurements (decided by Fable for the user, 2026-11-15).** Measured at `2e43d820` (`design/archive/native-goose-performance.md`, `native-goose-growing-array-results.json`): string-building `GrowingArray<Byte>` 1.085 times `Array<Byte>` in CPU; growing-index 1.665 times Goose at 16 items, 1.06 times at 1,000,000 (1.49 times in instructions).
	- *The 16-item result is not a case for a reserved segment.* With `k = 3`, 16 integers span segments 0 and 1, and the compare placed before the `clz` is a branch taken at random under random indices: the gap is that branch and the 13 instructions of the later-segment path, an implementation cost of the lookup. It exists for every array between 1 and about 8 times its first segment, whatever the default size, so a larger default first segment only moves it and is rejected; so is a reservation, which would cost a page and two system calls for 16 items and help at most 64 arrays.
	- *Rule: the lookup of an unknown index has no branch that depends on the index*, apart from the bounds check: `t = index >> k`, `segment = 63 - clz(2t + 1)`, `start = ((2^k << segment) >> 1) & -2^k`, one directory load. The directory pointer of the header is always valid (the inline entries, then a heap directory holding all of them). The loop-invariant test `segments <= 1` and the provably contiguous paths stay. If needed, the directory stores segment addresses biased by their start. Same code on every target.
	- *Instructions are not the metric.* At 1,000,000 items the lookup is 75% of the instruction gap and almost none of the CPU gap: the time is cache misses, which the lookup overlaps. Every threshold of this decision is in CPU time; a share of a gap is measured against the `Array` control (CPU of `GrowingArray` minus `Array`, over `GrowingArray` minus Goose), not by counting instructions.
	- *Benchmarks:* growing-index gains a 1,000-item row (in cache, 8 segments, overflow directory). *Closed* when `GrowingArray` is at most 1.10 times Goose and 1.10 times `Array` in CPU at 16, 1,000 and 1,000,000 items (ratio of medians and median of paired ratios), and `GrowingArray<Byte>` at most 1.10 times `Array<Byte>` on string-building. The gap of string-building to Goose is shared by `Array<Byte>` and `String` on a path that is already contiguous: it belongs to the general Goose goal, not to this layout, and replaces "not slower than Goose on string-building".
	- *Reserved first segment, amended:* never for small arrays. It stays conditional for large ones only: if, with the branch-free lookup, a row of at least 1,000,000 items stays more than 10% slower than Goose in CPU and more than half of that gap is the `GrowingArray` minus `Array` difference. The other conditions are unchanged (64-bit native, arrays alone and long-lived, 1 GiB, at most 64, fallback). Not triggered by the measurements above. A reservation chosen past a size threshold is the reserved last segment already rejected (items can't move).
	- *Not decided here:* announcing a capacity from a counted fill loop (`for i in 0..n { push }`), a separate optimization that must not be used to pass these benchmarks.

- **Closure (decided by Fable for the user, 2026-11-15).** Measured at `83d8763d` (`native-goose-growing-array-branchless-results.json`): the branch-free lookup and the biased directory pass every indexing gate (16, 1,000 and 1,000,000 items, both ratios, at most 1.076×); conditional mispredictions at 16 items fell from 4,006,041 to 4,152 (`Array`: 4,138). The large row is 0.913× Goose: the reserved first segment is not triggered and is **not implemented**.
	- *String-building is not resolved by the measurement, and is not declared passed*: 1.122× `Array<Byte>` by ratio of medians, 1.090× by median of paired ratios, 1.089× on lower quartiles, 1.164× on minimums, 1.070× in instructions; the previous series gave 1.085×. On this host the paired ratios of one series span 0.93 to 1.32, and `String` moved from 1.00× to 1.10× of `Array<Byte>` between two series with the same binary. The estimate is 1.10 ± 0.03.
	- *The layout question is closed anyway*, by attribution instead of by threshold: every buffer of this benchmark announces a capacity and stays in one segment, the extra instructions are in `appendInteger` (+7.0 M) and `main` (+5.1 M) while `add` is level, and the only remaining layout alternative (a reserved first segment) is conditioned on the large indexing row, which passes. No result of this gate could change the layout. **`GrowingArray` is a segmented list with the branch-free lookup on every target; this is final.**
	- *The gate is not changed after the fact* (not "paired median only"). The residual is code generation of `GrowingArray` on contiguous paths, tracked in `design/todo.md`: inline reset for `x = []`, block append when iterating one growing array into another, invariants of the indexed write hoisted. Its acceptance is the same 1.10× in CPU on both measures.
	- *Rule for CPU gates:* a result within ±0.05 of its threshold is decided only by a series containing a same-binary control (one binary under two labels, interleaved) whose labels differ by less than 3% on both measures. Otherwise it is recorded as not resolved, and settled by a profile, never by choosing the statistic.

## Local immutable collections on the stack (user decision, 2026-11-15)

**User rule:** every local immutable collection uses preallocated frame storage
when its lifetime permits it. An immutable collection known at compile time,
local or module-level, instead uses read-only data, like a string literal. This
applies to arrays, maps, sets, pools, columnars, their growing variants, and
`Bytes` once implemented. JavaScript keeps its existing objects and copy rules.

Implementation choices:

- **Budgets:** at most 2 KiB per collection and 4 KiB of collection storage per
  non-recursive function invocation. A resolved direct-call cycle has 512 bytes
  total, including at most 128 bytes summed over all call-result offers in the
  frame (see the reviewed rule below). Headers, alignment, indices and directories
  count toward these limits.
  Two KiB accommodates an ordinary stable-table chunk and its index, or small
  pool/segment bookkeeping; the frame cap bounds the sum of many such literals.
  The limits are shared by every target rather than tuned to a benchmark.
  All stack allocations have constant sizes and are emitted in the entry block,
  so a loop reuses its space rather than accumulating allocations. Larger
  constructions use the existing heap path. No input-sized `alloca`, virtual
  address reservation or unbounded async frame is introduced. The budgets bound
  additional space per call, not recursion depth; the existing native stack
  overflow handler and wasm engine limits still apply. Freestanding retains its
  existing limitation: stack overflow is not converted into a Fa stop there.
- **Escapes (user decision): favor stack over heap, but heap over copy.** A
  non-escaping collection uses frame storage. An owning field/collection/module
  store, an escaping capture, a task/thread transfer, or survival across `await`
  requires heap storage from creation. An unknown use also chooses the heap.
  Never construct in a frame and copy out to rescue an escaping value. The
  initial lowering proof accepts indexing, scalar properties, immediate builtin
  receivers and iteration. It rejects owning and unknown reads, deferred
  iterators, bound methods, captures, foreign exposure and asynchronous code. Heap locals retain the analyzer's existing moves. Static constants
  still copy when a mutable owner needs independent storage.
- **Return destinations (user decision):** a fresh collection returned by a
  builtin or user function must be built directly in caller-provided storage
  (a local, field, collection slot or forwarded return destination). Returning
  is therefore not an escape. This rule also applies to objects and tuples:
  returned aggregates must not be copied through memory. Existing SSA moves, early recursive
  boxes, direct construction of pushed object literals and foreign `sret` are
  useful foundations, but do not implement a universal destination-passing ABI.
  Until that ABI reaches a construction path, use the existing heap return and
  ownership transfer, rather than introducing frame-to-heap copy-out.
- **References:** `use` and iteration borrow the original slots; the analyzer's
  mutability and invalidation rules remain authoritative. A reference cannot
  outlive its owner. A value slice keeps its existing independent copy semantics.
- **Destruction:** static storage drops nothing. Frame storage is never freed,
  but its owned items are still dropped at each scope exit, including errors,
  breaks and returns. A mutable copy of static data owns independent payloads.
- **Layouts:** arrays retain `{ items, length, capacity }` and the word following
  the header (already present for the 96-byte inline heap buffer). The word
  distinguishes heap, static and frame storage without overloading the negative
  capacity used for compact character arrays. Tables retain their ordinary
  stable chunks and index, allocated together in frame storage when they fit.
  Immutable pool reads use compact chunks because they never derive a chunk
  from a slot address. Object columnars retain their aligned chunks: a 64 KiB
  chunk cannot silently become a large stack allocation. Growing storage must
  retain its segment addresses and any later segments must remain independently allocated.
- **Construction scope:** literals directly initializing a `let`, and nonempty
  separator `String.split` directly initializing a proven non-escaping local.
  `split` receives a fixed caller buffer up to 2 KiB in a non-recursive function;
  recursive calls draw from a shared 128-byte offer budget per frame. Both are
  bounded by the remaining collection frame budget (see the reviewed rule below). A byte-length upper bound can
  prove it fits without counting; otherwise counting stops as soon as the slot
  budget is exceeded. It chooses the frame or ordinary heap path before building
  any items. The bounded scan trades some CPU work for avoiding allocation and
  relocation; all Unicode boundary checks are preserved. Empty separators
  keep the existing character/compact-character path. Array `map`/`filter`, required borrowed `Array.from` copies and synchronous
  object/tuple return slots are covered by the extensions below. Collection
  return forwarding is implemented below; remaining constructor paths are tracked in
  `design/todo.md`; no post-construction copy onto the stack.
- **Targets:** use the same ABI and fixed limits on native, freestanding and
  wasm32. On wasm, entry allocas use LLVM's linear-memory shadow stack; no
  input-dependent extension or larger suspended task frame is permitted.

The implementation report and tests specify the currently covered constructors
and element shapes; this decision is the intended rule for every collection,
not a claim that all construction paths have been converted at once.


### Reviewed by Fable for the user (2026-11-15)

These verdicts supersede the initial implementation choices above:

- **Confirmed:** fixed byte budgets shared by targets, conservative escape
  proofs, runtime object-columnar heap chunks, completed-prefix cleanup,
  static no-op drops, frame item destruction without freeing the frame, and
  no stack-to-heap copy-out. Larger aggregates and collections retain caller
  destinations, forwarding through calls, function values, branches, named
  locals and nested construction.
- **Small aggregates return by value:** on 64-bit targets, an object/tuple
  whose layout flattens to at most two scalar leaves and at most 16 bytes
  retains the baseline SSA return. On wasm32, exactly one scalar leaf returns
  by value. Other aggregates use output slots. Throwing small-value functions
  keep `{ value, error }`. The return layout, per generic instance, is the only
  selection input, shared by direct calls, thunks, function values and lambdas.
  “Never copied” forbids a copy through memory: register results store directly
  into their final early box, field or element. Parent-before-child allocation
  remains; returned-local coalescing applies only to output-slot types.
- **Recursive budget:** 4 KiB per non-recursive frame, reduced to 512 bytes for
  functions in a resolved direct-call cycle, including methods and generic
  instances. The source declaration's cycle applies to each instance. Literal
  blocks retain their exact aligned size, within both byte budgets. Recursion
  through function values is not detected in this revision, as accepted by
  the review.
- **Call-result offers (tightened by Fable for the user):** non-recursive
  functions reserve `min(2 KiB, remaining frame budget)`. In a resolved
  direct-call cycle, all offers share a **128-byte per-frame sub-budget**
  inside the 512-byte collection budget. Each reserves
  `min(128 - offer bytes reserved, 512 - collection bytes reserved)` with the
  existing alignment and no offer below 64 bytes. Literals consume only the
  total collection budget, in either lowering order. Charge offer bytes only
  when storage is actually reserved. Forwarded offers reserve no frame bytes
  and are unchanged. Further results take the heap path before construction;
  never copy out later.
- **Recursive scratch (implementation):** `split_into` calls in recursive
  functions keep their scanning/construction scratch in the helper's transient
  frame (`noinline` on the call), instead of embedding it at every recursive
  level. Immutable borrowed String parameters in recursive frames decode inline
  bytes directly from the parameter's stable place. Primitive parameters cannot
  be mutated; computed values and mutable places retain SSA snapshots against
  intervening writes. This optimization is confined to recursive functions,
  where it is needed to control frame storage. A broader experiment changed
  three benchmark binaries and is not retained. The storage constants are
  unchanged.
- **Output alias invariant:** an output destination is never reachable from
  an argument, capture or global during the call. This justifies `noalias`.
  Future forwarding into existing fields or ordinary push/insert slots must
  prove this invariant, or use a variant without `noalias`.
- **Stack probes:** native functions, generated helpers and linked runtime
  definitions use `"probe-stack"="inline-asm"` on x86-64 and aarch64. LLVM 18
  was checked with a 16 KiB aarch64 frame: it touches each crossed 4 KiB page.
  A large frame must not jump over a worker's guard page. This does not add
  freestanding signal recovery or per-worker alternate signal stacks.

**Depth gate (Fable for the user, 2026-11-15):** A recursive function holding
`split` locals must not cost more than 2× the baseline stack per frame
(inclusive), on native and wasm, for `recursive_split` and its four-live-splits
variant. It is checked on builds without leak checking as
`baseline_depth ≤ 2 × final_depth + 8`; the 8 frames absorb the fixed,
non-per-frame stack overhead. Leak-checked depths are recorded alongside for
information but are not the gate.

Native measurements use a 256 KiB stack limit; wasm retains its default 1 MiB
shadow stack. The gate covers call-result offers; exact literals remain bounded
by the 512-byte total instead. All four unchecked comparisons pass. At the wasm
four-split boundary, 16,385 ≤ 2 × 8,191 + 8 = 16,390, with exactly 64 → 128 bytes
per recursive frame. The allowance is a number of frames, not a percentage.
Measurements and validation are recorded in `native-goose-stack-review-results.json`.


## Capacity and reserve on every collection (2026-11-15)

- `reserve(additional)` follows Rust's `Vec::reserve`: reserve for current length/size plus the argument; `from(source, capacity = n)` requests total capacity. Arguments are nonnegative integers; the operations never truncate or shrink. Allocation failure (including size overflow) follows the runtime's ordinary allocation failure path.
- The API covers `String`, `Array`, `Map`, `Set`, `Pool`, `Columnar`, `OrderedColumnar` and every growing variant. `String.from` copies an existing string, with a byte capacity hint natively. `Bytes` stays fixed-length and has no capacity API: no operation could consume spare storage, and `filled` already asks for its exact length.
- `capacity` is an O(1) storage observation: items for collections, bytes for native strings. On JavaScript and in the compile-time interpreter it equals length/size and reservation is a no-op, matching the existing JavaScript decision without inventing a second counter. String capacity is therefore intentionally target-dependent, as is spare collection capacity; it must not govern program logic.
- `reserve` needs a mutable receiver on every target. Arrays, sets and ordered columnars use `mutates self` (their items may move); strings use the same effect as appends. All other collections use `mutates self.capacity`: reservation preserves existing item addresses and length/size references, but may change capacity. Maps and sets reserve both entry storage and the index (accounting for tombstones and load limits).
- Copies preserve contents, not spare capacity. A copied `GrowingArray` starts with one segment large enough for its length. Its header keeps a small inline segment directory and allocates further directory entries only when needed. `k` is fixed while items exist. On an empty array, reservation may replace retained segments with one larger first block, preserving at least the old total capacity; the assignment that emptied it already invalidated references into the former items.

- **Directory detail**: the growing-array header is 64 bytes on 64-bit native targets and 40 on wasm32. The first three segment pointers always stay inline. The fourth segment allocates eleven directory entries: copies of the three inline pointers and eight more slots, enough for eleven segments altogether. The twelfth segment reallocates that directory once to its final size: 64 pointers on 64-bit targets, 32 on wasm32. Only the directory moves; every item keeps its address. A lookup reloads the directory from the header after a call that may grow the array. An empty reservation that rebuilds the first segment frees its old overflow directory before resetting the segment count; this lets sized deallocation infer either directory size from that count without another header field. Explicit reservations choose the smallest power-of-two first block that fits; unreserved arrays keep the approximately 64-byte default. After the branch-free formula missed the string-building gates, the authorized second step stores integer addresses biased by `start * item_size`, with wrapping pointer-width arithmetic. Indexing adds `index * item_size`; runtime walks and frees restore the original allocation address. This avoids forming an out-of-allocation pointer in C or an inbounds LLVM GEP. Segment zero has no bias, including in frame and static headers.
- **Argument ownership**: a constructor keeps its copied or moved source registered for cleanup until all capacity expressions succeed. This preserves normal left-to-right argument evaluation and frees the source if a later hint throws. Storage hints still evaluate their expressions on JavaScript, despite not allocating storage; the Boolean-array-to-`Uint8Array` optimization evaluates the hint before the fill-loop bound too.

### Storage and capacity integration (2026-11-15)

- Keep the GrowingArray header at 64 bytes natively and 40 bytes on wasm32.
  Its segment-count word is represented as two 16-bit fields: count (at most
  64) and storage kind, followed by the existing 32-bit `k`. LLVM uses a nested
  struct for these fields so the layout does not depend on byte order.
- A static or frame literal reserves one first segment large enough for its
  known item count, with `k` at least the type's ordinary default. This avoids
  a second directory in the bounded buffer. Read-only globals point their
  directory at their own three inline slots; frame headers do likewise.
- Reserve on a live growing frame collection keeps its first segment and puts
  later segments/directory on the heap. Destruction frees those later blocks
  but neither the frame header nor its first block. Reset already invalidates
  old references; replacing an empty first segment switches to a frame-header
  marker whose new segments are all owned. Ordinary Fa `reserve` requires a
  mutable owner: the immutable-frame proof rejects owning/unknown uses and
  mutable owners use heap storage from creation. Static values are copied
  before mutation. Thus array/set relocation never applies to frame/static
  originals, and stable map/pool/columnar reservations retain ordinary heap
  layouts and their existing address guarantees.

### Reviewed by Fable for the user (2026-11-15)

- **1. `reserve(additional)` and `from(…, capacity = total)`: confirmed.** It is the user's wording of 2026-11-03 and Rust's pair (`Vec::with_capacity(total)`, `reserve(additional)`), and the two are not the same question: a constructor has no current length to add to, and `reserve` is called when `n` more items are about to arrive. Three reasons against a total everywhere: (a) on a string the capacity counts bytes and `length` counts UTF-16 code units, so `text.reserve(text.length + n)` would mix two units, and the correct total needs `utf8Length()`, which is `O(n)` on JavaScript; "n more bytes" needs no measure; (b) a total is always written `reserve(x.length + n)`, a read and an addition that `additional` makes unnecessary; (c) the mistakes are not symmetric: a total passed to `reserve(additional)` reserves too much, while an addition passed to a total `reserve` reserves nothing, silently. The parameter is named `additional` in every signature and hover, and the option is named `capacity`: the names carry the difference.
- **2. A target-dependent `capacity`: confirmed, with the guarantee stated.** `capacity >= length` (or `size`) is the only relation that holds everywhere; the rest is unspecified, and differs between targets, between allocator versions, and between compile-time and run-time evaluation of the same expression on one target (`@f()` against `f()`). So `assert buffer.capacity >= 1000` is a native-only test, and the pages now say so. It is not the `length` problem: `length` is what every program computes with, while `capacity` has no use in logic that `reserve` doesn't cover (a "grow when full" test is harmless on JavaScript, where it reserves nothing); what is left is checking and printing a reservation, which is what the property is for. Not chosen:
	- *no `capacity` property*: the strictest reading of "same results on every target", but it overturns the user's decision of 2026-11-03 (restated in the strings decision) for a risk limited to one misuse (a buffer bounded by its capacity instead of a limit of its own), leaves `mutates self.capacity` naming a place nobody can read, and removes the only way to check a reservation from Fa code (the native test programs do). It is the alternative to take if a real program is ever bitten;
	- *the last requested hint on every target*: a counter next to every JavaScript array and string, which is the boxing the JavaScript rule forbids, and a number that describes no storage;
	- *a warning when `capacity` flows into logic*: exact, it is a taint analysis through variables and calls; syntactic (a comparison of `capacity`), it flags the legitimate native assertions and misses a value stored first.
- **3. Effects: confirmed, with the implication made a rule.** `mutates self` for `reserve` on `Array`, `Set`, `OrderedColumnar` and `String` is the effect of their `push`, `add` and append: reserving may move the items, and "may" is all a signature can say. `self.capacity` is a path of the same kind as `self.length` and `self.size`: an `Integer` property of the collection, disjoint from the items, so it invalidates no reference. **Rule added: an effect on `length` or `size` implies the same effect on `capacity`** (adding or deleting may allocate or release storage). The analyzer already applies it to invalidate what is known about `capacity`; it must also let a function that declares `mutates items.length` call `items.reserve` without declaring more (to check, `design/todo.md`). The converse doesn't hold: `mutates items.capacity` allows neither `push` nor `add`.
- **4. Copies and `Bytes`: confirmed.** A copy takes what its contents need: ~~copies are implicit and frequent in Fa~~ (**superseded wording:** collection copies require explicit `copy`, ownership landing November 15/16), spare room in each would be memory nobody asked for, and nothing observes it on JavaScript. `Bytes` has a fixed length, so spare storage has no use; `Bytes.from(array)` still moves the block of a dead `Array<Byte>` natively, spare room included, which nothing observes.
- **5. `GrowingArray` header: confirmed against the layout decision, with one amendment.** 64 bytes (40 on wasm32) for the length, `k`, the cursor, the end, three segment pointers and the directory pointer is the "smaller header" that was asked. `k` fixed while items exist is the invariant that matters (item addresses depend on it); replacing the retained segments on an *empty* array is safe, since the assignment of `[]` invalidated every reference and an empty array has no item to keep in place, and it converges: the next `x = []` then `reserve(n)` finds a first segment that is large enough. **Amendment**: a directory of 64 pointers allocated at once costs 512 bytes at the fourth segment, that is at the 33rd item of a `GrowingArray<Integer>`, whose items then hold 512 bytes too: more than the 400-byte header it replaces for arrays of 4 to 7 segments, and "an array per object is a normal program". The directory starts with 8 entries (64 bytes, enough for 11 segments) and is reallocated once to its final size, which is 64 entries on 64-bit targets and 32 on wasm32. It holds only segment pointers and is reloaded from the header after any call that may grow the array, so moving it moves no item (`design/todo.md`).
- **The measurement doesn't change the layout decision, and the question is not closed.** On string-building, `GrowingArray<Byte>` is 1.085 times `Array<Byte>` in time (under the 1.10 threshold, by a margin smaller than the noise of a shared machine, and 1.27 times in instructions) and 1.37 times Goose (over). Two facts frame the next step:
	- most of the gap to Goose is not the segments: `Array<Byte>` is itself 1.26 times Goose and `String` 1.16 times. In time, 41 ms of the 58 ms belong to code the three versions share; that part is followed under the Goose goal, not under this decision;
	- the benchmark reserves its buffers, so every array is already one contiguous first segment. A reserved region of address space would run the same path (one compare against the first segment, one addition): **it cannot gain anything here**, and the conditional "reserved first segment" stays as written, to be judged only on `benchmarks/growing-index` with arrays whose size is not announced.
- **Next step: fix the segmented code, as the decision says ("otherwise, profile first").** The +8.8% of instructions is a regression of the per-array `k`, which the decision asked to check ("`push` and indexing of default arrays don't get slower"), and nothing structural explains 47 M instructions more than `Array` on arrays of one segment. In order: (1) in a loop that neither grows nor assigns the array, load `k`, the first segment's pointer and its size once, and index with one compare and one addition before any `clz` (the stores of `appendInteger` and `add`); merge that compare with the bound check when the capacity covers the length; (2) acceptance: at most the 206.5 M instructions of `c74a2278`, then at most 1.10 times `Array<Byte>` in instructions as well (195 M); (3) write `benchmarks/growing-index` and apply the thresholds on both benchmarks, with paired runs.

### GrowingArray contiguous fast paths (implementation, 2026-11-15)

- An allocated segment count of at most one is a sufficient proof that the
  live prefix fits in the first segment, including frame/static literals and
  zero-size items. Indexing checks a positive index against the live first-segment prefix
  with one comparison; the ordinary bounds and negative-index normalization
  remain on the fallback. More than one allocated
  segment conservatively keeps the `k` lookup, including its first-segment
  comparison: retained or preallocated segments need not contain live items.
- This count test avoids reconstructing `2^k` at every indexing site or copy.
  Stable loops can select a contiguous version once. Growing-array pointer
  loads describe the complete initialized header and its eight-byte alignment;
  this permits speculative header loads, without asserting immutability across
  growth or replacement.
- A closed-use proof can keep the default `k` of a nonzero-size empty local
  owner: every use must be a direct `push`, indexing or iteration. Replacement,
  reservation, aliases and unknown uses reject the proof, as do foreign and
  multifile programs. These ordinary pushes and nonzero-size block appends
  never change `k`; zero-size appends can reserve and are excluded. The proof
  is cached per source symbol and uses the item's layout, never a collection
  length. General values still read `k` from their header.
- The amended lookup uses a nonzero `2t + 1` code and one all-segment
  directory, with no branch or select based on the index. Its initial heap
  directory contains eleven slots to preserve the existing reallocation
  boundary at segment twelve while mirroring the three inline pointers.
- Byte-match iteration uses the ordinary array search when there is at most
  one segment, with the header captured before iteration under the existing
  iteration rule. Each search still reads the current bytes after the previous
  body; the segmented cursor remains the fallback. Append/fill/search helpers
  defer the default `k` normalization to the segmented helper that needs it.

### Caller buffers for array transforms (implementation, 2026-11-15)

- `Array.map` and `Array.filter` directly initialize a proven immutable local
  in its bounded caller buffer when the input-length capacity fits. The ordinary
  heap path is selected before callbacks run otherwise. Filter uses the input
  length as an upper bound: it never evaluates a callback twice to size storage.
- Register the result before invoking callbacks, with length zero, and advance
  its length only after each completed item. A callback error therefore drops
  exactly the constructed prefix, including owning string/object payloads.
- A borrowed live `Array.from(source)` without an explicit capacity hint builds
  the required value copy directly in that destination. Already owned/movable
  arrays retain their existing storage: moving a heap owner beats copying it
  into a frame. Explicit hints retain the existing source-snapshot-before-hint
  semantics until that case can choose final storage before the snapshot.

### Object and tuple return slots (implementation, 2026-11-15)

- In synchronous compilation mode, object and tuple results use a caller-owned
  output pointer before ordinary parameters, after a closure environment when
  present. Successful nonthrowing functions return `void` and mark that pointer
  with LLVM `sret`. Throwing functions return only their error pointer: LLVM
  requires an `sret` function to return `void`, so their destination is plain.
  This placement also meets LLVM's first-or-second-parameter `sret` constraint.
- Direct calls, generic instances with supported layouts, function-value thunks
  and lambdas share this protocol. A fresh local, nested object field/tuple item,
  mapped array element or forwarding return supplies its actual slot. Literals,
  blocks, `if` and `when` forward it. Structural conversions and existing-place
  assignments retain staging until aliasing and error behavior permit direct
  construction. Never overwrite an existing owner before its RHS succeeds.
- Completed constructor fields remain individually registered until the whole
  object/tuple succeeds. A later field error drops them without treating an
  unfinished object as initialized. Task and arena adapters read result slots
  only on success; errors retain their zero-payload promise representation.
- Coroutine compilation retains its current promise ABI, including synchronous
  calls in that mode. The local-coalescing extension below also removes the
  aggregate transfer for proven immutable returned locals. Other return forms
  remain precisely listed in `design/todo.md`.

### Collection return buffers (implementation, 2026-11-15)

- Synchronous collection functions receive `(buffer, byte_count)` before their
  ordinary parameters, after a closure environment if present. They still return
  their final header pointer (plus an error when throwing). Direct calls,
  monomorphized calls and function values/lambdas share this ABI. A null/zero offer
  requests ordinary heap construction. An offer is either the proven immutable
  caller's fixed frame buffer or its own forwarded return offer; it is never a
  callee-frame pointer. Coroutine compilation keeps its existing ABI.
- Fresh return expressions, value-preserving block/if/when tails and explicit
  returns forward the offer. A returned immutable local can do so only when
  every other use borrows, no capture/foreign exposure exists, and the ownership
  lowering proves a move on every return. Otherwise it starts on the heap.
  No new frame-to-heap copy-out is introduced.
- Array, map/set (including growing), pool and growing-array literals choose
  frame or heap before initializing any payload; tables include their indices
  and stable entry chunks. Existing object-columnar chunks exceed the budget
  and use the heap from creation. `split`, array `map`/`filter` and supported
  borrowed `from` copies forward the same offer through user functions.
- A returned constant local shares its static data when the ultimate caller
  supplies a non-null offer, which proves that owner immutable and non-escaping.
  An unknown/mutable ultimate owner instead receives one independent owning copy.
  That conditional storage choice does not modify read-only headers or payloads.
- Array and growing-array literals allocate their final slots before evaluating
  items. Aggregate-returning items construct in those slots. Register a zero
  length first, then commit each item: errors drop the completed prefix. Growing
  literals use one first segment sized at least to the type default, including
  on the heap, avoiding an intermediate flat array and its relocation. Later
  segments keep their ordinary stable-address rules.

### Coalescing a returned immutable local (implementation, 2026-11-15)

- An object/tuple local can occupy the caller's result slot from its declaration
  when every successful exit returns that same immutable owner. Reuse existing
  capture, reference and move proofs, and reject observer/reference contexts or
  other owning uses. Other return forms keep their existing staging.
- A normal move leaves the caller's bits intact. Scope/return cleanup omits that
  particular owner only on the path transferring it; error cleanup still drops
  it. The cleanup stack is retained for other branches. No new runtime drop flag
  or stack-to-heap copy-out is introduced. This is necessary because zeroing a
  moved-from local would otherwise zero the caller's result too.
- `try` around an immutable initializer preserves its collection destination
  proof, just like grouping. A thrown constructor drops its completed prefix
  before the uninitialized caller owner is registered.

### Constructing recursive return values in early boxes (implementation, 2026-11-15)

- In synchronous mode, an eligible recursive field's existing early-box hint
  can be the output slot of its object literal or call. The subsequent recursive
  ownership conversion consumes the same box and omits the aggregate transfer.
  This preserves parent-before-child allocation and the existing arena protocol.
- Key the offer to the field's exact initializer expression. After evaluating
  arguments, recheck that the pending-box hint still names that box and type:
  an argument conversion may already have consumed it. A consumed hint cannot
  be reused as an output overlapping a live input. That case keeps ordinary
  staging; neither an item nor an existing owner is overwritten prematurely.

Completed fields are written into the private output as soon as they are ready,
while retaining their individual cleanup entries until the whole constructor
succeeds. This avoids keeping earlier child values live across later calls.
The aggregate output parameter is `noalias`: callers use fresh local/element/field
storage or an unconsumed early box; existing-place assignments keep staging.
This communicates the construction rule to LLVM instead of treating output
writes as possible mutations of borrowed inputs.

The coalesced local is keyed by `(FileId, SymbolId)`, as symbol numbers are local
to a file. Imported-global lookup switches the file being lowered while keeping
the caller's frame; a bare symbol number must never select its return slot.
The regression fixture deliberately overlaps these numbers across two modules.

## Trunk integration (lead, 2026-11-15)

`perf/native-goose` (41 commits: the string redesign as documentation, generic angle brackets, capacity and reservation, immutable collections in the frame and in read-only data, caller destinations, the `GrowingArray` layout) is merged into the line of `compiler` (515 commits). The two lines implemented several features twice; each choice below names the line kept as the base (A: `compiler`, B: `perf/native-goose`), what was ported from the other one, and the decision that settles a disagreement. The most recent user decision wins; the sections above are kept as each line wrote them, and a statement of theirs that a choice below contradicts is superseded by it.

### Language and diagnostics

- **Generic angle brackets: A's implementation** (parser nodes, `FunctionSignature::generics`, `GN031` for the parenthesized spelling, `E-GEN-1`/`E-GEN-2`, `fa migrate-generics`). B's `GN009` for the old spelling is dropped for `GN031`, and its expectation `E-TYPE-1` for a lambda that isn't generic becomes `E-GEN-2`.
- **A generic function type is written only as the type of a parameter** (B, "Open points of the implementation", 2026-11-15), which supersedes the lead's resolution of 2026-11-04 on A (a generic function value stored in a `let`, a field, a collection, or returned). `GN030` is reported for a type alias, a field, a collection item, a `let`, a return type and the annotation of a `function`; A's cases pass their functions as arguments instead. A's native tables of instances stay the implementation of such a parameter. The polymorphic recursion that `generic_values.rs` reports can no longer be written (the type of a function that takes itself has no name); the check is kept as a guard. Not implemented yet: `GN030` for the parameters of lambdas and of function types, and the check of the argument (`design/todo.md`).
- **A lambda written without types is generic from its expected generic function type** (the generics page): ported onto A's analyzer; a lambda that annotates a parameter isn't (`E-GEN-2`).
- **A line break is never a separator in a generic list** (B, 2026-11-15, "Long generic lists"): items are separated by commas, and a line break ends an unclosed list. A's parser accepted line breaks as separators; its two tokenizer expectations are updated. The message of an unclosed list names its operands (B's). The formatter keeps the commas of a list broken by comments.
- **`GN007`** also reports angle brackets on a function that has no generic parameters (B), and says so when a generic function names itself with arguments in its own definition.
- **Capacity and reservation**: one API (`capacity`, `reserve(additional)`, `from(source, capacity = n)`), implemented on both lines. A's analyzer, interpreter and JavaScript lowering are the base. From B: the effect `mutates self.length` of the builtins (`MutatesLength`), a declared effect on the length or the size covers the capacity, `EFF008` for `length` on a collection that has a `size` (and the converse), the real capacity and reservation of growing collections, pools and columnars, and `capacity` of a string at compile time in UTF-16 code units (its length on JavaScript). `reserve` evaluated at compile time is a mutation that changes nothing.
- **`reserve` of a map or a set allocates the entries too** (B, "Capacity and reserve on every collection", 2026-11-15: "Maps and sets reserve both entry storage and the index"). A's runtime grew the index only; `fa_table_reserve` now allocates the chunks of the entries to come, and a capacity given to `from` does the same.
- **A capacity is evaluated on JavaScript** (B, "Argument ownership", 2026-11-15: "Storage hints still evaluate their expressions on JavaScript, despite not allocating storage"). A's backend dropped the capacity of the collection constructors and evaluated the capacity of `String.from` before its text; both now evaluate it where it is written, and the byte array of a fill loop evaluates it before the end of its range.
- **Strings**: the pages are B's specification (UTF-16 semantics over UTF-8 storage, no `Character`, `Bytes`), with A's capacity paragraphs. A's "Strings: byte access" section above describes the implementation that the redesign replaces; nothing of the redesign is implemented.

### Native backend

- **Maps and sets: A's layout** (a directory of chunks of 32 entries with their live bits, dense entries, entries in the probe array, a linear index without tombstones; `lru` 34.0 M → 28.6 M instructions). B's storage of immutable literals is ported onto it: a `storage` word in the header, `fa_table_local` laying out a table in a frame block for the three layouts, read-only tables built by the compiler with the hashes of the program (`tables.rs`, `constant_key`), and buffers of the caller for returned tables. B's constructors (`fa_table_new_growing`, `fa_table_new_map`, `fa_table_reserve_additional`) are gone with its layout.
- **Arrays**: A's regions keep the low marker bits (`2`, `4`, `8`, `16`); B's storage kinds of the same word move to `32` (read-only) and `64` (frame), and are read only when the array isn't in a region. `fa_array_storage` answers as on B.
- **`push`**: B's inline push. A region array grows through `fa_array_region_grow`, which replaces A's `fa_array_region_push_slot`.
- **Result slots and buffers of the caller** (B) reach A's features: functions of other units (`remote_signature`), compositions, C library wrappers, foreign callbacks, tables of generic instances and error adapters. A call through a function value repeats the `sret` and `noalias` attributes of the slot, which AArch64 needs.
- **Recursion and stack probes per unit**: each unit indexes its own recursive functions, and a function that calls into another unit is recursive (the smaller frame budget). Stack probes are added to every unit.
- **Loads of growing collections**: B's `dereferenceable` metadata isn't put on the loads of a cleanup, whose local may have been moved out (zeroed) by A's last-use moves.
- **Capacity lowering**: A's `capacity.rs`, with B's `fa_segmented_reserve`/`fa_segmented_capacity` and `fa_pool_reserve`/`fa_pool_capacity`. B's duplicates of A's string and array helpers (`fa_string_size`, `fa_string_allocate`, `fa_string_storage_capacity`, its `fa_string_reserve`, `fa_string_replace_buffer`, `fa_string_finish`, `fa_array_capacity`, `fa_array_reserve_additional`) are removed.
- **Strings**: A's `text.rs` and runtime (frame strings, split views), which already held an early copy of B's string building; from B, the owned decimals of coroutines, the copies of inert values and the borrowed read-only strings. `split` into a buffer of the caller has a variant for views.
- **`filter`**: A's in-place path, then B's destination for the other case; `map` is B's.

### Found by the other line's tests

- `pairWith(1)(2)`, the call of the function that a generic function returns, was a direct call of `pairWith` for A's analyzer when both calls took as many arguments (any callee with an instantiation was read as a generic application); natively the closure was read as the result. B's `generic-lambdas.fa` skipped the native targets for another reason; it runs on them now.

### Tests, benchmarks and records

- **IR checks**: A's 62 tests and B's 25 run together. Adapted: the reservation check names A's `fa_array_reserve`; the two push checks use 24 pushes, since B's shorter push made LLVM inline their function of 12; the polymorphic recursion check asserts `GN030` for the type that names itself.
- **Programs**: B's `capacity.fa` is `capacity-reservations.fa` beside A's; `growing-indexing.fa` indexes with a parameter, since A's analyzer proves a constant index of a literal (`E-ERR-10`); two of B's programs print floats and are listed as skipped on the freestanding target. `table-storage.fa` covers the ported tables.
- **Benchmarks**: A's programs; `benchmarks/audit/compare.py` is A's planner with B's variants and sizes.
- **`design/archive/native-goose-performance.md`** is B's record, with the four JSON files of its first rounds: A had condensed the older record into these pages and deleted it, and B wrote its later measurements in it (`design/todo.md` asks to condense them too). The JSON records of the measurements in `design/` are left as their scripts wrote them (`bunfig.toml` keeps them out of `bun fmt`).


## String redesign: analyzer contract (2026-11-15)

- `Bytes` is `TypeKind::Bytes` / `TypeId::BYTES`, distinct from `Array<Byte>` and `String`. Its runtime kind is `RuntimeKind::Bytes` (a `Uint8Array` on JavaScript), so unions can distinguish bytes from arrays. It is comparable, owns memory and is not flat; item writes and references follow the array rules. The predefined id reuses the removed scalar's slot; its stable type hash uses a new tag, 39.
- String literal lengths and their bound facts count UTF-16 units with `encode_utf16().count()`. A string index has type `String`; a direct `codeUnitAt` call uses the same proof and `INDEX_CHECK` / `CAN_FAIL` flags as indexing. Reading a bound method through a function value retains `throws IndexError` without a receiver-specific proof.
- `NodeFlags::STRING_CODE_UNIT` marks a string index (not an `Array<String>` index). Backends can compare it with a literal, including a `when` pattern, without constructing a string. `CODE_POINT_COUNT` marks the access in a direct `text.codePoints().length`; `UTF8_ITERATION` marks the direct `text.toUtf8()` call used as a `for` iterable. These facts never change the expression's public type or evaluation order; a saved array or `Bytes` must still be built.
- `Bytes.from` inherits the source array's known length, `Bytes.filled` its length argument's interval, and encoding a string literal its UTF-8 byte length. These constructor facts use the existing index proof engine. `Utf8Error` is appended to the built-in error table (id 12), preserving all existing runtime error ids. Built-in error payloads are installed in the type store; a catch with a single-variant `Errors` type knows that variant, so `error.position` is directly accessible.
- The file API has four paths: `File.read` / `File.write` for bytes and `File.readText` / `File.writeText` for text; the old `File.readBytes` is replaced by `File.read`. All remain impure, throwing `FileError`, and may be awaited. `Json.parse` takes `String | Bytes`. There are no HTTP declarations in this prelude to migrate.

## String analyzer review (2026-11-16)

- Parentheses around a direct method preserve its builtin identity, just as parentheses around its receiver do. `(text.codeUnitAt)(i)` uses the same receiver-specific proof as `text.codeUnitAt(i)`; `(text.codePoints)().length` and `for byte in (text.toUtf8)()` retain the allocation facts. A method saved in a binding remains a function value. No builtin ids, signatures, types or flag bits change.
- Literal UTF-8 byte-length proofs use the resolved receiver, including grouped callees and receivers, rather than assuming the root of an access is the string. Copies of a one-unit index and `Bytes` keep length facts independently of later writes to their source.
- Exact-expression tests complement the line-based case annotations: they verify the node carrying each public flag, not a neighbouring node on the same line. Every fenced example of the three string/bytes pages has a standalone case, checked against the source page so examples cannot silently drift.


## JavaScript backend gaps (2026-11-15)

- **Recursive values** retain the specialized copy path for finite types and use the existing iterative structural copier for recursive edges. Recursive references themselves are composite, so their children cannot accidentally be shared by a typed copy. Generic formatting, JSON writing and in-place assignment use explicit work stacks too; JSON parsing's schema support and resource destruction are separate work.
- **Replacing an optional root** transfers its single read into a fresh object, or transfers the selected child into the same local. The JavaScript proof excludes calls, closures, suspension and repeated root reads; other cases keep their copies. This removes quadratic linked-list construction and consumption without changing the analyzer's ownership facts. A shared analyzer proof is a follow-up; verify native review #19 with the new fixtures before claiming its current status.
- **Statement guard cleanup** uses `try`/`finally` for awaited and non-awaited temporary guards, including positional and named arguments. Initializer bindings are hoisted so their values remain visible after cleanup, including when an initializer propagates an error. A discarded fresh guard result is unlocked directly at the existing value-discard point; a discarded `await lock()` or `tryLock()` must not keep the mutex locked.
- **Detached arguments** use the normal copy/move decision for every argument place, including fields, indexing (under `try` too), spreads and ordinary method receivers. The copy context names the started call, so nested calls evaluating its arguments retain their normal borrowing. This completes the earlier plain-name-only `StartInfo::copies` path without changing analyzer rules; block captures still use that side table. Worker transport already copies and is exempt from another copy; resource expressions keep their existing moves.
- **Shared handles in generic copies** retain their identity inside optional/erased data too. Atomic, mutex and channel prototypes expose the `fa.shared.handle` symbol; structural and relation-graph copying treats them as leaves. There is no per-instance marker cost and the copy helper depends only on the symbol, without importing those classes. The worker's existing transport marker remains separate.
- **Worker cancellation** separates preparing a call (the existing immediate message snapshots its arguments) from committing execution (an id-only message, from a microtask, with one call committed at a time). The caller skips cancelled queue entries in linear total time. This needs neither another argument copy nor a new shared-memory requirement. A cancellation received while importing a method is checked again before method entry.
- **Small routing gaps**: optional enumerations compare their primitive representations directly, as non-optional enumerations already did. Console spreads append formatted items to an array and join once, so they do not turn an unbounded collection into JavaScript call arguments. Tuple pool elements keep their JavaScript array identity in a `Set`; their generated copier copies each component, including nested collections. Primitive pool references, plain-name detached argument copies and both async declaration exports were already implemented; regressions cover them.

## Waiting-branch integration (implementation, 2026-11-15)

- Native console array spreads use the existing array loop and typed formatting, after argument evaluation, with a separator only after an emitted item. Empty spreads emit no separator. No runtime ABI changes.
- The LLVM program ratchets also record executed failures with an explicit `runtime: ` reason. These programs still compile and run on every suite invocation; a success requires removing the entry. Existing compile-gap entries do not excuse a runtime failure. Deep recursive copy/equality stack exhaustion needs iterative native helpers; it is not a fixture-output difference.
- Review #19: native lowering already transfers the root in a prepend through `reassigned_after`. The original repro still copies the remaining chain when replacing `cursor` with `cursor.tail`. A safe field transfer must detach that child before dropping the old root, retain the region ownership rules, and exclude aliases, captures, repeated reads, calls and suspension; this is a shared ownership proof follow-up, not a change to value semantics.
## Node and web program harness (2026-11-15)

Keep Node and web in `cargo test -p fa --test programs`: the existing Bun harness owns the annotations, comparisons, filters, timeouts and worker limit. Node/web run the same corpus plus existing async fixtures, building with explicit overflow checks to match `fa run`. No second generator or browser dependency is introduced.

Web output runs as ES modules in a Node VM with web globals, including Web Workers implemented by fresh VM contexts on Node worker threads. Server imports are rejected by the linker. The runner observes `faExit(code)` through a private synthetic import because web deliberately ignores process exit; it neither provides `process` nor infers status from stderr. A void synchronous main proven unable to fail is emitted as a direct call and ends naturally with code 0. Worker messages use receiving-realm prototypes, timer IDs are numbers and Node port/thread methods remain private. This is an accidental-API-use test, not a hostile-code security sandbox.

Maintain exact per-target failure ratchets for build and execution failures. Documented target restrictions are successful negative tests only when every build error is a corresponding target diagnostic. Pending annotations do not excuse Node/web failures. Bound the whole test binary to three programs at once and monitor child RSS on Linux rather than limiting virtual memory, which JavaScript engines reserve sparsely. Serialize concurrent executions of the same source importing `std.fs` across targets because the async file fixture writes a fixed external path; pure and distinct programs still run in parallel.

### Node/web harness integration (2026-11-15)

The deep recursive value entry now passes after `js/gaps` and is removed from both ratchets. By the lead's decision, the four argument-dependent fixtures and `async-deadlock.fa` are annotated `-- skip-target: web`: an empty web argument list and the absence of a process-exit deadlock report are target semantics. The targets page states both limits. Remaining ratchet entries are scheduled separately; no expected output is changed.

The worker-pool timeout fixture gives a replacement worker 1,000 ms to start and makes its slow work last 3,000 ms (previously 300/1,000); its final wait is 3,500 ms. The full concurrent web matrix exposed a cold-start timeout of the one-millisecond success case, which passes in isolation. This preserves the timed cancellation/restart assertions and outputs on every target while allowing concurrent host startup.

## Coroutine decimal append cleanup (integration review C1, 2026-11-15)

The decimal fallback of `append_integer` brackets `integer_string` and its append with the existing statement cleanup mark. In a coroutine the decimal is an owned temporary; its drop must stay in that branch, before the join reached by the inline and single-digit paths. The ordinary template/independent-parts paths create their decimals unconditionally, and `append_part` already brackets its temporaries. Scalar non-integer appends use the builder. No decimal outlives an append or a branch, and no storage or string semantics change. The regression fixtures cover started coroutines, Int32 and UInt8, loops, multi-part templates, construction, `toString`, other scalars, and suspension both between appends and inside a multi-part template, at O0/O3 with leak checks on every LLVM target.

## Lead decisions (2026-11-15)

### Repository and process (lead, 2026-11-15)

- One trunk: `compiler` and `perf/native-goose` are merged on `integrate/trunk`; after review it becomes `main` (local; pushing is the user's call) and the two line names are deleted. Branch namespaces: `pending/*` (validated, to integrate), `wip/*` (unfinished snapshots), `refs/archive/*` (superseded branches, old stashes).
- The web target is tested without a browser: the `web` build runs in a sandbox exposing only web-standard globals (no `process`, `Buffer`, `require`, `Bun`, `node:` imports). Ratchet files per target (`expected-skips/<target>.txt`), like the LLVM harness.
- CPU thresholds: Fable's rule of 2026-11-15 stays (a result within ±0.05 of its threshold only counts with a same-binary control within 3%).

### Ownership landing (lead, 2026-11-15, from `/home/castor/fa-lead/reports/wip-assessment.md` §4.2)

The final ownership policy is the user's (2026-11-07): `Task` and every type declaring `destroy` (and composites owning one) are unique/noncopyable; resource parameters are borrowed; collections and objects owning collections need `copy value` to keep both values usable, a proven last-use move is implicit and invalidates the source and its aliases; other ordinary objects keep value semantics; Mutex/Channel handles share identity; an escaping capture cannot own a unique value. The counted-Resource paragraph of "Explicit copies, shared resources and written type unions" is superseded. `Set` uses standard hashing and equality (no `key` option; use `Map`). No WIP snapshot is merged wholesale: focused slices (report §3.4).

- Q1 **Defaults of a started function are evaluated when the task is created**, with the written arguments, in source order (native already does; JavaScript changes). Same as a JavaScript call of an async function. An error thrown by a default is thrown by the `start` expression; arguments already evaluated are dropped.
- Q2 **No implicit copy inside a function adapter**: adapting a function returning a resource to one returning its plain data is an error whose fix is an explicit copy/projection at a visible site. Fields are never moved out from under `destroy`.
- Q3 **A `throw` written inside `do … catch` is caught by that `catch`** (lexical, like JavaScript's `try`); an uncaught error leaves the function. `errors.md` is clarified; both backends already behave so; the compile-time interpreter and the analyzer's flow (moves and mutable state at the failure point) follow.
- Q4 Local methods capturing data carry their environment through written method/finalizer capabilities; no new restriction.
- Q5 Generic exact mutation: with unique resources the "shared resource" premise is gone. For generic synchronized payloads: conditional effect summaries resolved at specialization (fine-grained effects); only an instantiation that can't be proven gets a specific diagnostic. No language-wide generic restriction.
- Q6 Defaults across files: a portable owner recipe for written declarations; where no written owner exists (anonymous nested object annotations) the explicit-argument diagnostic stays. Never pick a default from structural type equality.
- Q7 Callable adaptation under erasure: compile-time specialization / static adapter within the generic-function-type scope of 2026-11-15 (`GN030`), same assignability on every target. Stored/returned generic function values ("forall") are dropped.
- Q8 A finalizer binds its exact written owner and capabilities when it is constructed; never looked up later by structural type.
- Q9 Resource origins through callable types and named-union payloads: metadata with exact owner identity in the one portable callable graph.
- Q10 Across workers: independent copy, common Mutex, or proven exclusive transfer (user); implemented with unique owner/loan proofs and binary transport of protected data; only unproven transfers are rejected; `Task` never crosses.

### Ownership specification and copy syntax (2026-11-16)

This makes the November 7 policy and Q1–Q10 precise; it does not merge a WIP snapshot or enable its unfinished enforcement. The public contract is [memory management](../documentation/advanced/memory-management.md), with the affected pages linked from it.

- **Ordinary / collection / unique / shared.** Scalars, strings and ordinary composites preserve value semantics. Collections are `Bytes`, `Array`, `GrowingArray`, `Set`, `GrowingSet`, `Map`, `GrowingMap`, `Pool`, `GrowingPool`, `Columnar`, `GrowingColumnar`, `OrderedColumnar`; map/columnar tables and materialized owned relation collections obey the same rule. Structure ownership (including recursive values, per the further lead decision below) propagates through data fields, tuples, optionals, anonymous/named unions and recursive payloads. A fixed inline `CArray` propagates its item category. References borrow; relation fields do not own their targets; synchronization handles stop owned-data traversal. A unique member wins over collection copyability. Narrowing to an alternative refines its category.
- **Every storage site.** Declarations, assignments, fields/elements, owned returns, defaults and escaping captures use the same rules. A collection/owner transfers only at a proven exclusive last use; otherwise `MEM004` asks for `copy value` or removing the later use. A unique owner moves and invalidates its source/aliases (`MEM002`); an explicit unique copy is `MEM003`. No field moves out from under a resource's destructor. Resource-result function adapters cannot insert hidden copies (Q2).
- **Parameters/captures.** Ordinary/collection/resource parameters borrow; the callee never finalizes the caller's resource, even when it owns a Task. Task-consuming parameters transfer ownership through plain owning composites, stopping at Resource/Sync. Nonescaping captures borrow. Escaping captures own immutable values: collection moves or visible snapshots, never unique captures, even at last use. There is no invented one-shot closure category.
- **Flow.** Last use follows branches, loop back edges, aliases and calls/captures reading the source. A moved whole invalidates every field and reference into it. Borrowed parameters, aliases, loop items, indexed stored elements and imported values cannot give away their owner. Fields of a last-use data record can transfer, unused siblings drop; resources retain all fields for destruction. Failure edges use the ownership and mutable state at the exact failure point, and lexical `catch` does not resurrect moved data (Q3).
- **Generic conditions.** Infer conditional copy/effect summaries once, carry them in interfaces/callable facts and substitute at instantiation. Explicit `copy T` accepts ordinary or collection instances and rejects unique instances (`MEM003`); implicit stored borrowed `T` rejects collection instances (`MEM004`). Borrowing imposes no copy condition. No `Copyable` syntax and no blanket restriction on generic synchronized mutation (Q5). Preserve GN030's restricted generic-function-value scope (Q7).
- **copy syntax (initial implementation choice, superseded by the lead decision below, 2026-11-16).** The initial contextual spaced prefix preserved calls, indexing and declarations named `copy`. That spelling-dependent interpretation is revoked. The Copy node is a fresh value, not a place; expected-type projection is recorded on its operand. Existing interpreter value reads/COW, JS typed/structural copiers and native `emit_copy` implement it; no new runtime copy engine. `copy resource` remains forbidden; an explicit projection to copyable plain data copies only that data and retains the resource for its exact destructor.
- **Written identity.** A join retains written alternatives with different methods/destructors despite equal fields. The actual origin selects behavior. Bind exact owner/arguments/environment/capabilities at resource construction, never search by structural equality. Preserve local method environments (Q4), written declaration default recipes (Q6), exact callable/named-union resource origins in one portable graph (Q8/Q9). Where anonymous nested annotations have no default owner, require an explicit argument.
- **with/start/errors.** `with` uses the visible signature's names, including function-valued parameters/fields; binds once in source order using capture rules, retains remaining defaults/effects and only legal static generics. Started defaults run at creation alongside argument binding; failures belong to `start`, and prior owned arguments drop (Q1). A direct throw inside `do … catch` enters that lexical catch; only uncaught errors leave the function (Q3).
- **Reserved copy (decided by the lead, 2026-11-16).** `copy` is reserved, in the same token class as `await`, with the same newline and member-name rules. `copy(x)` copies a parenthesized expression, `copy[0]` and `copy [1, 2]` copy array literals, and `copy -x` copies a negated value; spacing never changes the reading. A variable, parameter, function or type named `copy` is `E-LEX-3`: “`copy` is reserved: it copies a value (`copy items`); choose another name”. After a dot, `object.copy(value)` remains a member call, just as `object.await(value)` does; keywords cannot declare object members. Precedence stays `Priority::Prefix`: access/calls/indexing first, arithmetic later. The initial contextual-copy sentence above and the WIP identifier-preservation policy are superseded. Repository Fa-visible bindings named `copy` are renamed, and syntax/formatter/highlighting/completion and runtime fixtures use the reserved spelling.
- **Workers/Set.** Workers require an independent copy, common Mutex or proven exclusive transfer invalidating aliases; Task never crosses (Q10). Guard payloads/old aliases cannot bypass protection. Build-time binary codecs replace legacy JSON transport, without runtime schema interpretation or function compilation. WorkerPool state is repeatedly copied per worker/restart and cannot be unique. Set/GrowingSet hash and compare their entire item by standard operations; no key callback (`FN023`), separate keys use Map.
- **String/Bytes (lead, 2026-11-16).** String is ordinary, never needs `copy`; an object holding only scalar/string fields is ordinary. Bytes is a mutable collection and requires explicit copy to retain two owners. Native strings: ≤23 bytes inline; literals static and not copied on store; long stores move at last use, otherwise view only for an immutable destination bounded by an unchanged source lifetime, otherwise one allocation and one block copy. No RC. `use` rules the byte copy out. JavaScript uses strings directly. Add a later `fa check` report of implicit string copies for performance work.

**Further rules decided by the lead, 2026-11-16 (supersede WIP predicates and older paragraphs where different):**

- **One category: structure.** A collection or recursive value, and any value owning one through fields/tuples/optionals/unions, moves at its proven last use or requires `copy` (`MEM004`). Recursion containing only ordinary leaves is included; the previous implicit recursive-copy rule is superseded. Scalars, String, ranges, enumerations and nonrecursive composites of these remain ordinary. Unique membership still wins, references borrow, synchronization handles share. No unbounded deep copy is silently inserted. WIP excluded String correctly, lacked Bytes, and incorrectly treated collection-free recursive trees as ordinary.
- **Parts at last use.** The last use of an owner is the last use of its parts. Reading a structure field transfers it when the owner has no later use, dropping unused siblings. `list = List { head, tail = list }` and `cursor = cursor.tail` are moves when replacing that owner. Nonconsuming traversal uses `mutable use cursor = list` and `reuse cursor = cursor.tail`. `let rest = list.tail` with a later read of `list.tail` is `MEM004`, fixed by `use rest` or `copy list.tail`; reading only the sibling `list.head` permits a partial move. Patterns follow field-store/borrow rules; resource destructors still forbid extracting owned fields.
- **Partial field moves (decided by the lead, 2026-11-16).** A move invalidates exactly its field path (fields of fields and known tuple positions) in an owned local or temporary. Siblings remain readable; the moved field/references and whole-owner uses are invalid until replacement. MEM002 names the path and move line, with fixes copying the source field at the move or assigning it before a whole use. Never partially move through a collection index/key, a use reference, borrowed parameter or a destroy resource. A collection element transfers only through removal or the whole collection's last use. Conditional partial moves join like conditional whole moves, preserving sibling validity and requiring definite field reinitialization. Patterns use the same path rules.
- **Every construction stores items.** Callback parameters always borrow. The WIP callback-arity copy gate is rejected: reading an Array item in some/every/map/filter/find/reduce/sort does not copy it. Slice/filter/map/concatenation/from/toArray, array/object spread, object/array rest and set algebra construct independent owners: ordinary items copy; structure items transfer at source last use or need `copy` on that source (`MEM004`), unique items cannot duplicate (`MEM003`). A method name or rest/spread syntax never authorizes hidden deep copies. Examples: `nested.some((item) => item.length > 0)` borrows; `nested.map((item) => copy item)`, `(copy nested).filter(predicate)`, `[...copy matrix]`, and `let { ...rest } = copy source` visibly authorize the required copies.
- **Built-in lifetime owners (decided by the lead, 2026-11-16).** Worker, WorkerPool, TcpListener, TcpStream, Guard, Subscription and any other built-in value with a close/stop/dispose lifetime are unique like a destroy resource: assignment moves, parameters borrow, `copy` is an error. Task retains its executor-local consuming ABI. Only Mutex, Channel, AtomicInteger and AtomicBoolean share public identity on copy. Share access to a unique owner through a common Mutex or a Channel to its owning task. The WIP counted public Worker/socket/Guard/Subscription handles are dropped, not integration prerequisites. Immutable Function environment counting is implementation-only and grants no duplicate unique capture. MEM003 wording covers any unique value or owner, including these built-ins, rather than only a Task/destroy field; MEM004 names the structure category (collections and recursive owners).
- **General common union members.** A field/method present with compatible types in every alternative is available without narrowing. A common method has the same visible parameter names and types (apart from its implicit receiver); its result and effects are the unions of the alternatives' results/effects. Dispatch goes to the actual alternative (plain method call in JS, tag branch natively). Otherwise require narrowing with a diagnostic identifying the missing member or signature difference. Field reads likewise join result types; field writes retain the common writable-type requirement. Destruction always selects the actual alternative. The old blanket ban on union method calls is superseded.

All questions raised during this slice are resolved by these decisions (rest/spread is part of the construction rule). None enables enforcement code in this syntax slice.

### Roadmap order (lead, 2026-11-15)

1. Trunk (merge, review, `pending/*` integration, full baseline against Goose and Rust).
2. Language semantics before optimization: strings (UTF-16 semantics, `Bytes`, no `Character`) and ownership (explicit `copy`, unique resources, `Set`, `with`), each on its integration branch, specification first.
3. Completeness: native expected-skips to zero, compile-time values natively, analyzer pending cases and codes without emitter, interpreter coverage, JavaScript gaps, Node/web.
4. Performance: every Goose benchmark at most 1.10× Goose, ahead of Rust; clean and optimized JavaScript output.
5. `fa check`: clarity audit of every diagnostic, check time against `bun check`; the three project shapes on every target.

### JavaScript targets, from the Node/web ratchet (lead, 2026-11-15, `reports/node-web-harness.md`)

- **JSON parse errors are engine-independent**: the message and position of a `Json.parse` failure are Fa's (the native parser's wording is the reference); on JavaScript the engine's `SyntaxError` is replaced on the error path by a Fa scan that produces the same message. No fixture may depend on Bun's or V8's wording.
- **`Pointer.allocate`/`free` on Node and web are refused at build time** (`FFI008`, like a call of an `@extern` function), never a run-time throw.
- **Web has no command-line arguments** (`arguments` is empty, by design) and **cannot report a deadlock** (a page never exits; no `beforeExit`): the fixtures that need either are `-- skip-target: web`, and the documentation of the web target says so. The ratchet only lists real failures.
- **`TcpListener.port` on Node** (bound asynchronously by `node:net`): left in the Node ratchet; decide with the standard library pass (make listening an awaited operation on every target, or keep it a Node limit).
- To fix (real bug): the blocking instance of a generic async method called on web (`written-method-origins-async.fa`).

## Records retained from the former resume note (2026-11-15)

These are historical measurements and archive locations from before the trunk integration, not measurements of the current trunk. The new baseline and remaining experiments are tracked in `design/todo.md`.

Baseline dbcee1d and exact Clang18 executables are archived in
/tmp/fa-native-perf-next/compilers; reports are default-clang18-original16,
initial-arrays-cpu.json and initial-arrays-memory.json. The latter uses GNU time,
not inherited wait4 RSS. Baseline interp10496/Goose5504KiB, sexp57856/27136,
scene7552/6656. CPU gaps remain largest on interp2.08x, scene1.50x, sexp1.39x,
respond1.17x, records1.14x and lru1.12x. A general empty-array private-buffer
prototype was rejected for regressions elsewhere. No overall win is claimed.
Direct Root-to-Root compact fields remain a separate prototype; its interp
instruction count regresses5.2 percent, so CPU/memory still require measurement.

The all-payload relative16 experiment is preserved in
/tmp/fa-native-perf-next/compilers/relative-edges-stage8 with strict manifests and reports
relative16-{selected-instructions,memory,selected-cpu}.json. At original default sizes,
18 quiet rotations using the same Clang 18 toolchain gave interp 66.89→54.31 ms versus
Goose 39.45 ms; child RSS 7808→5888 KiB and faults 1635→1162. Instructions increased
151.39→164.03 M. Calc regressed 220.67→240.05 ms without a memory saving, so the final
candidate keeps all mixed/scalar payloads in the fixed 32-bit layout. These CPU numbers are
the experiment's measurements, not final candidate measurements or an overall victory.
The baseline, direct32 checkpoint and all reports/executables remain archived under
/tmp/fa-native-perf-next. The final original 16 source/output/manifests are verified in
direct-relative-final-clang18/preparation.json. Thirteen executable hashes are unchanged;
their checked instruction counts are explicitly reused in instructions.json. The changed
programs were profiled again: calc 1251.812 M (3.08 percent below baseline), interp 164.029 M
(11.76 percent above baseline) and sexp 789.235 M (611 instructions above baseline). Final
CPU samples await the next naturally quiet window after Root's combined full; no overall
Goose victory is claimed.

The external Codec reference checkout was `/home/claude-dev/projects/codec`, branch `codex/fa-worker-codecs`, AOT checkpoint `577e1e0`. Its binary-primitives/fromFunctions runtime is a reference for ownership slices 30–32, not a validated Fa transport integration. The separate repository's 129 tests do not validate the Fa consumers. The staged explicit-copy String-view regression is `/tmp/fa-native-perf-next/region-string-explicit-copy.fa`: preserve ancestor-arena view materialization when landing explicit Copy.

The proposed split-aggregate optimization remains unimplemented: for a proven immutable `let parts = text.split(sep)` used only by `parts.length` and `parts.join(literal).length`, evaluate the source/separator once and retain a count and byte length when both are simple ASCII without CR, the separator is nonempty, and the join literal is also simple ASCII without CR. Otherwise keep the ordinary array. The proof excludes other reads, captures, aliases and `use`; joining computes `bytes - (count - 1) * sep.length + (count - 1) * literal.length`. Test mutated inputs after declaration, empty/non-simple strings, evaluation order and leaks. Split views already reduce the allocation cost, so measure before implementing it and revisit the proof under the string redesign.

Full LLVM workspace validations share `/tmp/fa-compiler-full-suite.lock` (`flock --close`, so children do not inherit the lock), use `CARGO_BUILD_JOBS=2` and two test threads, and keep sanitizer runs outside virtual-memory caps. The current Node/web harness enforces resident memory instead: JavaScript engines reserve sparse address space, so the former resume note's virtual-memory limit is not carried forward.


## Native string redesign (2026-11-16)

The native string core implements UTF-16 positions over canonical WTF-8 bytes. The three-word value and the 23-byte inline/64-byte frame optimizations remain. The capacity word uses its top bits for ASCII, inline, possible lone surrogates and a static literal's cached UTF-16 count; the low frame tag remains unchanged. Static capacity queries still return the byte length. Packed values and region-owned text retain the encoding flags.

An owned heap block reserves a metadata prefix at allocation, preserving the promise that appending within reserved byte capacity never reallocates. While the ASCII flag is present, its metadata is neither initialized nor read. A transition to non-ASCII initializes every metadata field and publishes its count; the second position conversion builds offsets every 64 units. An offset's low bit denotes the second half of an astral sequence. Only exclusive writers publish the byte/unit base. ASCII appends preserve it, allowing length to add the byte delta without any metadata writes in the append path. Non-ASCII writes, including equal-size replacement and shrinking normalization, publish a fresh base. A per-block lock protects breadcrumb creation by concurrent readers; length reads only the immutable base pair. Non-ASCII normalization and cache disposal stay outside ASCII code paths.

A non-ASCII literal carries its compile-time UTF-16 count in its otherwise unused capacity word. A code-unit index compared with a literal, including a literal-only when subject, reads a UInt16 directly using STRING_CODE_UNIT; parentheses and try wrappers retain the optimization. Ordinary iteration decodes code points and advances its UTF-16 index by one or two. Concatenation receives both operands' encoding flags, keeps the ASCII path free of scans when known, and canonicalizes adjacent surrogate halves on the non-ASCII path. Every text output replaces isolated WTF-8 surrogate sequences with U+FFFD.

The ASCII and possible-surrogate encoding flags occupy the two highest bits, followed by inline and literal-count tags. This keeps the mask used by writable-room guards contiguous. The inline tag byte is derived from these constants. Packed loaders merge the encoded header before decoding length and flags, exposing that their values are borrowed external strings. Pure length queries on non-owning strings are separate from heap cache updates. Normalization uses known result flags in registers, avoiding a byte-tag/word-load alias that hid ASCII facts from LLVM. Appending non-ASCII text normalizes only the join; inline results recompute exact flags in their bounded payload. The output builder also joins pairs across interpolated pieces before replacing isolated surrogates.

Owned UTF-16 length queries read only the immutable prefix base; Clang infers argument-memory reads and the inaccessible effect of the invariant-failure trap. No metadata-writing cache helper or synthetic alias scope is needed for those queries. An observable unpublished base is an internal invariant failure, rather than a scan fallback. Join lengths add UTF-16 counts directly, including reunited surrogate halves, while retaining checked byte totals; no joined string is needed.

### Native caught access and lossless constants (2026-11-16)

A small scalar method whose signature cannot throw may be expanded even when its body handles errors locally with `try`/`catch`. Its handler stack, bindings and cleanups stay in the expansion. An unused local catch binding needs no stored payload: an already constructed user error is still dropped, while a pure builtin IndexError constructor may be omitted after evaluating its arguments and preserving all cleanups. Observed and rethrown errors keep their payload. Code-unit access consumes the shared nonnegative-index proof, and ASCII slice endpoints become byte positions before calling the Unicode position helper.

Native compile-time strings use the existing UTF-8 literal path when well formed. Otherwise the emitter decodes `Text::units()` and writes canonical WTF-8, including paired scalar values and isolated three-byte surrogate sequences; every recursive constant container uses this emitter. A malformed static uses the counted-view tag conservatively, so copies detach its bytes instead of assuming immortal sharing. UTF-16 length and output replacement remain distinct. Repeating an empty string returns before any count narrowing or loop, and a nonempty repetition checks its total against the representation limit at both pointer widths.

### Unicode count publication (2026-11-16)

The owned Unicode prefix remains 32 bytes native /20 wasm32. Its byte/unit pair is published by exclusive writers after construction or non-ASCII mutation. Only ASCII appends may leave the base behind current byte length; those hot paths remain unchanged. Readers never rewrite either base word, and length takes no lock. Breadcrumb readers lock only their pointer, conversion counter and array. Slot zero stores the allocated entry count (including itself); position zero is implicit. Bounds use that coverage before access and rebuild if necessary, and freeing uses the stored allocation size. The construction sentinel is not observable; length traps on an invalid base without invoking a memory-writing diagnostic path. The C regression retains breadcrumbs across ASCII appends, checks both immutable base words, extends beyond old coverage, balances allocation bytes, and rewrites the same pointer/byte length from 16 euro units to 24 accented units before an ASCII/Unicode transition.

### Native string views: count without growth (lead, 2026-11-16)

Copying or reseating a String content designation snapshots its descriptor into storage belonging to that binding, while an alias of a whole String keeps pointing at its owner's place. The runtime selects between these using the view tag; nullable collection references remain null. A module-level reference holder is available even when a function reseats it before its initializer has been lowered. Slicing an inline owner borrows bytes from that actual place, not from an expression snapshot reused on the next loop iteration. These rules preserve previously copied spans without changing the three-word String or ordinary place-reference ABI.

Every String view has O(1) UTF-16 length. Store its fixed count at creation in the third word that a non-owner does not use for capacity: normalized end minus start for a code-unit slice, byte length for ASCII, or a count in the same pass as a non-ASCII byte search. The three-word String remains 24 bytes native /12 wasm; there is no fourth word. Two-word views remain an optimization for ASCII or when counts/positions are unused. View indexing scans from its start, iteration keeps a cursor; measure a sequential one-entry cache before keeping one. Preserve the current ASCII compact layouts and audit costs. The implementation details of the strings page now state this contract.

Current compact storage is explicit: optimized split parts use two words (16native/8wasm) even on the non-ASCII path; packed/tree headers store byte length without a count. A non-ASCII split whose parts need counts must select the existing general String layout (24/12), while ASCII retains16/8. The earlier unit-count-only proposal is superseded: recovering byte extents by scanning would hide linear work in a length query.

The lead explicitly permits compact additional counts on Unicode paths (2026-11-16), rather than an external metadata map. Packed ASCII headers remain1byte or1+usize (9native/5wasm). Non-ASCII adds an unsigned LEB128 UTF-16 count (1–9native/1–4wasm) while retaining byte length; no reader scans text to obtain either length. Inline arena strings retain the4-byte compact or16-byte ordinary prefix on ASCII; Unicode adds a2-byte unit count before its bytes. External arena strings retain their existing owning3-word descriptor and eagerly initialize the owner's Unicode count before storage. Readers select formats with the existing ASCII flag. Add IR/size assertions pinning the ASCII forms.
### Virtual String span encoding (2026-11-16)

Cut spans retain the two final bytes for a low-half head and the three initial bytes for a high-half tail of the original four-byte scalar. These edge forms are unambiguous in otherwise canonical WTF-8; pointers and physical lengths remain plain, with no additional descriptor bits or words. The counted view tag supplies UTF-16 length. Logical encoded length adds one byte for a low head. Bounded decoding, canonical copying/output, equality/order and hashing consume the logical content; an owning copy encodes cut halves, while reading or passing a borrowed view does not materialize it. Hashing shares the byte hash algorithm with a bounded virtual-byte reader; Bytes remains bytewise.

A capability is fixed after all functions and late generic/callback instances have been lowered. A closed module enables it when a view constructor is used; C libraries and separate units/runtime enable it conservatively. Thus a cached unit's value does not depend on which other unit makes a view. Modules without constructors eliminate edge handling. Counted-view lifetime protection is independent of this flag. All external text must be canonicalized/validated at ingress before it can be interpreted as a String span.

Owning copies, frame assignments, concat/join, builders, reserve hints and append reserve logical encoded space, copying a virtual suffix before freeing or normalizing any aliased source. Pair joining runs after the canonical suffix is copied. Local append lowering enters the runtime remainder after its own common-path guard; repeating that guard in the snapshot branch gave LLVM's hot Boolean a second use and changed direct comparison branches into materialized Boolean arithmetic. Keeping one guard preserves the same predicates and slow paths while restoring the ASCII loop's instruction count.

## String redesign: JavaScript backend (2026-11-16)

- UTF-16 strings use native JavaScript operations, with only the analyzer's index/range checks and optional search-result conversion. An indexed single-unit literal comparison uses `charCodeAt`, including `when` patterns without bindings. Code-point counting and UTF-8 iteration consume their analyzer facts without allocating arrays or byte buffers.
- Bun and Node emit native `isWellFormed()` and `Buffer.byteLength`. The ES2022 browser target uses code-unit loops for both operations. Grapheme segmentation alone links one shared `Intl.Segmenter`. Encoding and strict/lossy decoding link their own shared encoder/decoder only when used; both decoders keep BOMs. Strict decoding scans for the malformed sequence's starting byte only on failure.
- `Bytes` is a `Uint8Array` throughout copying, equality, formatting, type tests and file I/O. Whole-value byte references follow their owner when a replacement changes its length; slice references designate a subarray. Dynamic byte recognition uses an internal view check and the Uint8Array tag, so values from other JavaScript realms remain bytes. Owning slices use `slice`; `use` and `reuse` slices use `subarray`. JSON bytes are scanned directly with an explicit container stack: only string tokens are decoded, and native `JSON.parse` validates string escapes and scalar spelling. String-only JSON programs do not link the byte scanner or decoder.
- Per the lead's 2026-11-16 replacement decision, replacement text is literal. A known replacement without `$` keeps the ordinary call; dollar signs in known text are doubled for JavaScript's replacement syntax; dynamic text is evaluated once before the call and returned by a replacement callback. Named arguments retain source evaluation order.

- Mutexes and channels preserve Bytes with a tagged internal representation and share the UTF-8 encoder/decoder, including when their state crosses workers.
- **Lead decision, 2026-11-16: whole-slice assignment.** A reference to a `Bytes` slice is a view of a range of items: its items can be assigned through a `mutable use`, and `reuse` can reseat it. Assigning the slice as a whole is forbidden. The analyzer will diagnose it and suggest assigning the items in a loop or using `reuse`; the JavaScript backend adds no whole-slice assignment operation. Bulk lowering of proven copy/fill loops is a follow-up.

## String redesign: compile-time interpreter (2026-11-16)

The interpreter's `Text` (also the string constant stored in `Analysis`) has two
canonical representations: well-formed UTF-8 in `Arc<str>` with a cached UTF-16
length, and `Arc<[u16]>` only for strings holding lone surrogates. Correctness
comes first: indexing/slicing can preserve either half of a pair, and joining
halves canonicalizes to well-formed UTF-8 again. `as_str()` returns `Option<&str>`;
it never silently substitutes U+FFFD. Emitters must consume `units()` when it is
`None`. Until the backend branches are integrated, such constants are explicitly
refused at emission rather than changed.

ASCII keeps one byte per unit, the existing shared text allocation, byte-based
search/split/replace and concatenation, constant-time length, and direct indexing.
Non-ASCII operations may walk code units or build bounded temporary unit buffers;
the interpreter need not reproduce the native WTF-8 layout or breadcrumbs. Storing
a UTF-16 copy of every ordinary string was rejected: it doubles the common ASCII
payload and would duplicate ordinary text for the checker and emitters. Only a
malformed value needs the raw-unit allocation. Strings remain copied on write by
sharing immutable buffers. `Bytes` has its own value and runtime type test and
stores `u8`, rather than the much larger per-item `Value` used by arrays. Preflight
allocation checks include temporary conversions and collection outputs; the
existing per-evaluation heap, step and depth budgets still apply.

The lead confirmed that replacements are literal strings: `$` patterns have no
special meaning. This applies to compile-time evaluation as on every target.

Locale comparison is evaluated only at runtime: it depends on the locale data
of the machine running the program. The interpreter refuses `String.compareLocale`
with that explanation and adds no ICU dependency (lead decision, 2026-11-16).
A malformed compile-time string infers `String`; a literal type always holds
well-formed text, so literal-type symbols remain UTF-8 (same lead decision).

## String integration: grouped calls and bounded text (2026-11-16)

Both lowerers unwrap a direct callee's groups before reading its receiver, preserving the reviewed builtin identity and allocation facts. Saved bound methods retain function-value semantics. Compile-time well-formed concatenation writes once into its final shared UTF-8 allocation, with the cached unit length known from its inputs. The buffer is initialized from complete UTF-8 strings before being exposed as `Arc<str>`. This removes the intermediate full-size buffer that exhausted allocator address-space reservations under the existing 512 MB check limit; evaluation still preflights its existing memory budget. Neither the limit nor the memory regression was changed.

## String integration: compile-time constants (2026-11-16)

JavaScript preserves the interpreter's UTF-8 literal fast path. A malformed `Text` instead emits every UTF-16 unit as a four-digit JavaScript escape, including punctuation and line breaks; recursively stored values use the same emitter. Compact `Value::Bytes` emits a `Uint8Array`, retaining inferred Bytes types. Output encoding alone replaces lone surrogates. Native emission retains its explicit lone-surrogate refusal until it can write canonical WTF-8, UTF-16 lengths and ASCII/surrogate metadata; it must never use lossy output conversion for constants.

## String integration: well-formed literal types (2026-11-16)

The interpreter's lossless `Text` now makes the lead's literal-type rule enforceable: malformed values infer `String`; TY008 rejects a malformed static used as a type, and TF042 rejects known malformed schema construction and reconstruction. All paths share “a literal type cannot hold a lone surrogate: use `String`, or make the value well-formed”. Known constructors point at their field value, evaluated schemas at their initializer, and reconstruction at the direct or generic application. Schema inputs are validated after evaluation at the application, avoiding premature errors in deferred generic declarations. Recovery remembers rejected construction nodes and follows constant names, so reconstructing an already-rejected schema adds no duplicate. Unknown runtime Schema.StringLiteral payloads remain data. Joining a high and low half restores the exact well-formed literal type, including through schema reconstruction.

## String edge cases (decided by the lead, 2026-11-16)

These decisions apply on every target and at compile time; the matching shared fixtures are `values/07-strings-and-characters/edge-01` through `edge-13` (negative analyzer cases accompany 07/08). They make the analyzer review's recommendations normative, with the standard library deferrals in point 13.

1. Empty search: includes/startsWith/endsWith are true, including on empty text; indexOf is 0 and lastIndexOf is length. Replace inserts once at the start. ReplaceAll inserts at every UTF-16 boundary including both ends (once on empty input), possibly splitting a pair.
2. Split retains every empty field, including leading, trailing and repeated separators. Empty text with an empty separator gives []; with a nonempty separator it gives [""]. No match gives [text].
3. Matches are consumed left to right without overlap in replaceAll and split. Searches longer than the source give false/none; unsuccessful replacements preserve the source.
4. Padding targets no larger than length (including negative and zero), and empty fillers, preserve the source. Otherwise filler repetition is cut to the exact unit width, including inside a pair.
5. Repeating zero times or repeating empty text gives "". Impossible sizes use the existing allocation/overflow stops, never wrapping or adding a declared error.
6. Get and codeUnitAt normalize negative indices from the end. Outside the bounds get gives none; codeUnitAt throws IndexError.
7. Strings, arrays and Bytes normalize negative slice endpoints. Start == length is valid and empty, reversed normalized bounds are empty, and empty [..] succeeds. An inclusive end must name an existing item; length is a valid end only for an exclusive range. Certain invalid bounds are compile errors; unproven bounds are checked, never clamped. The shared analyzer proof uses the effective exclusive end, including compile-time Range values.
8. Strings have no item assignment, including through aliases: build a new string and assign its owner. Views have no structural operation (push/insert/delete/take/pop/clear/deleteWhere/reserve): change the owner, then reuse the view. Item writes through array/Bytes views remain legal. The analyzer rejects bound structural method selection as well as calls, checks every flow visit after reseating, and records no effect for rejected writes/calls.
9. Case conversion preserves lone surrogates and uses Unicode's default full, context-sensitive mapping (final sigma), with no locale. Casing and characters() depend on the engine's Unicode tables on JavaScript and the compiler's tables natively/at compile time.
10. Trim variants remove exactly ECMAScript white space and line terminators, without normalization: FEFF is removed; 0085 and 200B are retained. The full set is enumerated on the operations page.
11. UTF-8 decoding follows WHATWG on every target and at compile time: lossy replacement is one U+FFFD per maximal invalid subpart; Utf8Error.position is the first byte of the first such subpart. BOMs remain text.
12. A runtime Schema.StringLiteral value is data. Known compile-time construction and any reconstruction as a type enforce well-formed literal payloads; unknown runtime payloads need no new declared error.
13. Defer compareLocale's default/invalid-locale/normalization policy and TcpStream's Array<Byte> → Bytes buffers to the standard library pass. Preserve runtime-only locale comparison. The review recommends a deterministic root default, root fallback for malformed/unsupported locales with the existing nonthrowing signature, and allowing collation equality without String equality (only the sign is promised). These are recorded recommendations for that pass, not newly implemented locale semantics.

### Live array views found during string integration

The shared point-08 fixture exposed that JavaScript `use` ranges of arrays were copies. Borrowed array ranges now use a live Array proxy with fixed normalized bounds; indexed writes reach the owner and iteration/methods/formatting/copying see the selected items. Ordinary owning slices still copy, Bytes still uses subarray, and String views are immutable JavaScript values. A mutable String view retains its local slot for reuse; compile-time place lowering unwraps `try` around a reseated place. No view's structural operation or whole assignment is added. Runtime tests cover overlapping/nested views, reflection, copies and item permutation, with the shared program on all JavaScript targets.

## Byte loop integration decision (2026-11-16)

Keep the indexed copy/fill loops in JavaScript until their proof includes more than bounds. For source `data[0..3]` and destination `data[1..4]`, a forward indexed copy of `[1, 2, 3, 4]` gives `[1, 1, 1, 1]`; set(subarray) snapshots and gives `[1, 1, 2, 3]`. Point-08's shared fixture pins the former. A future bulk lowering needs owner/interval relationships and a disjointness or equivalence proof, stable values and no per-iteration observable effects (including calls, suspension/reactivity and zero-iteration evaluation). The missing proof contract is in the performance to-do; no speculative backend-specific proof is duplicated here. This is the explicitly permitted deferral of integration step 5, with no semantic work deferred.

### Chained compile-time string views

The interpreter lowerer shares receiver extraction for calls, method arguments, code-point counts and UTF-8 loops, including grouped flattened field chains. A loaded input can be counted/iterated under an 8 KiB evaluation budget without allocating a result array or encoded Bytes. The regression failed with Memory(8192) before this correction; both paths now pass. A compile-time unrolled iterable retains its ordinary precomputed-array path. No builtin, signature, type, runtime id or flag bit changes.

## External text decoding (lead decision, 2026-11-16)

External text operations with no declared decoding error, including arguments, environment text and `CString.toString()`, use WHATWG replacement decoding: one U+FFFD per maximal invalid subpart, without stopping the program. Operations with a declared text error remain strict (`String.fromUtf8`, `File.readText`). Exact input bytes are read as bytes. Node and Bun already decode arguments with replacement. `CString` has no direct byte accessor; a C binding returning `Pointer<Byte>` can copy a known number of bytes with `toArray(count)`. A direct CString byte route is deferred to the standard library pass; no API is added in this redesign.
## Native Bytes ownership and borrowed descriptors (2026-11-16)

`Bytes` has its own lowering representation, copy/drop operations and binary comparison/hash. Owners retain the fixed-length Array-of-Byte block layout. A view is exactly `{ payload pointer, usize byte length }` (16 bytes native, 8 wasm32); its descriptor address is tagged in the value pointer's low bit, which is free on aligned owners and descriptors. No payload pointer is tagged. Borrowed function arguments retain the tagged value. Each content designation snapshots its descriptor on binding or reseating; whole-place aliases still designate the original place. Owning destinations copy views and read-only constants. Shared array traversal uses a stack-only borrowed header, without copying payloads. UTF-16 and WTF-8 interpretation never applies to Bytes equality or hashing.

Descriptor snapshots of both String and Bytes are keyed by binding and compiled function instance. Generic instances must never reuse another function's stack allocation. Module-level designations instead keep one global descriptor per binding, shared by their readers and reseatings.

UTF-8 conversions consume only temporaries or proven last local reads; parameters and other live inputs remain borrowed. A dead canonical heap String transfers its payload block to Bytes, releasing breadcrumbs first and replacing lone surrogates in place. Large newly allocated byte payloads reserve the existing String prefix (32 bytes native, 20 wasm32), without initializing or reading it as Bytes. Strict decoding validates/counts first and only then adopts or copies. Small combined array blocks can become the prefix in place; wasm32 shifts at most 96 bytes to account for its smaller prefix. Allocation padding is never an accessible extension of Bytes length. A consuming strict failure frees the input and reports the first invalid-subpart byte in Utf8Error; lossy decoding shares the WHATWG consumption logic.

## JSON preserves lone surrogates (lead decision, 2026-11-16)

`Json.stringify` writes a lone surrogate as lowercase `\uXXXX`, producing well-formed JSON text. `Json.parse` restores the original unit, joining an escaped high/low pair. Round-tripping a String through JSON preserves every code unit on every target and at compile time. Replacing a lone surrogate with U+FFFD belongs only at UTF-8 output boundaries, after JSON has escaped it. A dedicated JSON page records this rule and strict byte input.

The lead explicitly retains `std.json`'s existing native-freestanding AN004 restriction: float parsing/printing without libc is separate work. New JSON fixtures carry the same target annotation as the existing JSON fixtures; the string redesign does not remove this capability restriction.

## Native grapheme segmentation (2026-11-16)

Explicit `characters()` follows Unicode 17.0.0 extended grapheme clusters, UAX #29 revision 47. The runtime uses generated combined Grapheme_Cluster_Break, Extended_Pictographic and Indic_Conjunct_Break ranges, with algorithmic Hangul syllables. Unicode's source files and license are checked in; generation is offline and verifies their hashes. All official segmentation cases are sanitizer-tested. Ordinary string operations do not retain the tables after linking. ASCII character collections retain compact byte storage when they contain no CRLF; a CRLF is one grapheme cluster while still counting as two UTF-16 units.

## Native ASCII string reads (2026-11-16)

Numeric indexing dispatches on the ASCII flag before checking byte bounds, keeping successful byte loads apart from Unicode cache writes and missing-unit sentinels. Locally caught end-of-input is an unweighted branch, and unused IndexError payloads are never built. Helpers retain their truthful memory effects. Call sites state the actual result ranges. Negative ASCII indices are normalized before joining positive indices at one byte load, so successful reads preserve their byte range before extending to UInt16. The whole-program frozen-field proof also permits borrowing inline bytes directly from the field throughout a synchronous method call. ASCII region slices finish directly from normalized bounds, preserving the existing short-view and long-copy policy without reloading the result descriptor.


## Frozen String method variants (2026-11-16)

At O3, specialize complete lowered LLVM bodies for a single String field proven unchanged after construction. Restrict duplication to mutually recursive method groups and their same-receiver callers: a single self-recursive method can already become one loop, and duplicating it regressed the measured sexp parser. Candidates have direct pointer receivers, synchronous bodies, no captures/default/consumed/variadic parameters, numeric unit or indexed UTF-8 byte reads and at most 2048 LLVM instructions. Size optimization and other optimization levels retain the ordinary body.

Internal ASCII/Unicode bodies retain the original ABI, ownership, cleanup and arena choices. The original symbol becomes a capacity-flag dispatch with identical-prototype musttail calls. Function addresses continue to designate that symbol; only direct calls on the exact same receiver and stable type/field select a matching variant. The assumption loads the same capacity address using the target DataLayout. The pass runs before O3 and ThinLTO summaries in monolithic and separate-unit compilation.

The frozen-field proof consults the complete WRITTEN_FIELDS set, including possible later compatible shapes. Hash that full sorted set into each native object-cache key and bump its format version: logging only existing members would miss newly added writes. No memory effects or alias claims are weakened.

The faithful byte-parser ports retain toUtf8().get() instead of code-unit reads. Before O3, the frozen-field pass recognizes fa_string_utf8_byte alongside string_code_unit_slow; the wrapper has not been inlined yet. Both readers depend on the proven frozen field’s ASCII bit. The existing receiver, group and size restrictions stay unchanged, and the native cache generation advances to frozen-ascii-2. ASCII clones fold UTF-8 replacement handling; Unicode clones keep it. The unchanged faithful calc port measures 123,860,738 instructions with this selection, versus 125,614,692 on trunk cbe3c5a6 and 128,672,404 before the byte-reader fix. These are audit-size Callgrind counts; CPU comparisons use the separate controlled series.

## Trunk performance baseline (implementation, 2026-11-16)

- One checked-manifest audit driver, `benchmarks/audit/compare.py`, replaces the
  overlapping first-audit shell pipeline and variant timer. The quick TypeScript
  runner remains a wall-time smoke check, not the CPU acceptance measurement.
- Native CPU uses default inputs, 21 rotating/reversing rounds with Fa, Goose,
  Rust and a second label of the exact Fa binary. Preserve all samples, ratio of
  medians, paired median and type-7 paired quartiles. Apply the existing ±0.05
  threshold/control rule to both statistics; disagreement is unresolved.
- Profiles use the audit inputs and explicit cache geometry. Secondary targets
  use the same default inputs (three rounds, 512 MiB RSS ceiling); retain a second
  audit-size series as a small-input proxy for outliers. Record errors and sizes explicitly. Keep CPU, instruction, modeled cache miss, RSS and
  executable-size measurements separate, with checked output for every execution.
- Schema-2 phase JSON includes full compiler/artifact provenance and load at each
  boundary. Combine phases into a dated JSON and generate Markdown from it.
  Fa has no source DWARF: line-level profile attribution is to assembly/IR, with
  source locations established by inspection, not invented source-line counts.

## Aggregate performance: object child arrays stay in the heap (2026-11-16)

Owning the child arrays of a recursive object in its root region (exact buffers
next to their parent, root copies into an independent region; commits `4fd04130`,
`d720d7be`, `1e7aa90f`, reverted) was built, validated and measured on `scene`.
It saves 0.5% of the instructions but runs the traversals about 40% slower on the
hardware (21-round series: 1.27× the CPU time of the exact heap reservations;
frame-count variants isolate the walks, whose instructions are identical). The
region interleaves headers, buffers and chunk ends; the heap keeps headers dense
in their own size class and buffers by size. Larger chunks narrow the loss
(4 KiB: 1.17×) without removing it. Exact heap reservations remain the layout.
The analysis also showed that `analysis.coercions` misses conversions into an
object root (optional narrowing, adapted function returns): a future region proof
for object roots must exclude convertible layouts from the whole program's
inventory instead of trusting coercion entries.

## Aggregate performance: scalar union leaves at recursive calls (2026-11-16)

The existing expansion of a scalar union leaf at recursive call sites now also
applies to functions that don't throw, to any arm whose preceding arms only test
other members (they exclude it, so testing its member first selects the same arm),
and to leaves made of scalar arithmetic (`Arithmetic`, `Negate`, groups; at most 16
nodes) over the arm's fields, scalar parameters and constants. Calls, `try`, local
declarations and blocks keep the call. The result keeps the callee's ABI and its
range-checked return still disables the expansion. `interp`: default-size
instructions 164.03 M → 159.43 M (Goose 148.79 M), audit −2.23%; every other audit
row within +0.03%. The tag dispatch is already an IR `switch` that LLVM lowers to
three compares; the narrow/far link format costs one predictable test per binary
node and was left alone. CPU: see the aggregate report.

## Benchmark ports (lead, 2026-11-16)

A port of a Goose benchmark uses the corresponding documented Fa collection
and performs the same construction and traversal passes, in the same order.
Checksum agreement alone is insufficient. Keep a natural recursive-value
implementation as a named variant when the main becomes a collection-based
port, and pair each version with the Rust row of the same structure. Preserve
field widths and disclose source-level reservation differences.

The [sixteen-port audit](../benchmarks/audit/ports/README.md) records ownership,
widths, passes, exact source evidence and intended Rust pairings. The pool ports
need language decisions about one-way links in GrowingPool, compact reference
widths and bounded inline ordered reference lists. Do not replace those with
owning child arrays, hand-written containers or extra reverse-relation writes
and then call the result faithful. Fixed CArray storage already exists; it does
not supply an appendable bounded reference-list abstraction.

`push` uses unreserved `GrowingArray<Item>`, retaining integer marks as explicitly
prescribed for local reference collections in the reference documentation.
`push-array` retains the original reserved Array version byte-for-byte. Both
pair with the suite's only safe Rust push row (`push.rs`, Vec+reserve/indices);
its allocation policy differs from Fa's segmented growth. No compiler changes
are part of this port audit.

At the completed push checkpoint, the 21-round CPU-5 series is 1.119 / 1.143
times Goose with a passing control, so the faithful main remains behind the
1.10 goal. Audit-size profiles isolate scalar GrowingArray iteration and hot
cursor/length metadata work; segment allocation is negligible. Preserve the
first series and its broad quartiles. The direct Array pair straddles equality,
and the separate Array series fails its control, so neither establishes a CPU
improvement. The driver has an optional `--require-control` publication policy:
every failed control renders as `not resolved`, raw phase samples/verdicts stay
intact, and the policy survives re-rendering of combined JSON. Its default
historical near-threshold policy is unchanged. See the dated ports results.


### Lead continuation decisions (2026-11-16)

The language study owns one-way pool links, compact reference widths and bounded
inline ordered lists. Keep tree, binary-trees, interp, graph, sexp, scene and calc
unchanged until that study resolves their representations; do not approximate
them with integer links in CArray fields. The recursive owning versions remain
the main rows and are explicitly described as different structures from Goose.

Words and lru keep standard Fa Map in the main row: it is the corresponding
collection of the hand-written Goose table, and its CPU goal remains 1.10 times
Goose. An explicit-table variant may be added only when idiomatic Fa can express
the same slot layout/probe sequence today. Pair standard variants with
words_hashmap.rs/lru_hashmap.rs and explicit variants with words_open.rs/lru_open.rs.
Record missing stored borrowed string keys rather than materializing owning keys
or encoding ranges by hand. Keep the missing Array reference-field rejection as
an analyzer bug with the existing scene-children probe; no compiler fix here.

Sum, particles and blur use unreserved Arrays in their main rows, preserving
their reserved originals as variants; blur declares its stencil sum as UInt16.
Respond appends escaping into one output buffer instead of returning quoted
temporary strings. Since a primitive String parameter cannot declare mutates,
an ordinary Output object owns that String and the helper mutates its text
field, matching the existing documented object-field mutation model.

The explicit lru variant uses Int32 keys and UInt32 arena indices, with zero as
the empty slot since the head sentinel is never a cache entry. The matching safe
Rust lru_open.rs row is adapted to the same zero marker and runtime size input;
the probe/deletion order is preserved. A per-variant Rust entry is selected in
the checked driver and hashed as main.rs, while unused alternate entry files
are excluded from other rows' manifests. Main words uses Int32 counters to match
Goose; words-wide retains both original 64-bit-counter sources. Its Rust HashMap
profiles retain the same three-execution policy as the standard map mains.


The [continuation measurements](../benchmarks/results/2026-11-16-ports-2.md)
apply strict controls to all twelve rows: main sum and blur meet the Goose goal;
main particles/respond/words/lru remain unresolved. Sum-reserved also meets it;
respond-interpolation is behind with a passing control, and the other four
variants remain unresolved. Preserve the first 21-round series rather than
retrying failed controls. Removing source capacity hints retains effectively
identical kernels; the corrected ports do not establish a speedup. Profiles
prioritize String field append/return costs, explicit-table checked operations
and standard Map short-key probe work. No compiler optimization is part of this
continuation; the implementation and language gaps remain separate TODOs.

## String redesign and faithful trunk ports (2026-11-16)

The trunk merge starts every benchmark main and variant from main cbe3c5a6. Its byte parsers keep Byte and their existing sentinel behavior: the old bytes() access becomes toUtf8(), including direct get/index reads and iteration. A byte parser is not changed into a UTF-16 parser. The backend retains its lazy UTF-8 byte reads, so immediate access does not construct a Bytes allocation. UTF-16 numeric access remains codeUnitAt where the program requests code units. No algorithm, counter width, reservation or Rust pairing changes as part of this migration.

The comparison uses separately frozen release executables for unmodified trunk and the merged redesign, with compiler-source revisions and hashes recorded by the trunk audit driver. Instructions cover all audit rows and variants; CPU conclusions use the eight requested default-size rows, 21 interleaved rounds and their identical-binary controls on CPU5. Builds and tests stay on CPUs0–4; CPU timing waits for all builds, tests and profilers. Keep the first controlled series, including unresolved results, and preserve the trunk profile as a supplemental baseline rather than replacing it with candidate data.


## String review fixes (2026-11-16)

- Only static external String storage is shared by generated copies. Empty reserved owners use the ordinary materializing copy, which returns an inline empty value. Reserved capacity belongs to its owner and does not need to survive a value copy. Main already cleared the owning capacity in its empty shortcut; the redesign lost that step.
- Eligible split parts use the same counted virtual edge spans as explicit views, including matches that cut a surrogate pair; split-view constructors enable the closed-program capability too. The existing source lifetime proof remains authoritative.
- Native direct code-point counts consume the analyzer's `CODE_POINT_COUNT`, alongside existing saved-array and UTF-8-length shortcuts. In a flattened longer chain (`codePoints().length.toString`), the analyzer marks the `length` member; all three lowerers consume that prefix fact without treating the whole chain as a count.
- JavaScript direct UTF-8 loops encode once through the shared TextEncoder and index the resulting temporary. Per-byte generator resumption was a measured regression and is removed. Size-related host RangeErrors become the existing out-of-memory stop, while unrelated host errors keep their report.
- Compile-time JSON serialization follows runtime rules through an explicit work stack and the argument type schema, including lone-surrogate escapes, pinned enums, flags, field order and omission. String/Bytes union parsing dispatches once without copying or re-evaluating the input.
- Differential testing has a fixed seeded quick tier and a complete `FA_STRINGS_DIFFERENTIAL_FULL=1` tier. Three bounded workers execute shards; every string change must pass the complete tier before landing. Coverage grows by source/storage/operation classes, rather than one case per discovered symptom.


## Field enumeration follows the static written type (lead, 2026-11-16)

The static type at the place of an enumeration decides its field order: declaration order for a declared type, field-name order by UTF-16 code units for an anonymous object type. Declared types have distinct identities for reflection and enumeration while retaining structural assignability. Thus `type A = { z: Integer, a: Integer }`, `type B = { a: Integer, z: Integer }` and the corresponding anonymous type are assignable to each other; after conversion to `B`, a value prints in B's order. JSON, printing, reflection/schemas and key loops follow the same static-type rule on every target and at compile time. A runtime object's key order never directs an enumeration.

Implementation belongs to [O34c, ownership and written origins](todo.md#o34c-static-type-field-enumeration), using the mechanism that already selects methods of a written type. It is outside the string redesign: this branch retains trunk's existing field-enumeration behavior, including the preexisting anonymous-object target difference, and reverts the partial ordering changes from the review investigation. Acceptance fixtures are retained under `design/reviews/repros/strings/field-enumeration/`. The differential harness's explicit `DEFERRED_CASE_CLASSES` list links both generated enumeration classes to O34c and reports their exclusion; `FA_STRINGS_DIFFERENTIAL_DEFERRED=1` opts into them for that work.

The independent recursive JSON bug remains part of the string review fixes: schema name bindings are scoped to the serialization subtree, so unrelated recursive declarations sharing a short name cannot reuse each other's definition. Required JSON probes use declared envelopes to test this without depending on the deferred anonymous order. Object-union schema selection checks fields and literal discriminants. Compile-time generic key-set calls and native keyed borrows keep their own regressions, with sorted probe output so the current enumeration order is not changed or assumed.

## Collections performance (implementation, 2026-11-16)

### Ported private negative map probes

Port the proof of `1e3a91d7` onto trunk's storage ABI, without changing map
semantics or the eager reservation contract. One function-local private inline
Map/32-bit-key pair can retain a failed lookup. A runtime valid bit plus table
pointer and raw-key equality protect joins and backedges; ordinary lookup is the
fallback. Index-changing runtime calls, potentially map-mutating named calls and
map-owning drops invalidate the hint. Calls proved to mutate only map-free data
can keep it. Closed synchronous whole-program compilation excludes callbacks,
generics, external code, captures and reference uses. This deliberately retains
the validated optimization's conservative scope.

An inline backward shift adds exactly one empty slot and leaves former empty
slots empty. Update a missing key's probe to the earlier of its old empty slot
and that hole, in cyclic order from its home. The separate all-ones-key slot
cannot affect a run. Append receives raw key bits, allowing the sentinel guard
to disappear when range facts exclude it. Read-only literal construction and
`fa_table_local` use the same all-ones marker as heap slots; explicit copies,
reserve/growth, clear, iteration and deletion keep every 32-bit key available.
Bump the object-cache version for the changed append ABI.

Validation: LLVM-enabled workspace 1,378 passed, zero failed, eight existing
ignored; 90 IR checks included. C ASan/UBSan passes. Shared fixtures additionally
pass Bun/Node/web and every LLVM target with leak checks. A borrowed-only runtime
literal is verified to call `fa_table_local` in a fixed 160-byte frame block;
read-only and explicit-copy cases are separate.

All 36 audit rows pass exact output/source checks and the +1% instruction gate.
Lru: 20,241,014 → 18,739,665 Ir (−7.417%); words unchanged, word-count −5 startup
instructions. Largest other increase is five Ir on lru-open (+0.000024%). The
21-round CPU-5 before/after/Goose/Rust series fails the identical-binary control
on all three map rows. CPU gains and regressions are **not resolved**; preserve
these first samples, with no retiming to replace them. Canonical profiles,
artifacts, paired samples and strict-control tables are retained in
`benchmarks/results/2026-11-16-collections-{before,probes}.json` and the generated
`2026-11-16-collections-probes.md`. No benchmark source or string code changed.

### Ported private inline map headers

Port `3d93c163` using today's `storage` word rather than its old `directory=-1`
marker: 1 means a private frame header owning ordinary heap probe slots. Growth,
reserve, clear and drops retain their existing payload ownership; free releases
slots but not this header. Copies already reset storage to heap (0); immutable
read-only and whole-frame storage remain 2/3.

The existing closed synchronous whole-program and inline KEY32 proofs apply.
Every owner use must remain in its function and be a supported immediate map
operation, indexing, scalar measurement or direct iteration. Copies, returns,
unknown uses, references, captures and shared top-level initializer locals are
excluded by this proof. Literals and literal-source `Map.from` are the covered fresh
constructors; replacement retains normal drop/ownership rules.

Record eligible initializers without allocating. Existing read-only, whole-frame
and caller-buffer storage stays preferred. Only the actual remaining constructor
allocates a fixed entry-block header, charging 96 aligned bytes against the
shared 4 KiB / recursive 512-byte collection frame budget on both pointer widths.
Tests require 42 ordinary headers, five recursive headers, or 41 after a 160-byte
immutable literal; additional constructors fall back to the heap. Bump the object
cache version. No input-sized stack allocation or map-value layout change.

Final validation: LLVM-enabled workspace 1,381 passed, zero failed, eight existing
ignored, including all 93 IR checks. New shared fixtures pass Bun/Node/web and
native/freestanding/wasm with leak checks. C ASan/UBSan, fmt and Clippy pass.
Manual O0 IR confirms private frame headers in the reassignment loop and the
throwing cleanup fixture, and the earlier immutable-literal path stays distinct.

All 36 audit rows match exact output and unchanged source hashes. Lru rises
18,739,665 → 19,070,292 Ir (+1.764%) versus probes alone, with 181,188 fewer data
reads and more register moves/stores. All 35 other rows remain within +1%.
The named/literal LLVM header type produces identical optimized main IR and is
not the cause of that instruction trade-off.

**Keep the port on CPU evidence.** In the first 21-round header series on CPU 5,
header/probe-only CPU is 0.917 / 0.919 (ratio of medians / paired median), while
Fa/Goose is 0.986 / 0.967 and Fa/Rust 0.489 / 0.491. The identical-binary control
0.993 / 1.028 passes strict <3% on both measures. Lru meets both CPU goals in
this series despite its additional instructions. Retain its broad quartiles;
instruction count alone is not the acceptance metric. Words/word-count controls
fail and their CPU verdicts remain not resolved. No primary series is replaced.

Canonical complete profiles, samples, manifests and strict-control tables are
`benchmarks/results/2026-11-16-collections-headers.{json,md}`; the earlier probe
and baseline files remain separate. No benchmark source or string code changed.

### Successful same-key probe reuse (2026-11-16)

Part 1 item 2 extends the accepted private inline KEY32 cache to found as well
as missing slots. An inline remove/take only looks up its entry before release,
so it can consume the same guarded lookup as insertion or value replacement.
The ordinary lookup remains the fallback whenever the existing closed-program,
layout, local owner/key, capture/reference or effect proof does not hold.

Replacement of a scalar value changes no index position. Keep that position,
but always load the new value from its slot. A deletion may move any positive
slot by backward shifting: invalidate positive entries of that table before
release. Negative entries retain their existing final-hole update; another
map's release leaves a cached slot untouched. Append/growth, reserve, clear,
drop and unknown effects keep their existing invalidation. Key/table identity
checks and entry initialization still protect joins and backedges. No C runtime
or String-key code changes; bump the object-cache generation for the lowering.

New IR tests cover firing on native/wasm and fallback for references and key
parameters. Programs cover same-key overwrite/take/delete, the sentinel, zero,
wraparound colliding deletion, mutable keys and named calls that clear/rehash.
Validation and measured acceptance follow in the continuation report.

Instruction checkpoint: all 36 audit rows pass exact output and unchanged-source
checks, with none above +1% versus the accepted private-header compiler.
Lru is 19,070,292 → 19,047,821 Ir (−0.118%); words is unchanged and word-count
changes by −19 Ir. The complete profile is retained in
`benchmarks/results/2026-11-16-collections-positive.{json,md}`. Full workspace
validation is still running; controlled CPU measurements follow after it.

Final item 2 validation: LLVM-enabled workspace 1,382 passed, zero failed,
eight existing ignored (68 groups, 94 IR checks). Shared CLI 11/11 and LLVM
4/4 pass, including native/freestanding/wasm leak checks. Fmt/Clippy are clean.
The complete retained dataset adds 21 interleaved CPU-5 rounds on each map row,
including the accepted-header compiler as the before actor. All three identical
binary controls fail: lru 1.100 / 1.073, words 1.009 / 0.947, word-count
0.939 / 0.948 (ratio of medians / paired median). Their CPU verdicts are **not
resolved**; no speedup or regression is established. Keep the correct guarded
reuse and its small instruction reduction. Preserve the accepted item 1 series
separately; this unresolved series neither replaces nor reconfirms it. No source
benchmark, String code or runtime ABI changed in this item.


### Scalar64 inline map entries (2026-11-16)

Part 1 item 3 extends inline entries from 8/16/32-bit integer keys and narrow
values to 64-bit integer keys and scalar values (integer, boolean, float) of
at most 64 bits. Keep the existing dense-map reference proof, merged per-unit
facts, deleteWhere exclusion and GrowingMap stable chunks. String keys and all
String hashing/comparison/lowering are unchanged. Private header/probe proofs
retain their 32-bit key restriction.

KEY64 uses the full key as its presence marker. All ones lives after the probe
array with the existing separate presence bit, just as KEY32. Hash homes for
rehashing and backward shifts match generated integer hashing: xor with the
upper 32 bits, multiply by the odd golden-ratio constant, xor again with the
upper half. Each step is bijective. Preserve the existing KEY32 rotated hash.
The append ABI now carries 64 raw key bits, zero-extending KEY32; bump the
object-cache generation. All three runtime IR targets are regenerated.

Small tagged keys with wide values use an 8-byte prefix (tag plus padding) so
the entry remains ABI aligned. Narrow tagged entries keep their 4-byte prefix.
Match runtime stride/offset, read-only global padding, frame-buffer sizing and
copy/grow/clear/iteration. No unaligned wide loads or changes to shared Slot
lowering. Runtime tests cover all four key widths, wide value bits, heap and
private frame headers, randomized operations and 64-bit wraparound deletion.
Shared fixtures separately cover full-width extrema, mutable/static/frame maps,
copy independence, small-key alignment, references and deleteWhere/GrowingMap
fallbacks. IR checks require firing and the three fallbacks on native and wasm.
Full validation and controlled measurements follow.

Actual benchmark IR check: word-count uses KEY64-eligible integer fields, but
its numeric map retains stable chunks. `facts::short_reference` rejects the
named `random.next` call inside getOrInsert: it scans the initializer as well
as the statements after the reference. The String map already uses dense
entries. Preserve this existing reference-proof boundary in this item, as
required; do not change ownership/fact analysis or the benchmark to force a
layout. Scalar64 fires in the new eligible programs and remains unavailable
where the existing reference proof declines it. The pre-reference argument
call case is a separately recorded proof follow-up, so this item must not be
reported as solving word-count even if a noisy CPU point estimate improves.

Item 3 checkpoint: 27/36 instruction profiles completed, all within +1%; lru 19,047,821 → 19,153,936 Ir (+0.557%). Complete validation and remaining profiles/CPU phases are pending. Preserve these partial rows as the work checkpoint, not an acceptance claim. Full Bun/Node/web program suites and multi-file packages pass. Manual O0 native/wasm IR confirms KEY64 frame payload 232 bytes rounded to an aligned 240-byte buffer.

Complete instruction phase: all 36 audit rows pass the +1% gate versus the
successful-probe compiler, with exact unchanged source hashes and outputs.
Lru is 19,047,821 → 19,153,936 Ir (+0.5571%), words is unchanged at 28,382,794,
word-count is 235,017,839 → 235,017,865 (+26 Ir). The 27 checkpoint records are
identical in the complete profile. No instruction win on these map benchmarks
is claimed. Canonical scalar64 results now contain the complete instruction
phase; full workspace and controlled CPU acceptance remain pending.

The full corpus exposed two wrong pre-existing order assertions in
`table-storage.fa` and its O0 counterpart: returned Map<Integer,Integer> printed
[(9, 2), (8, 1)] instead of [(8, 1), (9, 2)]. The language specifies no map
iteration order. Correct both fixtures to require the exact formatted string
in either of the two possible orders, plus both keyed values and size two;
print the keyed values deterministically. This preserves formatting/content
checks and adds cardinality checking, without pinning a storage layout.
No expected-skip changes. All other outputs in all three targets matched.
Focused corrected fixtures pass all LLVM targets/leak checks (4/4), fmt and
Clippy pass; the whole workspace is rerun. Compiler sources remain identical
to 1f8e7118, so existing instruction profiles and archived binaries are valid.

Scalar64 validation checkpoint after correcting the two order assumptions:
37 complete workspace result groups, 706 passed,
zero failed so far; all 95 IR checks, packages, Bun/Node/web, C-library,
object-cache and memory groups pass. The full LLVM program corpus is still
active; final workspace acceptance and CPU phases remain pending. Compiler
sources remain unchanged from the archived 1f8e7118 build. The GCC sanitizer
runtime harness independently ran and passed (1/1) rather than relying on the
Clang environment's unavailable ASan probe. No additional skip was introduced.

Final scalar64 validation: LLVM-enabled workspace 1,383 passed, zero failed,
eight pre-existing ignored, 68 result groups including all 95 IR checks.
Native 812 / freestanding 723 / wasm 791 programs pass with leak checking;
existing documented skips remain 31 / 120 / 52. Fmt/Clippy are warning-free;
GCC ASan/UBSan passed via both the script and actual Rust runtime harness.
The two corrected order assumptions are the only existing tests changed.

The first 21-round CPU-5 series is retained in full. Lru control 0.991 / 0.966
fails, and word-count control 0.960 / 1.006 fails: both remain not resolved.
Words control 0.992 / 0.999 passes; Fa/Goose 1.171 / 1.137 is behind the 1.10
goal, Fa/Rust 0.483 / 0.464 meets its goal. After/before words 0.987 / 0.961
has broad paired quartiles [0.848, 1.011]; do not claim the scalar64 layout
caused a speedup in this unchanged String-key workload. Word-count still needs
the separate reference-initializer proof, and String work remains separate.
This item supplies the requested guarded layout, not a demonstrated map-row
speedup. Preserve the accepted header lru series independently.

Complete evidence is `benchmarks/results/2026-11-16-collections-scalar64.{json,md}`:
all 36 profiles, three CPU phases, 315 samples, 63 round orders, binary/source
hashes and strict-control publication. Benchmark sources and driver unchanged.
The dataset round-trips byte-for-byte; all 27 checkpoint rows are retained.
Part 2 remains unimplemented at this completed-item context boundary.


## Arrays and arithmetic performance (implementation, 2026-11-16)

- **Boolean block fills (item 2):** extend the existing byte-fill recognizer
  to `Repr::Bool` with a Boolean literal or analyzer compile-time value,
  encoded as the canonical byte 0/1. Both contiguous and segmented arrays
  use their existing fill runtime; the storage layout and ABI do not change.
  The single-push body, plain receiver, finite range, reactive and coroutine
  restrictions remain. Runtime values (including ordinary named constants
  not supplied by compile-time evaluation), non-byte representations and
  additional effects keep their original rounds. O0 IR checks cover firing
  and fallback on all three LLVM targets; generic instances, function values,
  callbacks, captures, async suspension and whole/split packages execute with
  leak checks. Bounds still evaluate left to right once, appends retain
  existing items, and empty ranges do nothing. Measurements and final
  validation follow in the lead's `reports/perf-arrays.md`.
- **Item 2 instruction gate:** all 40 comparisons pass +1%, with unchanged
  sources, flags and exact outputs. Sieve's main loses the 10 M-instruction
  initialization loop, but libc's repeated byte stores contribute 10 M Ir:
  whole-process counts are 203,737,011 before and 203,737,139 after. Its hot
  marking loop is unchanged. This is a block-fill code-generation change,
  not an instruction-count speedup. CPU acceptance is measured separately.
  The largest other increase is 36 Ir on words (+0.000127%). Full native,
  freestanding and wasm executable/leak corpora pass (829/740/808 programs).
- **Item 2 CPU outcome:** retain the first 21-round series at 100 million
  items (105 samples, 21 orders, CPU 5), including the archived before
  compiler in the same rounds. After/before point ratios are 0.876 / 0.901;
  after/Goose 1.019 / 1.002 and after/Rust 0.907 / 0.935. The identical-binary
  control is 0.970 / 0.900 and fails strict 3% on both estimators, so every
  CPU gain/goal verdict remains **not resolved**. No favorable retiming
  replaces this series. Keep the safe block-fill lowering and its complete
  instruction gate, without claiming a demonstrated CPU speedup. Canonical
  data: `benchmarks/results/2026-11-16-arrays-boolean.{json,md}`. All 1,392
  distinct workspace tests validate; the initial run's sole stdout/stderr
  capture flake passes in the unchanged 22-test workspace rerun and has a
  separate harness follow-up in TODO.
- **Constant remainder:** an exact positive immutable divisor declared outside
  the innermost loop can use the existing guarded unsigned reciprocal for a
  64-bit signed `%%` on native/freestanding targets. The singleton type, use
  interval or initializer interval supplies the constant proof. The guard
  still checks the actual divisor is positive and the dividend nonnegative;
  negative dividends keep the floor-adjusted signed remainder. Zero and
  minimum/-1 guards still precede this lowering. Exact negative/zero divisors,
  constant quotients, unsigned helper calls and wasm retain their old paths.
  No collection representation, runtime ABI or floating operation changes.
- Firing/fallback IR checks and programs cover local/module constants, signed
  endpoints, generic instances, callbacks/function values, captured constants,
  suspension and whole-program/per-unit package compilation. Measurements and
  final validation are recorded in the lead's `reports/perf-arrays.md`.
- **Item 1 acceptance:** all 40 instruction comparisons pass +1% (the 36
  audit rows plus indexing at 16 and 1,000 items). At one million items,
  GrowingArray falls from 418,172,759 to 394,172,782 Ir; Array from
  336,668,459 to 314,168,479. Maximum other increase is 0.685642% on
  string-building-bytes; String lowering is unchanged. The first six 21-round
  CPU series retain 693 samples and all controls. The large Array control
  passes: after/before 0.848 / 0.860 (ratio of medians / paired median),
  after/Goose 0.933 / 0.926, after/Rust 1.058 / 1.059. It meets the Goose
  goal and remains behind Rust. GrowingArray at one million and 1,000 items
  and Array at 16 fail their controls: their CPU effects stay unresolved.
  Keep the wide quartiles and the other controlled results in
  `benchmarks/results/2026-11-16-arrays-remainder.{json,md}`. No universal
  hardware speedup or GrowingArray layout verdict follows from this series.
  Full LLVM-enabled validation: 1,389 passed, zero failed, eight existing
  ignored, including 98 IR tests and nine new O0/leak executions.

## Collection map review fixes (2026-11-16)

C1 exposed an ABI disagreement: a generic `deleteWhere` used the generic
map TypeId's dense layout while its concrete caller constructed scalar64
inline slots. C2 has the same cause in the other direction: concrete callers
requiring stable references passed chunked tables to generic mutation code
using dense/inline entries. C2 predates scalar64.

One policy now lives in `facts.rs::map_excluded`, called by
`lower/tables.rs::table_of` after resolving the concrete instance. The same
collectors supply whole-program exclusions and merged per-unit facts. Each
generic key/value component becomes a wildcard, including nested parameters;
non-generic components retain their stable identity. We deliberately widen
constraints and repeated-parameter correlations rather than requiring a
complete call/instance inventory before any constructor is lowered. This
changes only representation eligibility, never accepted programs or map
semantics. Generic code without exclusions retains inline entries at every
supported integer width. Concrete reference facts apply inside instances too.

Sibling checks exposed helper caches keyed only by scalar representations:
`Map<Int64, Int64>` requiring chunks and an inline `Map<Integer, Integer>`
shared a generic copy helper and crashed. Copy/drop/equality helpers and
read-only literal caches now include exact type bindings; map representations
carry concrete type identities, generic argument conversion forwards those
bindings, and nested collections compare actual table layouts. Callback
indexing also registers generic type methods before their child lambdas and
defers local named closures to their enclosing instance. These retain accepted
generic methods and captured-map code while avoiding eager erased layouts.

An additional view boundary used the same scalar storage with different
range spellings: `Map<Int64,Integer<min=0,max=100>>` could be read as
`Map<Int64,Integer>`, losing the source reference exclusion and reading the
wrong value. Scalar fact components now use their storage type; literal
components widen to their base type. Union/optional refinements conservatively
use a wildcard, and enum member subsets share their nominal identity. This
keeps erased scalar views on the same side of the layout rule.

Cache logs query all matching concrete/wildcard exclusions, including their
absence; the object ABI version changes. Copies, drops, callbacks, readonly
literals and frame constructors all pass through `table_of`; private headers
and lookup hints retain their narrower separate proofs. M1 (split freestanding
O0 runtime linking) is independent and remains a documented follow-up.

A generic constant constructor with a local `let` literal exposed static
header reuse between UInt32-key/chunked and UInt16-key/inline instances
(both with Int64 values). The static-cache fix is guarded by native/wasm IR checks
requiring both a chunked 32-entry block and an eight-slot tagged inline block, plus
leak-checked O0/O3 execution. Scalar-range, optional, union and enum views
have shared runtime regressions too.

Focused validation passes: 97 IR tests, 24 O0/leak executions, the shared O3
map corpus on all LLVM targets, 105 reviewer standalone executions, 15 package
executions (only the three pre-existing M1 links remain blocked), 12 split IR
module checks and 28 independent optimization controls. Workspace Clippy is
warning-free; the GCC sanitizer runtime test actually executes and passes.
Final LLVM-enabled workspace validation passes: 1,387 tests, zero failures,
eight pre-existing ignored tests, 69 result groups. Native/freestanding/wasm
program counts are 822/733/801 with unchanged skips; CLI Bun/Node/web, JIT,
packages/workspaces, memory, C-library, formatter/parser, language-server and
doctests all pass. No expected-skip list changed.
No benchmark source/runtime C/String code changes are involved.

The shared multi-file runner now recognizes an explicit `package.fa` fixture
and invokes the package root, so library namespaces and split compilation
are exercised on Bun, Node and web. The read-only fixture varies only
Number-backed generic keys and retains concrete Int64 values: a generic
Int64 value literal separately exposes a pre-existing JavaScript conversion
bug (recorded with a durable repro in todo). The corrected fixture still
fails on the archived scalar64 native compiler and preserves both static
layouts and all value assertions. No expected-skip list changes.

## Array performance — guarded range reversal (2026-11-16)

- Rejected after controlled CPU measurement. The candidate recognized the
  ordinary six-statement two-ended swap over one scalar Array.
  Both counters must be local mutable i64 values, distinct from the item storage;
  copied scalar temporaries have no observable copy/drop effects. Representation
  conversions, references, shared/reactive places and asynchronous programs
  withhold the proof. Different steps or extra statements keep their loops.
- It versioned the loop with `0 <= low < high < length`. The inclusive span and all
  pair indices then fit i64 and stay in bounds. One typed pair loop replaces
  its checks, with final low/high written exactly as after the original rounds.
  Its two halves are disjoint; scoped alias declarations apply once per reversal
  invocation, allowing vectorization without claiming disjointness across flips.
  No floating-point arithmetic is introduced or reordered. The original loop
  remains the fallback, preserving negative-index normalization, error order,
  no-op ranges, copies/drops and partial mutations. No runtime or ABI change.
- Portable oracle, extreme bounds, generic/function-value/callback/capture,
  async and per-unit cases cover firing and fallback behavior on every target.
  Performance/validation records live in the array report and dated audit data.
- Although fannkuch N=9 instructions fell 9.63% and all 40 instruction gates
  passed, the first N=10 CPU series has after/before point estimates
  1.024733 / 1.036930 with a passing same-binary control. There is no demonstrated
  CPU gain. Restore ordinary checked loops; retain the behavioral fixtures and
  all evidence. The firing/vectorization assertion belongs to the rejected
  implementation and is replaced by a check that ordinary loops remain checked.
  The Goose goal is unresolved; Rust passes the task's point-estimator policy.
  No statistical significance is inferred from that policy or the quartiles.
  Two read-only committee reviews agreed to close this attempt without a tuning
  sweep or selecting a favorable same-binary repeat.

## Array performance — closed array extents (2026-11-16)

- Extend the existing analyzer array-family walk with a separate exact-length
  fact. Minimum-length index proofs continue to allow push; exact extents
  require no push anywhere in the family. The single root must be a direct
  passive literal, with no spread, call, implicit default, conversion, failure
  or reactive observation during construction. Generic/unknown types, escapes,
  replacement and opaque inputs withhold the stronger fact.
- Reuse the private-array and direct-call claims across compilation units;
  explicitly consult program opacity independently of the index prover.
  Record absent private-array/opaque exclusions and advance the object-cache
  version. Changes to either exclusion must invalidate consuming units.
- Substitute only an Array header loaded from a source slot, after every
  local/global binding of that address has the same known extent. Unknown or
  conflicting provenance retains the header load. Reserve may move storage,
  so the items pointer remains an actual load. C-library exports and key-loop
  snapshots retain their conservative paths.
- Keep existing per-outer-iteration distinct-index scopes. Constant trip counts
  allow LLVM to choose unrolling and register promotion without cloning source
  loops, changing layouts or adding floating-point reassociation/contract flags.
  Exact floating-state, generic/function-value/callback/capture/async, O0/leak
  and whole/split/cache tests cover the proof and its fallbacks. Measurements
  and final acceptance follow in the array performance report. The first CPU
  series passes its control (1.000995/1.003666) and observes 4.81%/3.55%
  before/after reductions. All 40 instruction gates pass; nbody falls 13.146%
  to 753 M Ir. Goose passes (0.881/0.882); Rust remains ahead (1.122/1.091).
  Retain the general proof; outer-loop/register promotion remains a follow-up.
  Quartiles describe samples, without a claim of statistical significance.

## Array performance — GrowingArray loop facts (2026-11-16)

- Ordinary GrowingArray scans use one counted inner loop per live segment,
  clamped to the snapshot length. There is no per-item segment-boundary lookup.
  The existing iteration rule forbids resizing/replacing the iterated receiver,
  including via callbacks; item mutations and all control flow remain live.
  Zero-sized items and specialized byte searches retain the prior cursor path.
- A synchronous counted loop over a private owner may hoist lookup metadata.
  The full use set must stay in the owner's function and never expose its
  header: only direct indexing, iteration, measurement, replacement and known
  direct push/reserve calls are accepted globally. Within the loop replacement
  and reserve are rejected. Exports, references, shared/reactive owners and
  foreign-file uncertainty reject the private-owner proof. Parameters may
  instead use the existing no-reference hoisting proof only when the body has
  no calls at all: an aliased GrowingArray parameter may push without
  invalidating item references. The invariant contiguous mode is
  available to LLVM's existing loop unswitching, preserving the segmented path.
- If that loop pushes, cursor/end/length use private scalar slots promoted by
  LLVM, with write-through stores on every push. Cold segment growth refreshes
  cursor/end; it leaves length unchanged. Other calls cannot reach this private
  header. Index entries and items remain live. Unproven cases keep the prior
  lowering, layout, bounds checks and error behavior. No inferred reservation,
  runtime ABI change, string change or relaxed floating-point rule is involved.
- Measurements and validation are recorded in the array performance report;
  CPU acceptance requires the retained interleaved same-binary control.


## Array performance — conditional loop inspection (2026-11-17)

- Retain each first 21-round series and require the identical-binary control
  to pass on both estimators. Particle control 1.045095/1.033545 fails: all
  its CPU verdicts are not resolved, and its loop is not inspected or changed.
- Mandelbrot control 1.011932/1.006945 passes. Fa/Goose 1.010024/1.017118
  meets the goal; Fa/Rust 1.040557/1.052847 remains behind. Its loop has the
  same 17 instructions, 75 bytes and FP operation order as Rust, except the
  counter register. The Fa loop begins at 0x5920 (0 modulo 32), Rust at
  0x15190 (16 modulo 32). Fa's two-byte forward exit branch at 0x595f
  straddles a 32-byte boundary; Rust's at 0x151cf does not. The inspected
  binary hashes match those timed by the driver.
- This is a concrete placement hypothesis, not a demonstrated causal speedup.
  Keep production lowering unchanged and leave a bounded branch-placement
  experiment as a follow-up. Do not infer an alignment policy from a single
  pair of binaries. No benchmark source, arithmetic or FP flag changes.
  Raw samples, strict-control publication and inspection live in the dated
  arrays-loops result files and the array report.


## Array performance review fixes (2026-11-17)

- The private GrowingArray loop proof admits only known direct header uses
  throughout the owner's use set and nested bodies. Fixed snapshots require
  no header change. Push caches hold only length/cursor/end: scalar pushes
  write through; segment growth refreshes cursor/end; every bulk append
  refreshes all three from the real header before subsequent code. This rule
  lives in `lower/growing_loops.rs`; `copies.rs` invokes its single refresh
  after both fill and extend (flat and segmented sources). Reservation, owner
  replacement/reset, escaping calls, aliases and captures withhold caching.
  Item writes preserve the proof; growing collections have no `clear`.
- Arithmetic narrowing must hold every input and every intermediate, not
  just the final result. `ArithmeticBounds` in `lower/arith.rs` keeps the
  result interval separate from the interval needed to compute it, so an
  enclosing expression can still narrow independently. This fixes UInt32
  remainder by small literals and UInt8/UInt16 division and remainder by
  large literals; it also prevents poison from wider steps followed by zero.
  Compute types, runtime checks and floor-division semantics do not change.
- Advance the native object-cache version for both fixes. Keep existing
  optimization gates and benchmark sources. O0 IR proves small cases still
  narrow, bulk calls refresh all caches, and interfering uses withhold them.
  Portable fixtures compare every sized integer's boundaries/powers of two
  with compile-time execution and Bun, then LLVM O0/O3 with checks on/off.
  Runtime, ABI, layout and floating-point rules are unchanged.

Review-fix acceptance: all 40 instruction comparisons against reviewed source
15d6f7f5 pass +1%; the maximum is graph +36 Ir (+0.000344470%). Full LLVM-enabled
workspace validation passes 1,405 tests (eight existing ignored); final focused
arithmetic/JIT runs cover the two late tests, for 1,407 distinct validated tests.
All 107 IR checks and native/freestanding/wasm corpora pass. No CPU timing claim
is made. Evidence: `benchmarks/results/2026-11-17-arrays-review{,-before,-gate}.json`
and its generated Markdown. The independent compile-time widening follow-up is
in TODO; the already recorded per-unit freestanding O0 linker issue remains.

## String landing with native map optimizations (2026-11-17)

Retain both cache generations and both sets of runtime changes. The map-probe
classifier treats `Bytes` as map-free: its fixed-length raw payload cannot contain
a map. This replaces the removed `Character` arm from the trunk's classifier.
Mutating a separate Bytes owner therefore preserves a private scalar map's cached
probe, under the existing table/key identity and effect proofs. The shared program
checks execution; native and wasm IR checks require the probe to survive the call.


### Preserve ASCII costs with virtual-span support

The landing profiles include the reviewed constructor-capability fix. Enabling
virtual spans for split/region constructors exposed a table comparator that
ignored existing String flags, and a reservation helper whose whole materializer
was called on the common path. Route table keys through `fa_string_equal_flags`;
keep the ASCII/view predicate inline and outline only actual virtual-span
materialization. The capability and cut-span semantics remain enabled. C tests
cross key representations and all three reserve entry points on short/long cuts.
Bump the native object-cache String generation to 6. Gate the result on fresh
map/String instruction profiles against main; retain the first failing profile.

The frozen field proof also permits its encoded UTF-8 length to be computed once
at method entry. Cache that value beside the already frozen pointer/physical
length and reuse it for direct UTF-8 reads and `utf8Length()`. This avoids repeated
virtual-head byte probes in parser loops without duplicating recursive methods or
changing the existing proof. ASCII append guards likewise bypass virtual-edge
materialization. A shared ASCII/Unicode/cut-surrogate fixture and native/wasm O0
IR check require one encoded-length computation and two indexed byte readers.


Closed-program capability selection distinguishes split calls proved to use a
nonempty ASCII literal. Mark those lowered calls and retain virtual-span support
for every unmarked use, unknown/empty/surrogate separator, explicit slice, region
slice, separate unit and C library. Splitting at an ASCII separator cannot create
a surrogate edge; if the source already has one, its other constructor keeps the
capability enabled. Late instances participate in the same final use scan.
This refines the capability proof without disabling a supported constructor.

The final short-copy path proves the inline byte limit before checking the heap
representation limit. Keep that latter check on the heap branch before allocation;
empty/single-byte/inline copies need no second bound check. This removes a
redundant instruction path without changing any allocation limit.


The execution matrix exposed an overbroad runtime assertion: canonical Unicode
views also passed through `unit_slice_positions`. The capability guards only
actual half-surrogate boundaries (`first` or `last` odd), rather than every Unicode
view. Canonical Unicode views remain valid when no edge constructor is present.
A C test disables the capability and exercises all three split-view constructors
with Unicode text and a nonempty ASCII separator, including caller storage.
The existing frame-string and split-view execution fixtures pin the regression.

Keep the Unicode split implementation in one non-inlined helper. It runs once per
Unicode split and retains every view/copy/empty-separator behavior. Inlining its
complete cursor and constructor loops into ASCII callers increased register
pressure in surrounding append/count loops. The ASCII split path remains inline;
no benchmark algorithm or input is changed.

The final cache generation is 6, invalidating objects from the intermediate
virtual-span capability and inlining implementations.
## Links step 1b: InlineArray (2026-11-16)

`InlineArray<Item, capacity>` is represented in the analyzer as a collection
with a new kind and its integer capacity in the second type argument slot.
This keeps capacity in type identity, stable hashes, substitutions and exported
interfaces using the existing collection machinery. Capacity is invariant.
The collection's category flags come from its items, unlike a heap collection.

LLVM uses the existing aggregate ABI with a dedicated layout: an array of
capacity item slots followed by the smallest unsigned initialized-prefix count.
Copy and destruction traverse only that prefix. Existing read-only array
algorithms can borrow a temporary stack header pointing at the inline slots;
that header never owns storage and is never used for growth or destruction.
JavaScript and the interpreter keep ordinary arrays and obtain the capacity
from the analyzed type. A distinct capacity-check flag records conditional
append errors independently of index checks.

JSON schemas retain the bound: JavaScript's array schema carries an optional
maximum count; the native schema has a bounded-array tag. Validation happens
before constructing the typed value, including in nested fields and unions.
CapacityError's only member is InlineFull; existing built-in error numbers
remain unchanged by appending it to the prelude error table.

Inline capacities can be UInt32-constrained compile-time parameters as well as
constant integer expressions. Their HAS_PARAM flag is retained independently
of the items' ownership flags; native instantiation resolves the constant and
JavaScript uses the existing hidden value parameter. Scalar optional results
of get/pop are derived from the analyzed result type, preserving flattened
optionals and the value-less representation of none.

The interpreter's existing value-only user-call arguments lost mutations of
borrowed lists. Calls now carry resolved caller places for borrowed arguments
and write back their parameter slots on normal and error exits, including
partially applied calls. Collection iteration binds ordinary loop variables
to the original indexed place; index expressions are saved once before the
loop. This uses the shared interpreter path rather than an InlineArray-only
mutation mechanism.

A constant inline capacity property still evaluates its receiver and destroys
its temporary owner at the statement boundary. Native numeric-constant folding
therefore excludes instance properties; JavaScript temporary-resource accesses
include collection length/capacity reads. `None` items use one byte of slot
storage with no semantic payload, so generic slot addressing retains a stride.

JavaScript in-place writes of resource-containing objects and positional lists
now drop their old contents and transfer the new ones while retaining the
outer object/array identity required by `use` aliases. They avoid structural
copying of unique items. Printing a None-typed effectful expression evaluates
it before emitting the fixed text `none`, including in interpolation.

## InlineArray review fixes (2026-11-16)

The initialized-prefix bound must survive every generic call, including compile-time calls. The interpreter receives leading value parameters in declaration order (owner parameters before method parameters), forwards symbolic bindings through nested calls, and binds them in function values using its existing closure argument map. Capacity reads and checked pushes use that value. Builtin argument omission follows `Argument::Default`/`Missing`; a supplied `none` is never an omitted argument. Receiver places retain all field steps for both ordinary and inline collections. Native constant lowering checks the bound before creating any storage, independently of interpreter correctness.

Inline-array flags inherit the item's ownership/category and containment flags, plus parameter/unknown metadata from the bound. They exclude scalar ordering and JavaScript BigInt representation. JavaScript lifetime dispatch identifies inline arrays even when the capacity is symbolic; destruction depends on Item, not on knowing a numeric bound. Native hashing visits the initialized prefix with the array hashing algorithm; an inline list is never exposed as a fictitious tuple field layout.

Lead decision: reflection uses a distinct `Schema.InlineArray { item: Schema, capacity: Integer<min = 0> }`, because the capacity belongs to the type and has no meaning for other collection kinds. There is no existing fixed-count CArray schema representation to reuse. `TypeFromSchema` reconstructs the exact item and bound, rejecting non-integer, negative or greater-than-UInt32 capacities with an actionable diagnostic.

The cleanup audit also found that erased generic Item had no destructor capability in the reviewed implementation. Generic requirements now include a drop operation for each type parameter, passed through local/imported calls and function values; ordinary instantiations pass a shared no-op. A composite drop involving a parameter is a local closure capturing that operation, not a global helper referring to a function-local name. Generic locals use the existing drop-flag/move machinery. This adds no metadata or wrapper to an inline array.

Generic field defaults on native retain type bindings as well as representation bindings, since a value parameter can change aggregate layout without changing the scalar representation of the parameter. Native substitution promotes the module identity before using a scratch type-store view; a local ID belongs only to its source view. The ordinary `Array<none>` control uses canonical byte storage when push/pop have no semantic item payload.

Inline representations carry their fully instantiated identity in the shared type store. The identity must outlive temporary binding scopes: call sites, function-value thunks and another compilation unit use exactly the same slots and count layout. Remote signature construction binds value types as well as representations. Shared interning supplies exact identity comparisons for resource methods and conversions; field lookup compares resolved names across local and shared symbol IDs. Structural generic instances need not retain a nominal identity, so field defaults recover their declaration from the default's source and the recorded generic application.

The native object-cache version advances to `inline-length-3` so a cached caller with the previous incomplete generic aggregate ABI cannot be reused. Recursive type arguments and targets participate in native parameter collection, and generic recursive declarations are published before scratch-view substitution creates an instance with new arguments.

Native JSON entry points resolve their concrete type before building schemas and memoizing readers/writers, so different capacity instances cannot reuse a symbolic reader with a different aggregate ABI. Hidden generic capability names use the same synthesized-name sanitizer as global helpers, including derived types displayed with angle brackets.

The imported generic-owner O0 probe exposed an inherited freestanding link failure: an unused constant containing the libc stack-guard callback kept the callback live from a shared data section. Per-unit ELF emission separates data sections as well as function sections, so garbage collection discards the unused constant and callback together (since the merge with the trunk, through the target machine: see "Links step 1b: merge with the trunk"). The required split O0 imported-owner fixture covers this on every LLVM target.

Contextual generic function-value specialization also applies to lambdas and parenthesized names. JavaScript binds their destructor/method/value arguments exactly once at the node carrying the instantiation; native declaration values recover that node through their group parents before constructing the thunk. The inline callback fixture checks named, lambda and grouped values at runtime and compile time; the existing ordinary Array.map generic-lambda case remains the control.

The full corpus exposed a timer race in the existing async-starter regression: sleeping 5 ms cannot guarantee a yielded detached task has finished. The test now polls explicit completion flags through asynchronous sleep, retaining detached tasks and all ten event-order/shared-state expectations. This is a test synchronization correction, with no scheduler or runtime change.

## InlineArray second review fixes (2026-11-16)

Aggregate parameters use the same borrowed-place ABI in direct calls, function
values, generic thunks and asynchronous entries. The representation does not
change because another function in the program suspends, or because an item has
a destructor. Awaited and kept coroutine calls retain the caller's place;
detached tasks construct their owned snapshot in the frame before suspension.
Only Task-consuming parameters transfer ownership; ordinary resource parameters
borrow as required by the memory-management specification.

Native representation identity compares promoted and local nominal identities
through the shared store before interpreting a union as a box. Hash helpers
borrow aggregate keys by address so an inline capacity never becomes wasm
function arity. Nested aggregate fields use that same helper convention.

The LLVM integration matrix is deterministic and grouped by item kind to bound
compiler memory. Each operation sequence is evaluated by the compile-time
interpreter in a local place; the runtime encloses that value in each tested
position. Bun must agree with that oracle before native/wasm/freestanding O0/O3
are compared, with leak checks. Generated annotated sources remain in target/tmp
for inspecting individual failures; the generator and harness live in tests/.

The O0 wasm audit additionally removes tagged code pointers: wasm callable
indices can be odd, so they cannot share their low bit with a linear-memory
entry table. Every callable in an asynchronous program now uses a constant
`{ sync, async }` entry table, with a null async entry for synchronous functions;
synchronous programs keep direct code pointers. Generic producers, compositions,
error adapters and worker callbacks share this rule. Aggregate copy helpers use
caller-owned result storage as well as address parameters, including their early
return paths, so wide return values are not flattened either.

Inline copy/drop/hash and nested equality helpers operate on initialized places,
without loading capacity-sized values at entry. Wide helpers remain out of line
to bound optimizer expansion. Resource destructors borrow the actual cleanup
place; field cleanup observes their writes. The object-cache ABI suffix advances
to `inline-length-4` for these calling conventions. Closure captures transfer
unique ownership only when the closure escapes; aggregate literal fields and
items publish that escape just as assignment does.

Destructor lookup searches matching declarations for the method, rather than
letting an empty alias declaration hide its nominal Resource's `destroy`.
This applies to local and other-file native lowering and JavaScript. The
generated Resource rows check construction-derived destruction counts as well
as the cross-engine trace, so agreement between two missing destructors cannot
serve as a passing oracle.

Wide evaluated aggregates get private stack snapshots at their original read.
Helpers borrow those immutable snapshots; stores from them remain byte copies
before LLVM SROA. This preserves evaluation order if a later argument mutates
the source, and prevents capacity-sized SSA expansion and wasm argument
promotion. Copies of owners still construct only the initialized prefix; an
opaque byte snapshot neither creates another owner nor interprets spare slots.
The same normalization runs for whole-program and per-unit compilation.

Imported function names and namespace paths use the same reached-function
resolver as direct calls and explicit generic applications. Their values use
the existing synchronous/asynchronous thunks, including defaults and aggregate
borrows. Non-LTO asynchronous units also run the coroutine pipeline at O0:
dead-code removal alone cannot emit their unsplit coroutine intrinsics.

The indirect argument path uses the Task-consuming predicate too; a fresh
Resource argument remains a caller-owned temporary. JavaScript retains fresh
borrowed arguments through the statement and releases them before an enclosing
error handler on failure, including errors evaluating later arguments. Cleanup
frames belong to the function being generated, never its enclosing declaration.
The throwing-literal fixture constructs its resource prefix through a factory;
moving a borrowed generic resource parameter into the prefix was invalid under
the documented parameter contract. Typed errors retain their declared payload
field formatter, independently of ordinary union payload representation order.

## Links step 1b: merge with the trunk (2026-11-17)

Objects linked without LTO (per-unit O0 builds, cached `fa run` objects, the
JIT) are compiled by a target machine with LLVM's `FunctionSections` and
`DataSections` (`fa_use_unique_sections` of the shim), as clang's
`-ffunction-sections -fdata-sections`; the pass that named a section per
function and global in the IR is removed. Sections named in the IR left the
jump tables of every function in one shared `.rodata`: once any live
function's jump table was there, `--gc-sections` kept every function those
tables jump into. After the merge, the unused `json_value` of the
freestanding runtime was kept this way, with its `strtod`, and the split O0
freestanding imports fixtures no longer linked; the trunk's leak-checked
per-unit map packages failed the same way. Wasm and ThinLTO objects are
unchanged. The object-cache version is bumped.


### String landing with InlineArray at `caeec90c` (2026-11-17)

The interpreter uses one hidden-parameter order for both compile-time capacities
and key sets: owner parameters precede function parameters, and each retained
value has exactly one VM slot. Keep the ordered key-set path conversion beside
ordinary value conversion. Borrowed argument gathering and writeback use the
String redesign's checked place accessors, including Bytes slices. String
arguments remain immutable values, so indexing a String does not create a
mutable caller place. The typed compile-time JSON reader accepts the distinct
InlineArray schema and checks its capacity before converting the initialized
items through the existing array path. The writer also recognizes InlineArray
when selecting a union member.

Native aggregate helpers retain the caller-provided result ABI for String copies,
while literal sharing retains all String representation flags. Keep Bytes hashing
alongside the initialized-prefix array hash helper. Preserve frozen String method
specialization and the target machine's unique function/data sections together;
the object-cache version includes both String generation 6 and inline length 4.


A generic compile-time JSON reader substitutes its VM capacity value into the
InlineArray schema before conversion. Only dynamic schema paths are constructed;
static subtrees and lazy defaults remain shared constants. This preserves bound
checks through generic decoders of String or Bytes JSON inputs. CapacityError
retains the trunk's internal error ID 12; Utf8Error is appended at 13, with its
runtime constructor and explicit ID assertions updated together.


Borrowed compile-time key-set arguments retain a distinct checked field-path
step. Resolve it to ordinary field steps before gathering the argument and its
writeback, sharing the existing object copy-on-write preflight. A generic key
read's quiet analysis can have unknown type, so treating only String-typed
arguments as immutable does not cover it. The required differential corpus
caught writeback through an ordinary object index; the mixed capacity/key-set
fixture checks nested paths, UTF-16 lengths and hidden argument order on every
target without weakening that corpus.
## Links reference review fixes (2026-11-16)

Reference contracts name parameters of their own function, or module values;
parameters captured from an outer function cannot accidentally become the inner
function's parameter at the same ordinal. Validate reference defaults in the
callee against the same owner contract as given arguments. Flow origins, rather
than the last syntactic alias, determine every possible owner and all-path
freshness at joins and structured returns. Reject reference types before erasure
at every owned type-expression root. Async reference results fail at declaration.

As the lead decided, writes through `node: Node in self.nodes` are covered by
`mutates node.world` and by `mutates self.nodes[..].world`. Infer the narrow form;
callers apply the declared form. An escaping closure cannot retain a reference
into a local collection; MEM004 identifies the collection and suggests a data
snapshot or an owner that outlives the closure.

Objects use the direct-object JavaScript ABI through parameters and results.
Primitive and mixed-union places cache an accessor carrier in the container (or
its weak cache), with pool slot identity retained and retired on removal. Generic
functions receive a hidden representation flag for each type parameter, forwarded
through generic calls and imports; a mixed union needs a slot even when its
current value is an object. No call creates a new object wrapper. Ordinary storage
continues to follow its data's ownership rules.

The evaluator uses evaluated frame/slot/key paths with frame generations,
caller-lived argument/default storage and stable pool slots. Nonescaping captures
borrow those paths; escaping data captures keep snapshots. Native structured
results merge addresses rather than loaded values. No interpreter address or
internal carrier is a public constant. The link/relation initialization rules
remain as decided: link defaults are explicit; collection-maintained sides start
empty.

Native map policies use canonical stable type names in both whole-program and
split builds. Before lowering, retain each unit's map-use type templates and
complete generic application tuples in the shared type store. Resolve them by
type substitution, identifying binders by declaration and position, so imported
and forwarding calls restrict the concrete maps they actually use. Keep tuple
correlation and leave unused generic declarations and unrelated maps optimized.
Type-growing recursive substitutions widen only the affected key/value family;
cache fact reads and validation use the same family matching. Imported signatures
and helper caches retain exact type bindings; map conversions require matching
physical storage policies. Hash helpers use the same bound shape keys as copy
and drop helpers. Generic map deletion also runs through the evaluator's existing
mutating callback path, with separate key and value callback arguments.

A scratch type store receives global module identities as well as global type
identities. Promote the source module before merging a substituted generic
object back out of the scratch store; otherwise its application/name metadata
can index a nonexistent local module. This applies to call-layout substitution,
generic function-value instances and selected method argument lists.

Implicit generic-to-concrete function conversions bind the same erased
capabilities as explicit applications. JavaScript binds them once with the
function value, preserving the task-first async entry and generic owner
arguments; callbacks and monomorphic reference-function aliases therefore keep
their visible argument positions. Generic type applications are static prefixes
when selecting an associated function in JavaScript and compile-time lowering.
Native Sync values compare canonical exact types across local/global stores.

Full validation exposed interleaved hot-reload status formatting. Build the
status text before printing it, keeping each message contiguous when stderr
and application stdout are collected together; existing assertions stay intact.

A generic associated function value captures exactly its fixed owner's complete
argument prefix, including phantom types, value parameters and forwarded method
selections. Reuse positioned producer bindings for that prefix, anchored to the
function declaration; lambdas keep their enclosing context. Entry construction
validates the prefix, appends the function value's own arguments and rebases its
method selections before checking substituted constraints or creating an
instance. Imported type-function proxies read their generic lists from the same
published function metadata as native instances. Split cache generation
`reference-results-6` invalidates records with the earlier producer semantics.

The existing awaited-task starter regression waits for explicit completion
through cooperative yields. Elapsed sleeps cannot establish that a detached task
has resumed under load; all starter-order and live module-value assertions stay
unchanged.

## Links second reference review fixes (2026-11-16)

Lead decision: JavaScript primitive references use the pair (innermost container,
key). A reference parameter passes the two parts as two arguments; this extra
argument is exclusive to primitive reference parameters. A reference result
returns one part and leaves the other in a module-level temporary, read by the
caller immediately after the synchronous call. Async reference results remain
forbidden. Calls through a function value use the general pair convention for
its function type. A known function can return only the key when all paths
locate an element of its named owner, or only the container when its key is
static. Local references rewrite reads/writes to direct member accesses;
object references remain the objects. No reference cells, caches or generic
representation flags are part of this convention.

Implementation choices: evaluated value provenance is interned with flow state,
including projected closure origins and weak unknown-index updates. Call effects
use existential overlap; result/dependent-owner proofs require every reachable
origin. Formal effect roots remain distinct from normalized owner paths. The
JavaScript result's key is a live shared-runtime module binding, published after
callee cleanup and consumed immediately. Portable result-layout and generic
representation-sensitivity summaries are included in interfaces and hashes.
Only sensitive generic representations get emitted bodies; generic callbacks
select existing functions through static properties, without reference binding
wrappers. Numeric, async and reference entry names compose in one selection.
Map object replacement preserves existing identities wherever a caller may hold
a bare reference. The deterministic pairwise test keeps explicit diagnostic and
value oracles, plus fixed join/escape and locator regressions.

Primitive pool locators retain the existing slot array directly. Separate live
indices drive iteration, and a free list reuses dead slots; former references
are already statically invalid, so no runtime identity generation is required.
Native object-cache producer `reference-results-7` invalidates artifacts from
the earlier provenance/borrow-result lowering.

Second-round sibling audit: evaluated reference-result paths are published in
the module interface and included in its hash. Unknown callable results carry
a descendant bound, kept separately from a formal dependent parameter's root.
This preserves narrow formal effects while invalidating a returned nested slot
when its inner collection changes. Primitive local reseating uses scalar locals
and a selector, with a container/key alternative for member places; no box or
closure is allocated. Whole writes to optional storage replace its value, since
its previous payload may be absent.

Static result locators include literal nonnegative array indices and map keys,
not only field names. They are exported and hashed with their key representation;
a negative array index remains general because normalization depends on length.
The generated matrix includes nested arrays, string and Int64 map keys, negative
array indices and calls through function values using those functions.

Sequence-index provenance distinguishes negative and possibly negative indices
from raw numeric keys. Their normalized position may overlap a positive index;
map keys remain raw. Length-derived index facts are snapshots, so growing a
collection does not reinterpret a previously selected position. Formal index
parameters remain available when publishing declared effects. Value blocks
publish origins at `walk_block`, including blocks checked directly by branches.

Native object-cache producer `reference-results-8` invalidates objects emitted
before evaluated block/callable provenance correctly marked escaping closures.
Optional owned storage can be absent and is replaced; a selected bare-object
reference always writes in place, including a generic object body whose type
parameter itself conservatively admits `none` during type checking.

## Links reference landing: merge with the trunk (2026-11-17)

Reference owner paths also carry InlineArray borrows, including generic capacity
arguments. The evaluator uses those live paths instead of the older delayed
copy/writeback protocol; loop items keep their existing reference semantics.
Stored reference types use the common pre-erasure checker, including InlineArray
aliases and generic defaults. JavaScript keeps both reference entry selection
and resource destructor capabilities, with cleanup scopes local to each function.

Native map exclusions resolve complete concrete generic application tuples before
layout selection, then normalize each concrete key/item to the scalar or union
ABI shared by its views. Per-unit provisional generic patterns are replaced by
that complete result, keeping unused generics and unrelated maps optimized. Cache
lookups retain matching families and invalidation logging. Exact helper type
bindings, aggregate/async function entries and reference results remain combined;
the object-cache generation includes both branches and a landing suffix.

Aggregate construction snapshots captures and records owned-handle transfers,
without declaring that a local borrowed capture has left its lifetime boundary.
The eventual boundary checks evaluated origins after field replacements. A closure that owns
its captured handle reads that owned capture when called; the original local
remains consumed. *(Superseded, decided by Fable, 2026-12-02: an escaping
closure owns no unique value, `MEM003`; see task 44 below.)* Explicit generic applications produce function values, so they
do not use the synchronous reference-result container/key read protocol.


## Links landing with the String redesign (2026-11-17)

Portable reference result provenance retains a slice bit in addition to its
unknown index/key projection. Publish and hash it with the semantic interface;
whole slice writes stay REF016 through calls and aliases. Bytes is an owner
collection for dependent reference parameters/results, with Byte items represented
as Uint8Array/key locators in JavaScript. A read-only string unit or slice result
uses the general pair with a reserved null key, without a carrier allocation.

Native String, Bytes and array reference results receive trailing caller-owned
view-descriptor storage. Ordinary referent addresses are preserved; temporary
view descriptors are snapshotted before the callee returns. The same tail
parameter is forwarded by function-value thunks and error adapters and declared
by imported units. String units are inline descriptors copied into that caller
storage. Cache keys distinguish the convention. This avoids returning pointers
to dead callee allocas while keeping primitive/object reference results unchanged.

Compile-time references retain evaluated frame/owner paths, with the String
redesign's allocation preflights, Bytes slice edits and checked key-set paths.
Ordinary String arguments are immutable values; explicitly dependent String
arguments still retain their place. Borrowing a compile-time constant gives it
caller-lived temporary storage. JSON default closures capture their snapshot
slots by value, matching their nonescaping parser lifetime.

## Ownership enforcement: verdict on `feature/ownership` and language decisions (lead, 2026-11-17)

The enforcement of the ownership rules was given on 2026-11-16 as one all-or-nothing task. After 36 hours the branch `feature/ownership` held 118 commits, 367 files and 25,000 added lines, and nothing that could be reviewed or merged. It was stopped and reviewed as a design: [`reviews/ownership-enforcement-2026-11-17.md`](reviews/ownership-enforcement-2026-11-17.md). Decisions:

- **The branch is not merged and not finished.** Its core is right (a control-flow graph per body, a backward liveness that sets the `MOVE` flag the engines read), but it was added next to the mechanisms it should have replaced (four answers to "is this the last use?", two use-after-move passes), and half of its analyzer code is interprocedural machinery for closures, module owners and tasks. About a third is ported, by path, in the slices below; the rest is redone smaller. The branch is kept as the read-only reference `refs/archive/feature/ownership` until the closure and default slices have landed.
- **The design to build** (§4 of the review): one fact (`MOVE` on a read: this read transfers its place), computed in one place (after the walk, per body: the graph, one backward liveness over places, one forward may-be-moved pass) for **every type that owns storage** — the category only decides what a store that is not a move means (an ordinary value is copied, a structure needs `copy`: `MEM004`, a unique value is `MEM002`); one rule for everything that reads later (**borrowers**: an alias, a function value, a kept task, the module's end read their places wherever they are read and at the end of their own life); engines never decide a move themselves (the textual last-use tests of the analyzer and of the native backend are deleted); one switch (`Form`) says which forms are enforced, so that each form is turned on by one small branch.
- **The plan**: the 23 slices of §6 of the review, each a day at most, green on every target by itself; the first seven add no ownership error on existing code. Every enforcement slice lands negative `.fa` fixtures on every target, not only Rust unit tests. The interpreter keeps the place model of the trunk (`Value::Reference`); a loan model would be a separate proposal.
- **The migration of the branch is not landed.** Each slice migrates the fixtures its own form breaks. A `copy` of a part of a dying owner (`cursor = copy cursor.tail`) must never land: the field moves of slices D1 to D3 make it unnecessary.

Language decisions on the questions the work revealed (§9 of the review). No page changes yet: each rule enters the pages with the slice that implements it.

1. **A function takes ownership of a parameter through the effect `invalidates <parameter>`** (confirms the lead's decision of 2026-11-16). A function whose body stores a parameter has the effect, inferred like `mutates`, shown in its signature and carried by function types; its absence promises a borrow. At the call, the argument is a store: moved at its last use, a temporary is moved, otherwise `MEM004` whose fix is `copy` at the call. `Task` parameters stop being a special case, and a function may close or keep a resource it receives. Slice B3 waits for this rule's implementation.
2. **A detached started call on a worker or a pool queues the call and releases the handle at once.** The queue belongs to the worker; stopping it (explicitly or at the end of its owner's scope) runs or cancels what is queued, as the page says for `stop`. The handle is not moved.
3. **The stores of one literal or one argument list take effect when the whole construction has been evaluated.** `{ items, count = items.length }` is valid whatever the order of the fields; two sibling stores of the same source still conflict (`[items, items]`). Evaluation stays left to right.
4. **A function value keeps what it reads in use for as long as the value is live**, not only where it is called. "A function that reads `items` keeps `items` in use until the function's last use." It is less precise for a function value kept and never called again, and it removes the interprocedural analysis; the diagnostic names the function.
5. **A pattern is a store of each part it binds**: destructuring an owned value at its last use moves the bound parts; binding a structure part of an owner that is still read needs `copy` or a `use` binding.
6. **Item types stay invariant** (confirms the decision of 2026-11-16; the read-only "collection of supersets" view is given up on purpose: it can't be free natively). When a collection is passed to a parameter of a wider item type and the callee is in the program, the fix offered is the generic signature (`<Item: Human>(items: Array<Item>)`), not `copy` at the call.
7. **Reading a compile-time constant yields a fresh value**: it moves into its destination and never needs `copy`; an engine may share static storage for an immutable destination.
8. **Key collisions after a converting `copy` of a `Set` or a `Map`** give what building the collection from the converted entries in order gives (a `Set` keeps the first item, a `Map` the last value), as `from` does.

Also decided: a store that already has a type error gets no ownership diagnostic (no cascade), and one mistake is reported under one code.

**Known defect of the trunk found by the review** (to-do, ownership section): the textual last-use rule moves a module-level array that a function kept in an array still reads; the program `reviews/repros/ownership-enforcement/g2.fa` prints `4 4` on Bun instead of `3 4`. Slice A2 fixes it.

## Tooling audit: decisions (lead, 2026-11-17)

From the audit [`reviews/tooling-2026-11-17.md`](reviews/tooling-2026-11-17.md):

- **A Git tag whose `package.fa` version doesn't match its name (`DEP003`) is skipped with a warning** when versions are resolved; it is an error only when that exact version is requested. One bad tag of a library must not block every consumer's `fa update`.
- **A distribution of Fa always ships `fa-native` next to `fa`.** A target that a package declares is never skipped silently: without `fa-native`, `fa build` builds the other targets, reports the native ones as failed (`CLI009`) and exits with 1, as today.
- **Dependency cycles between packages are refused**, with a diagnostic that names the cycle. Files of one package may refer to each other freely; packages form an acyclic graph (they are compiled, cached and published as units).

## check-speed (2026-11-17)

The checker audit uses the existing seeded compiler generator and a TypeScript
renderer of its restricted fixture grammar, preserving constants, function bodies
and module edges. Main paired inputs have no target-dependent branches: Fa and
TypeScript each check one program. Compile-time statics become ordinary TS
constants; TS does not check Fa's ownership, thrown-error sets or integer bounds.
The old unrelated TypeScript 6 API fixture is not a checker-speed baseline.

Bun's built-in checker reports TypeScript semantics through
`process.versions.typescript`; the audit requires this to match the repository's
pinned native TypeScript version and validates generated inputs with that native
compiler independently. Installing the TypeScript 6 API does not select Bun's
checker. Every measured run starts a fresh process with a warm filesystem cache.

The lead clarified that the <=1.20 goal concerns **wall time at default
parallelism**, both tools on CPUs 0–4 on the shared machine. CPU 5/one worker is
the CPU-cost reference. At least eleven interleaved Fa/Bun/identical-Fa rounds
retain both ratio of medians and paired median/quartiles. The existing ±0.05
threshold/control rule applies to the metric being judged: near the threshold,
both control estimators must differ from one by strictly less than 3%; straddling
estimators are unresolved. Profiles use CPUs 0–4. Callgrind exclusive instruction
categories supplement existing broad wall-phase timings; they are not converted
into fictional per-phase milliseconds. No checker optimization is part of this
audit. See `benchmarks/compiler/README.md` for the reproducible command.

The resource collector measures RSS in GNU time's post-exec child: Linux wait4
otherwise retains the Python launcher's earlier high-water mark for small tools.
CPU keeps microsecond wait4 precision for the whole waited command, including the
identical small GNU-time launcher on both sides. The first reference timing
series is retained, with separate eleven-round RSS supplements for its affected
small rows. Every completed new round is checkpointed and resume keeps it.

Optimized Rust Walker symbols omit their source module. The phase attribution
therefore records a method-to-phase registry from the formatted source impls,
with source hashes; allocator accounting and shared syntax decoding stay separate.
Exclusive categories partition user-space instructions; inclusive caller costs
are retained separately. Kernel time and scheduler waiting are not converted into
instruction-based phase milliseconds.

Validation without LLVM exposed missing compile_file/run unavailable-result APIs.
Their non-LLVM stubs now match the other compile APIs and have direct tests, so
runtime-guarded native fixtures still compile. The checker implementation and the
measured release binary are unchanged.

The lead's overload rule is explicit: finish matched-input correctness,
instruction profiling and memory first; timing requires one-minute load <6.
Each completed timing round is retained if a load spike stops the run. An explicit
--allow-busy produces one provisional series with observed load beside the
figures, without a 20% acceptance claim. The lead reruns it in a quiet window.


## Diagnostics audit: style rules and decisions (lead, 2026-11-17)

From the audit [`reviews/diagnostics-2026-11-17.md`](reviews/diagnostics-2026-11-17.md). **The seven rules of its §5 are the style of every diagnostic**: the shape "what is wrong: how to fix it" (lowercase, contractions, an exact fix written "write `…`" and exported as a machine-applicable fix); the user's own names and types; the documentation's vocabulary (value, reference, element, field, member, method, error, optional; never place, temporary, sink, facts, consumed, "the analyzer"); every other place as a note with its location, never "(line N)" in the text; one error per mistake (sorted by position, no cascade, no warning that depends on a failed check); "Fa has no `X`: write `Y`" for a construct of another language, "not implemented yet" only for documented Fa and with the workaround; one printed code scheme with every code documented.

- **An unused `catch` binding doesn't warn.** A `catch` names its error by syntax (`E-ERR-9`), and a `catch` that gives a fallback (`catch error => 0`) is the common, documented form: `W-DECL-2` is not reported for it.
- Open: which code scheme is printed (the area codes such as `MEM004`, or the `E-…`/`W-…` names); the other becomes an alias.

## Set standard hashing and equality (2026-11-17)

`Set.from` and `GrowingSet.from` now use the common `[source, capacity]` constructor ABI. The removed `key` option emits `FN023` with a `Map` suggestion. No stored-key provenance or special sharing flag exists in the current analyzer; the obsolete callback slot and its type checks are removed. This ports only the Set slices from the ownership WIP, without changing ownership operations.

The JavaScript runtime's `FaSet` stores the complete item as its hash-table key. Set operations probe the other set directly, since both sides use standard equality. Existing source/capacity evaluation and exceptional cleanup are preserved. The compile-time interpreter distinguishes ordinary IEEE equality from structural SameValueZero key equality, so NaN-containing items deduplicate, can be found and can be removed consistently with both backends; arrays retain IEEE membership. Map key lookup/insertion uses that same key equality when maps occur inside set items.

The combined async/generic Set regression exposed a pre-existing JavaScript function-value ABI gap: an explicit application used as a value was mistaken for a call by the async instance planner. Such applications now request both function entries and bind their hidden arguments through the async-value descriptor, keeping the task argument first. The original compiler reproduces the failure. This changes only entry planning/binding, not capture ownership or function lifetime.

A rejected `key` option does not contextualize or check its callback: no valid callback signature exists. This avoids an unrelated FN061 annotation suggestion on the old untyped callback syntax; the single FN023 instead directs the user to Map. Other unknown options retain their normal expression checking.

The wasm regression also exposed the same classification error in the analyzer: after checking a generic application it recorded a blocking call of the underlying function. Generic applications now skip the runtime-call hook, while ordinary invocations still contribute their async/blocking summaries. A wasm-targeted negative fixture accepts creating/awaiting the function value and still rejects a real blocking invocation (CONC010).

## Analyzer pending cases, first lot (2026-11-17)

Values and control-flow brief, branch `analyzer/pending-a`.

- **Syntax rules come from the parser with their code.** `E-WHEN-4` (a guard, skipped up to `=>`), `E-WHEN-7` (`when` without subject), `E-CMP-10` (`as` after `is`, the binding skipped), `E-OPT-5` (`?[`, `?(` written together) and `E-STR-6` (the `{` of the first interpolation never closed, instead of "string never closed") are parser diagnostics, like `E-WHEN-6` and `E-STR-5`.
- **E-ERR-5 is retired.** Each context it named has a specific code that is emitted and tested: `REA004` (`watch`), `REA002` (`derived`), `CONC016` (a detached task). A lambda given to a parameter only called during the call passes its errors to the call (functions/defining-functions); stored in a function type without `throws`, it is a type mismatch (`E-TYPE-1`).
- **CL031 and CL032 are aliases** of `E-DECL-3` (a set element or a map key is read-only: a case of writing a read-only place) and `E-LOOP-3` (an index binding on a collection without positions): the types brief and the values brief named the same conditions.
- **W-ERR-4** replaces `W-CMP-1` for an `is Error` that is always true; never true stays `E-CMP-7`.
- **W-BOOL-1 on `assert`** only when the facts make the condition always false and it is not a literal: `assert false` is a deliberate stop, and an assertion always true is what a test checks.
- **A repeated integer literal pattern is W-WHEN-1** whatever the facts (the other integers are still judged by the values left).
- **An invalid `break`/`continue`** (`E-LOOP-12`, `E-LOOP-13`) has a recovering type, not `Never`: the code after it is not also reported unreachable.
- **Assigning a parameter** (`EFF006`, `E-DECL-13`) marks the function's effects as not covered: its `mutates` is not also reported unused (`EFF011`).
- **E-OBJ-14**: a function body block whose statements are all assignments to undeclared names (`{ x = v, y = 0 }`, read as `x = v, y = 0`) is reported once on the block, and the block is not checked further.
- **E-CMP-5 in `when`**: a range value used as a pattern, as for `is`. **TY057 (E-CMP-9) after `is`**: an unqualified member, as in `when`.

### Review fixes (2026-11-17, decided by the lead)

- **Nested literal lengths**: the length of a nested literal is known at every depth (`[[1, 2], [3, 4]]` has 2 items of 2 items each) as long as the value keeps its literal type; `let [[a, b], [c, d]] = m` needs no `try` (values/numbers rule 3). Not implemented yet: T-DST-13 is pending.
- **W-LEX-1 is retired**: the blank line is the documented way to write a comment that is not documentation.
- **Tuple bindings of `when` arms**: the analyzer accepts and checks them; the printing cases stay pending until every engine lowers them (no skip list for it).
- **E-OBJ-14** is reported alone only where the block can't be meant as a block: the comma form, or a function whose return type is an object type (named in the fix). A block assigning undeclared names otherwise keeps `E-DECL-1` on each name, with the object hint in its message. The field values are always checked.
- **An invalid `break`/`continue`** ends its path, vacuously (`FlowState::impossible`): the narrowing after it holds, and the code after it is not reported unreachable.

## JavaScript follow-ups (2026-11-17)

`Pointer.allocate` and `Pointer#free` use the same analyzer target check as C calls, report FFI008 on Node/web, and mark the analysis target-dependent so conditional compilation and interface caching retain the restriction.

Successful JavaScript String JSON parsing stays on the engine parser. On rejection, an iterative error-only scanner follows the native parser's grammar, wording and error precedence; no engine wording or offset enters JsonError. Successful Bytes parsing still decodes individual string tokens; only its error path may decode the whole document, first diagnosing invalid UTF-8. The scanner does not construct values or apply schemas. Shared runtime helper extraction keeps it absent from programs without JSON parsing.

Dense numeric `when` decisions use the existing switch emitter from sixteen arms when their signed-32-bit constants fill at least half the span and no arm contains a loop break. Smaller, sparse, BigInt and nonnumeric matches keep their current lowering. Five fresh-process samples per variant on CPU 5: the 16-arm chain/switch medians are 149.514/121.959 ms on Bun 1.4.4 (-18.4%) and 127.113/109.362 ms on Node v26.13.1 (-14.0%), for ten million randomized dispatches. Peak RSS is essentially unchanged (24,320/23,808 KiB Bun; 55,508/55,380 KiB Node). Sources, exact checksums and samples are in benchmarks/js-followups; the experiment also preserves the separate 64-bit RNG study requested for a later representation project.

A checked destructuring pattern, codeUnitAt argument list, or when decision list missing its required analysis data is an internal compiler fault, not an unsupported language feature. These three defensive paths now emit an internal JavaScript compiler diagnostic under AN001 without panicking. Other refusal sites retain their existing meaning until individually audited.

### Generic async method follow-up (2026-11-17)

Preserve conditional blocking requirements as (generic owner declaration, parameter position, method name), recording only invoked methods. Generic applications are vertices in the existing async-effect fixpoint; selected written methods contribute their synchronous target requirements, forwarding unresolved parameter requirements and walking selected generic-owner dependencies iteratively with visited selections. Ordinary nongeneric calls retain their existing path. Conditional requirements participate in interface merging and hashing, including retarget/incremental reuse. Generic argument normalization is shared by the checker and JavaScript dictionary emission.

On a target with no synchronous method entry, its dictionary holds a per-value unreachable blocking stub plus the real async entry. The checker reports CONC010 at a forbidden blocking application, so the stub is never the language's target-refusal mechanism. This prevents both task/receiver argument shifts and imports of absent $sync exports; stubs must not share mutable $async properties.

Recursive generic calls inside a definition retain the existing current-instance type: explicit self type arguments remain GN007. Their lowered calls record an identity application of the rigid binders for erased dictionaries; publishing a generic recursive signature would incorrectly change this language rule.

### Compile-time composite tables (2026-11-17)

JavaScript constants share the runtime literal class selection: primitive Set/Map keys use engine tables, composite keys use FaSet/FaHashMap. Choose by the checked key type, including empty tables and nested constants, rather than refusing nonprimitive interpreter values. Preserve duplicate replacement and structural equality through the existing constructors.

### Direct pool-reference removal (2026-11-17)

JavaScript value-pool delete/take obtains its slot through the common reference-pair lowering, including direct builtin and user-function results. Evaluate the receiver before any emitted argument statements, and never recover a slot by value equality: equal live elements remain distinct. The same path keeps named references and columnar slots.

### Defensive JavaScript lowering contracts (2026-11-17)

Thirty-nine additional audited fallbacks report an internal compiler diagnostic under AN001: missing mandatory analysis data, checked call arity or numeric-dispatch inconsistencies, invalid range/destructuring/when shapes, static reference layouts containing dynamic bindings, and blocking socket calls that bypassed CONC010. Reachable optional/numeric-generic/JSON/builtin-value and unresolved metadata families retain ordinary refusal diagnostics until fixed. Internal diagnostics remain recoverable and do not panic on user input.

The general function-declaration fallback remains a feature refusal: the checker also accepts indexing an ordinary array of callables, which is neither a name alias nor a composed-chain slice. The specification requires a compile-time-known function, and static callable containers are separately rejected by the frontend. Resolve this unchecked boundary before calling its generator fallback unreachable.

### JavaScript optional-chain continuations (2026-11-17)

Retain checked receiver types per optional-chain member and the exact result before a call adds absence. A present result can itself be nullable; reconstructing it by removing None loses that distinction. JavaScript lowers the whole chain continuation under its guard, including lifted argument statements, builtin helpers, local/imported methods and awaited calls. Scoped evaluated receiver/callee bindings preserve single evaluation and the existing reference-call ABI; no runtime wrapper or closure is introduced. Async capability lookup uses the present callable signature and selected optional constraint method, preserving CONC010 on a forbidden blocking call.

Optional member resolution shares the ordinary resolver, including written field origins and generic owner instantiations. Inference passes a written origin through an optional parameter. The generator records present receiver/callee overlays only while lowering that invocation, then restores the outer context. Builtin fields and methods use the same present-member path; the former partial local-method guard and raw optional-member emitter were removed.

## JavaScript follow-up review fixes (2026-11-17)

Optional chaining adds absence to the operation it guards. In particular,
`start receiver?.method()` gives `Task<Result>?`, not `Task<Result?>`: no task is
created on the absent path. The concurrency page did not explicitly settle that
combination; the lead authorized this reading in the review-fix assignment.
Direct `await receiver?.method()` gives `Result?`. Started arguments, defaults
and detachment stay inside the guard. The analyzer's present-result table keeps
chain-added absence separate from an optional declared result, including a
returned optional function pointer; ordinary continuation never strips the latter.

The JSON diagnostic contract is native's grammar and error precedence, shared by
an annotated String/Bytes fixture used by ordinary and generated tests. The
interpreter reads containers iteratively, matching native's 1000-container bound
without depending on the Rust call stack. No host-specific line/column/byte text
is added to syntax errors; invalid UTF-8 has the native message. JavaScript keeps
engine parsing for short successful String input. A potentially over-deep valid
document needs at least 2002 code units, so only inputs at least that long need
the iterative Fa check before engine parsing. Bytes check their existing explicit
container stack. Syntax failures continue to use the native-compatible scan.

Invalid-escape diagnostics retain a complete scalar or lone UTF-16 unit, rather
than a UTF-8 byte or half of an astral scalar. Malformed interpreter String
input uses byte-position markers, restored in values and error text, without
rewriting invalid escapes into valid ones. JSON-quoted diagnostic fixtures make
lone-unit preservation observable through static and runtime calls.

Native optional imported/constraint calls use the analyzed present receiver;
worker calls reuse the value retained by the guard. Native capture discovery
visits a named argument's value and excludes its navigation-only parameter label.

The full JSON corpus exposed wasm O0 exhausting its host call stack inside the
recursive C reader before reaching the valid 1000-container boundary. Native
container parsing now uses explicit frames, with the same token reader,
arena-backed values, error precedence and depth limit. A sanitizer regression
checks the complete 1000-container tree and releases on deep malformed inputs.

### JavaScript JSON depth check after the engine parse (2026-11-17, second review)

The pre-parse scan of every String input of 2002 code units or more made `Json.parse`
2–5 times slower on JavaScript (7.55 MB: 691 ms instead of 307 ms on Bun). The depth
limit is now checked on the parsed value by an iterative container walk
(`faJsonTooDeep`), and the Fa scanner runs only on the error path, where it names the
error with the native wording; outcomes are unchanged.

## Native completeness (2026-11-17)

Enumeration integer conversions preserve the backend's declaration-index ABI.
Unpinned members widen their unsigned index; pinned members read a private
constant table built from nominal payload literals, in the destination integer
representation. Every unit can construct that table from shared type metadata,
without an exported runtime table or a second enum representation. Names,
matching, parsing and iteration continue to use declaration indices.

Range field writes retain the packed range ABI. Assignment resolves the owning
place once, then updates the bound and its presence flag together; clearing a
bound stores zero so range keys keep canonical hashes. Equality compares all
flags and only the present bounds. No heap storage or new runtime helper is
needed for ranges, including generic, async and per-unit compilation.

Rest patterns use the analyzer's rest type for object projection and the existing
owned range-slice lowering for arrays. Loop rests own their projected values;
ordinary loop bindings still designate their original fields. Destructured
function parameters bind the same PatternInfo after receiving each argument,
before later defaults or the body read its names. This also fixes the previously
masked uninitialized bindings in tuples-ranges-patterns.fa.

Destructuring defaults join in the bound symbol's representation (or the nested
pattern's nonoptional source type), rather than PatternElement.ty, which describes
the optional field as read. Keep the existing lazy branch and ordinary ownership
helpers on each arm, including nullable collection/union storage and errors.

JavaScript module generation enumerates rest symbols along with a pattern's
ordinary/nested symbols. The same enumeration declares module values and exports
initializers, so the program's analyzed init order can import every rest binding.

The InlineArray conformance matrix accepts the exact documented nonfatal long-turn
warning only in dev/O0 builds. Its old empty-stderr oracle was incorrect: wasm
JIT latency and host scheduling can exceed the 50 ms threshold without changing
any Fa result. Exit status, all stdout lines, leaks and every other diagnostic
remain strict, as do O3 diagnostics; a negative oracle test guards those cases.
The dedicated async-long-turn runtime regression still requires the warning.

Loop rest projections belong to the iteration's cleanup scope. Take the existing
mark before binding the pattern in array and pool/columnar loops; keep iterable
temporaries in their surrounding scope and retain the existing copy-slot cleanup.
This covers fallthrough, continue and break without changing ownership rules,
copy/drop helpers or collection layout/optimization decisions. The owned-array
field regression exposed five leaked blocks before this integration fix.


## Native completeness: nullable lookup references (2026-11-17)

Collection lookup references share the existing nullable address ABI of user
reference results. Reseating to `none` writes a null address into the reference
holder; it creates neither an optional value slot nor an owned temporary. Strip
parentheses and `try` before recognizing every built-in reference producer.
Capture discovery traverses named call argument values only: a key resolves to
the callee parameter and is metadata, not a captured variable.


## Native completeness: common union fields (2026-11-17)

Select the actual anonymous-union payload layout by its tag before projecting a
common field. Equal field layouts merge addresses, preserving borrowed reads and
writable aliases; heterogeneous fields merge an owned value of the complete
joined field type before ordinary narrowing. Runtime alternative tags use the
concrete type in the shared store, so local analyzed types, generic substitutions
and separately compiled consumers agree. This retains written type origins.


## Native completeness: optional array lookups (2026-11-17)

Flatten lookup optionality at the representation boundary. Already optional items
keep their representation, and None-only items have no value to load. Array and
GrowingArray share the get lowering while retaining their own addressing;
collection-reference reads use the same optional representation rule. Receiver
and index evaluation still occur for None-only lookups.

## Native completeness: module reference initialization (2026-11-17)

Module references participate in the existing value initialization graph, with
keys and initializer dependencies published in interfaces. Both backends emit
ordinary initializer functions for them; native per-unit builds do so as well.
The designation borrows its owner and contributes no second owned value.
Native functions determine a shared reference's slot representation and nullable
address convention from its declaration before initializers are lowered. An
optional stored item keeps its own representation. Nullable-reference metadata
is per file, just like the address holders; equal SymbolIds in separate files
must not share that state.

## Native completeness: optional-valued reference reads (2026-11-17)

An optional Use/MutableUse can begin at an ordinary optional-valued slot, then
receive an absent lookup by reseating or aliasing. Read it through the existing
flattened optional loader regardless of its first designation. The loader accepts
both nullable addresses to scalar items and addresses to stored optionals; no
reference cell or copied referent is needed.

JavaScript scalar reference metadata also derives optionality from the declared
type, so a present first designation cannot disable nullable container access
after reseating. Immutable aliases inherit the same locator convention.

## Native completeness: directory-entry exclusions (2026-11-17)

The common anonymous-union field lowering also handles directory entries with
different literal names and paths. The existing multi-file @readDirectory case
passes native, wasm and freestanding with its unchanged output oracle. Remove
its native annotation and wasm/freestanding ratchets; no separate directory
lowering or target-specific implementation is needed.

## Native completeness review: enumeration to a narrower integer (2026-11-17)

`UInt8(status)` with a member pinned to `70000` was accepted and truncated natively (112) while
Bun printed 70000. The conversion of an enumeration to an integer type now exists only when the type
holds the value of every member the source type may hold (its pinned values, else its declaration
indices), exactly like the conversion of a `Fields` value (`E-NUM-16`, "convert to a wider integer
type"). Refusing rather than checking with `ArithmeticError`: the page groups enumerations with
fields, whose conversion is refused, and an enumeration's value set is known statically, so a
check could only fail on a type the programmer chose too small. A narrowed member type (`Status.active`)
needs room for its own values only. Every engine agrees because the program is refused.

## Ownership: second verdict on `feature/ownership`, and the plan in small tasks (lead, 2026-11-25)

A second, independent reading of `refs/archive/feature/ownership` (Claude Fable 5.2, formed from the
code and the pages before the review of 2026-11-17 was opened) is
[`reviews/ownership-branch-verdict-2026-11-25.md`](reviews/ownership-branch-verdict-2026-11-25.md).
Its verdict is adopted: **keep parts, leave the branch.** About 1,200 lines of code and 1,000 lines of
tests are ported by path (the event graph of `check/moves/graph.rs` reduced to one backward pass, the
category query of `types/ownership.rs`, the `MEM004` report with its machine-applicable `copy` fix,
the `Fix`/`TextEdit` plumbing, `MEM005`); the provenance machine for closures and callables, the
loan-based rewrite of the compile-time interpreter and the converting copies are left. Measured on
the branch: `fa check` twice slower on plain code and cubic on a chain of calls (19.6 s against
0.29 s for 400 functions), and one aliasing program accepted (`let (items, count) = pair`).

The plan of that report (§5, twelve tasks of one to two hours, `main` better after each) **replaces
the 23 slices** of the review of 2026-11-17; the language decisions of 2026-11-17 (Q1 to Q8) stand,
with these precisions and changes:

1. **A value read by code that runs later is in use until the end of its scope** (an escaping
   function or lambda, a local function read as a value, a started block, a `watch` body, a function
   that reads a module-level binding): no read of it is a move. This is the conservative form of
   decision 4 of 2026-11-17 ("a function value keeps what it reads in use while it is live"); every
   program it accepts stays accepted under the precise form, which is decided later with the counts
   of the fixture migration. It closes the trunk's wrong moves (`g2.fa` and three siblings) without
   any code of the branch.
2. **Decision 3 covers sibling reads only**: the stores of one literal or argument list take effect
   together, but a sibling that writes or invalidates the source is a later use
   (`{ kept = items, last = items.pop() }` keeps three items in `kept`, as today).
3. **`copy` is not a conversion operator.** Storing a structure into a type whose items are laid out
   differently stays `CV005`, as on the trunk; no converting copier is written for any engine, and
   decision 8 of 2026-11-17 (key collisions after a converting copy) has no object.
4. **Explicit copies land in two stages that follow what the liveness knows** (stores of a whole
   binding, then stores of a path once path liveness and field moves exist), and inside a stage by
   severity: `MEM004` first as a hint, the fixtures migrated with the fix while everything stays
   green, then the hint becomes an error. The eleven-form switch of the earlier plan is dropped.
5. **The trunk's forward state for consumed unique values stays**; the single use-after-move pass of
   the earlier plan (slice A4) is dropped: a structure moves only at a proven last use, so it is
   never used after a move by construction.
6. **Other projects found on the branch are not part of this plan** and wait under their own names:
   shared immutable function environments (a performance task, with a benchmark), sort staging,
   the retention summary, default arguments that borrow, loans in the interpreter. "An error never
   rolls back completed effects" stays the recorded rule; its implementation is a task of its own
   that starts with fixtures showing today's behaviour on every engine.
7. **Every task that touches `check/moves*` has a check-time gate**: the checker benchmark within
   3%, and `fa check` linear on the chain input of the report's appendix.

## Moves: values read by code that runs later (lead, 2026-11-25)

A binding read by code that runs later is in use until the end of its scope: no read of it gets `MOVE`, so a later store is the copy it is on every engine (before, the JavaScript targets shared one array between two owners: `reviews/repros/ownership-enforcement/g2.fa` printed `4 4`). "Code that runs later" is an escaping closure, a local function used as a value, a started block or started call, a `watch` body (and a `derived` value, which re-runs the same way), and, for a module-level binding, any function body that reads it (module-level values are not captures: a use at a deeper function depth than a declaration outside every function pins it). A callback that does not escape and a direct call of a local function keep their moves (`c5.fa` still moves). This is the conservative form of "a function value keeps what it reads in use while it is live"; the liveness graph of function values is the next slice.

Implementation (moves-pin-later-readers): one set, `Walker::read_later` (the former `pinned_captures`), fed by `note_read_later` where a closure escapes (`snapshot_closure`, which covers escaping lambdas, detached starts, `WorkerPool#submit` and reactive bodies), where a `start do` block or a reactive closure finishes, and by `note_use` for module-level bindings; a started call doesn't mark its callee as called by name, so a local function started by name pins its captures like a function value; a kept started call pins the roots of the places it borrows (`start_task_borrows`: its arguments, receiver and field paths), which it reads when it runs (a detached one copies them at the start). `finish_moves` reads the set; no engine changes.

## Absent reference writes (2026-11-25)

The rule is the lead's (2026-11-25): a reference bound from a lookup that may find nothing, or moved with `reuse x = none`, may designate nothing, and every write through it is refused (`REF022`) until a narrowing proves it present; reading stays allowed (it reads as `none`); no engine checks at run time. Implementation choices, decided by the engineer:

- **A fact of the origins, carried into the reference state.** `ValueOrigins::absent` and `RefState::absent` hold the lookup (or the `none`) that may have found nothing, like `readonly`: a join keeps it when either side has it, so loops reach their fixpoint with the rest of the reference state. The reference-returning built-ins say it in their existing table (`get`, `find`: may find nothing; `getOrInsert`, `add`: always a place).
- **A function's optional reference result counts as maybe absent.** Its signature doesn't tell `(T in p)?` from a reference to an optional-valued place (`T??` is `T?`), so a call whose reference result type has `none` may designate nothing. Conservative (sound): a function returning a reference to an existing optional-valued place must be narrowed before a write. Inferring "always a place" like freshness is a follow-up if it matters.
- **The proof is the optional narrowing of the reference itself**: the reference may designate nothing while its current (narrowed) type still has `none`. No second narrowing mechanism. A write accepted under a proof clears `absent` for the rest of the path, so `slot = none` then `slot = 8` inside `if slot is not none` stays valid (the place exists).
- **One diagnostic per write.** The check is asked where a write is decided: `assignment_place` (assignment and compound assignment; the target is then checked quietly, so the optional type of the reference doesn't repeat it as `E-OPT-1`), `write_effect` (`.=`), and `check_mutable_argument` (every receiver or argument a call mutates or invalidates; skipped when the argument's type already refused it). A method call on the reference (`row.push(1)` without a test) is refused by the type checker first (`E-OPT-1`, "use `?.push`, or check it first"): the receiver is optional, so the call never reaches the effect check; `row?.push(1)` is accepted and correct. A `mutable use` bound to a sub-place (`point.x`) is likewise refused by `E-OPT-1`.
- **`reuse x = none` keeps the owner place** in the reference state (it designates no element of the same owner): the write is `REF022`, no longer a misleading `REF015` (the state had no place, so the alias looked read-only).

## absent-reference-argument (2026-12-10)

A lookup that may find nothing, given itself as a mutated argument (`replace(counts, counts.get(5), 7)`, the `start` of such a call too), is `REF022` at the argument, as the same lookup bound by `use` first is. `report_absent_designation` asked only the reference a write starts from (`written_reference`, a name), so an argument that is a call escaped it. When the written place starts from no reference, it now reads the `absent` of the argument's evaluated origins (set by the reference-returning built-ins and by a call of a function whose reference result is optional), the fact the analyzer already computes; the message says to bind the lookup and test it. The fallback serves every caller of the check, so the lookup written itself with `.=` (`points.get(3) .= { y = 5 }`, accepted before, a `TypeError` on Bun) is `REF022` too; `points.get(3).x = 4`, already `E-OPT-1`, gets a second diagnostic (`REF022`) at the target. The callee's parameter stays a place: nothing is refused inside it. Reading through a non-`mutates` parameter stays allowed.

## Union float keys (2026-11-25)

The LLVM comparison of two values of unions exists in two modes, `fa.equal_box` (`==`, IEEE) and `fa.key_equal_box` (`Set` items and `Map` keys, floats with SameValueZero), both defined by `define_equal_box_with(same_value_zero)`: the mode is the frame's `same_value_zero` flag, which the float comparison and the nested structural comparisons already read, so a float at any depth under a union key gets key equality. `unions_equal` picks the function from the current frame. A separate symbol per mode, rather than a third mode argument, keeps the mode a compile-time fact as for the other comparison functions; the per-unit entry object switches over both (`EQUAL_BOX_FUNCTIONS`). The same-box shortcut exists only under key equality (a `NaN` in one box is not `==` to itself); a null box is equal only to another null box in both modes. Hashing needs no change: a union hashes its member id only, and floats hash `NaN` canonically and `-0.0` as `0.0`.

The cached objects of a split build are keyed by `VERSION` in `packages/codegen-llvm/src/units.rs` (with the runtime's IR, the target, the options, the sources and the facts a unit consulted): this change adds the per-unit symbol `fa.key_equal_box.<unit>` and changes what every union key comparison calls, so it bumps `VERSION` (`union-key-equality-1`); without the bump, an object cached by an earlier compiler was reused (old results, or a link failure on the missing symbol). The rule: every change to the code generated for a unit, or to the symbols units and the entry object expect from each other, bumps `VERSION`.

**Patterns and NaN (decided by the lead, 2026-11-25).** A literal or static pattern of `when` and `is` compares like `==` (IEEE for floats), so a NaN never matches a pattern on any engine. Every engine conforms since the nan-pattern task (2026-12-03, below); the review's program is part of `packages/cli/tests/programs/static-patterns.fa`.

## Patterns compare like `==` (nan-pattern, 2026-12-03)

A `static` pattern (`notANumber =>`) is a type pattern whose type is the literal type of the value; the engines tested that type as a type: compile time and JavaScript matched every value of the base type (every `Float`, every `String`), native compared it with `==` outside a union, never inside one, and matched every present value of an optional. A literal pattern took its value from the syntax, so a `0.1` pattern on a `Float32` kept the unrounded `Float` value that `==` rounds. One function, `lower::when::type_literal`, gives the literal of a literal type (an integer singleton, a float rounded to its width, a string, a boolean), and it is read in two places: the shared decision list (`decision_list` takes the type store) turns every pattern whose checked type is a literal type into `Test::Equals`, literals and statics alike, which every engine lowers with its `==`; and each engine's type test starts with it, for `is` and for a union type with literal items (`type FloatPattern = notANumber | half`, tested item by item). Native `is` on a union value tests literal alternatives one by one too: the type of `5 | 7` is a range. Native's `Equals` test made two mistakes `==` doesn't: an integer literal compared with a union value was a float constant (it is an `Integer`, as for `==`), and the box made to compare a constant with a union was dropped at the end of the scope, where its allocation did not dominate (an LLVM verifier error for `true =>` on an `Integer | String | Boolean`): its temporaries now end with the test. JavaScript compares an integer with a union of `Number` and `BigInt` integers (`Integer | Int64`) against both constants, the subject evaluated once (`twice`); such a `when` gets no `switch`. The checker's coverage follows the same rule: a `NaN` literal type covers no value (`note_covered`), so `half => …` and `notANumber => …` over `notANumber | half` miss `NaN` (`E-WHEN-1`), and their `else` is not reported as unreachable; before, the last arm ran without a test.

## Module-level references (lead, 2026-11-25)

A module-level reference that can be invalidated is read only by the top-level code of the file that declares it: its statements, in the flow the checker follows, and the non-escaping lambdas they call. No function or method (hoisted, exported, stored, started, called from other files), `watch`, `derived`, test, started block or escaping lambda reads it. *Can be invalidated* is a property of the declaration: a `mutable use`, or a place below a value that is not a `let` through an owning edge. A reference into a `let` value, or an alias of a field path crossing no owning edge, is read freely. Rejected: treating a function as capturing the module-level references it reads and checking them at each call, the rule of local functions; at module level that is a whole-program analysis whose every gap is an unsound acceptance, for the sole benefit of not writing a parameter. The strict rule is one static test, obviously sound, and can be relaxed later without breaking a program. The fix a programmer applies: a reference parameter (`first: Integer in numbers`) or a `use` inside the function.

Implementation (module-references task, 2026-11-25): `REF023` for a `use`, the `REF011` wording adapted ("which other code can move before `read` runs") for a `mutable use`, once per reader and reference at the first read. The test is static (`module_reference_invalidatable`: the alias's canonical place, its root's kind, `mutation_invalidates` from the root), so a body's verdict no longer depends on the top-level flow state it was analysed in (cause D of the audit): the reader never consults it. A declaration that failed (its own error: no place recorded, a recovering type) gets nothing more; a name alias of a namespace member reference (`use again = store.first`, `use { first } = store`, an alias of such an alias) is the reference it names, and one declared in another file counts as invalidatable. A lambda of the top-level code records the references it reads (`Walker::module_reference_reads`) and is refused where it escapes (`snapshot_closure`); a non-escaping one keeps the flow check at its call. The callback alias rule (`REF013`) skips the module-level references a named function reads, already refused in its body. A `reuse` in a function of a module-level `mutable use` is not a read and stays accepted (it keeps the owner, `REF006`). Package files have no top-level statements, so there an invalidatable reference is read only by the initializers of the file.


## Local captures: one path for the captured references of every closure (2026-11-25)

Task `local-captures` (causes A and C of the audit of outer references).

1. **An effect on a captured owner invalidates the captured references in the closure's own
   body** (`record_effect`, `check/effects.rs`): the same `invalidate_references` as for a local
   owner, for lambdas and named local functions alike. Only the iteration rule stays deferred
   to the call (the loop over the owner is the caller's). The body's flow is its own copy, so
   the caller still sees the effects only through the call, as before. A called local function's
   effects reach this path through the call (`call = true`), so `grow()` then `read()` inside a
   third function is refused at `read()`. Module-level references in closures stay deferred
   (another task).
2. **`start f()` runs the local functions the call runs as `start do` runs its block**
   (`start_task_borrows`, `check/tasks.rs`): a kept task reads their captures until it ends
   (`REF013` on a conflicting operation), a detached one snapshots them (`snapshot_closure`:
   `REF021` for a write) and checks their captures as a detached block's (one function,
   `check_detached_captures`): a captured reference is `CONC017` only, for both forms (the lead,
   after the review: one mistake, one diagnostic; no `MEM004` beside it).
3. **A local function that calls itself is walked again once its captured effects are known**
   (`check_named_function`, `check/functions.rs`; the recursion is noted by `apply_call_effects`
   in `recursive_closures`), at most three walks, the flow diagnostics of a discarded walk
   dropped, as `check_lambda` does for the facts a lambda writes. Only recursive local functions
   pay the second walk. The local functions a call runs come
   from one function, `called_closures` (callee and given arguments), shared with
   `apply_call_effects`.
4. **A `start do` block's effects on what it captures are applied at the `start`**, as a started
   call applies its function's (`apply_closure_effects`, shared by `apply_call_effects` and
   `check_start_do`): the task collects them as its writes, so a block that writes a capture
   conflicts with the caller's later uses (`REF013`) as `start f()` does. They were stored by
   `finish_effects` and never replayed (found by the review of this task).
5. **One rule for a started block's effects, module-level values included** (the lead, after
   the review): they are effects of the function that starts it, as for a lambda it calls or a
   function it starts, so that function declares its module-level ones (`EFF001` otherwise).
   `packages/cli/tests/programs/tasks-awaited-starter.fa` relied on the gap and now declares
   `mutates completed` (output unchanged).

## Kept parameters (2026-11-25)

The design is the lead's (2026-11-25): one bit per function-typed parameter, *kept*, computed once
per function body, published in the function's interface, read at every call.
The implementation choices below are the engineer's.

1. **The taint is the existing provenance.** `check/provenance.rs` already follows closures
   through locals, fields, collections, tuples and captures (`ValueOrigins::closures`). The
   value of a parameter that may hold a function (a function type, or a union with one: an
   optional function) is one more closure origin, `CallableOrigin::Parameter(symbol)`; no second
   pass over the body, no taint set.
2. **The sink is the existing `escape`.** `Walker::escape` (returns, stores, escaping closures,
   started tasks) now also keeps every parameter among the origins of the escaping value; a
   closure that escapes keeps the parameters it captures, directly or through its locals
   (`CapturedOrigins::parameters`, read in the same transitive walk as `MEM004`). Two stores that
   called `escape` whatever their destination now tell a local destination apart: an assignment
   whose places are all locals of the function, and `push`/`add`/… into a local collection,
   still escape their lambdas as before, but keep no parameter (`o03`, `o04`). A `throw` escapes
   its value (it didn't: a lambda inside a thrown error wasn't checked).
3. **At a call**, the argument of a kept parameter escapes through `escape_kept_argument`, which
   names the callee and the parameter in `MEM004` and `REF023` ("`register` keeps its parameter
   `handler`"). Built-ins keep nothing by this bit (their stores go through `stores_arguments`
   as before). A function value (a parameter, a `let` holding a function: `Callee::Value`
   without a known declaration) keeps every function given to it, whatever its type says, so a
   function type's bit never needs to be trusted and function types stay assignable whatever
   their bits (`relate_functions` ignores `stored`). A function of another file reads the bits
   of its published type. A bound method's type drops the bit of `self`.
4. **Recursion.** The fixed point of effects for local functions (walk again) was not needed:
   a call of a function whose bits may still grow (its walk isn't finished: itself or a function
   suspended by an on-demand walk; or it finished inside a walk that isn't, `provisional_functions`)
   records its arguments that may carry closures (`recursive_arguments`, by parameter symbol). At
   the end of each declared function, the recorded arguments whose parameter is kept escape, which
   may keep more parameters, until nothing changes; the provisional functions publish their bits
   again; the outermost walk clears both lists. Bits of a whole cycle start at "not kept" and only
   grow, so mutually recursive walks that only call their visitor are accepted (review M1).
5. **Limits, on purpose**: none left after the review fixes (item 6): a variadic parameter is a
   collection that may carry closures, followed like any other (`for read in readers`: a name
   designating an element of the parameter carries its origin).
6. **Review fixes (same day).** The bit covers every parameter that may carry a closure, not only
   function-typed ones: a function type, a type parameter, or an object, tuple, union or
   collection containing one (`TypeStore::may_carry_closure`, a mode of the existing
   `holds_move_only` traversal). A parameter origin has no projection (its closures may be
   anywhere in its value): projecting keeps it, and prefixes don't grow it, which a loop's
   fixpoint would otherwise lengthen without end. At a call, `escape` of the argument reaches the
   lambdas inside an object or array literal, so `register(Box { read = () => first })` is refused.
7. **Second review round (same day).** The kept bits are a fact of the declaration, not of a
   function type (lead's decision): in `FnSig` they made a generic function used as a value a
   second type for one signature, which the LLVM engine crashed on. `FnSig::stored` is deleted.
   Calls of the same file read the set of kept parameter symbols; other files read
   `Parameter::kept`, published next to `only_called` in the file's interface. An escape keeps a
   parameter only when the escaping value's type may carry a closure (a data field read from an
   object of callbacks keeps nothing). `may_carry_closure` is answered once per type for the
   check of a file (a map of the walker).
8. **Third review round (same day).** A detached task keeps the parameters it uses: the captures
   of a detached `start do` and the arguments of a detached started call carry their parameters to
   `kept_parameters` in `check_detached_captures` and `start_task_borrows`, the checks that already
   refuse a detached task's references (`CONC017`). A task kept and awaited inside the callee keeps
   nothing.

## Moves: the last use from a control-flow liveness (moves-liveness-graph, 2026-11-25)

`MOVE` on a store of a whole `let` or `mutable` binding is decided by one liveness of the body's control flow (`check/moves/graph.rs`, ported by path from `refs/archive/feature/ownership` and reduced); the walk-order rule (`LastUse`, `last_uses`, `declaration_depths`, the loop of `finish_moves`) is deleted. Implementation choices:

- **Reads** are what `note_use` records per name node (`Walker::move_reads`): the name, the root of a `use` alias, the captures of a local function at its call; a lambda reads its captures where it is created. Nothing of the branch's `ownership_reads` is ported. Only locals whose type owns memory are recorded (a type not inferred yet is recorded too).
- **Call borrows.** A call has a second event when it finishes that reads the places given to it (receiver, arguments, through fields, items, branch results and calls' receivers, a lambda argument's captures); a stored argument (a copy site) is transferred, not borrowed. This replaces the branch's interprocedural reads and is what makes `both(items, { items = items })` keep its copy.
- **Sources.** A body's sources are the stored names whose binding the same graph declares or assigns: a nested function body is its own graph, so a capture is never a source, which replaces the function-depth test; the loop-depth test is the back edge. A pattern binding is not a source because its symbol is not the declaration's.
- **One backward pass** over bit sets per body (one bit per source binding), repeated while a back edge changes a set, replaces `later_uses` (one traversal per binding). Graphs are built only for the bodies that declare a source (found from the binding's scope), plus the module, parameter defaults, started blocks, `watch` bodies and the tests the module declares.
- **Result inputs.** `lower::copies::result_inputs` (an `if`/`when`/`catch`/`??`/`do`/`try`/block results in its branches) is shared by `note_copy_site` and `value_place_root`, which had its own copy of the list (it now includes `try`).
- **Writes.** An assignment of a whole `let`/`mutable` name defines it (the old value is no longer read); an assignment through a `use` or `mutable use` alias is a use of the place it designates (the branch's port treated it as a definition of the alias, which would have moved a value still written later).
- A `loop` is built like `while` with an edge out of its head (conservative: it can only keep a value live, never move one), to keep one loop builder.
- Dropped from the branch: the module-export event, `before_definition`/`definition_reached`, the reachability vector (an unreachable node has no event), the per-node position table.

## Moves: the value-semantics corpus (moves-soundness-corpus, 2026-11-25)

Task M2. The corpus is the folder `packages/analyzer/tests/cases/value-semantics/`, made of ordinary analyzer cases, so the existing runners run it at compile time and on every engine without a runner of its own (the analyzer harness; `programs`: `analyzer_cases_print_what_they_say`, `node_programs`, `web_programs`; `fa-codegen-llvm`'s `programs` on native, wasm and native-freestanding). Compile time is covered by the cases themselves: every function of the table is also called with `@`, and the line prints both results. The table of owning types × ways to read the source later is generated by `packages/analyzer/tests/value_semantics_table.rs` (one file per way, one section per type), which compares its output with the files and rewrites them with `FA_UPDATE_GOLDEN=1`: the generator stays in the test code while the engines read plain files. The table is small enough (7 programs) to run whole in the regular suite, so it has no separate quick tier. The repros keep their code and get their top-level names suffixed with the repro's name, to share three files; the ported archive cases keep their names (`ownership-*.fa`) and their text.

Review fixes (same day): every row writes, through the copy, a payload the source already has (an item, a mapped value, Set membership, a recursive child, a long string built at run time) and reads it from the source; the loop rows store on the first iteration and read the source only on the second, so the back edge alone keeps it alive; the object-pattern rows copy the wrapper and destructure the original after the change; the union rows store a value typed as the whole union (`makeShape`) and, in a row of their own, a member (`makeGroup`); the module rows also run a store and a later read in an `@` call. Changes that need a narrowed or index-proven place go through `mutates` helpers (`changeShape`, `writeBytes`), since neither narrowing nor index proofs reach a field path.


## Ownership categories: the query of the type store (task M5, 2026-11-25)

Implementation details of the port of `TypeStore::ownership` (`packages/analyzer/src/types/ownership.rs`) from `refs/archive/feature/ownership`:

1. **No cache** (lead, after review): the query walks the type at each call. A cache keyed by type identity returned stale categories after edits that replace a named union's payloads or a recursive target in a reused session, and nothing calls the query yet; a cache is designed when a caller's profile asks for it, with its invalidation.
2. **`takes_task_parameter` and `parameter_can_be_consumed` are not ported**: they share the intent of the trunk's `consumes_parameter` (a parameter owning a Task transfers it; resources and synchronization handles borrow), which stays the one parameter-contract predicate, but not its results: the archived walk skips the members a named-union mask excludes and relation fields and visits `CArray` items, where `consumes_parameter` does the opposite (a narrowed union whose excluded member holds a Task consumes on the trunk). Not porting them keeps the trunk's behaviour. `consumes_parameter` is not a category (a resource is unique but borrows), so it is not written with `ownership`. The branch's `owned_any` had no other user and is not ported either.
3. **`owns_unique` stays separate**: it is a backend drop fact ("a copy would be dropped twice"), not the unique category. It differs from `ownership == Unique` on `Subscription`, `Guard`, `Worker`, `WorkerPool`, `TcpListener` and `TcpStream` (unique, but not counted by `owns_unique`), on `CArray` items, on the members a named-union mask excludes and on relation fields (followed by `owns_unique`, not by the category). Expressing it with the category would change code generation.
4. **`is_ordinary` and `is_shared_handle` are not ported** (no user; tests compare `ownership(…)` directly); `is_structure` and `is_unique` are.
5. **The query changes no behaviour of the store** (decision of the lead after the second review, 2026-11-25): it does not fix the stale or incomplete payloads of generic union instances (an attempt changed the data under retained analyses, the relation cache and the publication, and scanned the payload table per declaration; reverted). It answers `Unresolved` whenever it cannot be sure the payloads it reads are complete and current: an instance of a generic union (its list is built once, from the declaration's data at that time), and a global nominal whose local list hides the published one. The store defect is a to-do item of its own.
6. **A `CStruct` cannot declare `destroy`** (decision of the lead, 2026-11-25): it has C's layout and C code copies it freely (an `Array` of a `CStruct` is passed to C without a copy), so Fa cannot promise to destroy it once; a resource is a Fa type that owns the C value (`type Owner = { value: Vertex, function destroy = (self) => … }`). The checker refuses the declaration with `FFI015` since cstruct-destroy (2026-12-06; reviewer's program: `design/reviews/repros/ownership-categories/ffi-resource.foreign.fa`); the category query classifies a C structure by its fields (ordinary).

## Diagnostic fixes and `fa check --fix` (M6, 2026-11-25)

- A `Fix` is a title and edits of the diagnostic's file (`Diagnostic::local_fixes`: a fix with an edit in another file is never offered nor applied until a diagnostic needs one). The JSON output, `fa check --fix` and the language server read only `local_fixes`.
- One application rule, `fa_analyzer::diagnostics::apply_fixes`: fixes in the order of the diagnostics, each applied whole or not at all; a fix with an edit that is not a span of the text, overlaps another edit of the same fix or an edit already taken, or starts at the same offset as one (two insertions at one place have no order), waits for the next run. Conflicts are found in an ordered map and the result is assembled in one pass (8,000 fixes: 23 ms in a debug build, 437 ms before). No fixpoint loop.
- What `fa check --fix` defends against (lead, 2026-11-25): it runs on a developer's machine, where other programs (an editor, a formatter) may save a source file at any moment; such a save is never knowingly lost, and an ordinary failure (permissions, a full disk, an interruption, a crash of `fa` itself) never loses the original text. A program that rearranges the project's folders or takes the backup's name while `fa` runs is outside what the command defends against, as for every source tool.
- The write order: the backup and its folder are flushed to disk before the source is touched; the new bytes are written over the old ones first and the length is set last, so a failure before the first byte leaves the file intact (nothing is restored); a failure after it writes the original back through the same descriptor; a backup that can't be removed after a success is reported with its path (exit code 1).
- One writer, `packages/cli/src/rewrite.rs` (`replace_file`), in place as `gofmt -w` does (lead's decision of the second review round, replacing a temporary file and a rename): the fixes apply to the text that was analysed (the pipeline keeps it for the modules with a fix, `ModuleReport::source`; a file whose targets read two texts is refused); the file is opened once for reading and writing without following a link, refused unless it is a regular file whose canonical path is its path under the canonical project root (a path given on the command line through a link is refused too), read through that descriptor and compared with the analysed text; then a backup is created next to it (`create_new`, mode `0600`, a short name retried on collision: only this run's file is ever deleted), the new text written through the same descriptor (truncate, write, `sync_all`), and the backup removed; on a failed write the original is written back, else the backup stays and its path is printed. The inode, owner, group, mode, access lists and hard links are untouched, and an editor that saved by replacing the file keeps its save. The one gap: another process writing the same inode between the read and the write. A failure doesn't stop the other files; the files changed are reported, the program is checked again, the exit code is 1.
- `fa check --fix` writes only the files of the project (never a dependency's) and prints `<path>: N fixes applied` on stderr (stdout stays the JSON of `--format=json`).
- The first fix is `E-ERR-8` (`await try f()` → `try await f()`): `try ` inserted before `await`, and the keyword removed with the horizontal space after it (before it when a line break or a comment follows), so that comments, line breaks and indentation stay. The indentation of a line starting with `try` stays. The fix is offered only when it is certain: the operand of `try` is a call whose result is not and may not be a `Task` (its analysed type, and the declared return of its function, which may be a type parameter: there `try await f()` gives the task), outside the operand of a `catch` (removing `try` may be what was meant), and never for a pair holding another `await` (`await try await f()`, `await try await try f()`): when in doubt, no fix; the diagnostic stays.
- The language server offers the fixes only to a client that declares versioned document edits (`workspace.workspaceEdit.documentChanges`; otherwise no code action capability and no action), sends a fix as a versioned document edit (the version its ranges were computed for), only when the caret or selection is on the half-open range of the diagnostic, and only when the requested kinds admit quick fixes.


## Native `?.` through an absent reference (2026-11-25)

The optional chain already tested a nullable reference before reading through it; the binding
did not. A reference to an `Array`, `Bytes` or `String` referent holds a snapshot of the view
descriptor of its place (`fa_*_reference`), and the array and byte functions dereferenced a null
place. The lowering now takes the snapshot only when the address is not null, for a designation
that may be null (a lookup, a reference result, `reuse … = none`); `use` and `reuse` compute that
fact in one function. The guard is emitted, not added to the runtime: designations that can't be
null pay nothing, and the borrowed-result path shares the same guard.

## Generic constraints wherever parameters are bound, parameters held by named unions (T1 and T2, 2026-11-25)

- **One finisher.** `finish_bindings` (defaults, `GN015`) ends with `check_constraints`: every path that binds type parameters calls it (calls, explicit applications on a declaration and on a value, a generic function given as a callback, a member of a generic union, object literals, compositions, type applications). `check_constraints` alone is read only for the methods a constraint requires (`check/structural.rs`).
- **Arity of an explicit application.** The same for a declaration and a value: more arguments than parameters is `GN007`, fewer take the defaults (else `GN015`), as `documentation/types/generics.md` "Inference" lists the default of a parameter as the last source for any generic parameter. A generic value given fewer arguments was `GN007`.
- **A refused generic callback** reports its problems once on the value and keeps the substituted type, without recording the instantiation, so that the call around infers its other parameters without a second diagnostic.
- **The written type of a callback's argument (review of T1).** A method a constraint requires resolves on the written type of the actual argument, never on another declaration with the same fields. A generic callback is instantiated after the other arguments of its call are inferred (as lambdas are); its parameters take the written types the call bound to the parameters of its declared type, else the written type held by the receiver of the method called (`Cat` in `cats.map(describe)`, found by walking the receiver's type and written type together, `origin_within`). The instance the call made is kept when the argument is then sunk into its parameter (the sink no longer re-instantiates it without written types). A generic union member reads the written type of its data the same way.
- **A required method is never chosen by its fields (lead, on the review of T1).** `missing_method` takes a method only from the written type of the argument bound to the parameter, or from the type itself when it is nominal; for an object type whose written type isn't known on the route that instantiated the generic code, it answers "can't be determined" (`GN018`: annotate the callback's parameter or write a lambda) instead of the first declaration with the same fields. A refused callback instance is recorded too, so that the later check of the argument against its parameter doesn't instantiate it again without written types.
- **`HAS_PARAM` and `HAS_UNKNOWN` of a named union and of its members** come from the arguments of their nominal, at interning (the arguments are part of the nominal's identity, so the flag can't go stale; the payloads are not read, so the payloads built once of `design/todo.md` don't matter). `has_nominal_params` and the detour of `collect_params` left. The stable hash of a type doesn't read the flags; the interface hash does (`modules.rs`: the roots of the reachable parameters are filtered by `HAS_PARAM`), so an interface exporting a generic union now hashes its parameters' constraints and defaults: one invalidation of the cached interfaces and objects of such packages, and a change of such a constraint is now seen by the dependents.

## Architecture: designed replacement, resolved forms, and the data layout (lead, 2026-11-25)

Four studies of the same day are the evidence: an audit of the analyzer's size
([`reviews/analyzer-size-2026-11-25.md`](reviews/analyzer-size-2026-11-25.md)), an audit of the
contract between the analyzer and the three engines
([`reviews/engines-contract-2026-11-25.md`](reviews/engines-contract-2026-11-25.md)), and two readings
of other compilers ([Goose](reviews/reading-goose-analyzer-2026-11-25.md), the one language with the
same kind of checks: 21,500 lines of checker for a smaller language; [Bun's TypeScript
checker](reviews/reading-bun-checker-2026-11-25.md): fast through its data layout). The owner asked
whether to refactor or rewrite, added the rule "the least code that solves one problem; tests do not
count", and asked for Bun's data layout.

1. **No whole rewrite; a designed replacement, one responsibility at a time.** Of the analyzer's
   82,200 non-test lines, 13% is located fat and 4,100 lines are backend proofs in the wrong crate; a
   lean analyzer for this specification weighs 62,000 to 68,000. A whole rewrite reaches about 5,000
   lines fewer for three to four times the hours and has to reproduce a contract read at 3,400 places.
   Each part is replaced from a written design, behind the same published facts, with the old part
   deleted in the same series. Three parts are rewritten from the specification: the built-in members
   and calls (the prelude), the reactivity pass, and the publication of a file's interface.
2. **The engines read resolved forms, not the raw tree** (option C of the engines audit): about
   fifty forms computed by `fa_analyzer::lower` over the same nodes, adopted by the compile-time
   lowering, the JavaScript generator and the LLVM generator one family at a time. **The rule that
   makes it hold**: a decision about the program that every engine must take alike is fixed in
   `lower/` and adopted by the three engines in the same batch, or it is not accepted; a checked-in
   ratchet lists what each engine still reads raw and may only shrink. Shared lowering was designed
   twice before and built neither time because nothing made it mandatory.
3. **The data layout of a fast checker is adopted**: names as `u32` atoms interned by the parser;
   per-node results in dense arrays behind the interface the hash maps have today; types born in one
   shared store, with no merge; per-thread memory for scratch data; a flat syntax tree built by the
   parser, last, once the engines no longer match on the tree. Types are already hash-consed. Each
   step has a measurement before and a gate after.
4. **The prelude is Fa source** (decision A12, taken on 2026-11-02 and never done), and the identity
   of a built-in is a Rust enum generated from it, matched by the three engines in place of 847
   path-string literals.
5. **What keeps it lean this time** (the first analyzer's design was reviewed before code and grew
   anyway): a line budget per part, counting non-test lines; three ratchets in the suite (function
   length, hand-written traversals of a type, built-in path literals outside the prelude) and the
   engines' ratchet; a dump of every published table, flag and form of a file in a stable text,
   compared before and after every replacement; every report states the non-test lines added and
   removed.
6. **Language points settled on the way**: `every` and `some` of a map or a set stop at the first
   deciding entry, as for arrays; an assignment evaluates its target before its value on every engine
   (the page already says so; the LLVM targets did the opposite); a store between two places neither
   of which can change may alias or copy at the engine's choice (`Share`), because no program can
   tell; a `mutable` of a top-level block written by a function declared in that block is a captured
   local, not a module-level value; the kept bits of a function's parameters are a fact of the
   declaration, not part of a function type.
7. **Facts without a reader are kept until their family of forms is done** (`loop_results`,
   `non_escaping`, `optional_results`, `reference_origins`, `CAN_FAIL`, `PLACE`, `CONST_FOLDED`: the
   engines derive them again today); `Analysis::build_inputs`, written and never read, is deleted.
8. **Going below about 60,000 lines of analyzer means removing rules of the language**, not code: that
   is the owner's decision and is not taken here.


## E2. One transfer for every stored value (2026-11-25)

Decided by the engineer of E2 (implementation details):

- **`fa_analyzer::lower::copies::transfer`** gives the `Transfer` (`Fresh`, `Move`, `Copy`, `Share`)
  of a value stored into a destination (`mutable` or not); `copies` is `transfer(…) == Copy` for a
  type that owns memory on the target. `Fresh` has no place root, `Move` is `NodeFlags::MOVE`, a call
  flagged `PLACE` is a `Copy`, a place is a `Copy` into a mutable destination or from a place that may
  change, a `Share` otherwise.
- **A place's root is a `PlaceRoot`**: `Local(SymbolId)` or `Module(DeclKey)`, a module-level value
  of another file. `place_root` keeps answering the local symbol only (its readers ask about a local:
  the LLVM generator, the regions, the JavaScript references); `value_place_root` returns the
  `PlaceRoot`. The regions keep the local roots only (`PlaceRoot::local`), which changes nothing
  there: they ask about an `Access`, whose root an import never was.
- **An imported `export mutable` value is a place that may change**: the checker, when it turns a
  proxy into `Resolution::External`, records the key in `Analysis::mutable_imports` if the proxy is
  reassignable. `let snapshot = counters` of an `export mutable` copies, as for a `mutable` of the
  file (the page's rule for ordinary values).
- **A loop's value is read from a place when one of its `break` values is** (`Analysis::loop_results`
  in `value_place_root`), and a value read through an optional chain from its receiver's place
  (review C1; `place_root` itself, read by the LLVM generator, does not go through it).
  `result_inputs` stays syntactic: the moves checker reads it and is not changed here.
- **JavaScript**: the returned value and the destructuring call `transfer`; the goldens stay
  byte-identical. The returned value keeps one rule of its own: a local the function owns (a
  `mutable`, or a `let` of a fresh value) is returned without a copy, which is a move the liveness
  does not grant yet (see `design/todo.md`).

## The two working designs, and three sentences the pages lacked (lead, 2026-11-25)

[`resolved-forms.md`](resolved-forms.md) (the forms the three engines read, the built-in enum, the
ratchet) and [`analyzer-data-model.md`](analyzer-data-model.md) (dense tables, atoms, per-worker
buffers; the flat tree last) are adopted as **working designs**: each was reviewed twice before any
code ([forms](reviews/resolved-forms-design-review-2026-11-25.md),
[data model](reviews/analyzer-data-model-design-review-2026-11-25.md)), and what the reviews left
unsettled is written in each note's "Open" section rather than decided in a hurry: the end of a
lifetime with conditional ownership, the single shared type store, the layout of the flat tree. A
task is cut from a note only when the note gives its failing case and its gate; a family listed as
open needs its own design first. The forms change no behaviour of the engines: they state what the
generators do today (the arithmetic check policy included), and behaviour changes only through a
task that says so.

Three language points, each to be written in its page by the task that touches it, after a probe on
the three engines:

1. In `target += value`, the target is evaluated once to a place, its old value is read, then
   `value` is evaluated, then the result is stored (JavaScript's order).
2. In an object literal, the written fields and the spreads are evaluated in source order, each
   once, then the defaults of the omitted fields in declaration order (as a call does with its
   omitted parameters).
3. A task that is cancelled runs its scope exits and none of its `catch` handlers; a `catch` sees
   `Cancelled` only when it awaits another task that was cancelled.

## Error payloads cannot own a unique value: `MEM005` (task M7, 2026-11-25)

The rule is the lead's ("error payloads are data", 2026-11-16); the implementation details of its port from `refs/archive/feature/ownership`:

1. **One predicate**: the payload is refused when `TypeStore::ownership` answers `Unique` (`is_unique`), nothing else. `Dependent` and `Unresolved` payloads are not refused: a wrong refusal is worse than a late one (`design/todo.md`, "`MEM005` at instantiation").
2. **When**: the payloads of the `Errors` declarations are collected as they are built (`type_decls.rs`) and checked once the file's statements are walked (`finish_error_payloads`), so that a payload naming a resource through a forward or recursive reference sees its complete target.
3. **Where and what** (amended after two reviews): one diagnostic per member, on its written payload. The message names the member (`Failure.Bad`), the payload as written (an alias stays `Work`; an inline object is not repeated), the unique value it holds, and the steps of `TypeStore::unique_path` (the shortest path of owned data) in order: fields and items as one place (`rows[…].job`, `[1]` for a tuple position), and the alternative of each union on the way (`when it is `Choice.Working``; an optional adds no step). A payload that is itself a resource is named as one (`its payload `Handle` is a resource; `Handle` declares `destroy``), never by one of its fields. Then why (an error is copied as it travels; a unique value has one owner) and how to fix it (carry an identifier, a path or a message). `is_unique_boundary` is the one definition of a boundary, read by the category query too.
6. **One answer per payload type for the pass** (after review): `finish_error_payloads` keeps the answer of each payload type in a map local to the pass, since members often share one payload type and the declarations are complete at that point. It is not a cache of the type store. 5,000 members sharing a 25-object payload: 49.8 ms without it, 41.3 ms with it, 48.0 ms on the trunk in the same session (release builds, CPU 7, 15 alternating samples; the machine was busier than during the review); 500 small errors unchanged (3.3 ms).
4. **Not checked**: the error types built by `Schema.toType` (`schemas.rs`): a schema describes data only and cannot produce a unique type.
5. **The code table**: the `MEM005` line is added by hand to `diagnostics/codes/advanced.rs` and to the brief. Running `extract-codes.py` today rewrites about thirty other entries, since the generated files were edited by hand since their last generation; regenerating them is not this task's.

## An assignment evaluates its target first on every engine (native-assignment-order, E7, 2026-11-25)

The page already says so (`values/declaring-values.md`, "Assignment"): the target's operands are
evaluated before the value, left to right, as in JavaScript. Natively and at compile time the value
came first; the compile-time evaluator also evaluated the keys of a compound assignment's place twice,
and gave `.=` the fields' values one by one (`point .= { x = point.y, y = point.x }` didn't swap).

- Natively, `assignment_operands` evaluates the indices and keys of the target before the value and
  `expr` takes them back when the place is computed. The address itself is still computed after the
  value, which may grow the collection it designates: computing the place first, as the compound
  assignment does, would write into freed storage (see the open question in `todo.md`). Constants
  (tuple positions, key-set keys) stay where they are. The optimized IR of `items[index] = value` is
  unchanged; at `-O0` the same instructions load the index before the value.
- At compile time, `keys_once` evaluates the keys of a place into temporaries before the value, once,
  for `=`, `op=` and `.=`; `.=` computes every value before the first field changes, and accepts the
  shorthand `{ name }`.
- The fixture is `values/05-declarations-and-assignment/assignment-target-before-value.fa`.
- Second round, decided by the lead: **the value of an assignment must not change or invalidate the
  place it is assigned to** (option A of the report). It is the rule of arguments that alias applied to
  `=`, `op=` and `.=`: every place changed by a call of the assignment (its value or its target) is
  checked against the target's places with the overlap of `REF013`, at `write_effect`, from the
  changes the calls record in `BodyCx::value_changes` (those inside the assignment's span, at its
  function depth). `items[i] = grow(items)`, `items[i] += grow(items)`, `.=` likewise, a value that
  replaces the owner (`team.members[i] = renew(team)`), a map (`scores[k] = addScore(scores)`) and a
  pool element (`ana.age = addPerson(people)`) are refused; the fix is `let value = …` first. With it,
  every engine may compute the whole place before the value. `textual-templates.fa` replaced `buffer`
  in the value assigned to `buffer`: it now computes that value first.
- Third round. The changes a value makes through a closure count: a local function called in the value
  records the captured places it changes at its call (`apply_closure_effects`), and a function literal
  written in the value records them where it is created (`check_lambda`), as its effects already were.
  Only the value is checked: a call in the target (`items[growAndPoint(items)] = 7`) runs before the
  address, so it is accepted.
- Decided by the lead for the next task (not this branch): on every engine the target of an assignment is
  evaluated first with its checks, left to right, each step once: an index out of bounds or a missing key
  in a step fails before the value is evaluated. Only the insertion of a new key by the **last** step of a
  map target stays at the store (its key expression is still evaluated first). The JavaScript helper, the
  interpreter and the native path change together; natively `=` and the compound assignments become one
  path and `assignment_operands` / `Frame::evaluated_operands` are deleted.

## The target of an assignment first, with its checks: the native lowering (assignment-target-first-native, E7b, 2026-11-25)

- Decided by the lead: a step in the middle of a target is a read, for the analyzer too. `check_step_place`
  (`check/objects.rs`) flags `map[key]` below the last step of a field or element target like the read
  (`INDEX_CHECK | CAN_FAIL`, `KeyNotFound`, unless the key is proven present): `people[name].age = 9` needs
  `try` or `catch`. The last step of `=` still adds the key; the target of `.=` and of `op=` is unchanged.
- Natively `=` computes its place first, as `op=` and `.=` already did: `assigned_place` (`lower/mod.rs`) calls
  `place`, whose steps run left to right, once, with their checks. Two targets are not a plain slot
  (`AssignedPlace`): the last step of a map (its map and key evaluated first, the entry found or added by
  `table_place` after the value, so a value that fails adds nothing) and a range bound (`range.start`, packed:
  the range's slot first, `assign_range_bound` after the value). `table_place` reads the analyzer's flag: a
  flagged step looks the key up and fails as the read does (`table_index`, the place of the read).

## The target of an assignment first, with its checks: JavaScript and compile time (assignment-target-first, E7b part 1, 2026-11-25)

- JavaScript: an assignment to an unproven index keeps `faIndexSet(items, index, value)` when the
  value has no effect (`Expr::pure`, no statement): checking at the write can't be told apart then,
  and `items[index] = index` stays byte-identical. Otherwise the index goes through
  `faNormalizeIndex` into a local before the value (`items[$t0] = value`). Every other place
  (`place()`: nested paths, compound assignments, `.=`) already checked its steps first.
- Compile time: `target_first` (`comptime/lower.rs`, was `keys_once`) evaluates each key into a
  temporary after a read of the steps before it, then reads the whole place once, without the last
  step of a map target (a new key is inserted by the write). The reads are the checks: the same
  errors as an expression. The compound assignment reads its place again (one more step of the
  budget, no other cost).
- No helper in `fa_analyzer::lower`: each engine reads the target's syntax; the only "may insert"
  step is the last one of a map target, one type test.
- Review round (lead, C1): each evaluated step of a target is held until the store, as `use row =
  rows[0]` would be, so a call in a later index that changes an earlier step is `REF013`
  (`try rows[0][advance(rows)] = 7`, `=`, `op=`, `.=`): `check_assignment_aliasing` checks the calls
  of each index against the places of the steps before it (a root name is not held: `items[grow(items)]
  = 7` stays accepted). The engines need nothing more. M3: `faMapIndex` received the nested formatter
  of a `String` key (`faQuote`): the key of `KeyNotFound` is its `toString()`, raw
  (`top_level_formatter`).
- Round 4 (lead, 2026-11-25): **the target of an assignment is checked as references taken where its
  steps are evaluated and used at the store**, the verdict of its twin `use step = …`, `let index =
  …`, `let value = …`, `step[index] = value`. Each container of a step (and the place, except a
  variable and the map of a plain `=` that inserts) is a hidden reference (`hold_reference`, built as
  `check_use` builds one), used at the store (`REF013`); the named references the target goes through
  are checked again there (`REF001`). Stricter than the twin, decided: a later step or the value that
  replaces the root variable (`items = …`, `reuse`, a local function, a call that changes a whole
  module-level value) is `REF013`. The later-step rule above and the E7 value rule are deleted;
  `scores["bao"] = addScore(scores)` and `scores["ana"] += fill()` are accepted (map entries are
  stable across insertions).
- Out of scope (decided for a later task): `map[k] += v` on a missing key stores `NaN` on Bun and
  throws `KeyNotFound` at compile time; `map[k] .= { … }` is a `TypeError` on Bun and a stop ("`none`
  has no field") at compile time.

## F1. The boundary of the engines fires: proof on three items (forms/boundary-proof, 2026-11-25)

Task 1 of `design/resolved-forms.md` §7.3. Implementation details, decided by the engineer:

- **Marked**: `View::Fallback`, `Analysis::loop_results`, `NodeFlags::MOVE`, each `#[deprecated(note = "raw contract: read through fa_analyzer::lower, design/resolved-forms.md")]`. Nothing else.
- **The lint fires on a constant made by `bitflags!`** (bitflags 2.13, rustc 1.100): "use of deprecated associated constant `NodeFlags::MOVE`". The fallback of the note (a marked accessor) is not needed. Marking a variant also marks its fields: a pattern `View::Fallback { operands }` reports both.
- **Levels**: `fa-analyzer` allows `deprecated` at its root; `comptime/mod.rs`, `fa-codegen-js`, `fa-codegen-llvm` and `fa-interpreter` deny `deprecated` and `unfulfilled_lint_expectations` at theirs. The language server and the command line needed no `allow` (they read none of the three items): they get one when an item they read is marked. `fa-interpreter` does not depend on `fa-analyzer`, so no marked item reaches it today; decided by the lead after the review: a crate listed as an engine carries the same root attributes all the same.
- **The reason names the family** of §4 (`#[expect(deprecated, reason = "raw: 3")]`) until task 2 names the slices. Marked: compile time `Lowerer::expr` (3) and `mark_reference_result` (4); JavaScript `expr_value` (3); LLVM `expr_inner` (3), `prepare_reference_values` (4), `collection_returned_binding` and `movable_local` (1).
- **The proof** is `packages/analyzer/tests/boundary.rs` (`trybuild`, a new dev-dependency of the analyzer) over `tests/boundary/`: four sources must fail with the checked-in `.stderr` (the variant through `use View as Shape`; the field through `self.a` and through a local binding; the flag constant; a stale `#[expect]`), and `known_gap_boolean_wrapper.rs` must compile, the written record of what the boundary does not see. Its cost: 1.3 s warm, about 40 s after an edit of the analyzer (trybuild rebuilds it in `target/tests/trybuild`, 556 MB).

## F2. The contract list of the engines' raw readers (forms/contract-list, 2026-11-25)

Task 2 of `design/resolved-forms.md` §7.3. Implementation details, decided by the engineer:

- `packages/analyzer/tests/engine_contract.rs` reads only the marks: a line `#[expect(deprecated, reason = "raw: <slice>")]` followed (after attributes and comments) by the `fn` it marks. A line `<engine> <slice> <path> <function>` per mark in `engine-contract.txt`, the path relative to the crate's `src` as in the note. Engines: `compile-time` (`analyzer/src/comptime`), `javascript`, `llvm`.
- **The adoption of a slice is the explicit line `slice <name> <engine>`** of task 2, not the rule of the illustration of §5.1 ("a slice name in some engine columns and not in all fails"): the trunk would fail that rule at once, since families 1 and 4 have raw readers in the native engine and not in the JavaScript one. A `slice` line names all three engines or the slice has a `transition` line; and an engine that recorded a slice keeps no mark of it.
- **The policy the compiler does not see** (from the review of F1): the test also fails when an engine root (with the interpreter's) lacks `#![deny(deprecated, unfulfilled_lint_expectations)]`, when an engine source allows `deprecated` anywhere, or writes a mark in another form (multi-line, without the `raw:` reason, on an item that is not a function).
- `FA_UPDATE_CONTRACT=1` removes the lines whose mark is gone (keeping comments and the `slice`/`transition` lines) and fails when a mark has no line: the first seven lines were added by hand.
- After the review: the scan reads every attribute whatever its spelling (arguments in any order, over several lines, inside `cfg_attr`); one that sets the level of `deprecated`, `unfulfilled_lint_expectations` or `warnings` is the root policy or a mark of the one form, else the test fails. `slice` and `transition` lines name one of the three engines. Two marked functions with the same line (two methods `same` of one file) are refused: one is renamed. The count of `raw` dump lines and its fixture are deferred to task 5, by the lead.
- The boundary test of F1 is `#[ignore]`d in the regular suite on the lead's instruction (it rebuilds the analyzer in `target/tests/trybuild`); `AGENTS.md` gives the command the landing runs.

## F4. The dump renderer of a `when` (forms/dump-renderer, 2026-11-25)

Task 4 of `design/resolved-forms.md` §7.3. Implementation details, decided by the engineer:

- `lower::dump::when(out, types, node, list)` writes the entry of one `DecisionList`; the header lines of the dump (version, path, target, bodies) and the node's result type after the form name are task 5's, common to every form.
- **The entry**: `  <node> When`, then `     subject <node> : <type>` (its evaluation list: the subject is the only operand a `when` evaluates before its tests, §2.4), then one line per arm in source order: `arm <tests> [as <binding>] => <value>`, the alternatives joined by ` | `, an `else` arm as `arm else`. A test is `equals <literal>` (an integer in decimal, a float as Rust's `{:?}` so that `2.0` keeps its point, a string quoted with Rust's escapes, `true`, `false`, `none`), `is <type>` (`TypeStore::display`) or `range start=<node> end=<node> inclusive=yes|no`, an absent bound `open`: the bounds are expression nodes, so they are printed as `key=value` and never as `3..=9`, which would read as values. Nodes are numbers only, as in §5.2's example; the binding is its pattern node.
- **No `..` in a pattern of `lower/dump.rs`**: checked by `tests/forms.rs` (a `..` followed by `}`, `)`, `]`, `,` or the end of the line), until the ratchet test of task 5 takes it over.
- The expected dumps are `packages/analyzer/tests/forms/*.forms`, beside their sources, compared by `tests/forms.rs` with no rewrite mode: they are written by hand.

## A function argument's changes count for arguments that alias (task 41, callback-argument-effects, 2026-11-25)

At a call, the places a function argument changes through what it captures are changed by the call for
the overlap check of `REF013`. One loop, the callback loop of `check_aliasing` (`check/effects.rs`), checks
both directions for each function argument (a literal, or a local function given by name): the references
it reads against the places the call changes (as before), and the places it changes (a literal's,
recorded where it is created, `check_lambda` → `value_changes`; a local function's, `closure_effects` of
its declaration) against what the callee uses: its other arguments and receiver, the places the call
changes (a module-level value changed through the callee's effects), what a local callee captures, and the
module-level `mutable` values it uses, directly or through the functions it calls. That set is one fact
per function (`Walker::file_module_values`), computed once per file: one pass over the tree gives each
function its direct uses and the functions it names (a function of another file contributes what its
interface publishes), then a worklist carries each function's set to its callers until nothing changes
(sets only grow: recursion needs no special case). The interface publishes it as `Declared::values_used`,
next to the direct `uses` (the worker check, `program.rs::shared_value_of`, names the functions a chain
goes through), and the interface hash covers it. A callee of another file is read through it
(`external_module_values`, shared with `check_external_read_aliasing`), so a value reached through a
helper of the callee's file counts. The whole-program summaries of `program.rs` come after every file is
checked, too late for this check. A kept parameter needs
no exception: a closure that escapes copies its captures (`REF021`).

## Wave E: three sentences fixed before the code (lead, 2026-11-25)

- **A step in the middle of an assignment's target is a read.** In `rows["b"][0] = 5`, `rows["b"]` fails exactly
  as the read `rows["b"]` fails in an expression (same error, catchable by `try` the same way) and never inserts;
  an index out of bounds in a middle step fails as the read does; both fail before the value is evaluated. Only
  the last step of a map target may insert. Rejected: a distinct error for "missing key in a target" (one more
  code for the same fact), and inserting a default (it invents a value and was the native crash).
- **A parameter the callee consumes is a value its function owns**, like a `let`: it is defined at the entry of
  its body's graph and the liveness decides its moves. The rule is by category (`TypeStore::consumes_parameter`),
  with no type named. Wherever the "consumed" check lets a value that cannot be copied leave, the move flag must
  be there: the two are one fact, and a disagreement between them is a defect to report, not to patch on one side.
- **The measurements decide the tables.** `value_origins` (1.34 operations per node, keys always below the node
  count) becomes a dense table (K2); `reference_results`, `capture_origins` and `closure_effects` (0.44, 0.02 and
  0.08) stay hash maps until a measurement says otherwise. No table is converted on the argument of memory: the
  review showed a growing vector of rows can own more than the hash map it replaces. The parser's reservation by
  token count (30 to 37% unused) is a follow-up of its own.
- **A write that reads its entry reads the key.** Found on `main` while cutting E7b: `counters[name] += 1` on a
  missing key is accepted and stores `NaN` in a `Map<String, Integer>` on Bun (natively a zero is inserted first);
  `people[name].age = 9` and `people[name] .= { age = 9 }` are accepted and crash Bun with a `TypeError`. One rule:
  every read of a map key is checked the same wherever it is written, so a middle step of a target, and the last
  step of an operator that reads the current value (`op=`, `.=`), `throws KeyNotFound` unless the key is proven
  present; only plain `map[key] = value` adds a key. Counting stays the page's idiom: `use count = counts.getOrInsert(word, 0)`, then `count += 1`. Rejected:
  inserting a default (no type has a default value in general; it is the `NaN` above) and a separate rule for
  numbers (a special case of one type). The middle steps land with E7b, the last step as its own task (E7c).
- **E7b is cut in two branches that land together** (JavaScript with compile time; the native lowering), each
  with programs limited to its engines until the joint landing: a decision every engine must take alike is
  adopted by all of them in the same batch.


## A reference is held from where it is evaluated to where it is used (held-references, 2026-11-25)

The lead's rule (one mechanism for E7b's analyzer rule and E7d), and the implementation choices made with it:

- **One table.** A held reference is a row of `FlowState::refs`, keyed by a symbol with no name declared by the
  evaluated node (`SymbolTable::unnamed`); its state is made by `bind_reference`, the tail of `check_use` that both
  call. `hold` and `release` (`check/references.rs`) are the only entry points: the containers of a target's steps
  (`check_root_place`), the place of an assignment, the arguments and the receiver of a call, the container of an
  index read. A name is never copied: its own row is asked again at the use (`REF001`), whatever declared it.
- **Read steps too.** `(try rows[0][erase(rows)]).value = 7` evaluates its index inside a read, so the container of
  an element read is held until the element is loaded: without it the Pool and Columnar pairs of the oracle differ.
- **Loaded values are not held as arguments**: a flat value with no field, or a union of such values
  (`is_loaded`). `console.log(values.get(1), values.pop())` on integers stays accepted. Rejected: holding every
  argument as its `use` twin says (it refuses programs every engine runs right).
- **The replacement of a root is refused for arguments and index reads as for targets** (the lead wrote it for
  targets): `show(items, do { items = [8]; 0 })` passes the new array at compile time and the old one on Bun
  (`reports/repros/held-references/root-replaced-argument.fa`). The fact is `EffectEntry::replaces`, born with the
  write of a whole variable, kept by the replay of a closure's effects; a callee replaces a module-level variable
  when its effect path is that variable itself (not when the variable is its argument).
- **Not held**: the fields of a constructor (the native lowering makes the field's own copy in the iteration that
  evaluates it, `lower/objects.rs`, `object_literal`: `owned_as`; Bun and compile time agree on the probe). Not held
  and not verified natively: the items of a literal, the operands of an operator, the parts of a template, the
  arguments of a spread (follow-up in `todo.md`).
- **Second round, after the review (2026-11-25).** A held plain variable is an unnamed row like any step (what
  `use held = top` is), so an `await` while another task may replace it invalidates it as its twin; the stricter
  case (`Held::replaced`) asks the places the held row designates as well as the first name of its syntax, so a
  root replaced under an alias (`use alias = items`, `use alias = box.cells`) is refused. Held through the same
  function: a spread argument (its value is checked with the other arguments, in the written order), the receiver
  of an optional call, a part of a template. **Decided not held, each a copy or a load made when it is evaluated**
  (programs: `reports/repros/held-references/review/positions/`): an item of an array literal, an item of a tuple,
  a field of an object literal, a callee read from a collection (a closure with no capture is loaded; one that
  captures heap storage is not verified), and a string variable read by a template part (the native suite's
  `textual-templates.fa`). Their `use` twin is refused: a known difference, their twin is a `let`.
- **Third round (2026-11-26), two claims of the second corrected.** A template part that is a variable of another
  type than a string is held like an argument (`"{items} {do { items = [8, 9]; 0 }}"` printed `[] 0` natively):
  the exemption is the type (a string is copied when evaluated), not the syntax "a variable". **An operand of `==`
  or `!=` is not compared from a value read when it is evaluated** when it is an element that is an array or an
  object (`rows[0] == [advance(rows) + 1, 2, 3]`: Bun `true`, native `false`): it is not held yet; `todo.md`.
- **The stricter case is every place on the path (decided by the lead, 2026-11-26).** Between the evaluation of a
  held reference and its use, nothing may invalidate it nor assign the place it designates or a place it goes
  through (the root, a field, an element, a union member): `team.members[renew(team)] = 7`,
  `rows[0][try replace()] = 9`, `holder.shape.sides[flip(holder)] = 7` and their argument forms are `REF013`, so the
  moment an engine loads a step is not observable. One check for targets and arguments (`assign_held`). **The bit
  stays**: inside a function and through local functions an assignment is known exactly (a write that is not a
  call), but the effects of a signature are `mutates` and `invalidates` paths, which do not tell an assignment
  from a change in place. Choice made: a callee's path assigns its place and everything below it, except a bare
  parameter (never replaced, `EFF006`), so root growth stays accepted and `mutates team` refuses every held field
  of `team`; a precise declaration (`mutates team.count`) is accepted. Choice made: the comparison is by the
  steps of the places, an index or a key that only may be equal is another one (the map whose other keys a later
  step adds stays accepted; `rows[i] = …` with an unknown `i` while `rows[0]` is held is not refused).

## F3. The IR oracle of the whole-program pipeline (forms/ir-oracle, 2026-11-25)

Task 3 of `design/resolved-forms.md` §7.3. Implementation details, decided by the engineer:

- **The manifest is `scripts/ir-oracle-inputs.txt`**: one input path per line, or `refused <path> <reason>`. Every `benchmarks/**/main.fa` that Git sees (tracked, or untracked and not ignored, so a benchmark not yet committed counts) must be listed; a listed path must exist; a refused file must still be refused (the run fails when one compiles, so the list cannot go stale).
- **The output is flat**: `<benchmark>.ll` (`binary-trees.ll`, …), the IR only; the executable and object are built in a scratch directory and discarded. The binary used, the commit (`--dirty` included) and the options are printed, not written into the directory, so two runs of different commits compare cleanly with `diff -r`.
- **The options**: `-O0 --overflow-checks=true --target=native --emit-ir`. The leak check (off) and the asynchronous runtime (each program's own choice) are the example's defaults, which have no explicit spelling; the script says so in its header. **Every `FA_*` variable is cleared** (after the review: `FA_COMPRESSED_LINKS=0` changed five files silently); the header lists those the compiler reads.
- **The compiler is the executable Cargo names** (`--message-format=json`), after the review found that `[build] target-dir` made the script run a stale binary; it must be newer than every source of its dep-info (`build.d`), else exit 2.
- **"The first differing function"** is the `define` around the first line `cmp` reports, in the "before" file; a blank or comment line between functions belongs to the next `define`; another line outside the functions is printed (`outside functions: …`); when one file is the beginning of the other, the first extra line of the longer one. Files present on one side only are listed as such. Any error (a directory or file that can't be read, Git failing) exits 2, never 0.

## E3c. A parameter its function consumes moves at its last use (moves/consumed-parameters, 2026-11-25)

A parameter whose type `TypeStore::consumes_parameter` accepts (a task, a value holding one: its caller moved it in) is owned by its function like a `let`: `may_move` (`check/moves.rs`) is the one test of a binding a store may move (a `let`/`mutable` whose copy copies memory, or such a parameter), read by `move_source` and by `note_use`, and `move_bodies` gives each function body the parameters its stores may move, which `Graph::build` defines at the entry of the body's graph. The liveness then decides their stores as it does a `let`'s: a return, a field of a literal, a declaration, an item pushed carries `MOVE` at a last use; a store in a loop, before a local function that reads the parameter runs, or of a value read by code that runs later keeps its copy (those programs are refused with `MEM002` for a move-only value). A resource parameter is borrowed (`consumes_parameter` says no): never moved. The native lowering and the JavaScript generator are unchanged: the IR of the 26 benchmarks, of `task-moves.fa` and of the async programs E3d broke is byte-identical, since the native rule already granted these moves. What still leaves without the flag is listed in `todo.md`, "What leaves without the `MOVE` flag".

## JavaScript temporaries are numbered across a nest of functions (task 11, javascript-nested-temporaries, 2026-11-25)

A nested JavaScript function (a local function, a lambda, an instance of either, a started block: everything generated through `Generator::in_function`) numbers its `$t` temporaries on from the function around it, which resumes after them. A temporary's name is therefore unique among the functions that can see it, so a captured `use` that reads through an outer `$t` is never shadowed by an inner `const $t` (it printed 4 instead of 3, or threw in the temporal dead zone). Siblings may reuse numbers: they don't see each other. At the module level (`FnCx::module_level`) nothing resumes, so every top-level function, method and instance still starts at `$t0` and no existing golden changed. Kept over naming temporaries through `Scopes::declare`: an inline temporary is declared at the start of its function, after the scopes it was allocated in are gone, so two of them could get the same name. Every name the generator invents and doesn't allocate (`temp`, `Scopes`) starts with `$`, which a Fa program cannot spell: the parameters of the generated functions (copies, formatters, drops, equalities, sums, the hot-reload and export-accessor setters: `$value`, `$a`, `$b`), rest parameters (`...$a` of a composition, `...$values` of a C binding, `...$arguments` of a promise wrapper), loop variables (`$key`, `$item`). Two of the old spellings hid a program's name (review of the task): a composition of a function named `a` threw a `TypeError` (`(...a) => b(a(...a))`), and the setter of an exported mutable named `value` discarded the write (`set v(value) { value = value; }`); the hot-reload setter had the same form. Untouched: an error class's constructor parameters (its field names; the body only copies them into `this`), and the names `Scopes` allocates, which see the enclosing scopes.

## Wave E, second part: what the reviews of 16:00 decided (lead, 2026-11-25)

- **Each evaluated step of a target is a reference held until the store.** `try rows[0][advance(rows)] = 7`,
  where `advance` deletes the row the first step designates, was accepted: Bun wrote the removed row, the
  compile-time evaluator the row that took its place, and a native lowering that computes the place first
  would write into freed storage. It is refused with the rule of arguments that alias (`REF013`), as
  `use row = rows[0]` followed by `row[advance(rows)] = 7` already is. Rejected: retaining the receiver in each
  engine (three implementations of a lifetime the language does not have).
- **A default value may read the parameters before it, not take one.** The body still owns them. The store
  of a parameter that cannot be copied, inside a default expression of its own function, is refused; a
  copyable one is copied.
- **A value that cannot be copied moves like any other.** The liveness's test accepts a type whose copy copies
  memory or a type that cannot be copied, for `let`s and parameters alike.
- **Moving a value invalidates the references into it** (E3e), and is refused while a delayed reader still
  reads it; **the bindings of a consumed parameter's pattern are owned** (E3f).
- **Generic code and types that cannot be copied** (E3g): one fact per type parameter of a declaration, "the
  body copies a value of this type", published in the interface; an instantiation binding it to a type that
  cannot be copied is refused, naming the copy. One body must be right for every instantiation, because
  JavaScript erases generics; ownership per instantiation is rejected for that reason.
- **K1's scope, revised.** `contains_key`, `len` and `clear` are not written until a client calls them.
- **The target of an assignment is checked as references taken where its steps are evaluated and used at the
  store** (17:15, after two reviews found holes in the list of cases from two sides). `rows[0][f()] = v` gets
  the verdict of its twin `use step = rows[0]`, `let index = f()`, `let value = v`, `step[index] = value`: the
  reference checker already refuses the twins (`REF001`), accepts growth of the root, and refuses a reference
  held across an `await` that lets a task invalidate it. The assignment did not ask it, because it counted the
  receiver as used where it is written, not at the store. One exception, stricter than the twin: a later step
  or the value that assigns the root variable of the target is refused (the engines load the old value).
  The oracle of this rule is differential: an assignment and its hand-written twin get the same verdict.
- **K2's result.** `value_origins` as a dense table of 96-byte rows: 2.3 to 3.0% less CPU at 2,000 files, 8 MB
  more peak memory of 280: rolled back by its own stop rule, and K1 does not land without a client. What the
  experiment says: a dense table pays for small rows present on most nodes, not for an 88-byte row of three
  vectors present on 57% of them. The next step is the row, not the table: intern the value (it is `Eq` and
  `Hash`) and keep a `u32` per node, after counting how many distinct values a unit has.
- **An argument passed by reference is held until the call** (E7d). `show(rows[0], advance(rows))`, where
  `advance` deletes the rows, is accepted today and natively reads freed memory. It is the assignment's defect
  for any call: the function that creates a hidden reference for a step of a target creates one for each
  argument passed by reference, used at the call.
- **A value that leaves through a result position leaves as it would written directly** (E3h). The store asks
  for the reachable results of the expression it stores (`if`, `when`, blocks, `try … catch`, `??`, `break`
  values) and treats each as the stored value, for the consumption check and for the move flag alike. E3c lands
  with a default value stored into its parameter by the code of `let`, so both are fixed at once.
- **A name the generator or its runtime brings into a module cannot collide with a name of the program**, by
  construction: it starts with `$`, or it is reserved in the scope where the program's names are allocated
  (so the program's name is the one renamed). The names allocated through `Scopes` keep their spelling: the
  rule is the absence of collision, not the prefix. The runtime's private bindings are reserved from its
  source, never from a list kept by hand (task 43).
- **A measurement's code lands only if it will be run again.** M4 answered its question (one value is 54% of the
  value origins; 16 to 20% are distinct per walk; 3.3 of 5.2 million lookups clone the row) with 212 lines of
  counters whose secondary counts the review found wrong: the answer is used (K3: the value interned, a `u32`
  per node), the counters are not landed.

## A captured reference reads the place it designates, in that place's layout (task 12, native-captured-map-reference, 2026-11-25)

- **Cause.** The native closure environment treated a captured `use` like any local, with the layout of its declared type (`repr_of(ty)`): `Integer?` for `scores.get("ana")`, `Human` for a `Columnar` element. But the frame binds a `use` to the place it designates, in that place's layout: a nullable address of an `Integer` entry, a `Row` of the columns. A local function read the entry as a stored optional and the row as an object: garbage (`c06c`), 0 (`c02c`). An escaping local function copied the place's bytes into a field of the type's layout: wrong values, or a copy of garbage (`stop: out of memory`).
- **Rule, for every kind of reference, in both environment forms.** A non-escaping closure (the frame's pointers) binds the captured address with the layout `shared_reference_repr` already computes for a top-level reference that functions read (`references.rs`): one mechanism for both. An escaping closure owns a copy taken at its creation and holds no reference (`defining-functions.md`, "Closures"; `reference-checking.md`): `captured_value` reads the place as a read of the name does (`optional_element` for a nullable address, a row as its object) and converts it to the type's layout. A `mutable use` is never captured (`REF011`); destructuring `use` is not analyzed yet (`AN001`).
- **Every binding that designates a place, not only `use` (review C1, 2026-11-25).** A non-escaping closure takes the layout of every capture from `shared_reference_repr`, which knows three kinds of declaration: a `use` (its call or place, and the aliases it follows, to a `use` or a loop item), a `for` item over a collection that is not a copy (`loop_item_repr`: `element_slot_repr`, a row for a columnar), and a parameter passed by pointer (`parameter_place_repr`, shared with the frame: a nullable element of an optional reference, a row through `reference_item_repr`). Anything else has the layout of its type. Checked and already right: destructured loop items and `when … as` bindings (copies or slots of their type), a narrowed optional reference (narrowing does not reach a local function: it is captured as an optional).
- **Programs** (`packages/cli/tests/programs/captured-reference-*.fa`, every engine): array items (read and written), map (`get` present and absent, `getOrInsert` written), set (`find`), pool (`add`, `find`), `Columnar` (`add`, `find`), fields (read and written), union payload and optional value, array and string slices, a callback and a local function passed to `map`, escaping local functions (map `get` present and absent, array item and its field, `Columnar` `find` with a `String`); loop items of every collection (the review's `k10`, `k18`, `k19`, `k20`, and growing and inline collections), a `when … as` binding, a reference parameter into a columnar. The map, set, pool, `Columnar`, callback and escaping ones were wrong on native, wasm and native-freestanding; the others stay as regression programs. The snapshot itself is the analyzer case `references/inline-array-local-closure-storage.fa`.

## K3. Interning `value_origins` adopted (2026-11-25)

- **Adopted (updating the rollback note).** Interning the walker's `value_origins` into `Walker::facts.origins` (`OriginStore`, exact single-walk lifetime, with constant non-hashed `EMPTY`/`OWNED` ids and a per-node `Vec<u32>` column, removing the 3.3M `evaluated_origins` clones) passed every behaviour check and cut CPU across every workload (**−4.2% to −6.1%** at 2,000 files 1 worker, **−6.3% to −10.9%** at 5 workers, **−3.2% to −7.8%** on `chain400.fa`, **−5.8% to −9.2%** on `plain400.fa`), as well as single-file peak RSS (**−8.2 MB** default / **−4.3 MB** `MIMALLOC_PURGE_DELAY=0` on `chain400.fa`; **−6.1 MB** / **−0.53 MB** on `plain400.fa`).
- **2,000-file RSS gate.** At 2,000 files (~4,000 nodes per unit), one in-flight walker's `value_origins` is ~415 KB on `main` vs ~83 KB interned, far below the 266–280 MB (1 worker) / 314–472 MB (5 workers) process RSS and its run-to-run swing. Paired RSS in two 9-pair release series (`fa-base` vs `fa-cand-vec`) was **+224 / +516 KiB** (default) and **−208 / +1,068 KiB** (`MIMALLOC_PURGE_DELAY=0`) at 1 worker, and **−26,204 / −1,228 KiB** (default) and **−2,372 / +12,772 KiB** (`purge=0`) at 5 workers. Replacing `Vec<u32>` with `FxHashMap<NodeId, u32>` was strictly worse on both memory (+9.1 MB default / +2.3 MB `purge=0` at 1 worker) and CPU. The 2,000-file peak-memory gate was the lead's error: throwing away −4% to −10% check CPU and −6 to −8 MB on large single files for ~0.5% flat memory at 2,000 files was wrong, so the lead adopted K3. To bring 2,000-file peak RSS down materially, memory work must target persistent multi-unit owners (`trees_cached`, `Session`, `Interface`s, `TypeStore`).

## Every top-level binding of the JavaScript runtime is reserved (task 43, javascript-runtime-private-names, 2026-11-25)

A standalone program inlines the runtime helpers it uses into its one module, so a helper's private top-level bindings (eleven today: `faJsonConvert` and six other `faJson…` functions of `system.js`, `faFieldSources` and `faBump` of `reactive.js`, `faLaterChannel` and `faLaterQueue` of `tasks.js`) shared the module with the program's names: a Fa function named `faJsonConvert` replaced the runtime's, and `Json.parse("1")` returned its result. The rule of task 11 holds by construction: a name the generator or its runtime brings into a module either starts with `$`, or is reserved where the program's names are allocated, so the program's name is the one renamed (`faJsonConvert$`; an exported function keeps its export name for the other modules). The runtime takes the second way: the extraction of the helpers (`runtime.rs`, `Helper::bindings`) reads every top-level declaration of a helper's code (a declaration at the start of a line, the form `bun fmt` gives), and `names::is_reserved` reserves them all, never a list kept by hand; the test `every_top_level_binding_of_a_helper_is_reserved` scans the tokens of every helper independently and fails on a top-level binding that is not reserved, and on a top-level declaration the extraction can't read (indented, destructuring, several declarators), on any `var` (a `var` in a block is a module-level binding: the runtime declares with `let` and `const` only) and on a backslash in an identifier (`fa\u004Ason`): rules of the runtime's style, since the runtime is our code, instead of a JavaScript parser (review of the task). The names `Scopes` allocates (`format`, `main`, …) already satisfy the rule and keep their spelling (the review of task 11 asked for `$` there too; the lead's answer: the rule is the absence of collision, not the prefix).

## E3h. A store consumes each reachable result of the expression it stores (store-consumes-branch-results, 2026-11-25)

A value that leaves through a result position leaves as it would written directly (the lead's rule). One enumeration, `Walker::for_each_stored_result` (`check/moves.rs`): the results of the stored value through `copies::result_inputs`, at any depth, skipping a node the checker flagged `UNREACHABLE`; itself for any other value. `note_store` (the copy sites the liveness gives `MOVE`) and `consume_local` (`check/foreign.rs`: the consumption of a move-only value, `MEM002` on a later use, a borrowed source refused) both read it, so every store, argument a call consumes, field of a literal, awaited operand and default value takes each result of a conditional, not the conditional as a whole. Two functions enumerated results: `result_inputs` (tree only) and `value_place_root`'s own arm for a loop's `break` values (`Analysis::loop_results`); `result_inputs` now takes the analysis and returns a loop's `break` values, and the second arm is gone. (`comptime/lower.rs` reads `loop_results` for its own lowering of a loop's value and stays.) An unreachable `break` was never recorded in `loop_results`. After the review (M1, M2): `check` records the flow's reachability on every node it checks (`UNREACHABLE` set or cleared, not only on block statements), and the results are visited without stripping groups, so a dead result in parentheses or in a `when` arm the facts rule out takes nothing; one visit (`for_each_stored_result`, no allocation for a plain value) serves the consumption and the copy site of a store (M3).


## A reference is held from where it is evaluated to where it is used (held-references, 2026-11-25)

The lead's rule (one mechanism for E7b's analyzer rule and E7d), and the implementation choices made with it:

- **One table.** A held reference is a row of `FlowState::refs`, keyed by a symbol with no name declared by the
  evaluated node (`SymbolTable::unnamed`); its state is made by `bind_reference`, the tail of `check_use` that both
  call. `hold` and `release` (`check/references.rs`) are the only entry points: the containers of a target's steps
  (`check_root_place`), the place of an assignment, the arguments and the receiver of a call, the container of an
  index read. A name is never copied: its own row is asked again at the use (`REF001`), whatever declared it.
- **Read steps too.** `(try rows[0][erase(rows)]).value = 7` evaluates its index inside a read, so the container of
  an element read is held until the element is loaded: without it the Pool and Columnar pairs of the oracle differ.
- **Loaded values are not held as arguments**: a flat value with no field, or a union of such values
  (`is_loaded`). `console.log(values.get(1), values.pop())` on integers stays accepted. Rejected: holding every
  argument as its `use` twin says (it refuses programs every engine runs right).
- **The replacement of a root is refused for arguments and index reads as for targets** (the lead wrote it for
  targets): `show(items, do { items = [8]; 0 })` passes the new array at compile time and the old one on Bun
  (`reports/repros/held-references/root-replaced-argument.fa`). The fact is `EffectEntry::replaces`, born with the
  write of a whole variable, kept by the replay of a closure's effects; a callee replaces a module-level variable
  when its effect path is that variable itself (not when the variable is its argument).
- **Not held**: the fields of a constructor (the native lowering makes the field's own copy in the iteration that
  evaluates it, `lower/objects.rs`, `object_literal`: `owned_as`; Bun and compile time agree on the probe). Not held
  and not verified natively: the items of a literal, the operands of an operator, the parts of a template, the
  arguments of a spread (follow-up in `todo.md`).

## Wave E, third part: the held references, and a gate the lead wrote wrongly (lead, 2026-11-25)

- **The held reference is a row of the table of `use`.** The mechanism decided at 17:15 was implemented by a
  second engineer in ninety minutes after four rounds of case patches by the first: `hold` gives an evaluated
  node a symbol with no name and its state through the tail of `check_use`; `release` asks a named reference's
  own row again, whatever declared it, and reports an unnamed one at the operation that invalidated it. The
  callers are the steps of a target, the three assignment forms, arguments and receivers, and index reads;
  nothing is held unless a later sibling can run code. Its oracle (the reviewers' pairs: an assignment or a call
  against its twin written with `use` and `let`) shows no pair accepted on one side and refused on the other,
  except the decided stricter case (a later step or the value that assigns the root).
- **Positions not yet covered are a second task, from a list**, not more cases found one review at a time:
  literal items, operator operands, template parts, spread arguments, factory calls, optional method receivers.
- **K3 is adopted against its own gate.** The task said: roll back unless peak memory at 2,000 files goes down.
  It did not (flat, inside the swing), and the engineer and the reviewer rolled it back correctly. But the same
  measurements show the check 4 to 8% faster on every workload, memory 6 to 8 MB lower on large files, and
  identical diagnostics. Speed of checking is the first design rule: the gate named the wrong quantity. A gate
  says what must not get worse and what must get better **among several quantities**, and the lead reads the
  whole result before applying it.
  The lead's own series on the final head, machine quiet (load 1 to 3, nine alternating pairs): at 2,000 files
  with five workers, the configuration the 512 MB rule is about, peak memory 472 → 435 MB (every pair lower, by
  12 to 60 MB) and CPU −5.8%; with one worker CPU −2.9% and memory +14 MB (280 → 294 MB, a steady difference,
  not explained: a question for the performance track, far from the limit); `chain400.fa` −8 MB and −2.2% CPU,
  `plain400.fa` −6 MB and −5.0%.
- **A held step is a place, and its loads happen at its use** (native, E7b). `team.members[renew(team)] = 7`,
  where `renew` replaces the array of the field, is accepted (its twin with `use members = team.members` is, and
  writes the new array on Bun and at compile time); the native lowering loaded the array's header before the
  index and wrote the freed one. `index_place` computes the receiver's place, evaluates the index, then loads.
  A step that designates an element is an address into a buffer: the analyzer refuses what would invalidate it.
- **A value that cannot be copied is taken only from a place its taker owns** (E3i, from the review of E3h): the
  consumption check recognizes a name or a field of a name by syntax and lets every other form through as if it
  were a fresh value (an optional chain, a field of a conditional target, a call returning a reference: double
  destruction or a crash natively). It is decided by the resolved origins of the result: fresh, or a whole
  owned place written as a name or a chain of fields of a name (parentheses included), the only places every
  engine gives up, which is then taken; any other value that designates storage is refused, and the message
  names the owning removal operation to use, or, for an owned place reached through a conditional target or
  an optional chain, the direct form (`if flag { holder.tasks } else { … }`, `when holder is { none => …;
  else => holder.tasks }`). *Corrected 2026-11-26 (E3i, lead):* the first wording took those two forms too;
  no engine gives a place up there, and widening it is an engine task.
- **The JavaScript runtime's style is checked, not parsed.** A top-level declaration of a runtime chunk declares
  one name in a form the extraction reads; `var` and escaped identifiers are refused. (A simpler rule exists if
  this guard grows again: reserve the prefix `fa` followed by a capital for the runtime, and rename any such
  name of a program.)

## Blaze: not a tool for this workspace now; five measured steps for Fa's own edit-to-run time (lead, 2026-11-26)

The owner asked whether Blaze (github.com/indexable-inc/blaze: Rust rebuilt in milliseconds by compiling only the
changed functions) should build this workspace, and whether its ideas can give the Fa compiler fast incremental
builds. The reading is [`reviews/reading-blaze-2026-11-26.md`](reviews/reading-blaze-2026-11-26.md).

- **As a tool: no, for now.** Its measured peak memory on Linux x86-64 is 5.8 to 7.6 GB for projects of our size
  (helix, nushell, biome), per project instance, and five or six engineers build in separate worktrees on 30 GB;
  it compiles with its own nightly and its own front end, so clippy, the `deprecated` boundary and the
  compile-fail tests still need cargo at every landing; and its repository head is a rewrite in which `build`
  does not exist and `run` and `test` write no executable, while our suites launch `fa` and `fa-native`
  thousands of times. What costs us is elsewhere: build directories of 27 to 51 GB per bench (stale variants of
  our own crates, full debug information, no `[profile]` section), which is task 46.
- **For Fa's compiler: the central idea is already there** (an interface hash per unit, objects keyed by
  source, the dependencies' interface hashes, options and the whole-program facts actually read). The reading's
  list of what not to take is adopted: no resident process holding gigabytes, no second linker or code
  generator, no migration of a running native program's state.
- **Adopted as tasks, in this order, each a measurement with a gate before any mechanism:** the time from a
  saved file to the first output, by stage, on a 100-file package (the watcher polls every 150 ms today); the
  identity of the compiler in the key of a cached object, computed, not bumped by hand (it was task 20); a
  bounded reuse of the previous analysis between two native builds; an oracle that compares an incremental
  result with a clean one over a sequence of edits; and a census that says whether compiling one function alone
  would beat the file as the unit. **The file (or the cycle of files) stays the unit of recompilation** until
  that census says that unchanged bodies cost more than 20 ms and 30% of an edit.

## Between the evaluation of a held reference and its use, nothing may assign what it goes through (lead, 2026-11-26)

Reverses the sentence "a held step is a place, and its loads happen at its use" written above the same night.
That sentence followed the twin faithfully (`use members = team.members` survives `team.members = […]` and sees
the new array), and each instance then cost an engine: the native lowering had to load a header after the index
(and nearly lost a vectorization), JavaScript loads the old element (`rows[0][replace()] = 9` prints differently
on Bun and natively), a `Bytes` field differs the same way, and a union member switched by a later operand
crashed natively. The rule that needs no engine: **a later step, a later argument or the value may neither
invalidate a held reference nor assign the place it designates or a place it goes through** (the root, a field,
an element, a union or optional payload on its path): `REF013`, fix: compute it first with `let`. The moment a
step's content is loaded is then not observable. It is the stricter case already decided for the root variable,
generalized; an assignment or a call is never looser than its twin, and is stricter exactly here. Still
accepted: growth of the root by a later step; a later operand that adds other keys to a map of which an entry
is held (map slots are stable; natively the map type of such a step counts as referenced).

## Workspace build profile, stale artifacts and shared caches (task 46, 2026-11-26)

- **Profile**: add `[profile.dev]` with `debug = "line-tables-only"` in the root `Cargo.toml` (inherited by
  `[profile.test]`). Measured across three runs each (`taskset -c 0-6`, `CARGO_BUILD_JOBS=6`, LLVM enabled):
  cold `cargo build -p fa` drops from 20.68 s to 17.90 s (−13%), incremental rebuilds after touching
  `packages/analyzer/src/lib.rs` or editing a body in `check/moves.rs` drop from 21.35–26.67 s to 2.12–3.14 s
  (−87% to −91%), `target/` shrinks from 4.75 GB to 2.28 GB (−52%, `fa` 229 MB → 78 MB, `fa-native` 252 MB → 100 MB),
  test run times stay unchanged (`fa-analyzer` 14.11 s vs 15.44 s, `programs` 73.71 s vs 73.40 s), and panicking
  test backtraces keep full file and line locations.
- **Rejected alternatives**: `[profile.dev.package."*"] debug = false` saves only 3.4% disk and 0% rebuild time
  because ~97% of debug information is in our own workspace crates; `split-debuginfo = "unpacked"` is slower
  cold (21.95 s), slightly slower incrementally (2.68–3.59 s), larger on disk (2.92 GB) and spawns 26,840 `.dwo`
  files; `opt-level = 1` for our crates speeds up `fa-analyzer` runs (14.1 s → 3.9 s) at the cost of 2.6× slower
  cold builds (53.37 s) and 30.8–52.5 s incremental edits, losing on edit-test loops.
- **Linker**: `rustc 1.100.0` already invokes bundled `rust-lld` (LLD 23.1.5) by default on `x86_64-unknown-linux-gnu`.
  With `debug = "line-tables-only"`, linking `fa` and `fa-native` takes 0.28–0.29 s each (down from 4.16 s), so
  installing `mold` would save at most ~0.2 s per rebuild and is not worth adding a host dependency.
- **Target directory hygiene**: Cargo 1.100 stores per-unit hash directories under `target/debug/build/<crate>/<hash>/`
  and never prunes superseded variants of our own crates. Run `cargo clean --workspace` (which removes only our nine
  workspace crates' `build/` and `incremental/` artifacts while preserving compiled registry dependencies) at the
  start of each task, or prune `target/debug/build/fa*` and `target/debug/incremental/` entries older than a task
  when disk exceeds a threshold.
- **Shared dependency cache (`sccache`)**: not worth setting up for `fa` builds. Measuring `cargo build -p fa` cold
  vs after `cargo clean --workspace` (all registry dependencies precompiled) shows 20.68 s vs 18.64 s — dependencies
  compile in parallel with `fa-parser`/`fa-analyzer` (the critical path is our own crates) and save only 2.05 s (10%).

## Generic copies from the copy decisions (E3g, second cut, fix/generic-copies-from-transfers, 2026-11-26)

- **The fact is collected, not derived** (lead's decision for this cut). A type parameter is copied by its declaration's body when one of the copies the compiler decides there is of a value that *owns* a value of the parameter (`TypeStore::owned_params`: the parameters that make the canonical ownership walk answer `Dependent`, so a function signature, a reference or a shared handle owns none): a stored value of `copy_sites` whose `lower::copies::transfer` is `Copy` or `Share` (the worst case is an `Item` that can't be copied, for which a second holder is a second owner), an explicit `copy` (`check_copy`), a capture of a closure that escapes (`snapshot_closure`). Collected in `finish_copied_params` (`check/copied_params.rs`), after `finish_moves` (it needs the `MOVE` flags), which then propagates the fact along the bindings, checks them and writes `Interface::copied_params` into the interface already published (as `finish_tasks` writes `async_summaries`).
- **Refused where a parameter is bound to a type that is `TypeStore::is_unique`** (the canonical query: a guard, a worker, a subscription too), `MEM003`, the message naming the copy's line and, when it is another file, its module.
- **The parameters of a generic function type are copied** (proposed by the engineer, **decided by the lead** after the review, 2026-11-26; the rule is in the public part of `memory-management.md`): the body of the function given for it is not known where the type's value is called, so `transform(task)` inside `apply = (transform: <Value>(value: Value) => Value)` is refused, and `apply(same)` is accepted. Refusing the function given instead refused every `describe(identity)` of the repository (11 cases). Consequence: a value of a generic function type is never called with a type that can't be copied, even when the function given only reads (`generic-copies-resources.fa`); a function type that says it doesn't copy was the other option, not taken. The reader (`design/reviews/repros/generic-copies/function-type-reader.foreign.fa`, which only reads and printed `8`) is a known false refusal; the message says the way out: a function type without generic parameters.
- **The last use of a local that owns a type parameter's value moves** (`may_move`, `check/moves.rs`): an instantiation may own memory or be unique. Without it every `let first = make(); first` was a copy: the trunk deadlocked on Bun with a task and destroyed a resource twice. The JavaScript goldens and the native IR of the 26 benchmarks are unchanged (the native lowering already moved there by its own rule).

## A value that cannot be copied is taken only from a place its taker owns (E3i, 2026-11-26)

- One function, `taken_root` (`check/foreign.rs`), replaces the syntax cases of `consume_result` and
  `report_item_moved_out`: a name or a chain of fields of a name is taken as before (its root symbol decides
  owned, borrowed or not owned; the resource holder above a field is found on the place, `resource_holder`);
  any other result is fresh when `places_of` gives no place and its origins have no bound and aren't opaque,
  and refused (`MEM002`) otherwise. The message is chosen from the places: an item step names the collection
  and its owning removal (`take(index)`/`pop()`, `take(key)`, `take(value)`, `take(…)`); all places owned
  roots through fields names the direct form; otherwise the storage is someone else's.
- `places_of` designates through an optional chain as through an access (`holder?.tasks` designated nothing,
  so it looked fresh). IR of the 26 benchmarks unchanged.

## Operands are held until their operation runs (operands-held-by-default, 2026-11-26)

The rule decided by the lead (an operand is stored when it is evaluated, or read by its operation and held until
the operation runs; the default is "held") is one frame per expression in `Walker::check` (`check/references.rs`:
`open_operands`, `before_operand`, `after_operand`, `close_operands`). Decided while implementing it:

- **The frame is the call of `check`, not the syntax of the parent.** Every expression checked while a frame is the
  innermost one is its operand, whoever walks it, so the calls with their own argument walk (`Array<T>.from`,
  `Set.from`, conversions, `pick`/`omit`) hold like the others, and a handler's order of checking is the evaluation
  order: the written order, named arguments included (the lead's decision; generated in both orders).
- **Not one operation** (a frame that holds nothing and hides its children): `Module`, `Block`, `Do`, `If`, `When`,
  `While`, `WhileLet`, `For`, `Loop`, `Watch`, `Test`, `Function`, `Lambda`, `Catch`, `and`/`or`, `??`, `let`, `use`,
  `reuse`, and the assignments (their target keeps `held_target`). A leaf (a literal, a name) opens no frame.
- **Stored**: the items of an array, tuple or object literal and the fields of a constructor; a value spread in a
  literal is read, and held (`review/positions/array-literal-spread`). A template part keeps part 1's rule (a string
  variable is copied) until the decided conversion at evaluation lands (`todo.md`).
- **`is_loaded` grows by evidence only, and natively the evidence is a run with the leak check at -O0 and -O3**
  (`cargo run -p fa-codegen-llvm --example build -- file.fa --target=native -O0 --leak-check --run`; the lead's rule
  after the review): a plain run reads freed bytes that are still there. A function is **not** loaded: with the
  leak check, `apply(actions[0], replaceFirst(actions))` crashes at -O0 and prints garbage at -O3 (the closure is
  not retained when it is evaluated), so a callee or an argument of function type read from a collection is held
  like any operand. **An optional is not loaded either**: `values[0]` of an `Array<Integer?>` (and `Boolean?`) read
  before a later operand deletes it prints `none` natively with the leak check at -O0 and -O3 (Bun: `7`; `get(0)`
  is right), so a union with `none` is held; `collections/inline-array-variants.fa` reads its `get`s first with
  `let`. Proved loaded with the leak check: `Integer`, `Boolean`, an enumeration member, a union of integer literals
  (`/tmp` programs of the task, listed in its report). Not added either: `String`, a whole variable a later operand
  replaces.
- **A `copy` is a store**: `copy rows[0] == […]`, `[...copy rows[0], advance(rows)]` hold nothing (a fresh value).
- **The evaluation order is the written order, and the checker follows it**: `check_is_in` checks the value first
  when the collection runs code (otherwise after it, for its expected type: nothing runs in between). The generated
  table has a row per operation kind of `Walker::check`, and a test fails on a kind with no row nor a listed reason.
- **A call releases before its own effects** (`release_operands`), so its effects never stale its own operands; its
  two rounds of lambdas restart the frame (`operands_snapshot`, `restore_operands`).
- **Refused now, right on today's engines**: `Array<Integer>.from(rows[0], capacity = shrink(rows))` (the engines copy
  the source before the capacity runs): refused as its `use` twin is, by the rule; no exception by position.
- **Cost**: `fa check` of `chain400.fa` and `plain400.fa` within 1% of `main` (`runs_nothing` is asked only while an
  operand waits; leaves open no frame; the pending operands of all frames share one vector; whether an operand is a
  `copy` is asked only when it is held; the frame functions are `#[inline]`).

## Wave G: the build profile, and three designs approved before their code (lead, 2026-11-26)

- **The workspace builds with line tables only** (`[profile.dev] debug = "line-tables-only"`, task 46, measured
  alone on the machine): a rebuild after an edit of the analyzer goes from 21–27 s to 2–3 s, the link from 4.2 s
  to 0.3 s, `target/` is halved, the test run times do not change, and a panic still shows file and line.
  `opt-level = 1` does not pay back its build time; a shared cache for dependencies saves two seconds of a cold
  build; another linker saves a fraction of a second: none is set up. Each task starts with
  `cargo clean --workspace`.
- **A template part is converted to its text when it is evaluated, on every engine** (E9). `"{items}
  {grow(items)}"` prints the old array on Bun and the grown one natively. JavaScript converts each part as it
  is evaluated; the native lowering and the compile-time evaluator will too. A template is then a sequence of
  stores and its parts need no holding. Rejected: temporaries in JavaScript to imitate the native order, and a
  refusal by position in the analyzer.
- **What may be taken is what every engine can give up** (E3i, correcting the sentence written the night
  before): a value that cannot be copied is taken from a whole owned place written as a name or a chain of
  fields of a name. Reached through a conditional target or an optional chain it is refused, and the message
  gives the direct form. Widening it would be an engine task nobody has asked for.
- **Operands are held by default** (the design of the engineer of the held references, adopted): a frame per
  operation in the walker's `check`; the exempt kinds are control flow, bodies that run later, short-circuits,
  assignments (their own frame) and stores; a type is "loaded when evaluated" only with a program per engine
  that proves it (function types yes; strings not yet: no sanitizer on this machine can prove a freed string
  was not read).
- **The fact "a generic body copies its type parameter" is collected, not derived** (E3g, second cut): from
  the transfers of `lower/copies.rs`, the explicit `copy` and the captures of an escaping closure.
- **Instantiating a generic function type with a type that cannot be copied is refused** (E3g, decided on the
  review's question): the function behind a value of type `<Item>(Item) => Item` is not known where it is
  called, and the type promises nothing about copies. The other rule (a generic function given for such a type
  must copy nothing) refused eleven ordinary programs. A reader that only reads is refused too: a known false
  refusal, whose message says to give the function a concrete type.
- **"Loaded when evaluated" is proved natively only with the leak check**, at -O0 and -O3. A plain run reads
  freed bytes that are still there: it "proved" that function values are loaded when they are not (a freed
  closure was read).
- **A module-level value is not a place a function owns**: nothing is taken from it.
- **The items of a literal are stores for the take check too** (they were for the liveness since the literal
  stores): one function decides what a store may take, wherever the store is written.
- **A task's bench is a folder copied from a warm template, not a git worktree** (owner's proposal, 2026-11-26,
  measured the same morning): after a build, a copy of the folder recompiles nothing (Cargo's fingerprints are
  relative to the workspace; `cp -a` keeps the dates), a commit made in the copy is fetched from the original
  with `git fetch <folder> <branch>`, and deleting the folder leaves nothing behind. A worktree starts with an
  empty build directory and freshly dated sources, so it always starts cold. The copy uses
  `cp --reflink=auto`: instant on a copy-on-write file system, seconds on ext4.
- **Optionals are not "loaded when evaluated"** (the operand task): natively an indexed `Integer?` printed
  `none` after a later delete where Bun printed the value; the refusal is the safe side and the native defect is
  recorded.

## `reactive` becomes `state`; `derived` stays (owner, 2026-11-30)

- **`state` declares a mutable value that can be observed** (`state count = 0`), and a field that can be
  observed on its own (`{ state count: Integer }`). It replaces `reactive`, which is now an ordinary name.
  Decided by the owner.
- **`derived` keeps its name** (owner, on the lead's recommendation). `state` / `derived` / `watch` is the
  vocabulary of Svelte 5 (`$state`, `$derived`, `$effect`), the closest precedent to the planned frontend, and
  `derived` says what the value is: derived from state. Rejected:
  - `reactive` for derived values: in Vue, `reactive` declares mutable state, the opposite role, which would
    surprise JavaScript developers; and every value of the feature is reactive, state included.
  - `computed` (Vue, Angular, Preact, MobX, `Signal.Computed` of the TC39 proposal): the most common word, but
    Fa already says "computed at compile time" for its `@` code, and `computed` is a common variable name.
- **`state` is a contextual keyword**, like `type` and `derived`: a keyword only when a name follows it
  (`resolve_contextual_keywords` in `packages/parser/src/tokenize.rs`). `state` stays an ordinary name
  everywhere else: `let state = …`, `pool.state`, and the `state` field of `WorkerPool` in
  `advanced/concurrency.md`. The website's grammar colors it as a declaration only before a name that is not a
  word operator (`if state is none` stays plain).
- **Words**: a *state value* is declared with `state`, a *derived value* with `derived`; both are the
  **reactive values** (the umbrella word of `advanced/reactivity.md`, which keeps the name of the feature).
- **Code**: the syntax names follow the keyword (`TokenKind::State`, `Node::State`,
  `VariableDeclarationKind::State`); the analyzer's semantic names (`SymbolKind::Reactive`,
  `BindingKind::Reactive`, `FieldFlags::REACTIVE`, the `reactivity` modules, the runtimes' `reactive.js` and
  `fa_reactive_*`) keep theirs: they name the category, reactive sources, not the keyword. Every text a user
  sees says `state`: diagnostics, the type display (`{ state count: Integer }`), the formatter, the language
  server's completion and outline, and the reserved names of `fa bind`.

## M4. The native lowering moves a local only where the analyzer decides it (ownership-native, 2026-12-01)

Task M4 of the ownership plan, with the ownership prerequisites the owner authorized. The native backend's private liveness (`is_last_use`, `is_returned_local`, `exclusive`, `reassigned_after`: 280 lines) is deleted; `movable_local` and `collection_returned_binding` read `copies::is_move` after their vetoes of representation and storage. Implementation choices:

- **One authority, two existing facts.** `MOVE` (the liveness, at a store) is an optional move of a copyable value and the move of a unique one; `moved_reads` is a unique value's place given up. No new per-node protocol and no second liveness. Every native proof success at the base was logged with the analyzer's reason (scratch instrumentation, not landed): 105 records; 57 are now analyzer facts, the other 48 are listed below.
- **Task combinators take their argument like an argument a function consumes** (`move_handles` instead of `move_tasks`'s own `consumed` entry): a consumed parameter, a field of an owned local (moved out) and each branch result are taken, a borrowed array (`use`, loop item) is `MEM002`. The base accepted these and natively copied the array of tasks (`Task.all(holder.tasks)` crashed).
- **A map literal's key and value take what can't be copied** (`check_map_literal` skipped the consumption): a unique value stored there is consumed (`consume_local`, key then value). They are not move sources: the first version made them literal stores, and the implementation review showed that JavaScript then shares a copyable value with an earlier immutable binding (`let saved = values` shares; the map's later write changed `saved`: `moves-after-a-share.fa`).
- **A replaced binding's life ends at its last read** (the M3 workaround is gone): `x = T { next = x }` and `x = x + text` move. The one assignment that keeps the old value's storage, `x = []` on a growing collection (its memory is kept, `growing-collections.md`), is a use of the old value, so `let duplicate = segmented` before it stays a copy and `capacity-reservations.fa` keeps its capacity. The native assignment of an array read from a place copies into the local's own block only when no read of the local moves (`moves_out`, from the same analyzer facts); otherwise the old block may already belong to another owner (a null header crashed). Reassigning a moved-out unique local is refused by `MEM002` already, so no native path reinitializes one.
- **A conversion between text and bytes stores its source into its result** (`takes_source`, beside `stores_arguments`: the receiver of `String#toUtf8` and `Bytes#toArray`, the argument of `Bytes.from` and `String.fromUtf8`): the native conversion takes a dead source's buffer (`utf8_conversions_consume_only_temporaries_and_dead_locals`), and JavaScript builds a new value there anyway.
- **The left operand of a `String` `+` is stored into the result** (a copy site), so `first + second` and `text = text + piece` grow the left buffer in place when it is dead. `owns_memory` counts string literal types (recursive values stay out for the same JavaScript sharing reason: `moves-after-a-share.fa`).
- **Moves no longer made natively** (each a copy now; the analyzer is conservative or the move was unsound): values pinned by `read_later` (15, including `read-later-started-places.fa`, which now runs on native, wasm and freestanding), pattern bindings (9), a source read later (or by an earlier argument of the same call) (3), and the optional transfers listed in `todo.md`, "Moves the analyzer does not grant" (`Bytes` locals and their conversions 9, map-literal entries 5, printed `Bytes` 3, recursive values 2, unstored `??` operands 2).

## Recovering safe moves after M4 (recover-safe-moves, 2026-12-01)

Follow-up to M4 (`5b23d439`), keeping the analyzer as the single authority for every move while restoring every safe move M4 lost and closing the pre-existing JavaScript share-then-move soundness bug. Implementation choices:

- **Two move flags and one sharing set (`Analysis::shared_bindings`).** JavaScript shares immutable bindings (`let saved = values` does not copy), while native lowering gives every local independent owned storage. Collapsing both onto one bit forced either unsound JS aliasing or avoidable native heap copies. The analyzer now computes:
  - `Analysis::shared_bindings` (`copies::is_shared`): every local whose JS runtime object may be shared with another binding, pattern binding, thrown error payload, or escaping closure, computed in one strictly O(V + E) adjacency-list + worklist pass (`compute_shared_bindings` in `check/moves.rs`). JavaScript's `is_owned_local` also refuses to treat any shared binding as exclusively owned on `return`.
  - `NodeFlags::MOVE` (`copies::is_move`): an exclusive logical move valid on both JavaScript and native (`!read_later && !shared_bindings && !storage_only`), keeping `Transfer::Copy` in JS whenever a binding is shared.
  - `NodeFlags::STORAGE_MOVE` (`copies::is_storage_move`): an independent-storage move valid on LLVM (`!borrowing_read_later && !owns_unique`), read by `movable_local`, `moves_out`, `collection_returned_binding`, and `regions.rs`.
- **Owner-root provenance across aliases and `when ... as`.** `use`, `reuse`, `for`, and `when ... as` arm bindings resolve transitively to their owner roots (`owner_roots` during the walk and monotonic `alias_all_roots` post-walk; `note_pattern_binding_roots` records `when ... as` subject roots). Every later reader (direct-called local function captures, `start do`, `watch`, `derived`, and escaping `View::Lambda` captures) resolves through owner roots so an alias capture cannot escape liveness or sharing tracking.
- **Escaping `View::Lambda` vs borrowing readers (`read_later` vs `borrowing_read_later`).** Native escaping `View::Lambda` expressions copy their captures into a heap environment at creation time, so moving the outer local afterward is sound on native (`STORAGE_MOVE`) while JS retains `Transfer::Copy` via `shared_bindings`. Borrowing readers that reference the outer frame (`start do`, `watch`, `derived`, module-level reads, and direct-called local functions) stay in `borrowing_read_later` (or CFG liveness) and block both `MOVE` and `STORAGE_MOVE`.
- **Recovered categories and prerequisites:**
  - `Bytes` and `Rec` added to `owns_memory`; map literal keys and values promoted to `note_copy_site`; `View::Destructuring` (`let`/`mutable`) bindings defined in CFG evaluation order with conditional defaults and failure edges (JS `bind_element` and `bind_nested_element` copy present mutable-RHS branches and absent place defaults without leaking outer `copy` flags across nested defaults).
  - Unstored `??` operands of concrete copyable owning types registered via `note_storage_move_site` (`STORAGE_MOVE` only; never consumes unique values or triggers `MEM003`).
  - Refined `borrowed_call` in `check/moves/graph.rs`: keeps `View::Spread`, `element_view` calls, `PLACE` reads, and boxed unions (such as `Integer | Boolean`) borrowed across later arguments, while allowing unboxed non-owning scalar reads (`bytes.length`, `arr.length`) to finish without pinning a later move/conversion of the same local, and skipping `storage_only_sites` when materialized before a chained call.
  - Native `views.rs::split_view_holder` vetoes split-string views when any read of the source moves (`is_storage_move || moved_reads`); `tables.rs` unwraps `self.ungrouped(item)` on map literal pairs while owning and registering the key for unwind cleanup before evaluating the value, eliminating the temporary tuple double-copy without shifting key evaluation order; `text.rs::print` drops the obsolete `fa_bytes_own` snapshot copy on printed `Bytes` so `console.log(bytes)` borrows zero-copy.
- **53-record accounting and measurements.** Against M4's parity table (`parity-final-joined.tsv`, 48 historical + 5 in `moves-after-a-share.fa` — 1 `Rec` read + 2 `Bytes` reads each queried twice): the planned classification is **44** recoverable safe moves, **3** eliminated printed-`Bytes` copies, and **6** genuinely unsafe moves retained as copies (`T-STR-31.fa:2`, `bytes_argument_lifetime.fa:2`, `async-frame-strings.fa:24`, `special-names.fa:23`), verified across all 22 unique fixtures and targeted per-function IR checks. All 26 whole-program IR oracle benchmarks match base byte-for-byte; O3 heap benchmarks improve by −18.4% to −52.0% vs base M4 (and `map-entry-heap` beats pre-M4); all five existing check-time gates stay within +3% and `share100`/`200`/`400`/`800` scale linearly in interleaved CPU-7 measurements.

## An object cache for whole modules (perf/llvm-object-cache, 2026-12-01)

- **What**: `Options::object_cache` (a folder, off by default) lets `compile.rs::with_module` reuse
  the object of a module handed to LLVM as in an earlier compilation: the verified module is
  hashed before any pass, and a hit skips the pre-passes, the pipeline and the emission. Linking
  always runs (the object does not depend on it). The LLVM test harnesses (`codegen-llvm`
  `programs`, `division_boundaries`, `inline_array_matrix`; `cli` `string_differential`,
  `reference_matrix`) set it to `$CARGO_TARGET_TMPDIR/fa-objects`; `fa build` and `fa run` don't.
- **Key** (revised: the emission's fingerprint and the LLVM loaded, see "The object caches are
  keyed by the emission code and the LLVM loaded"): `units::options_key` (the compiler's `VERSION`, the runtime's IR, the target, the
  optimization level, size, overflow and leak checks) with `SplitOptions::default()`, the format
  constant `OBJECT_CACHE_FORMAT` (bump it when an entry changes meaning), the LLVM version, the
  resolved asynchronous mode, and the module's bitcode (the program and the runtime linked in).
  One `StableHasher` for both caches. Not cached: the JIT (in-memory objects) and `emit_ir`.
- **The backend's fingerprint (lead, after the review)**: option values are not enough, the code
  that interprets them (pipelines, pre- and post-passes, target machines, the shim) changes too.
  `build.rs` hashes every file of `src/`, `shim/` and `runtime/` and the workspace `Cargo.lock`
  (with `rerun-if-changed` on those folders: no list of files to maintain) into
  `FA_BACKEND_FINGERPRINT`, which `VERSION` holds: all three caches (whole modules, units,
  runtime) miss after any edit of the backend. An edit of the analyzer, the JavaScript generator
  or the tools keeps them warm. The script now runs on every backend edit, so it compiles the C++
  shim again only when the shim or its command changed.
- **`Options::object_cache` stays `Option<&'static Path>`** (the review's minor point): `Options`
  is `Copy` and copied by value in about a hundred places; every wired folder is a literal
  (`concat!(env!("CARGO_TARGET_TMPDIR"), …)`), so nothing leaks outside the cache's own tests.
- **Entries**: `<target>-<key>.o`, the object followed by an 8-byte checksum; a missing,
  truncated or corrupted entry is a miss and is written again (unique name, then `rename`).
  The first use of a folder in a process removes the entries not used for 7 days; a hit
  touches its entry. A refusal after optimization (floats on the freestanding target) stores
  nothing and is computed again each time.

## The workspace's test binaries run concurrently (concurrent-test-binaries, 2026-12-01)

- **`just test` (`scripts/test-workspace.sh`) runs what `cargo test --workspace` runs, the binaries at once**:
  at most `FA_TEST_JOBS` (default 3, one agent's share of the machine), each binary one process run as cargo
  runs it (its package's folder, `CARGO_MANIFEST_DIR`), the doc tests as one more job. A script and not
  cargo-nextest: nothing to install, and since every binary stays one process the limits a harness shares
  between its tests (`RUNNING`, `RUNNING_PROGRAMS`) keep bounding it; nextest runs each test in its own
  process and would need the same limits stated a second time as test groups.
- **`-p <package>` selects, as for cargo** (tooling-leftovers, 2026-12-09): the packages named by `-p`,
  `-p<package>`, `--package <package>` or `--package=<package>` replace `--workspace`, for the build and
  the doc tests (`-p fa --doc`, its key); without one the script passes `--workspace`, and `--exclude`
  keeps its meaning there.
- **The longest first, from measured durations** (`target/test-workspace-times.tsv`, written by every run
  without test arguments), not from a list kept in the script: it follows the harnesses as they change. A
  binary without a recorded time starts first, so a new long binary is never started last. With three jobs the
  wall time is the longest binary's (the LLVM `programs` harness, measured: 1,602 s of a 1,602 s run under a
  load of 20).

## E3k. Every store is seen (the lead, 2026-12-01)

Implemented by the lead at the owner's request, design first. The rule in one sentence: **whatever puts a value into a new owner is a store, checked by the mechanism every other store uses**, and its oracle is its twin written with `let`, `copy` or `push`. Each form, and the decision taken for it:

- **A copy of what the source holds.** A spread (`[...rows]`, `{ ...holder }`), a built-in that builds a new collection out of the items of its source (`builtins::effects::copies_items`: every collection's `from`, `filter`, `sort`, `reverse`, set algebra, `Iterator#toArray`) and each binding of a `let`/`mutable` destructuring pattern are checked as an explicit `copy` (`Walker::copies_unique`, shared with `check_copy`): a unique value is `MEM003` there, and a generic body copies its type parameters (the E3g fact covers them with no new code). Twin: `[...rows]` gets the verdict of `[...copy rows]`. Rejected: taking the source at its last use (a move through the spread or the pattern). JavaScript would give the objects up, but no LLVM lowering transfers a spread's items or a part of a destructured value (native refuses an array spread of resources, destroys a destructured object's resource twice and a fresh tuple's resources before reading them; Bun never destroys a fresh tuple's), and E3i's rule holds: what may be taken is what every engine can give up. The messages give the direct form (`let handle = holder.handle`, `pop`, `take`, `deleteWhere`).
- **A built-in that keeps its argument** (`builtins::effects::stores_arguments`) includes `Channel#send` and `trySend`: the value is a copy site like an item given to `push` (a borrowed resource is `MEM002`, an owned one moves into the channel, a generic one is copied). Checked natively and on Bun: the received resource is destroyed once, by its receiver.
- **A function takes nothing declared outside it** (`is_outer_value` replaces `is_module_value`): a module-level value, or a local of the code around it captured by a local function, a lambda, a started block or a reactive body. Each of those bodies is walked with its own flow, so a take inside it was never seen by the code around it (a captured handle destroyed twice on Bun, a captured task awaited twice). The way out: take it where it is declared, or pass it as an argument (a task parameter consumes it). `review/task-awaited-twice.fa` now also reports the take inside the local function.

After the review (GPT Sol 6.1, stopped twice by its provider's filter before writing its report; its 21 programs are under `/home/castor/fa-lead/reports/repros/stores-not-seen-review/`, and the lead took its findings up):

- **A spread into a function's variadic parameter** (`consume(...rows)`) builds the parameter's array: it is checked as a literal's spread (native destroyed the resource twice). A built-in's variadic parameter only reads (`console.log(...rows)`: one destruction on every engine).
- **The rest of any pattern is a new value**: in a `for` pattern the bindings borrow (loop variables), but `...rest` is copied (`copy_pattern_bindings(pattern, None, rests_only)`; native destroyed twice).
- **A `when` binding is borrowed** (`SymbolKind::PatternBinding` joins the borrowed kinds of `consume_result`): `let other = handle` inside `Choice.Some as { handle } => …` was neither owned nor borrowed, so it was taken silently (native destroyed twice).
- **An object spread copies the data fields, never the `destroy`**: `{ ...resource }` is a data projection, as `copy resource` into a plain type is; each copied field is judged (`fields_of`), not the source type (a false refusal of the first cut).
- **`Iterator#toArray` stays a copy, even of the items a `map` makes**: the review called `values().map((number) => Resource { … }).toArray()` a false refusal, but natively those items are destroyed twice and tasks made that way are lost (`[0, 0]` instead of `[2, 3]`), so the refusal stands (E3i's rule) and its message proposes `items.map(…)`, right on every engine.

The second review (GPT Sol 6.1, `/home/castor/fa-lead/reports/review-round-2.md`) found the object spread's check still wrong twice: it judged private fields, which a spread leaves out, and an object without data fields fell back on the source type. `copy_spread` now asks what the spread brings with the function the literal's type already uses (`spread_source_fields`: public data fields), and a collection its items (`iteration_item`): an empty projection copies nothing.

Left out of E3k, each with its programs and an entry in `todo.md`:

- **A kept task's borrows outlive their block** (`design/reviews/repros/task-borrows-escape/`): `start measure(item)` returned by a function that borrows `item` was in E3k's list, but it is not a store: the design of tasks says a kept task borrows its arguments (`advanced/14-async/task-borrows.fa`, `owned`), and the defect is that the caller lets the argument die (or change) while the task lives. The same happens with no call at all: `let task = do { let owner = …; start measure(owner) }` is accepted, and so is `let task = spawn(scores)` followed by `scores.push(4)`. Refusing the borrowed parameter in the callee (tried, then dropped) contradicts the design and leaves the block case open.
- **An iterator's `map` collected natively** (`toArray` of the items a callback makes): destroyed twice, tasks lost; refused for unique items by E3k.
- **A destructured parameter** (E3f): `parameter-pattern` of the review, unchanged.
- **A lambda in a later item of a literal** (`s05`): the cause is `snapshot_closure`, which makes an escaping lambda take every unique variable it captures (`handle` whole, for a read of `handle.descriptor`), silently, before the earlier item is stored. It belongs with "captures of escaping functions as stores".

## E3l. A task value stays inside the scope of what it uses (task-borrows-escape, 2026-12-02)

Decided by the lead (2026-12-01, from E3k): the result of a call uses the arguments its returned task uses, one fact per function published like `copied_params`, and a task value can't leave the scope of what it uses (`CONC018`). Refusing the borrowed parameter in the callee was rejected. What the implementation decided:

- **One check at three exits** (`Walker::task_leaves`): a block's value (`end_block_tasks`; a function's body block is left by the function's exit), a function's value and every explicit `return` (`task_returned`; the `return` was not checked before), a store (`task_stored`, asked where `escape_into` is: an assignment, a built-in that keeps its argument). For a store the limit is the scope inside the one that declares the destination's root: a value declared in the destination's own scope is destroyed after it (reverse order, and no task runs during a scope exit); a destination outside the function (a parameter, a module value) is outlived by nothing of the function, parameters included. The reference checker has no scope exit to reuse (a reference is never a block's value nor stored: `REF010`), and the closures' `escape` is function-level; the lead asked for the check, which was done.
- **The call's task is a `Borrow` like a `start`'s**, keyed by the call node (`borrow_call_result`, from `after_call`, after the call's own effects): the places of the arguments of borrowed parameters (`Modifies` ones also written), a temporary refused as for `start`, unless the call is awaited in its statement. `tasks.groups[call] = [call]` lets every reader of tasks (`task_starts`, `await`, combinators) find it. A local task follows its initializer through `task_starts` (an alias, a block's value: only the block's last statement) and the tasks assigned to it.
- **A loaded argument is copied** when the task starts (`Borrow::copied`): it is still read until the task ends (`REF013` unchanged), but it never dies before the task, so `tasks.push(start compute(index))` in a loop stays valid. The captures of a `start do` or of a started local function stay borrowed: natively they read the enclosing frame.
- **The fact** is `Walker::result_borrows` (parameter symbol → `ResultBorrow::Reads | Modifies`), recorded at the function's exits, published as `Parameter::borrowed` and hashed with the other parameter bits.
- **Cycles: the least fixpoint, in one walk.** A call of a function being walked, or of one that called one and isn't settled (`TaskState::cycle_low`: the lowest position in `walking_functions` it reaches, a low link as in Tarjan's algorithm; `kept_may_grow`'s "provisional" covers every callee walked on demand, which made correct reads `REF013`), keeps each argument with the callee's parameter (`Borrow::cycle`), and holds nothing in the flow by itself: what the argument would make wrong waits as a `Conditional` diagnostic (the `REF013` of a write if the parameter turns out used, of a read if it turns out modified, the `CONC018` of an exit), and a function's exit turns its own parameters among them into edges (callee parameter → caller parameter). A cycle settles when the function that closes it ends: the parameters grow along the edges until nothing changes, then the conditional diagnostics whose parameter is used enough are reported (a `REF013` through `report_flow`); a condition belongs to the open flow round of the body that made it (`Conditional::round`, numbered with the flow buffers): a discarded loop round drops its own conditions, a kept one hands them to the round around it in the same body, or keeps them for good when the body has none left (a local function checked once inside a loop keeps its conditions); a function that ends inside a lower cycle hands what waits on it to that cycle. Every candidate is kept (one condition never stands for another). A loaded argument of such a call is copied, so it is not kept. The kept-parameter worklist could not carry it: its consequence is computed from the argument alone, these depend on the exits the call reached.
- **Loops, defaults, the top level, workers.** A `loop` designates its `break` values (`Analysis::loop_results`), and `break value` is an exit of the scopes inside the loop's (`LoopCx::scope`). A borrowed parameter left to its default is refused unless trivially copyable: the function owns the default and destroys it when it returns, so awaiting the task in the statement doesn't save it. A store of the top-level code is checked like a function's. A worker's call copies the arguments it sends to the worker's thread: they never limit where its task goes; its handle (the receiver, found by `callee_receiver_type`/`callee_receiver_places`, through fields too) stays used.
- **One walk per lookup.** `task_starts` and `starts_of_symbol` share `tasks_from`, which follows each local once (a chain of conditional aliases was exponential in the first cut).
- **Left out** (pre-existing, `todo.md`): a task moved out of a block into a longer-lived collection loses its borrows at the block's end; a factory's task that changes a module-level value; a function value returning a task over its parameter; a value that holds a task without being one (`Holder { task }`); a task over a local a local function captures.

## E7c. A write that reads its entry reads the key (the lead, 2026-12-01)

Implemented by the lead at the owner's request, on the rule decided in "Wave E" (a write that reads its entry reads the key). What was decided while doing it:

- **One check, one flag.** `check_read_step` (`check/objects.rs`) is the check of a step that reads its entry, shared by the middle steps of a target (E7b's `check_step_place`) and now by the last step of `op=` (`check_compound_assignment`) and of `.=` (`check_update_fields`): on a map it is the read's `check_key_presence`, which sets `INDEX_CHECK | CAN_FAIL` and `KeyNotFound` unless one of the page's three proofs holds. The engines already read that flag on that node: the native `table_place` fails as the read does, JavaScript's `place()` reads the entry through `faMapIndex`, and the compile-time `target_first` now includes the last step in its checking read when it is flagged (it excluded every last map step). No engine needed another change: Bun, Node, native, wasm and native-freestanding print the same, the value is not evaluated on a missing key, and the map is unchanged.
- **`op=` and `.=` declare `mutates self[key]` only.** `write_effect` adds `self.size` for a plain `=` alone. A consequence, right by the rule: a key proven present stays proven after `counts["a"] += 5`, so `references.fa` lost a `catch` the analyzer now calls useless (`W-ERR-2`).
- **The message is the read's**, and for `op=` it adds the page's idiom, `use value = counts.getOrInsert(key, initial)`, then `value += …`, through a context field of the walker (`failure_fix`, read by the next `E-ERR-3`, as `kept_by` is read by the messages of escaping closures).
- **A missing `mutates` is reported once.** The size effect of `map[key] = value` was recorded as a call's (`EFF001`, "this call mutates `counters.size`") next to the place's `EFF003`: it is recorded as the write's own effect, and the two give one `EFF003`. A held reference is not affected: no reference designates `size`.
- **Migration**: one analyzer case (`assignment-target-checked-first.fa`, a key inserted the line before, which a call result can't prove) and one program (`references.fa`); no benchmark counts with `op=` on a map (`words` uses `getOrInsert`).

## The names of a top-level block are captured like a function's locals (task 44, native-top-level-loop-item-2, 2026-12-02)

- **Cause.** A closure created in a block of the top-level code (a loop body, a `when` arm, a `catch`, a `use` in a loop body) read the block's names as globals of the file: the analyzer didn't count them as captures (`is_captured` stopped at the file), so an escaping closure was never checked (`MEM004`); the native backend made every top-level name a function reads a zeroed global (`find_shared_locals`), which a loop never fills (it binds its item to the element's place in the frame). Functions and lambdas in a top-level loop body read zeros; a stored one would have read the last item, or freed storage once the owner was replaced, with a shared holder (the first cut).
- **Rule.** A run-time name of a top-level block (`SymbolTable::is_top_level_block_local`: declared in a block whose scopes reach the file without crossing a function; not a compile-time name: the generic parameters of a function, types and values, live in a block scope of their own at the file) is a capture of the closures created in the block, as a local of a function is a capture of the closures created in the function. The analyzer applies the function-body rules to it (`MEM004`, `REF011`, `REF021`, the moves); the native backend captures it in the closure's environment (`find_captures`: by reference when the closure doesn't escape, a copy when it does) and no longer makes it a global. The first cut's address holders (`bind_place`, `element_loop`) aren't needed: every binder keeps its `slots.insert`, and the item of every collection kind, an iterator's item, a `Bytes` item and a destructured item are captured as in a function body. A top-level `for parallel` body's functions now read their item too.
- **Captures through calls.** `find_captures` also takes the analyzer's captures of the function (`FnInfo::captures`, which add what the local functions it calls capture), so a local function calling another one that captures lowers, in a function body as at module level (`captured-local-function-calls.fa`; before, "a function reading a local of the function around it (a closure)" refused it). Without it, two local functions of a top-level loop body calling each other, which worked through the globals, would have been refused.
- **A `watch` block writes its `state` values.** A `test` body is a top-level block: its closures now capture its names, which brought the function-body rule `REF021` ("captured by copy, the write would be lost") to a `watch` block of a test pushing into a `state` value. That was a false positive in function bodies too: a `watch` block refers to the reactive values it reads and copies the others (`advanced/reactivity.md`), so `REF021` leaves out the writes of a `watch` block to a reactive value (`watch-writes-state-in-block.fa`).
- **After the review (round 1).** Three defects of the closures this rule now reaches, all on the trunk in function bodies too:
  - **Nested closures.** A lambda is walked in a body of its own (`check_lambda`), so `finish_captures` never added what it captures from around its function to that function: an escaping closure holding a callback that reads a loop item escaped `MEM004`, and its writes escaped `REF021`. `check_lambda` now adds them (`capture_in_enclosing_function`, shared with `finish_captures`).
  - **A captured unique value (decided by Fable, 2026-12-02).** An escaping closure capturing a resource was accepted, and natively the resource then had two owners (`destroy` ran twice); a captured task moved into the closure, which a second call gave again (awaited twice on Bun, a deadlock natively). The page wins: an escaping closure owns no unique value (a task, a resource, a guard, a worker, a subscription, or a value owning one: `TypeStore::is_unique`), even at its last use: `MEM003` at the capture (`snapshot_closure`, once per closure), and the local is not consumed. The way out: pass the value as an argument, or keep the closure nonescaping. The `MEM002` of the four closure sites of `advanced/14-async/task-moves-errors.fa` became `MEM003` at the capture, and `references/inline-array-stored-handle-closure-errors.fa` gets `MEM003` beside its `REF021`. A `watch`, `derived` or started block still takes what it captures (`CONC017` for a detached task, where `concurrency.md` says `MEM003`: the architect's follow-up).
  - **The layout of a capture by reference.** When an escaping closure captures a name whose copy and place have different layouts (an object and its row), every function binds its capture of that name by reference in the copy's layout, and a frame holding the place lends the function a copy (`copied_repr`, `build_environment`). A callback nested in an escaping closure over a `Columnar` crashed, and a local function the closure calls read the copy as a row. The lent copy loses no write: an escaping closure captures such a place only when it is read only, an element of a module-level `let` or `static` (`MEM004` for any other owner) or of a temporary collection (`REF014`). The fact is one set per file (the names the copying closures capture), so generic instances agree and no frame graph is walked. (Rounds 2 to 4 of the review: a first version looked at the function around only; a second one followed the frames creating or calling each function, which missed generic instances and scanned the tree per capture; a third counted every closure that copies, also one in parentheses called at once, whose place may be written: a separate callback's writes were lost.)
- **A closure that doesn't escape borrows** (rounds 5 and 6 of the review). The native backend copied the captures of a lambda whose syntactic parent isn't a call, though the analyzer says it doesn't escape: with block names captured, `(() => { value += 1 })()`, `apply(callback = () => …)` or `map(do { (other) => … })` in a loop body lost its write and a captured resource got a second owner. Whether a closure copies is now the analyzer's escape fact alone (`captures_by_reference`: not stored, returned or kept by a callee), shared by `declare_function` and the generic lambdas; it also fixes the same lost writes of a function body on the trunk (`captured-block-local-called-at-once.foreign.fa`). The benchmarks' IR is unchanged. A closure given as a parameter's default value is stored in the parameter, which the function may return or keep: the analyzer escapes its closures as a `let` does and stores the default's origins in the parameter's place (`check_function`, rounds 7 and 8), so a default closure copies, and keeping or returning a parameter whose default forwards an earlier callback (`second: Callback = first`) keeps that callback too; a default of a destructuring pattern (`let { read = … } = holder`) is stored in its binding the same way (`destructuring.rs`, round 9) (`default-callback-escapes.fa`).
- **Checked** (`packages/cli/tests/programs/captured-reference-top-level-*.fa`, every engine; negative `packages/analyzer/tests/cases/references/top-level-*-escape.fa`): the loop items of `Columnar`, `Array`, `Pool`, `GrowingArray`, `GrowingColumnar`, `InlineArray`, `GrowingPool`, `Set`, `GrowingSet`, `Bytes`, an item with its position, `values()` and `values().filter(…)`; destructured items (map entries, columnar and array fields, tuples, a rest); writes through a lambda; `when … as` bindings, a narrowed optional reference, a `catch` variable, range items, an unrolled `@for`; stored closures (a local function and a lambda over a module-level `let` owner, a `let` of a loop body, a `when … as` binding of a replaced owner: copies, as in a function body); refused like their function-body twins (`MEM004`): a stored closure capturing the item of a `mutable` owner replaced or grown later, or a `use` of one. The 26 benchmarks' IR is unchanged (`scripts/ir-oracle.sh`).

### Silence inherits: the escape fact sees every store (task 44, decided by Fable, 2026-12-02)

Superseded: closure escape task 3 deleted these completions (see "The completions are deleted" below); their tests stay and pass unchanged.

The native backend borrows the captures of every closure the analyzer's escape fact says doesn't escape (`6382a6cf`); the fact must then see every way a callback leaves the function that received it. Rounds 7 to 10 of the review found the losses form by form (a parameter's default, a forwarding default, a pattern's default, every pattern binding); the architect's probes found eight more, none through a pattern (`??`, `?.`, `pop`, `find`, `filter`, `reverse`, an iterator, a `when` value). The rule (`reports/architect-wave-i-c9.md`): the provenance transfer never answers "holds no closure" by default.
- **Expressions.** The default arm of `record_value_origins` joins the closures of its operands when the node's type may carry a closure: a method call those of its receiver itself (its arguments are answered by the callee's kept parameters), anything else those of every child. `?.` joins the `Access` arm (projected by its members). An `Iterator` of callbacks may carry a closure (`may_carry_closure`).
- **Bindings.** One function beside `copy_pattern_bindings`, `bind_pattern_closures` (`destructuring.rs`): each binding whose type may carry a closure stores the origins of its source, projected by its field or position, joined with its default's (whose closures escape, as a `let`'s value), recursively for nested patterns; a rest holds the whole source. Called from the declaration (the value), the destructured parameter (the parameter's own callbacks), the loop patterns (an item of the iterable) and the `when … as` bindings (the subject; a name binds all of it, `as { read }` its field). It absorbs the lines of round 9 for a pattern default; the parameter defaults of rounds 7 and 8 stay.
- **Stores into a collection.** An item given to `push`, `add`… is held by the collection (`store_item_closures`): returning one of its items keeps the callback parameter it came from.
- **Round 11 of the review.** Loops: every loop binding, a plain name too, holds the closures of an item of its iterable (`bind_item_closures`, once per `for`). Calls: a built-in method inherits its receiver itself, a static conversion (`Array.from`, `Map.from`) its arguments; a call of a function is answered by its kept parameters, and a method's receiver only when the method keeps `self` (`self` now carries its caller's closures, `is_closure_parameter`): inheriting a method's whole receiver refused a method that only called the callback (a false `MEM003`). A map literal's pairs record the closures of their key and value (`collections.rs`). Round 12: the receiver of a method that keeps `self` escapes at the call as an argument the callee keeps does (`kept_receiver` in `keep_arguments`: a method of this file whose `self` is kept, any method of another file when its receiver may carry a closure, as a function value may keep every callback), which also covers a method returning nothing; a call of a function inherits nothing (`operands`); a member of a named union built with its data holds the closures of its data; every pair of parentheses around a map literal's pair records the pair's closures. Round 13: a receiver whose method's `self` isn't kept yet waits for it with the recursive arguments (`recursive_arguments`, mutual methods); a method of another file reads its interface's kept bit for `self` (`external_self_kept`), the conservative answer only when it is unknown; the receiver that escapes is the value the members before the method designate, not the access's root, and a parameter's closures placed at a known field keep that projection (`ClosureOrigin::prefix` now applies to them; `project_origins` matches them like the others below it and keeps them once their projection is used up), so a sibling field's callback doesn't escape with the receiver; a union member's payload step is transparent for closures (its literal adds none). Round 14: a transfer that reshapes its value (what silence inherits: a reversed or filtered collection, a popped or found item; a rest; a map literal's entries, by key) can't keep its source's projections, so the closures it passes on are "somewhere in the value" (`ClosureOrigin::anywhere`, the projection `[Child]`), which every later projection keeps; the projections of a value placed at a known field stay exact.
- **Checked.** `callback-escapes-through-values.fa`: the review's eleven pattern programs, the architect's eight and the positional form of the trunk, each returned and kept by a callee, identical to Bun on the six LLVM configurations; the borrowing twins `callback-borrows-through-values.foreign.fa` (writes preserved, one `destroy`); `MEM003` for a resource captured by a callback kept through a pattern or a `when … as` binding. The analyzer's cases are unchanged but for this branch's own `nested-closure-escape.fa`, whose function-body line now reports the two `MEM004` its module-level twin does. Not done: the guard that counts unrecorded reads, and the generated matrix (`design/todo.md`).
### Closed forms decide (closure escape, task 1 of 3; decided by Fable, 2026-12-02)

A closure borrows only by a positive proof (`architect-closure-escape.md`): every use of it is a direct use, the callee of a call or an argument (through parentheses, `try`, a named argument, a `do` block's value) given to a parameter that is only called; a parameter is only called when every use of it is a direct use and none sits in a closure that copies. Everything else copies and is checked where it is created; `Analysis::escapes` stays the one fact the engines read, now the complement of a closed set.
- **One predicate, `is_direct_use`** (`check/callbacks.rs`), asked by a lambda at the end of its check and by a name where it resolves (`check_name`): a lambda or a block-level function elsewhere escapes (`escape_closure`), a parameter named elsewhere is kept (`keep_named`), with no type test. A shorthand field `{ read }` is a name node, so the hook sees it. A generic application `read<Integer>` is a wrapper of the position, not a call (review round 1).
- **At a call**, a kept argument escapes by its kind (`keep_direct`: a lambda, a function, a parameter). A function value keeps every argument (no type test). A call that binds no parameter it knows (a union member, a conversion, a callee checked alone) keeps every argument; an erroneous callee doesn't, so an error doesn't cascade. A started call keeps the parameters it calls or is given (`keep_started_parameters`); its lambdas and functions are the task's (`CONC018` binds them to the frame), so a started local function or a function given to a started call keeps today's task checks. The recursive arguments are recorded whatever their type.
- **The price.** A function that puts its parameter in a local list or object (`kept-parameter-local-collections.fa`, `-local-list-length`, `-variadic-calls`, `-data-field`), forwards it through a default or a pattern, or reads it in a method of a local value, stores it: a callback given to it that writes a capture is `REF021`, one owning a resource `MEM003`, one capturing a reference `MEM004`. A block-level function used as a value (a local alias, a `function` rename, a field, a list) is checked where it is named, as a lambda stored there is: a `MEM004` of a captured reference now also points at the alias, and a unique capture is `MEM003` there instead of moving in (`moved-owner-still-read-errors.fa`). The borrowing controls of rounds 9 to 15 became the negative case `callback-through-values-copies.fa`.
- **A copying local function takes its copies where it is declared (CE1b, decided by the lead, 2026-12-02).** The page says an escaping closure's captures are taken when it is created; JavaScript copied them at the declaration, natively each direct call rebuilt the environment from the current locals (and leaked it). Natively the closure is now made at the declaration (`copy_local_function`): an owned local in the slot of the function's name, dropped at the end of its scope, lent to direct calls, copied for values and started calls, and captured like a local by the functions inside its scope; the per-call build stays only where no closure is in reach (the function's own body, whose captures are already its copies).
- **The closures a function reaches are found once per strongly connected component (CE1b, after review).** A function captures the closures of the copying local functions it names and of those the local functions it names reach, through aliases. That set is computed by Tarjan's algorithm over the block-local functions only (a module-level function can't name a local one), once per component, and shared by its members: no walk per path (`reached_closures`, `lower/closures.rs`; `tests/capture_graphs.rs` bounds the compile time).
- **Deleted by task 3:** the provenance completions, which ran beside the closed forms (they only added facts); task 2 marks the built-in callbacks.

### Built-in callbacks are marked where the signature is built (closure escape, task 2 of 3; decided by Fable, 2026-12-02)

- **The mark is a bit of the parameter, `ParamSig::callback`**, set only by `Walker::callback_with` (and `callback`, which calls it), which now return the parameter instead of the function type; the methods taking one are built by `method_with_callbacks`. A built-in's parameter without the mark keeps its argument (`callee_parameters`, `calls.rs`): a lambda given to `push`, `insert`, `add`, `getOrInsert`, `send`, `trySend` escapes by its kind, a parameter given to it is kept. Not a test of the parameter's type: types are interned, so `handlers.push(handler)` takes a function type equal to a callback's. A function value of a built-in method (`let filter = numbers.filter`) keeps every argument, as any function value.
- **The audit of the sites.** Each marked callback is run before its built-in returns, or by the `Iterator` it returns, which `CL030` binds to the frame: `find`, `filter`, `every`, `some`, `deleteWhere`, `map`, `reduce`, `sort`/`sortInPlace` of arrays (5 calls of `callback`), sets and maps (6), pools (4) and relation pools (3); `filter`, `map`, `find`, `every`, `some`, `reduce` of iterators (3). `WorkerPool.submit` (the 23rd site) runs its work after it returns: its type is built without the mark (`simple_sig`), so it keeps.
- **The same bit says which arguments a built-in only calls** (review round 1): `BindParam::passed` of a built-in is its mark, so only a marked callback that throws makes the call throw (`items.map(parse)`). A throwing function given to `push` is stored: its element type must declare the errors (`E-TYPE-1`; the base accepted it, and its stored function returned 0 natively, trapped on wasm, threw at the call in JavaScript).
- **`stores_arguments` no longer escapes closures** (`effects.rs`): the kept argument does. It still records the stored item's copy and its task; task 3 deleted the closure origins it recorded (`store_item_closures`).
- **Messages.** A closure kept by a built-in says "`list.push` keeps its argument" (it said "is a function value" for the new path).
- **The price.** A function that pushes its parameter into a local list stores it, even if only the list's length is used, and a closure capturing a reference into a local collection, pushed into a local list, is `MEM004` where it is created. No existing case or fixture changes (error counts per code over the 2,496 `.fa` files of `packages/`).

### The completions are deleted (closure escape, task 3 of 3, and 3b; decided by Fable and the lead, 2026-12-02)

The closed forms are the rule: a closure borrows only in a direct position given to a parameter that is only called (task 1) or to a built-in parameter marked as a callback (task 2); everything else copies and is checked where it is created. The provenance completions of task 44's rounds 11 to 15 (`36278fd6`, `dc963130`, `65036bc3`, `baccb5cc`, `9656c45c`, `9484f2a4`) and the three default stores (`7c164587`, `4c51da89`, `6fc067ff`) are reverted, newest first, one commit each.

- **First try (task 3): the closed forms missed flows on a file's first walk.** A lambda that is not in a direct position escapes at the end of `check_lambda`, before its value records its capture origins (`record_capture_origins`, when its origins are evaluated). So `check_escaping_references` kept none of the callback parameters it captured, and a closure given to such a parameter borrowed its caller's frame: a lambda calling the parameter in a parameter's or a pattern's default, as a loop item, through `Array.from`, as a map pair (grouped or not), in a rest, in a pattern binding, in a receiver's field, as a popped item. The completions, which run after the value is checked, had kept it. `Session::settle` walks a file again when it read a declaration still in progress, so `fa` sometimes recovered; the case runner and the `build` example didn't. Task 3 restored the completions.
- **The fix (task 3b): the escape at creation keeps the captured parameters** (`check_lambda` calls `keep_captured_parameters` with the lambda's captures, as a started block does). Recording the whole capture origins there instead was tried and refused: it also checks the captured references (`MEM004`) of closures that only copy and never leave the function (nine cases changed).
- **Deleted:** `bind_pattern_closures`, `bind_item_closures`, `parameter_closures`, `store_binding_closures`, `store_item_closures`, `store_origins`, `operands` and the operand join of `record_value_origins`' default arm, `kept_receiver`/`keep_receiver` and `external_self_kept`, `ClosureOrigin::anywhere` and `is_anywhere`, `self` as a closure parameter (`is_closure_parameter`), the `Sync` and `Iterator` arms of `holds_move_only` for closures, the map-pair origins (`collections.rs`), the union payload step of `project_origins`, the three default stores (`functions.rs`, `destructuring.rs`).
- **Kept:** `kept_parameters`, `recursive_arguments`, the origins used by reference results, and what tasks 1 and 2 read (`is_direct_use`, `keep_direct`, `ParamSig::callback`); `stores_arguments` stays without its escape (task 2) and records the stored item's copy and its task. Where a revert crossed the merge of `main` (`bind_arm_references`) or tasks 1 and 2 (`kept_reason` with its callee kind; `escape_into` removed from `stores_arguments`), what those added stays.
- **One case corrected:** `nested-closure-escape.fa`, line 18, expects one `MEM004` again, as before `36278fd6`: the lambda still escapes where `readers.push` keeps it (the `MEM004` at the call); the second report, at the lambda, is made only when an earlier walk already found the lambda escaping, and the case runner walks once (`fa check` still prints both).
- **Tests:** `default-lambda-keeps-captured-parameter.fa`, `nested-callback-through-values-writes.fa` (cases: `REF021`, `MEM003`, refused by a single walk), `default-lambda-captured-parameter.fa`, `nested-callback-through-values.fa` (programs, every engine).
- **Checked:** the error counts per code of `fa check` over the `.fa` files of `packages/`, the verdicts of the review programs through `fa check` and through the `build` example (one walk), and the IR of the 26 benchmarks are identical to `d1dc9241`, apart from the new tests.

## Task 45. A captured reference parameter is checked where its function runs (captured-reference-parameter, 2026-12-02)

- **One predicate, `is_reference_symbol`** (`check/references.rs`): a name designates a reference when it is a `use` or `mutable use`, a loop variable over a collection, a parameter typed `T in c` (`reference_parameters`, the parameters given a reference state when their signature is bound: an O(1) lookup instead of the walk of the annotation `relations.rs` did), or a `when … as` binding of a place (one that has an alias place). `is_alias` (`check/effects.rs`), the same list without parameters, is deleted.
- **A `when … as` binding of a place is a reference** (`bind_arm_references`, called where the arm binds its pattern): the whole binding designates the payload of the matched member (`Step::Payload`, when the place's declared type is a union, so replacing the subject with another member invalidates it), a field binding that field; a subject that is not a place (a call) binds a value, as before, and so does a binding whose type is loaded (`is_loaded`, the predicate of held operands: a number, a boolean, a member of an enumeration), which every engine copies when it binds it (review round 2: `mutable pending: Integer? = 7`, `when pending is { Integer as value => { pending = none; value } }` must stay valid). A `String` binding stays a reference, as a held `String` operand does, until a sanitizer run lets `String` into `is_loaded` (`todo.md`): the String twin of that program is refused, and its message says to read the binding first or copy it with `let`. Natively the binding reads the subject's storage: it was read after `shapes.clear()` (garbage at -O0, a segmentation fault at -O3). A field binding is not in the subject's class of identical references (`bind_reference_alias(…, None)`).
- **A write does not go through a `when` binding** (`writes_through` = `is_reference_symbol` minus `PatternBinding`): the write sites (whether a name is assignable, `REF014`/`REF015`, the absent designation of a written reference, the reference sensitivity of an assignment, the three relation writes) ask it, so `circle.radius = 3` stays `E-DECL-4` and `circle = …` `E-DECL-3`, as on the trunk. Whether a write through the binding should write the subject, as through a `use`, is a language question left open.
- **A detached task can't use a reference to a value it doesn't copy** (`CONC017`, `check_detached_captures` asks `captures_reference` = `is_reference_symbol` and not `is_loaded`). Decided by Fable, 2026-12-02 (`reports/architect-wave-i.md`, question 1): what outlives its creation (an escaping closure, a detached task) holds a copy taken at its creation, never a reference: capturing a reference name (`use`, loop item, `x: T in owner`, `when … as` binding) is accepted exactly when the capture copies the value it designates, and writing a captured name is always `REF021`. "The capture copies it" is today `is_loaded`; the language rule is "ordinary values", reached when the engines copy them. On this branch only `CONC017` asks it: a detached task over an `Array<Integer>` loop item is accepted (it was on the trunk) and prints the same on every engine; a `use`, a loop item or a reference parameter of a value that is not loaded is refused, a reference parameter and a loop item newly. The message says "a reference to a value it doesn't copy". The two cases whose `CONC017` the copy lifts (`detached-and-shared.fa`, `local-function-start.fa`) capture a structure element instead (`Array<Array<Integer>>`, `row.length`), with the same counts. The write rule and `MEM004` are the next task (`todo.md`). A started local function (`start show()`) copies no reference yet, loaded or not (its call gives `check_detached_captures` a `through_functions` that holds every capture): JavaScript copies its captures where the function is declared, LLVM at the `start`, so a write between the two printed different values (review round 4; on the trunk for a loop item and a reference parameter, now refused, `todo.md`); a `start do` block copies at the `start` on every engine, but only what it reads itself: a reference reached through a local function declared outside it (called by the block, or by a function declared inside it) is read where it is, not from the block's copy (JavaScript printed `undefined`, LLVM `0`; review round 5). `FnCx::called_captures` collects those captures with the outermost function outside the caller they go through (of the called one and those it reached them through: keeping only the nearest lost the outside function behind two helpers inside the block, review round 7; keeping all of them made a chain of helpers cubic to check, round 8; every function a call reaches is declared in a scope around the caller, so the outermost one is outside every function the others are outside of), at each call (`check_captured_references`), kept by function in `Walker::called_captures` and passed up when a nested function finishes, a pair staying only while its function is declared outside the receiving one (two helpers declared inside the block, one calling the other, read the copy: review round 6); `check_detached_captures` refuses a reference among them, loaded or not.
- **Writes through a `when … as` binding stay refused, as on the trunk** (decided by the lead, 2026-12-02): an open language question in `todo.md`.
- **The reads that check a reference's validity ask one helper**, `read_checks_validity`: the direct read (`use_local`) and the captured read (`check_captured_references`, "this call runs `read`, which reads `item`") had two lists, and the second one lacked the reference parameters. A loop variable is a reference whose reads are not checked: what would invalidate it is refused at the operation (`REF012`); checking its reads too reported every `REF012` a second time. An iterator local is checked, as before.
- **Lists that ask another question**, left as they are: the owner roots of an alias (`moves.rs`, the other engineer's area: a reference parameter is a root there), the borrowed kinds of a consumed value (`foreign.rs`: every non-consuming parameter, already), the immutable bindings that can stand for an index or a key (`effects.rs`, `collections.rs`), the writable roots (`place_writable`), the redeclaration of a `use` (`declare_reference`), the module-level `use`s (`is_module_reference`: a loop variable is never at module scope), the module-level values of an interface (`interface.rs`), and the words of messages (`unused.rs`, `effects.rs`, `references.rs`).

## E3e. A move invalidates, and a pinned value can't move (moved-owner-still-read, 2026-12-02)

- **One question, two answerers.** The liveness (`check/moves.rs`) already refused to make a move of a value read through an alias or pinned by a delayed reader (`borrowing_read_later`); the consumption check (`consume_result`, `check_consumed`) took a value that can't be copied anyway. It now asks the same two questions: the reads through references are answered by the existing invalidation (the move runs `Walker::record_move`: a pending task that uses the place, `REF013`; the iteration rule, `REF012`; the references into it, `REF001`/`REF002`), and the pin by `Walker::refuse_pinned_moves`, after the walk, over `moved_reads` (`MEM002`, naming the reader). Neither check can be deleted: the liveness decides the moves of copyable values from future reads; the flow check covers awaits, `stop()`, worker handles and partial moves, and reports at the read.
- **The pin keeps its readers.** `borrowing_read_later: symbol → readers` (`Walker::pin`). No reader is listed for code the flow follows: a started block or call (`REF013` until it is awaited), a function used as a value (`check_captured_references` at each call, a snapshot when it escapes). Listed: a `watch` block and a `derived` value, checked at the move while they may run (the scope they are declared in is open; a `watch` given to a subscription always, since the subscription may be kept elsewhere and the flow has no fact "stopped on every path", only "consumed on some path") and when they read a place that overlaps the moved one (a chain of fields of the owner reads its place; the owner alone, an alias of it, a local function or a function value whose closures capture it reads the whole; a function value whose closures are not known, everything), found in one walk per reader (`reader_places`); a read through an alias (a `use`, a loop item, a `when … as` binding, a reference parameter) is filed at the owner's place, the place the alias designates with the read's own steps after it (`owner_places`), so a reader of `view.count` does not stop the move of a sibling field (E3e round 6); a function reading a module-level value, checked after the walk (the bodies of the module's functions are walked after the top-level code, and they live as long as the program). Review round 1 of E3e found the first version, a permanent per-owner veto, refusing correct programs (a sibling field, a scope that ended, a stopped subscription, an awaited started call); round 2 found that reading a stop from `flow.consumed` accepts a stop on one branch only (native crash). A stopped subscription stays refused: following subscriptions (a stop on every path, a stop through another binding, a subscription that never leaves its scope) is a mechanism of its own, a follow-up in `todo.md`.
- **A stopped subscription still stops a move (decided by the lead, 2026-12-02).** A `watch` given to a subscription counts as a reader until the end of its function, even after `stop()`: refusing is sound, and accepting needs a fact "stopped on every path" and the identity of a subscription value, which the flow doesn't have (follow-up in `todo.md`).
- **Codes.** A reference read after the move: `REF001` (its own code, as for any invalidation, with "use `view` before the move"); a started block not awaited: `REF013`; the collection a loop iterates: `REF012`; a `watch`, `derived` or module-function reader: `MEM002`.


## E9, E10. Template parts and `is in` in the written order (written-order-templates-is-in, 2026-12-02)

- **A template part is a store** (`Operation::Stores` in `check/references.rs`; `Operation::Template` and its string exemption are gone): every engine converts a part to its text when it is evaluated, so a later part may change or replace what an earlier one read. `"{rows[0]} {advance(rows)}"` and `"{items} {do { items = [8, 9]; 0 }}"` are accepted (they were `REF013`); their `use` twin stays `REF001`, the known difference of every stored operand. The held-operand oracle's template row is a store.
- **Natively, a part is converted only when a later part may run code** (`template_part`, `last_effect` in `lower/text.rs`, the existing syntactic `is_inert`), and only when it is not a number nor a registered temporary: a string is copied (`own`, what the exact-size join already did), another value is formatted through the text builder into a temporary string. The three template paths (the exact-size join, the builder, the in-place `+=` append) share it; the append path did not copy its string parts before (`text += "{text} {do { text = "x"; 0 }}"` read the replaced buffer). A template whose later parts only read is lowered as before: no extra allocation.
- **JavaScript formats a part inside `in_order`**, so the temporary a lifted later part makes earlier parts wait in holds the text, not the value (a record changed in place by a `do` part printed its new fields on Bun).
- **`is in` binds its value first when the two sides don't commute** (`Expr::commutes_with`: one side may change what the other evaluates to): the collection is written first in JavaScript (`faArrayIncludes(collection, value)`, `collection.has(value)`, `faRangeIncludes`), and `keep` puts the value in a temporary before it. Rejected: swapping the helpers' parameters (it fixes the helpers, not `has`, and changes the runtime's API).
- **At compile time a set of flags is an ordinary `is in`**: the `Fields#includes` builtin (collection as receiver, evaluated first) is removed; `builtins::includes` tests the bits of an integer collection, which only a `Fields` value is there.

## Task 40. A derived argument is evaluated; a borrowed environment stays in its coroutine's frame (native-derived-string-and-jit-await, 2026-12-02)

- **A derived value is not a place.** `is_place` (`lower/references.rs`) listed a `derived` name as a stored slot, so an argument passed by pointer, a field or an item of a derived value took `slot_of` of the derived symbol: a fresh, never-written slot (out of memory at -O0, a crash at -O3). A derived name is now a value like a call: its read goes through `derived_read` (brought up to date, tracked), and a by-pointer argument gets a temporary. One line for every type, every read through a place.
- **Task 40 was not the JIT's.** The JIT compiles at -O0 and `fa run` links at -O3; the linked executable at -O0 printed garbage too. The environment of a callback given to a call (`build_environment`, borrowed: an alloca holding the addresses of the captured locals) reaches the callee only inside the function value's `{entry, environment}` aggregate. LLVM 18's coroutine frame building (`AllocaUseVisitor`) does not follow an address into an `insertvalue`, so it kept the environment on the stack of the caller's first turn, and the tasks the awaited callee started read it after the caller suspended. The coroutine now lists its borrowed environments and its end (`end_coroutine`, before `fa_task_finish`) ends their lifetime (`llvm.lifetime.end`, size unknown): a use after every suspension, so each one is in the frame. Exact (the environment dies with the frame; `CONC018` refuses a borrowed callback that outlives its statement), no run-time cost, and the IR changes only in coroutines that borrow an environment.
- **A callback reads a derived value of its function through the observer's slot (review round 1).** A borrowed environment (a callback, a local function) holds the address of the `derived` value's observer slot (`derived_slot`), and `bind_captures` binds it in `derived_nodes`, which `derived_read` reads; the lowering of a function forgets the other functions' derived values before binding its captures (it did so after, in `receive_argument_sources`, which erased them). An escaping function value keeping one is refused by the backend (`design/todo.md`): the observer computes from pointers to the locals of a function that may have returned.
- **A kept `start do` reads a derived value of its function through the observer's slot too (review round 2).** `start_captures` passes the observer's slot of a derived value and `start_do_function` binds it in `derived_nodes`; `nested_function` hides the outer function's derived values from the block's function (an alloca of another function failed LLVM's verifier). A detached task reading one is refused, as an escaping function value is.

## E3f. A destructured parameter the callee consumes (destructured-consumed-parameter, 2026-12-02)

The rule decided by the lead: the parameter and its pattern are one ownership. Implemented once, for every pattern form (object, tuple, nested, default, rest):

- **Analyzer.** The bindings of a consumed parameter's pattern (`consumes_parameter`) are `let`s defined at the entry of the body's graph, like the parameter (`move_bodies` reads them from the parameter's pattern with `collect_pattern_symbols`): each moves at its last use, and a store that a later event reads keeps the copy decision of a `let` (`MEM002` for a task in a loop). The bindings of a borrowed parameter's pattern are borrowed pattern bindings (`SymbolKind::PatternBinding`, as a `when` binding): a store of one that can't be copied is `MEM002`, and its rest is checked as a copy (`copy_pattern_bindings(pattern, None, true)`, as a `for` pattern's: `MEM003`). Rejected: one `SymbolKind::Parameter` per binding (the effects, the proofs and the signature read a parameter's index). The pattern is a use of the parameter: no `W-DECL-2`. A binding never used is still reported (a consumed one as a value); a borrowed one, like a `when` binding, is not.
- **Native lowering.** A consumed destructured parameter's slot is not owned whole: its pattern takes every part it binds, without a copy, and registers each part it doesn't bind as a cleanup of its own (dropped at the end of the function, where Bun drops it). First tried: zeroing each taken part in the owned parameter slot, as a moved local is; rejected because a holder of a resource is cleaned up through drop flags (a resource may be all zero), so a taken handle was destroyed a second time as `destroy 0`. A borrowed parameter's bindings hold their parts without a copy and own nothing (the copy each binding owned before destroyed a borrowed resource in the callee). A default's value is owned by the binding, or is a place a nested pattern takes from; a rest takes its fields from a consumed parameter and copies them from a borrowed one. An array pattern in a parameter binds no item (it could fail, `E-ERR-3`): a consumed array is taken whole by a rest, or dropped.
- **JavaScript** follows the native rule for what holds a resource (`own_pattern_parts`): the parameter is not dropped whole; a binding holding a resource owns it (dropped at the end unless it moved out: Bun destroyed a handle returned from `({ handle }: Mixed)` twice), and each part the pattern doesn't bind is dropped, in the native order. The drops read the parts through the parameter (`$t0.handle`, a rest's projection), since the bindings are declared inside the `try` whose `finally` drops them, and every drop flag of a parameter is declared before that `try` (a whole consumed parameter returned under a condition threw `ReferenceError: mixed$owned is not defined`). Compile-time evaluation needed no change.
- **After the first review** (GPT Sol 6.1, `/home/castor/fa-lead/reports/review-destructured-consumed-parameter-1.md`): the JavaScript drops first read every part through the parameter, a second walk of the pattern that disagreed with `bind_pattern` (invalid `?[1]`, a default's value missed, a rest's field moved out then destroyed again). Now a consumed parameter's bindings are declared before the function's `try` (`hoisted_bindings`, asked by the `guard_binding` every binding already asks), so each binding, default and rest is dropped through its own storage, by name; only the parts nothing binds are read through the parameter, the whole part when the pattern binds nothing (`[]`), and a member's payload fields. A **default makes its binding a copy** of the given part (or the default's value) in a borrowed parameter's pattern and in a loop pattern: `copy_pattern_bindings` checks it as it checks a rest (`MEM003` for what can't be copied; native destroyed a borrowed handle given to `{ handle = Handle { … } }`). A **later parameter's default takes no binding of a consumed parameter's pattern** (`refuse_taken_parameters`, `MEM002`, as for the parameter itself: Bun destroyed the handle twice).
- **After the second review** (`review-destructured-consumed-parameter-2.md`): a default copies the **whole element** a nested pattern reads, its unbound parts included, so `copy_pattern_bindings` checks that element, not only the nested bindings (native destroyed a borrowed `Named`'s handle bound to nothing); a default for a field the type lacks is refused with its own way out (create the value in the body). On JavaScript, `bind_pattern` publishes where a consumed parameter's nested pattern finds its value (`hoisted_places`: the default's selection, in a hoisted temporary), so the parts its pattern doesn't bind are dropped, given or made by the default; and the hoisted declarations are emitted even when nothing is dropped.
- **After the third review** (`review-destructured-consumed-parameter-3.md`): **a pattern takes every part it can before it runs a default** (native `bind_pattern`: the parts without a default, nested ones included, then the defaults in order; a default's value is bound the same way), so a default that fails leaves every part of a consumed parameter with an owner (a later field's handle was never destroyed on any engine). On JavaScript, the drops follow the same order, and a binding is dropped as `binding ?? part` (its part in the parameter, or in a default's place read with `?.`), so a part not yet bound when a default fails is still dropped, and a default's place that was never assigned is read safely. The copy check of a defaulted nested pattern checks its own defaults and rest too, and the pattern's type when the field is absent.
- **After the fourth review** (`review-destructured-consumed-parameter-4.md`; second engineer, 2026-12-02, the lead's decision): the two passes are gone (a later *given* part had no owner while an earlier default failed, natively, and a `let` pattern ran its defaults out of source order). At the start of a taken pattern, every part gets its cleanup, in the order of the type's fields (the whole value's drop order), a nested pattern's parts and a default's value in place of their part (`replace_cleanup`); a binding or a rest takes its part's cleanup with `forget_local` then `own_local`, so the bindings drop as locals, in the reverse order of their declarations (`memory-management.md`, "Owned values are destroyed in reverse order of declaration"), then the parts nothing took. (A first version replaced a part's cleanup by its binding's in place, to keep the whole value's order: a rest gathers fields from several places and can't stand in all of them, review 2-1 B2.) JavaScript builds the same list (`own_pattern_parts`, `replace_owner`): at each part's place `if (binding === undefined) drop(part)` while its binding is unbound (an array rest's part is the array: it built `{}`, not iterable), the bindings' drops after, and a nested pattern's default keeps `if (place === undefined) drop(part)` for the given value until the default ran. A resource stays whole for its `destroy` (review 2-1 B1: `{ handle { descriptor } }` never destroyed the handle): a nested pattern under a resource borrows its fields, natively and on JavaScript, and the analyzer declares those bindings as borrowed pattern bindings (`borrow_resource_patterns`: moving a resource's unique field out through the pattern is `MEM002`, as `outer.wrapped.task` is). Every pattern binds in source order.
- **Review 2-2** (second engineer): the analyzer rewrote the kind of a resource's nested bindings after the whole pattern, so a later default of the same pattern had already taken one as owned (`{ wrapped { handle }, extra = handle }`: destroyed twice). The kind is now chosen while descending (`PatternNames::consumed`, set for a consumed parameter's pattern: `destructure` declares a pattern under a resource as borrowed pattern bindings, its rest and defaults checked as copies), and a consumed pattern's default is checked as a parameter's default is: its value is stored into an owned binding (`consume_local`), and taking a binding before it is `MEM002` (`refuse_taken_parameters`), owned or borrowed. After review 2-3: only a pattern that goes into a resource's fields borrows (a name binds a whole resource and takes it: `((_task, handle): (Task<Integer>, Handle)) => handle` is accepted as before), and the defaults under a resource are checked for takes too (a call that consumes an earlier binding).

**The lead's answers to E3f (decided by the lead, 2026-12-02):**
- **Destruction order of a taken pattern**: the bindings drop first, then the parts nothing bound, in the whole value's order. It is the specification's reverse order of declaration (the parameter is declared before its pattern's bindings). Accepted.
- **Bindings under a resource borrow**: a value of a type with `destroy` is destroyed whole, so a pattern can't take its fields; moving a unique field out of a resource through a pattern is `MEM002`. Accepted.
- **A default may read the bindings written before it in the same pattern**, direct or nested, as in JavaScript (`{ a, b = a }`); it can't take one (`MEM002`). Today a direct earlier binding is `E-DECL-1` while a nested one is readable: the follow-up (d) of `todo.md` makes both readable.
- **Landing with round 4 at `fix`**: its only finding is that pre-existing `E-DECL-1` (not caused by the branch, recorded as follow-up (d)); every finding the branch caused was fixed and reviewed.

## Native reactive captures: one capture of a reactive value (native-reactive-captures, 2026-12-02)

- **A local `state` value lives in a cell `{ value, source }`** (`state_cell`, `lower/reactivity.rs`): its slot is the cell's address, and its source slot the cell's second field. The address that a borrowed environment (a callback, a local function), a kept `start do` and an observer capture of any local (`captured_address`: the slot, or a derived value's observer slot) therefore designates the source too, and the three paths bind it the same way (`bind_captured_address`). Before, `start_captures` passed the slot only (the block read the outer function's source alloca: LLVM's verifier refused it), a callback made a fresh null source (its write notified nothing: no `watch` ran, a `derived` value stayed stale), and only the observers carried the source, as a second capture (`Capture::Source`, removed). A copy of a `state` value (an escaping function value, a detached task) is a cell too, with a null source (`captured_copy_slot`): a callback inside it captures the copy's address, and must find a source there. Only a `state` value of a function has cells (`is_state`): a module-level one keeps its global slot and source, also when an escaping function value copies it (review round 1). A `state` value is never the coalesced return slot (that slot is not a cell). The IR changes only in functions with a local `state` value.
- **The function being lowered forgets the other functions' local sources before binding its captures**, as it does for derived values (`receive_argument_sources` did it after `bind_captures`); `nested_function` hides the outer function's sources from a started block.
- **`use`, `mutable use` and `reuse` of a `derived` value, or of a part of it, are refused (`REF004`; decided by the lead, 2026-12-02).** From the reference ("`use` takes a place or a call that returns a reference"): a derived value is computed when it is read, it is not a place. `reference_place` (`check/references.rs`) gives no place for an operand rooted in a derived value (`text`, `labelled.name`, `labelled.tags.get(0)`), and the message says why and proposes a fix that compiles for its keyword: `let alias = text` for `use`, `mutable alias = text` for `mutable use`, a `let` or `mutable` value for `reuse` (review round 1); a part of a derived value names the derived value. Bun, Node and web aliased the observer object; native refused it.

## Call argument ownership (call-argument-ownership, 2026-12-02)

- **A call takes its consumed arguments together, after reading them all** (`move_arguments`, `check/foreign.rs`, in place of `move_handles` at a call): after each consumed argument is taken (`consume_local`), every other argument of the call (`designated_arguments`, read once per call: the given and variadic ones, and the receiver of a method from its `Argument::Receiver`, designated by `callee_receiver_places`, `a.b` in `a.b.method(…)` and `a?.b.method(…)`; a function stored in a field has none; a receiver is never taken) whose places may overlap what it took (`may_overlap`) is reported once per call: `MEM002` when that argument is consumed too (`both(tasks, tasks)`, `pair(holder.tasks, holder)`: before, the second consumption of an already consumed symbol was skipped silently, and Bun printed 2 while native stopped), `REF013` when it borrows (`read(holder.values, holder)`, a `use` alias of a field, `holder.count(holder.tasks)`). An argument loaded when it is read (`is_loaded`: a number) is read before the call and never overlaps; a reference parameter the signature declares into the taken argument (`item: Item in shelf.items`, `declared_reference_overlap`) is allowed, as `check_aliasing` allows it. A copyable value given twice is copied for each parameter, as before. The items of a variadic parameter are taken like a consuming parameter's argument (before, they were not consumed at all: `all(tasks, tasks)` was accepted; review 1, B3). Calls with no consumed argument pay nothing (the check runs over the consumed ones).
- **The prologue receives every argument before any default runs** (`receive_arguments`, `lower/ownership.rs`): the parameters without a default are stored and each consumed one is owned (whole; a destructured one as one `Cleanup::Local` that its pattern's `own_parts` replaces in place by its parts), a parameter with a default gets its drop flag there too, set from its presence flag when it consumes what it was given (before, a given value was never dropped natively: review 1, B1), and set when its default runs; then the defaults and the patterns run in source order. So a default that fails (of a parameter, of a pattern, of a nested pattern) drops the later consumed arguments, once. After each parameter, the cleanups of the later received arguments are rotated behind what that parameter added (`after_later_arguments`, from the first later one's slot and their count, computed once by `receive_arguments`: nothing to do after the last owner), so on success the values still drop in the reverse order of their declarations (the IR of the 26 benchmarks is byte-identical). **JavaScript**: a function that drops a consumed argument evaluates its defaults in the prologue, inside the `try` whose `finally` drops it, never as JavaScript default parameters (evaluated before the `try`).
- **A default may read every binding written before it in its pattern** (the lead's answer to E3f): `bind_object_pattern` declares a direct binding in its first loop, in source order, on the first visit (the memoized `PatternInfo` reuses the symbol), so `{ tasks, count = tasks.length }` reads `tasks` as `{ inner { tasks }, count = tasks.length }` did; taking it stays `MEM002`. A name bound twice is now reported at the later of the two in source order.
- **An unused binding of a borrowed parameter's pattern is `W-DECL-2`** again (as a consumed one's `let` is): a `PatternBinding` whose scope is a function's; a `when` arm's bindings are still not reported.

## Components: the five base decisions (owner, 2026-12-02)

Decided by the owner on the lead's recommendations, from the draft of the syntax article (case 4, `component Counter = { … }`). Nothing is in the documentation nor implemented yet; the order of the work is in `todo.md`.

- **A component is an instantiable scope, not a `type`.** `component Name = { … }` keeps the shape of the other declarations. Its body follows the rules of the top of a module: declarations in order, a later one reads an earlier one, functions are closures over the scope, no `self`. An instance is a scope that lives as long as its element. **An instance is not a value**: it is never copied, moved nor compared, and belongs to its parent in the tree (its `watch` blocks refer to its cells). Rejected: a `type` with `self` (explicit receiver, defaults that can't read other fields, no method value: the draft needs the three).
- **`property` declares a read-only input, alive like a `derived` value**: the parent gives the expression, the component reads its current value (`state count = initial` copies it once, as every copy). A property whose expression reads no reactive place is a plain value (the analyzer knows). Two-way binding is not decided.
- **`mount { … }` replaces `function onMount`**: a block, with the cleanup convention of `watch` (a last lambda is the unmount). Creating and mounting differ as soon as a renderer runs at build time: it creates the instance, reads its tree and destroys it without mounting it. Rejected: a magic function name; a `watch` block that reads nothing (it runs at creation, so at build time too).
- **`- item` appends to the list being built**, in an element's braces and inside the `if`, `for` and `when` of a tree; the items fill the `children` field, typed by the component. No slot concept: a slot with parameters is a property holding a function. The dash is needed because a bare name in a literal is the field shorthand. `--` opens a comment, so a doubled dash drops a child silently: a warning is required.
- **The renderer provides typed primitives; the language knows nothing of rendering.** *Revised on 2026-12-03 (next entry): the body of a primitive is written in the platform's language, not in Fa, and nothing is connected with `provide`.* Three layers: the language (`component`, lifecycle, tree), a vocabulary (primitives: components without `render`), a renderer (a library giving a body to each primitive, in ordinary Fa). A renderer is connected with `provide` where the tree is mounted, at build time (`@if target`) or at run time. To prototype with a test renderer before the specification is written: the type of what `render` gives and the grain of the `provide`. Rejected: a tree of descriptions interpreted by the renderer (erased types, boxing, diffing), components generic over the renderer (the parameter spreads everywhere), generic node operations with untyped properties (Solid universal, Vue), code for the DOM generated by the compiler.
- **Implementation direction**: lowered in the analyzer to the existing forms (instance scope, `state` cells, `derived`, `watch`), so the interpreter and the two backends learn nothing; a dynamic region (`if`, `for`) is a `watch` that creates and destroys instances; no virtual DOM.

## Components: primitives in the platform's language, no JavaScript binding (owner, 2026-12-03)

Decided with the owner on 2026-12-03, on the lead's recommendations; the reasons and the alternatives are in [components.md](components.md). It revises the fifth decision of the entry above.

- **No binding of JavaScript code in the language** (the owner): Fa does not reuse JavaScript libraries, so code in the platform's language is needed for the standard library and for renderers only. The standard library stays what it is: built-ins of the analyzer, implemented by each backend's runtime. Set aside, kept in `components.md` §4: typed declarations of JavaScript members (`@javascript`, a type constructor for a JavaScript object), and a `.foreign.fa` contract with platform files and an opaque type.
- **Typed primitives are kept; their body is written in the platform's language.** A primitive is a component without `render`: its properties are its contract. The file next to it implements it for a target (`Text.web.js`, then `Text.js` for every JavaScript target): `create`, one function per property, `insert` and `remove` for a container. The compiler emits static calls; the element of the platform never becomes a Fa value, so no opaque type is needed.
- **Generic node operations stay rejected** (proposed then withdrawn by the lead the same day): `set(node, name, value)` takes a value of any type, which natively and on wasm means a tagged union at the boundary and a comparison of names at each write.
- **The renderer is chosen at build time, by the target.** `provide` where the tree is mounted, and the choice of a renderer at run time, are out of the first version.
- **No imperative call from Fa to the host**: what a component needs from the platform goes through a property or a function it gives.
- **`self` stays written in a type** (recommended by the lead on 2026-12-02 when the owner asked whether a type should read its fields bare, as a component does; the owner did not come back to it): a component has no hidden receiver, its names are declarations of a scope; a type's fields are the shape of a value. `self` tells a method from an associated function, the effects name it, and a bare name in a JavaScript method is an outer variable.
- **The renderers, in order**: the DOM; Windows, macOS, Linux, iOS and Android through the system's webview with that same renderer; then a renderer that draws by itself (SDL3, Impeller, Taffy rather than Yoga, AccessKit, each behind a C interface). Not first: the widgets of each system (five renderers). The risks are in `components.md` §6.
- **From Exact** (Expo's framework, its README read on 2026-12-03): one test driver for every host with a clock that only the test moves; "author, then platform, then default" for the look of a primitive; the first frame computed at compile time. Recorded as ideas, not decided.

## Components: elements, children, mutable properties, the contract of a primitive (decided by the lead, 2026-12-03)

The owner asked for the open points of the page to be specified ("Il faut spécifier ça. Fais-le"). The reasons and the alternatives are in [components.md](components.md) §3.6 to §3.11; the specification is `documentation/advanced/components.md`.

- **An element is a value.** Its type is the name of its component, or `Element` for any element. It is placed with `- item`, given to a property, bound with `let` or returned by a function; placing it twice creates two instances; the properties of an element of a known component can be read. It can't be stored in a `mutable`, `state` or module-level value, nor compared.
- **`children` is an `Array` of an element type, filled by the items only.** A component places what it received with `- item` and `- ...list`; the list is alive and followed by element.
- **A `for` of a tree follows the identity its collection gives its items**: position for an `Array`, key for a `Map`, value for a `Set`, item for a `Pool`. No key written in the loop. Validated by the owner the same day, with the owner's iterator of pairs for the rows of an `Array`: `for (id, todo) in todos.keyedBy((todo) => todo.id)` keeps its instances by key, as over a `Map` (the name, and the stop on two items of the same key, decided by the lead; `components.md` §3.8).
- **`mutable property`** designates a mutable place of the parent, as `use` does, without a mark in the element; with a default it can be left out.
- **`render` holds one expression**: an element, or an `if` or a `when` of elements. Validated by the owner the same day: one root makes sense for a component.
- **The contract of a primitive**: `create()`, one function per property called once then at each change (a third argument `set` for a mutable property), `insert` (which also moves) and `remove` for children, an optional `destroy`; a closed list of types that cross; functions given to the platform are not `async` and declare no `throws` nor `requires`; `fa develop` checks what the platform gives, `fa build` trusts it. On `wasm` the same JavaScript files with a conversion by the loader; on `native` one C function per function, called like an `@extern` function.
- **Still open**, first of all how an application starts (what displays the root of a tree): `components.md` §8.

## Planned syntax in the documentation: ` ```fa planned ` (decided by the lead, 2026-12-03)

The owner asked for components in the documentation before the parser accepts them, and every ` ```fa ` block of the documentation must parse (`doc_snippets`), be formatted, analyzed and served by the language server. A block opened with ` ```fa planned ` is the code of a feature that is specified but not implemented yet, which the parser may not accept: the collectors of the four tests match the line ` ```fa ` exactly and skip it, and the website still reads its language as `fa` (the rest of the line is the block's metadata) and colors it. No code changes. Rejected: listing the blocks in `EXPECTED_ERRORS`, which holds the examples of syntax errors; writing them as plain text, which loses the colors. The task that implements the feature changes its blocks back to ` ```fa ` (`todo.md`, Components, step 3).

## Reactivity, second round: writes through a reference, a dashed entry file, one diagnostic per refused reference (reactivity-fixes-2, 2026-12-02)

- **A reference to a reactive value carries its owner's place** (`designated_place`, `check/reactivity.rs`): a `use`, a `for` variable or a reference parameter with one designated place is tracked when read and notifies when written, as its owner (a `state` value, a parameter receiving a reactive place) would. A reference below an element designates no reactive place yet: its index was evaluated when the reference was made, and the container's source is not a correct fallback (it runs the blocks reading the other elements; review round 1). The static path of a reference to a parameter is rooted at the parameter (`root_of`), so a callee writing its argument through a `use` makes its caller flush. The engines read the one fact (`reactive_reads`, `reactive_writes`); a closure or an observer that tracks or notifies a local `state` value captures it natively (`reactive_values_at`), and a JavaScript `watch` refers to the locals it reads reactive places through instead of copying them.
- **The export name of a file's anonymous export is an identifier** (`export_identifier`, `check/interface.rs`): the file name when it is one, else `$` and the name with `$` for each other character (`async-tasks` → `$async$tasks`; no Fa name starts with `$`, so it can't meet another export). The JavaScript local names go through `names::identifier` in `Scopes::declare`.
- **A reference refused by `REF004` is not reported again when written** (`refused_write_roots`, which already held the parameters refused by `EFF005`).

**Landing of task 44 (decided by the lead, 2026-12-02, 22:50):** B2 of the final review is accepted as a narrowing: `function alias = read` makes `read` copy under the closed forms, and a copying function can't keep a `derived` value natively yet, so the native backend refuses a program `main` ran (a refusal, never a wrong result; JavaScript reads the derived value live). The general fix is the next native task: a copied environment owns the observer of the `derived` values it keeps (`todo.md`, "a function value that outlives its function cannot keep a `derived` value"), which also lifts task 40's refusal.

## E11. Writing a captured reference is `REF021`; `MEM004` asks `captures_reference` (captured-reference-writes, 2026-12-02)

Decided by Fable, 2026-12-02 (`reports/architect-wave-i.md`, question 1), implemented here: what outlives its creation (an escaping closure, a detached task) holds a copy taken at its creation, never a reference.
- **A write of storage declared outside the closure is a write of its copy** (`=`, `op=`, a field, a call that mutates it, the call of a local function that writes it; through a captured local, a captured reference, or a local alias of one, joined or projected): `REF021` where the closure escapes or the task is detached. `record` notes every effect whose place's root is captured (`is_captured`) in `FnCx::captured_writes`, which `finish_captures` keeps as the closure's writes: the write's place is the collection's when it goes through a reference, so the captured names alone missed it (review rounds 1 and 2). A reference a closure makes (`use`, `reuse`) from a captured reference, or from one made so, may designate the copy (`FlowState::copied_references`, replaced where its identity is bound, by `use` or `reuse`, united at joins: a write that may reach the copy on some path is the copy's, review round 5): its writes are the copy's too, which matters when the storage is module-level (a top-level loop item), whose writes are not captures (review round 3). A function walked in a body of its own (a local function at its call, a lambda where it is created) replays its writes through references into the function being walked, translated by that function's `captured_origin` (`replay_reference_writes`): a local function nested in the closure that writes an alias made from the copy writes the copy (review round 5). The message names the captured reference (`note_reference_write`), else the root of the place.
- **A capture refused because it isn't copied (`MEM004`, `CONC017`) keeps the `REF021` of its writes.** Suppressing it needs to know, where `REF021` is reported (`snapshot_closure`), whether the capture is refused, and `MEM004` is checked at the eventual escape, after a stored closure's snapshot. The two diagnostics say two things: fixing the capture with a `let` copy of the data still loses the write. A reference `MEM004` doesn't refuse (a field `use` of a local, whose owner is not a collection) is copied by every engine, and its write was lost natively and kept in the JavaScript copy: refused now. Measured over every tracked `.fa` file: the second diagnostic appears only in the two lines of the new negative case that test it.
- **`MEM004` asks `captures_reference`** (a reference whose value is not loaded), the predicate `CONC017` asks: an Integer loop item, `use` or `Integer in values` parameter captured by an escaping closure is copied and accepted. A capture it reaches through a local function declared outside it that doesn't escape (`called_captures`, `Analysis::escapes`) is read where it is on JavaScript: any reference is refused there, as `CONC017` does for a started function (review round 1). The 24 cases and 5 design repros that used an Integer element as a stand-in for escape tracking capture an `Array<Integer>` element and read its `length`, refusal counts per file unchanged.

## Native: tasks and resources held by collections, variadics, iterators and generic instances (native-tasks-resources, 2026-12-02)

One rule behind the four items: **a container takes a unique item only when it owns it, and the caller and the callee agree on who owns an argument** (the callee's rule, `is_moved_parameter`, decides).

- **A variadic array owns or borrows its items as its parameter does** (`variadic_array`, `lower/calls.rs`). A callee whose parameter consumes tasks owns the array and the items, taken from their owners; the array is not a temporary of the caller's statement (it was, and was dropped twice). A callee that borrows it reads the items where they are: the array holds them as they are (`push_item`; converted as a borrowed argument is, `convert`), the temporaries among them stay the statement's, and only its storage is freed (`Cleanup::Shallow`). The array is the caller's from its allocation (a temporary, or its shallow cleanup), so an error raised by a later argument frees it. A resource given to a variadic parameter is no longer copied, so destroyed once; a borrowed variadic of strings no longer copies each string.
- **The value an iterator's `map` makes is owned by the round in a holder with a drop flag** (`Holder`, `lower/iterators.rs`; the flag is cleared at the start of each round and by a consumer that takes the value, in place of a zeroed slot: a resource may be all zero, and a round a later `filter` skipped destroyed one). `toArray` takes it (no copy) and a `for` variable designates it. `MEM003` stays for `toArray` of unique items, even those a `map` makes: lifting it (asked by the task) admitted programs whose made resources the JavaScript targets never destroy (a later `filter`, a callback error mid-chain: review rounds 1 and 2); it is a follow-up gated on that cleanup (design/todo.md).
- **A generic instance asks the instance's concrete type whether a local holds a resource** (`own_local`, `give_up_place`, `moved_field_paths` through `concrete_type`): a local of a type parameter moved out is not destroyed as a zero.
- **A call gives a task argument only to a callee that owns the parameter** (`is_moved_parameter`, the callee's rule). A generic instance's parameter of a type parameter borrows (the generic body only reads it, E3g), so its caller keeps and drops the argument; it gave it up before (zeroed), and `countTwice` read a zeroed array.
- **Item 1 (a `Map` literal holding a task) needed no change**: the program and its variants pass at the base natively; `unique-items-map-literal.fa` locks them.

## Effects through delayed code (effects-through-delayed-code, 2026-12-02)

- **A task cancelled by a closure is cancelled wherever the closure may run** (lead's decision; `check/tasks.rs`, `note_cancelled`, `apply_closure_cancels`): a `task.cancel()` in a closure on a task of an enclosing function is noted in its `FnCx::cancels`, kept by `finish_captures` in `closure_cancels` (by lambda and declaration node, as `called_captures`), and the task joins the flow's `cancelled` tasks at the points where the closure's effects already apply: a lambda, a `watch` body, a `derived` value and a started block where they are created, a local function at its calls, where it is given and where it is used as a value. Applied in an enclosing closure, it joins that closure's `cancels` in turn. The await of the task then has `Cancelled` among its errors (`AwaitInfo::cancelled`), and the engines handle it. Conservative: a local function used as a value counts even if it is never called, a `derived` value even if it is never read; a closure created after the `await` does not count, nor a function only named or called in `Type<…>`, which doesn't evaluate its operand (`BodyCx::unevaluated` while the operand is checked, `check_unevaluated` in `structural.rs`: `note_cancelled` does nothing there; a body walked on demand from there is a new body and keeps its cancels; review rounds 5 and 6). A module-level task counts the same way (`Walker::is_outer_value`: the function doesn't own it), cancelled by a function, a callback or a reactive body of the module (review round 1).

## Borrowed arguments stay borrowed (native-borrowed-arguments, 2026-12-02)

- **A built-in that lends its items to a callback gives it borrowed parameters** (decided by the lead, 2026-12-02): `ParamSig::borrowed` on the parameters of the callback's function type, set once by `Walker::callback_with` for every lending built-in (`reduce_method` gives the accumulator, owned, and lends the items). A lambda checked against it declares its parameters `SymbolKind::Parameter { borrowed: true }`, and its own type keeps the flag. `Symbol::is_consumed_parameter` is the one answer to "does this function own its parameter" for the analyzer (moves, `MEM002` stores, destructured parameters), the JavaScript generator (drops of what a function consumes) and the native lowering (`is_moved_parameter`, `callee_owns_parameter`), so a lent task is no longer dropped by the callback natively (a segmentation fault or a deadlock afterwards). Storing, returning or giving away a lent unique item is `MEM002`, the existing rule of a borrowed parameter. A function value whose parameter consumes is not assignable to a lent one (`TypeStore::consumes_lent`, `E-TYPE-1` with a hint), rather than a new code.
- **A value lent to a union parameter is boxed where it is** (`lend_box`, `lower/objects.rs`): an argument the callee borrows (`callee_owns_parameter` false), or an item of a variadic parameter that borrows, converted to a union is a box on the caller's stack holding the value's bits; the value stays owned where it was (a local, a module-level value, or the statement's temporary), so the callee's reads see it and nothing is copied, allocated or dropped. Before, `box_value` boxed a copy that the statement dropped: a resource was destroyed by the call, then again by its owner. The callee can't keep the box (the parameter borrows); a copy of it (`fa.copy_box`) allocates a box of its own, since a box with data is never a constant box. An optional (`Resource?`) already wraps the value without a copy, and a named union holding a resource given to `Shape | Integer` is destroyed once (checked at -O0 and -O3 with the leak check); an inline named union (`InlineUnion`) and a recursive link keep `convert`'s path.

## An iterator never leaves its frame; a pattern's defaults run in the function (iterator-frame-and-pattern-defaults, 2026-12-03)

- **`CL030` of the inferred type, at the store points that exist.** A value is stored outside the function walked when the root of a destination of an assignment or of a built-in that keeps its argument (`stores_arguments`) is not a local of the function (`is_function_local`: a parameter, `self`, a module-level value, a local of the code around a local function or lambda): the two points `task_stored` already reads. A value holding an iterator there is `CL030`, and so is one captured by a closure that escapes (`snapshot_closure`, where every escape is noted). Module-level code is one frame: `mutable stash = [numbers.values()]` at the top level stays accepted. Conservative: a local function storing an iterator into a local of the code around it is refused even when the iterator was made outside it.
- **Generic instances: `framed_params`, the twin of `copied_params`.** In a generic body, the same two points (and an escaping capture) note the type parameters the value holds (`TypeStore::held_params`); the fact spreads along the generic calls in the same loop as the copies, is published in the interface (part 20 of its hash), and a binding of such a parameter to a type holding an iterator is `CL030` at the call. A generic function type's parameters have it (its body is unknown). A parameter the body copies (`copied_params`: returned when borrowed, put in a local list…) is stored too (E3k): bound to an iterator, it is `CL030` as well. That refuses `identity(numbers.values())`, which stopped on Bun on the base (`TypeError: %ArrayIteratorPrototype%.next requires …`: the generic copy of an iterator).
- **One walk, pruned by a flag computed at interning (review rounds 1 to 4).** "Holds an iterator" and "the type parameters it holds" are `TypeStore::holds`: fields, items, a named union's members of its mask (a member: its own payload), a shared handle's contents, recursive types, each type once; it enters only the types with the flag asked (`HAS_ITERATOR`, inherited where `HAS_PARAM` is: aggregates, `Sync`, a named type's arguments; `HAS_PARAM`). A named type's flag comes from its arguments, which relies on a written iterator in a type being refused at its declaration: a field (as before), and now a member's payload not written as an inline object (`type Held = Union { Stored = Iterator<Integer> }` was accepted on the base) and the fields a type spread brings (`{ ...Type<template> }`, review round 5). `framed_params` records the held parameters (a kept `Mutex<Item>` keeps `Item`), `copied_params` the owned ones (a copy of a `Mutex` doesn't copy its contents). Not yet one computation over every constructor: `CArray`, `Task`, `Pointer` and `CStruct` are missed (review round 6; `todo.md`, "The iterator-holding flag as one computed type property").
- **A parameter pattern's defaults are deferred, the pattern is not.** `destructure` runs where it ran (its bindings, typed by the fields' nonoptional types, are visible to the later annotations: `({ count }: First): Type<count>`); a default of an existing field is pushed to `PatternNames::deferred` with the number of symbols the function's scope had then, and checked after the `FnCx` push (`check_field_default`, shared with the other patterns) with the later symbols of that scope hidden (`SymbolTable::hide`): it resolves exactly as on the base, walk by walk. A default of a field the type doesn't have is still checked in place: the binding's type is the default's, which the later annotations need (follow-up in `todo.md`).

## Started union arguments and `reduce`'s accumulator, natively (native-started-union-and-reduce, 2026-12-03)

- **A started task owns a copy of the block of each union argument it borrows** (`fa.box_block`, `lower/ownership.rs`; `initial_suspend`, `lower/tasks.rs`): a started call lends a union argument as an awaited call does (`lend_box`, a box on the starter's stack, for direct starts and starts through a function value alike); a task started without being awaited at once gets `MODE_STARTED`, and before its first suspension copies the box's block (its size read from the box's id, as `fa.drop_box` frees it) into a block it frees when it ends (`Cleanup::BoxBlock`). The data is never copied nor dropped: its owner, which the analyzer makes outlive the task (`CONC018`), destroys it once. An awaited call, an `await start` (A15) and a detached task (which owns copies, `MODE_OWNS`) don't copy; a constant box (a member without data) and an arena box are kept as they are.
- **`reduce` gives its accumulator to a callback that owns it** (`callee_owns_parameter` of the callback's type, position 0: a task, or a value holding one): it no longer drops the old accumulator after the call nor when the callback fails. One `reduce_step` (`lower/closures.rs`) for arrays, sets and maps; `Iterator#reduce` owns its accumulator through a flag (`Cleanup::Flagged`), cleared while a callback that owns it runs, so that an error of the iterator still drops it.
- **A failing callback's handler drops only what was live when it failed** (`callback_with_fixup`): the call's result, registered after the call, is set aside while the handler raises. Before, a callback returning an object and throwing in `reduce` destroyed a zeroed object (`drop 0`).

## The iterator-holding flag covers every type constructor (iterator-flag-and-small-checks, 2026-12-03)

- **One list of containment edges.** `TypeStore::held_parts` lists what a value of a type holds: fields, items, payloads, a shared handle's contents, a task's result, a pointer's target, a `CArray`'s items. `TypeStore::holds` walks it (`contains_iterator`, `held_params`), and `TypeFlags::HAS_ITERATOR` is computed from it at interning; no arm of the flag computation lists `HAS_ITERATOR` any more. A named union's payloads and a recursive type's target may not be known at interning: there its arguments stand for them (`declared: false`); a declaration refuses an iterator it writes, so its parts hold one only through them.
- **A `Task<T>` holds what `T` holds** (the lead, 2026-12-03): `function make = () => start numbers.values()` is `CL030` like the plain return.
- **An iterator is never a C value** (the lead, 2026-12-03): `Pointer<T>` and `CArray<T, n>` written with an iterator-holding `T`, and `Pointer.allocate` of one without a written target, are `FFI009` (`check_c_value`: any `Pointer` or `CArray` the type holds, at the type constructors of `foreign.rs`, `Pointer.allocate` and every generic type application, so an alias `Address<Iterator<Integer>>` or a generic `CStruct` applied to an iterator too), and the type becomes `Unknown` (no `CL030` cascade). A `CStruct` field holds one only through them. A generic function's `Pointer<Item>` or `CArray<Item, n>` instantiated with an iterator by a call is not refused at the type: the walk enters them, so the instance's frame rule (`CL030` at the call, or at the return) applies.
- **A started block's result is returned from its frame** (review round 1): `start do { … }` whose result holds an iterator is `CL030`, like a function's return.

## A parameter's pattern has no default for a missing field (iterator-flag-and-small-checks, 2026-12-03)

- **Refused, `E-DST-3`** (the lead, 2026-12-03): in a parameter's pattern (nested patterns and lambdas included), a default for a field the parameter's type doesn't have is an error: it would always apply, so it is not a default; TypeScript refuses destructuring a property the type doesn't have; and it closes every effect of such a default (its `try`, a `mutates` call), which ran in the signature, outside the function. `let` and `mutable` patterns keep their documented behavior. The refused default is still checked in the function's context (`PatternDefault::expected` is `None`), with the binding typed `Unknown`, so it adds no `E-ERR-10` or other cascade.

## `fa format` reaches its fixed point in one pass (iterator-flag-and-small-checks, 2026-12-03)

- Brackets break around an item holding a group broken on purpose (a record literal written over several lines, hugged by a call inside the item): `bracketed_elements` reads `has_broken_group`, not only `is_broken`, so they break as for a directly broken item (a call that hugs its own last argument keeps its layout: review round 1): the first pass's `console.log(\n\tf(Paired {…})\n)` is kept by the second instead of becoming `console.log(f(Paired {` with the flat bracket's indent.

## A started task's variadic argument, natively (native-started-variadic, 2026-12-03)

- **A started task owns a copy of the variadic array it borrows**, by the mechanism of a union parameter (`box_block`, `lower/ownership.rs`; `initial_suspend`, `lower/tasks.rs`): the starter's statement frees the array (its shallow cleanup), so under `MODE_STARTED` the task copies the array's items bitwise (`fa_array_copy`) and the block of each union item's box (`fa.box_block`: the starter lends them on its stack), and frees both when it ends (`Cleanup::BoxBlock`). The items' data stays its owners' (`CONC018` makes them outlive the task), destroyed once. A variadic the callee owns (`is_moved_parameter`: the array is given), an awaited call, an `await start` and a detached task (which owns copies) are unchanged. The array is copied rather than handed over by the starter so that the starter's cleanup and the error path of a later argument stay as they are, and one mechanism serves both parameters.

## Written fingerprint API (O3, 2026-12-06)

`WrittenType::semantic_fingerprint` and `GenericMethod::semantic_fingerprint`
canonicalize method selections recursively before using the existing stable hash.
Method order is insignificant; declaration identity, phantom arguments, nested
written origins and their positions remain significant. Identities survive type
store remapping. Arguments must be substituted before fingerprinting.

This ports only the fingerprint delta from `5259a8b8`. The existing `stable_hash`
and all cache keys remain unchanged. The first consumers are planned in O14
(written generic Resource finalizers) and O19 (Bun pointer descriptors). No
consumer lands here; lexical finalizer capabilities and persistent compiler-cache
identity remain separate work (O14 and B2).

## pointer-read-unique (2026-12-06)

`Pointer#read` and `Pointer#toArray` use the existing `copies_items` effect
and `copy_built_items` check: the result type owns exactly the copied
referent (or referents), so the same uniqueness query and generic copy
facts apply without another check or a change to the engines. `MEM003`
suggests borrowing through `pointer.value`. Allocation, writes and freeing
retain their existing ownership behavior.

## worker-pool-unique-state

A WorkerPool literal always copies its worker state, including implicit default
state and replacements after a restart. The checker records the worker type with
the existing generic-copy facts and rejects its canonical Unique ownership
category with MEM003. This is independent of expression freshness, last use, and
worker count. Shared handles stop the ownership traversal as elsewhere; no
backend rule or extra pass is needed.

## `MEM004` for a captured reference into a record's field (mem004-record-fields, 2026-12-06)

- **The owner of a captured reference is the place above it** (`check_escaping_references`): the collection of an element (`owner_place`, as before), else the record of a field (`use name = holder.name`, `holder.inner.name`, `inner.name` with `use inner = holder.inner`). Its root decides as for an element: a local, or a module-level `mutable`, may not outlive the escaping closure (`MEM004`); a module-level `let` or `static` does. A reference whose place has no parent (`use alias = local`) is not checked, as before. Directly, the capture is refused when its value is not loaded (`captures_reference`, unchanged: a `String`, a record, a collection); through a local function declared outside the closure that doesn't escape, any reference is refused (E11), which closes the wrong result of `transitive-field-read.fa` (JavaScript 20, LLVM 10).
- **`captures_reference` keeps `is_loaded`; it doesn't ask the ownership category yet.** The task named option C (the category), and the outcomes the task listed (a `String` field and a `Point` field refused, the element cases of E11 unchanged) contradict it: an `Ordinary` value would be a copy, so both would be accepted, and measured over every tracked `.fa` file the category alone drops 27 refusals in 19 files (pool-node captures of the links reviews, top-level escapes, three `CONC017`), whose copies the engines haven't been shown to make (the sanitizer entry of `todo.md`). The owner rule above is the one question for elements and fields, with no list of field forms. Only `captured-reference-writes-errors.fa` changes among tracked files: four captures of a `Point` field (three of a local, one of a module-level `mutable` in a top-level loop) are now `MEM004` besides their `REF021`.

## Compile-time closures of copying local functions; `Map.map` (comptime-closures-map, 2026-12-06)

- **A closure captures the closures of the copying local functions it reaches, at compile time too.** The lowering to the interpreter (`comptime/lower.rs`) gives a closure the analysis's captures, then the copying local functions (with captures, escaping) it names or reaches through the non-copying local functions it names, declared outside it (`closure_captures`): their slots hold the closure made at the declaration, so a helper calls that closure instead of building another from the current values. The same rule as native's `reached_closures` ("A copying local function takes its copies where it is declared"). Each function's reach is computed once per session (`State::reached_closures`, beside the lowered functions, forgotten with them when a file changes): each function is lowered by its own `Lowerer`, so a cache in the lowerer would walk a chain of N local functions N² times (1,200 functions: 9.6 s, now 0.7 s). A memoized recursion, not Tarjan's components: `FN015` (a block's function names only the functions declared before it) leaves no cycle but a function naming itself, which `declared_outside` skips; every reached function is then bound in the frame that makes the closure.
- **`Map.map` gives a map with the same keys, `Set.map` an array of every result**, as the types and the JavaScript runtime say (`callbacks.rs`); the interpreter gave the array of the values (whose `size` read `0`) and a deduplicated set.

- **A started task owns a copy of the variadic array it borrows**, by the mechanism of a union parameter (`box_block`, `lower/ownership.rs`; `initial_suspend`, `lower/tasks.rs`): the starter's statement frees the array (its shallow cleanup), so under `MODE_STARTED` the task copies the array's items bitwise (`fa_array_copy`) and the block of each union item's box (`fa.box_block`: the starter lends them on its stack), and frees both when it ends (`Cleanup::BoxBlock`). The items' data stays its owners' (`CONC018` makes them outlive the task), destroyed once. A variadic the callee owns (`is_moved_parameter`: the array is given), an awaited call, an `await start` and a detached task (which owns its arguments, taken at the call: native-double-destroy) are unchanged. The array is copied rather than handed over by the starter so that the starter's cleanup and the error path of a later argument stay as they are, and one mechanism serves both parameters.

## Native double destructions: a watch's unique capture, a detached task's arguments (native-double-destroy, 2026-12-06)

- **A `watch` or `derived` refers to a unique `mutable` local it captures** (`observer_captures`, `lower/reactivity.rs`). It copied every `mutable` local not read for its reactive fields into its environment, and its release destroyed the copies: a resource captured that way was destroyed by its owner at the end of its scope and again when the program ended (`r5-watch-resource`). A copy of a unique value (`TypeStore::is_unique`) is not a value of the language; the observer refers to it as it does to a `let` local (JavaScript's `watch` closure does too; its `derived` value still snapshots it: `todo.md`). Sound because the analyzer already lists the observer as a reader of what it reads while it may run (`borrowing_read_later`): the owner can't be moved then (`MEM002`), and a `watch` outside the top level is disposed by a cleanup of its block, before the owner's own cleanup. A reassignment of the `mutable` local is seen by the observer, as on JavaScript. `advanced/reactivity.md` says it.
- **A detached task takes its arguments at the call instead of copying them** (`lower/calls.rs`, `task_call` in `lower/tasks.rs`). `task_call` copied every by-value argument with a drop (`emit_copy`) after the statement had registered its own: a temporary resource in a variadic was destroyed by the statement and by the task, and a moved resource by its local and by the task. The call now `take`s each argument the task doesn't consume once every argument is evaluated (an argument may throw before): a temporary is unregistered, a local the analyzer moves (`moved_reads`, `is_storage_move`) gives its value up, anything else is copied as before; a variadic array is built as for a callee that owns it (its items taken). The same values go to the eager branch (a start from a blocking call, or in a program without asynchronous mode, runs at once and borrows them), which drops them after the call. The copy loop is gone (−26 lines). The arguments passed by pointer, lent to a union parameter or given to a parameter with a default were not covered: native-detached-arguments, below.

## A callback's declared arity comes from the analysis (wasm-generic-indirect, 2026-12-06)

- **The cause of the wasm -O0 "function signature mismatch" in generic instances was not a wrong instance's signature but a missing truncation.** A call through a callback's type gives the parameters the callback declares (`map((item) => …)` declares one of `map`'s two), which `declared_arity` (`lower/closures.rs`) read from `functions`, keyed by node; the lambdas and local functions of a generic instance are keyed there by an instance key (`lambda_instance`), so it found nothing and the call passed the index too. Native ignores an extra argument and -O3 inlines the call away; wasm's `call_indirect` checks the signature. A callback that captures nothing is called directly, by its function; a capturing lambda goes through its closure: every capturing lambda declaring fewer parameters than its type, in a generic function, trapped at -O0, nested or not (the nesting and the aliases of the two reports were incidental).
- **`declared_arity` reads the analysis's `FnInfo`** (the lambda's, or the declaration's of a local name), which every instance shares: the declared parameters don't depend on the bindings. No instance-keyed lookup is added.

## A reference to a `state` field designates the field's source (reactivity-field-reference, 2026-12-06)

- **The analyzer gives a `use` the chain of its own value** (`declared_chain`, `check/reactivity.rs`): when the place a `use` designates is the one its value names (no `reuse` moved it) and its path crosses no element, a read or a write through the reference gets the reactive places of that value, so a `state` field on the way is a `ReactiveRoot::Field` whose access node is the declaration's (`use count = counter.count`: the source of `count` in `counter`), and the path is reactive for the static checks (a `derived` value reading through the reference is pure, a `watch` writing what it reads through it is `REA003`). The engines evaluate the object again from that node, as for any field root: the declaration's target is a chain of names and fields, pure. A parameter given such a reference receives that place (D24). A moved `mutable use`, a value starting at a `mutable use` (evaluated again after a `reuse`, it would designate another object: review round 1) and an element keep the previous result (`design/todo.md`, item 5).
- **Natively, the object of the field is reached like a `state` value** (`reactive_values_at`, `root_symbol`): a function, a lambda or an observer whose code tracks or notifies a field through a reference captures (or makes global, `find_shared_locals`) the root local of the object; an observer refers to it, never copies it, so the field's source keys on the same address.
- **A native observer keeps the global holders of top-level references** (`observer_function`): it emptied every reference holder, so a `watch` reading a top-level `use` that a function also reads made a second, null holder and printed a wrong value (`-0`, on the trunk, any field type).


## A detached task takes every argument it is given (native-detached-arguments, 2026-12-06)

- **One mechanism for every parameter kind**: the call takes the argument (`take`: a temporary is unregistered, a local the analyzer moves gives its value up, anything else is copied) once every argument is evaluated, and the task owns it under `MODE_OWNS`. Three kinds were left out of native-double-destroy's taking: a parameter with a default (nobody owned the given argument: the statement freed it before the task ran, `given 6 []` or a crash), a record passed by pointer (`initial_suspend` snapshotted the caller's place with a copy while its owner kept it) and a union parameter (the value lent on the stack, `lend_box`, then the box copied whole). Each resource was destroyed twice, or read after its statement freed it.
- **A parameter with a default**: the call takes its given argument as the others; the task owns its value through the flag of its default (`Cleanup::Flagged`, set when the default ran), which `initial_suspend` sets under `MODE_OWNS` too. A by-pointer parameter's default registers its flag on the parameter's place (the phi of the given pointer and the default's slot: the flag is only set when the place is the slot), so that `initial_suspend` finds it there.
- **A value passed by pointer** (a record, a receiver `self`): a detached start evaluates it as a value instead of a place (`argument_place` is skipped), takes it with the others and passes the address of a slot holding it; the task's snapshot moves it out of that slot before its first suspend, a bitwise move instead of `emit_copy`, unless its default ran (then it is the task's own already). The receiver's take reads its receiver node (`method_receiver`), the node the analyzer moves (`start named.show()` moves `named`: `MEM002` on a later use). A view of another object type is converted and copied by `take` as before; nothing is written back into the place a detached task doesn't borrow.
- **A union parameter**: instead of lending the value (`lend_box`), the call takes it and boxes it as a temporary (`box_value` moves a temporary into the box); the box is taken with the others and the task drops it (data and block) under `MODE_OWNS`. The copy of the box's block under `MODE_STARTED` (a kept task borrowing a lent box) is unchanged.
- **The eager branch** (a start from a blocking call runs at once and borrows) drops what was taken in reverse order, as a statement drops its temporaries.
- Not covered: a unique field given to a detached task while its owner keeps it is accepted by the analyzer and copied by `take` (`todo.md`: an analyzer rule, refusal or move). Settled by task-borrows-detached-move, below.

## JavaScript: a detached task destroys what it took when it ends (js-detached-arguments, 2026-12-09)

- **The start takes, the task destroys.** At a detached `start` call, each argument goes through `take_argument` (`codegen-js` `generate/functions.rs`) with the type of the parameter it is given to (`parameter_of`, the lookup reference parameters use too): a parameter that consumes it (`consumes_parameter`) destroys it in the callee as before; a parameter that may hold a resource (`may_hold_resource`, a type parameter too) makes the task take it; a parameter that can't hold one (a structural view, `(plain: Plain)` given a `Resource`) gets a converted value, and the statement destroys the argument at its end, as natively. A whole receiver (`value.method()`) is taken with its own type; the statement no longer destroys a temporary receiver (`temporary_receiver`). The taken values are kept in function-level temporaries and given as data, `faDetach(task, [[destroy, value], …])`, in the reverse order of the parameters (a variadic's elements in order), the receiver last. Every parameter kind goes through these lines; nothing is decided per kind.
- **At native's moment.** An async instance's end is seen by the runtime only a microtask after its body returned (its promise), after other tasks resumed in the same turn. So an async instance with a parameter that may hold a resource (`takes_task_arguments`) takes the destroys at its entry (`faTakeDrop($task)`) and runs them in its `finally`, before its own parameters' defaults, as the coroutine frame does natively; it is marked `faTakes` (a statement after a declaration's instance, `faAsyncValue`'s third argument for a lambda's, carried by `faBindGenerics`). `faStart` sets the task's `bodyDrops` from the body it runs, and `faTakeDrop` gives the destroys only while it is set, then clears it: the task's body takes them, in this file or another, called directly or through a function value; a later call of the same task (an awaited function receives the caller's task) never does, whatever its parameter types. Otherwise (an unmarked body: an instance whose parameters can't hold a resource, a value bound by another wrapper; a body that can't suspend, `faStartCall`; a task cancelled before its first turn) `faEnd` runs them, and a blocking start (`faFinished`, ended before `faDetach`) at once.
- **Not covered**: a field receiver (`owner.field.method()`) is not taken (pre-existing, `todo.md`).
- **js-detached-leftovers** (2026-12-09): a `start` in an argument of a detached call (directly or in a lambda argument's body) saves and restores `pending_start` around its own call, so the outer call still starts a task. An argument that throws after the call took others (the receiver, an earlier argument) destroys them as the error leaves, as natively: `start_expr` captures the lines of the call and, when it took something, emits them in a `try` whose `catch` destroys the taken variables and rethrows; the variables are cleared before the `try`, so a loop's earlier start (whose task owns them) is never destroyed again (a destroy skips `undefined`). A field receiver (`holder.inner.show()`) is copied with the field's type (`detached_receiver` gives it), not the target's; a move-only one is passed as before (not taken yet: `todo.md`).
- **One path** (slim-js-detached-arguments, 2026-12-09): the copy and the take of an argument are one call (`take_argument`); the drops are ordered once, by `start_expr`, which splits off what its call took (a `start` nested in an argument's lambda keeps its own). Same outputs, 68 fewer lines.
- **Compile time**: the interpreter has no tasks; nothing to change.

## Field paths in the effects of a function type (function-type-effect-paths, 2026-12-06)

- **One path resolution.** The `mutates` paths of a function type (`(out: Output) => Void mutates out.text`, `players[..].score`, a field of a field) are read by `declared_effects`, the declarations' own (`check/effects.rs`), in the scope of the type's parameters: the same steps and the same checks (`EFF005`, `EFF008`, `EFF014`), roots matched by position. A path must start at one of the type's own parameters (`path_root_name`, `check/type_expr.rs`): a module-level value, `self`, a requirement and `invalidates` in a function type stay `AN001`, as before.
- **The fit is coverage, not equality.** `TypeStore::uncovered_effect` (`types/relate.rs`) asks `set_covers` for every effect of the function, the rule a body's effects meet against its declaration: `mutates out` covers `mutates out.text`, `[..]` covers an index, `mutates c` covers `invalidates` below an element of `c`. A function that has an effect the type doesn't declare is refused (`E-TYPE-1`), and the message names it (`missing_effect_hint`: "`addBonus` mutates `player`, but the function type doesn't declare it"), with the function's own parameter names, since a function type is displayed without its effects.
- **A method fits a function type with its positions without `self`** (review round 1). A declaration numbers its parameters with `self` at 0; a function type, a structural type's `(self, …) => …` method and its calls number them without it. `effects::without_receiver` shifts a method's effect positions (roots, `[index]`, `[index..]`) where a method meets a function type: a method value bound to its receiver in `sink` (`tool.change`, one parameter fewer than the method: `method_value`; `Tool.change` takes the receiver as its first argument and keeps the declaration's positions), and a method a structural constraint requires (`missing_method`, `check/generics.rs`, whose `GN013` names the missing effect too). A direct method call keeps the declaration's positions.
- **A function type's `in owner` parameter is a reference for its effects** (review round 1): `declared_reference_parameter` (`check/references.rs`) finds the parameter in the current scope and accepts a written `in owner` annotation as well as the declarations' flow registration, so `mutates item` on `item: Integer in items` is a whole-reference mutation, not `EFF005`.

## `deleteWhere` and `reduce` destroy what they remove or replace, on JavaScript (js-destroy-replaced, 2026-12-06)

- **`deleteWhere` destroys each removed entry as the predicate accepts it**, as the LLVM targets do (the predicate's later calls print after the `destroy`): the generator passes the drop function of the receiver's items (a map's values; a key or a set's value can't hold a resource, `CL020`) as the last argument of `faArrayDeleteWhere` (an array, an ordered columnar), `faDeleteWhere` (a set, a map, a pool or a columnar of objects, a relation pool) and `FaValuePool#deleteWhere` (a pool of values, e.g. `Pool<Resource | Integer>`); one `removed_entry_drop` (`generate/resources.rs`) for all. `faDeleteWhere` now deletes each entry during the pass (a JavaScript `Map`/`Set` and `FaHashMap` allow it) instead of collecting them for a `finally`: a predicate that fails leaves the entries it matched before removed and destroyed, the others in place, as before.
- **`reduce` destroys each accumulator it lent to its callback once the callback replaced it or failed** (`faReduce`'s `drop`, in a `finally` around the call), unless the callback owns it (the native `callee_owns_parameter` rule: a task, or a value holding one; the callback drops or returns it). An array's `reduce` keeps the engine's `Array#reduce` when nothing is destroyed, and calls `faReduce` (which gives an array's callback the index) otherwise.
- **`reduce` consumes its initial value** (decided by the lead, 2026-12-06): memory-management says a borrowed resource parameter can't be returned as an owned result, and `reduce` over no item returns its initial value, so for a type that can't be copied the call owns it. The analyzer publishes it as for any consumed argument (`apply_call_effects`, `check/effects.rs`: the initial argument of every `#reduce` is a copy site, `note_copy_site`, taken before the callback's captures are checked, a lambda written in the call included): a local given there moves at its last use (used afterwards, a borrowed parameter, an element of a collection, a part of a returned reference, or captured by the callback, which runs after the call took it, a field moved out included (`consume_reduce_initial` checks what the callback reads against the fields taken, and conservatively what the local functions it calls capture: one reading only a field next to the one taken is refused too, design/todo.md): `MEM002`; a generic function's borrowed `Item`: `MEM003`), and its owner no longer destroys it, on every engine. The engines never classify the initial value: `faReduce` destroys every accumulator it lent, the initial value included. This also ends the native double destruction of a lent initial value.
- **A generic accumulator is never destroyed by `reduce`** (its callback's accumulator parameter has a type parameter): the generated JavaScript is erased, and an instance's callback may own it (a task-holding value) and destroy it itself. Its replaced values are left (a leak, design/todo.md, "JavaScript leaves the replaced accumulators of a generic resource `reduce`") rather than destroyed twice. The hidden drop capability (`Hidden::Drop`) gives generic code the drop function, not whether the instance's callback owns its parameter: that needs a new capability (design/todo.md).

## Landing js-destroy-replaced after eight review rounds (decided by the lead, 2026-12-06)

- **`reduce` consumes its initial value** (decided at round 4): memory-management forbids returning a borrowed resource as an owned result, and `reduce` over an empty collection returns its initial value, so the call owns it; the analyzer publishes it, the engines read it and no engine classifies the initial value as new or lent.
- **Landed with one recorded false refusal** (round 8's only finding): a `reduce` callback calling a local function that reads only a field next to the taken one is refused (`MEM002`), because the capture check doesn't follow the fields a called function reads. Sound, recorded in `design/todo.md`.
- **The general rule is its own task**: rounds 5 to 7 each found another way for a callback to capture what another argument of the same call consumes. That is not specific to `reduce` (a lambda argument capturing a value a later argument consumes is accepted for any call, `design/todo.md`): a call's arguments are taken in written order, the captures of the later arguments included, as a literal's items are.

## `every`, `some` and `find` of sets and maps stop at the deciding entry, natively (every-some-early, 2026-12-06)

- The native traversal of a set's or a map's entries (`lower/tables.rs`, `entries_until`) ends after the statement of the entry whose body returns a true stop flag; `for_each_entry` is the same traversal without a flag (its IR is unchanged). `every` stops at the first entry whose callback fails, `some` at the first that holds, `find` at the first match (it called no callback after the match already, but walked the remaining entries). Every kind of set and map (standard, growing, inline layouts) shares that traversal. Compile time, JavaScript, pools, columnars and iterators already stopped; `every-some-early.fa` counts the calls on each kind.

## The form `Compare`, adopted by the three engines (forms-compare, 2026-12-06)

- **`Compare` holds node identifiers, not `Operand`s** (`lower/compare.rs`): `first`, then `rest`, the operator and operand pairs, and `pairs()` gives each comparison with the operand before it. No `Operand` (consumption, conversion) exists in the code yet; a comparison's operands are read by value and converted by each engine as before. The field becomes an `Operand` when the type lands, for every form at once.
- **The engines build it from the view they dispatch on** (`Compare::new(operands, operators)`), and `compare::form(tree, node)` serves the readers that hold only a node (the dump). `View::Comparison` is not marked `#[deprecated]`: the dispatch of the three engines reads it inside functions already marked `raw: 3`, and the remaining readers (the operands of an `assert`, two lists of view kinds in the LLVM generator) would each need a new mark, a `+` line of the contract list. `slice 9a` records the adoption of the evaluation.
- **Compile time binds a middle operand on its first use**: its right side of `a < b()` is `{ let slot = b(); slot }`, and the next comparison reads the slot. The binding stays inside the short-circuit, so an operand after a false comparison is never evaluated.

## Task false refusals: a spread's source, the tasks a call's result holds (task-false-refusals, 2026-12-06)

- **A spread given to a kept task is judged by its source** (`borrow_arguments`, `check/tasks.rs`): `start read(...values)` borrows `values` like `start read(values)` would (the native task's copy of the variadic array is shallow, so the items stay their owner's, which must outlive the task), and `start read(...make())` is still a temporary (`CONC018`). A field or an item is judged by what it is read from: `make().values` and `...make().values` are temporaries (accepted on the base without the spread: the review of this task); a field or an item of a call's reference result (`pick(holders).values`, `Holder in holders`) is read from the owner the call refers to, which the task borrows.
- **A call's result holds only the tasks its callee may keep.** A `Task` parameter the function's body and its parameters' defaults only cancel or await (`task.cancel()`; `await task` when the task's value can't hold a task, `is_move_only` and no type parameter: the value of a `Task<Task<…>>` can be kept; outside the functions and `start`s it creates) ends in the call: a task left in its scope is cancelled and waited for when the scope ends (concurrency.md). That fact (`Walker::ending_parameters`, computed once at the end of the function's walk by `finish_ending_parameters`; `Parameter::ends_in_call` in the interface, in its hash) makes a call that isn't started end the tasks of those arguments (`after_call`; only an argument that certainly gives its task (`gives_one_task`: a `start`, or a local never assigned again whose declaration's value does; not an `if` that may give either of two); not a call that may not run: a `?.` call or a call in its arguments, `BodyCx::optional_arguments`, which a function walked from there starts again from zero), and `tasks_from` leaves them out of what the call designates (`TaskState::ending`). Any other use of the parameter (returned, stored, given to another function, captured) keeps the old answer: the result may hold every task of the argument. The fact is syntactic rather than the flow of the returned value (`tasks_from` follows only `Task`-typed locals, so a task kept in a record local or a collection would be missed): the rule is sound by construction, and covers the functions that cancel or await what they are given. A function of a cycle not yet finished has no fact (the conservative answer).

## The effects of a stored lambda (stored-lambda-effects, 2026-12-06)

- **A stored lambda's effects meet its function type with the named functions' fit.** A lambda's type doesn't carry the effects it infers (they happen where it is created, in the call it is given to), so a lambda given to a parameter that stores it, stored in a field or a collection, or returned, was never checked against the type it is called through later. `check_function` now records, for every lambda without written effects, the effects its body infers and those its expected function type declares (`Walker::lambda_effects`); `check_stored_lambda` (`check/requirements.rs`), the existing check of every stored lambda (`REQ007`), asks `TypeStore::uncovered_effect` whether the type covers them (`check_stored_lambda_effects`, `check/effects.rs`), and refuses the lambda with `E-TYPE-1` and the named functions' hint: "this function is stored (`keep` keeps its parameter `action`), so its type `(Lists) => Void` must declare its effects: this function mutates `lists.other`, but the function type doesn't declare it". No second list of effects: the inferred set is `finish_effects`'s, the fit is `uncovered_effect`.
- **The inferred effects of a lambda include its writes of module-level values**, as a named function's do (they are still applied where it is created too). A function type can't declare a module-level path yet (`AN001`, §2 of `design/todo.md`), so a stored lambda that writes a module-level value declares it on itself (`() mutates counter => …`), its type then carrying the effect; `references/captured-reference-writes-valid.fa` does so.
- **A lambda refused by `REF021` (it writes what it copies) gets no `E-TYPE-1`**: its writes change its own copies, and the program is refused already.
- **A lambda expected as `F?` is an `F`** (review round 1): `check_lambda` strips `none` from its expected type before reading its signature (`strip_none`), so an optional function field or parameter (`action: Push?`) declares the effects of the lambda stored in it, and gives an unannotated lambda its parameter types (it was `FN061`).
- **The work given to `WorkerPool.submit` mutates its worker** (found by the suite): its type is `async (worker: Worker<T>) => R mutates worker` (`worker_pool_member`, `check/concurrency.rs`), since the work changes the worker's state through its methods (`mutates self`) and `submit` stores it. No Fa code calls the work (the pool does, on the worker's thread), so the effect only states what the work may do. Work that writes a module-level value is `CONC008` and, as any stored lambda, `E-TYPE-1` (`advanced/14-async/worker-pool-calls.fa`, `worker-pool-rules.fa`).


## Lookups by source node inside generic instances (generic-instance-lookups, 2026-12-06)

- **A per-function fact of the code being lowered is read where every instance shares it, else from the instance around that code.** The analysis's `FnInfo` (`analysis.functions`, `generic_functions`) holds what the bindings don't change (the signature, `is_async`, the declared parameters, the captures); a layout (a parameter's representation, whether it is passed by pointer) depends on the bindings and comes from the `Function` of the instance.
- **`enclosing_function(owner)` (`lower/mod.rs`) finds that instance**: `functions[owner]` when the owner is no generic function, else the `Function` declared for `owner` whose bindings all hold in the bindings in effect. A local function of an instance reached through `lambda_instance` (a lambda, a local function without type parameters of its own, a generic lambda) is declared and lowered with the bindings of the instance around it (`lambda_instance` copies them), so the instance of every enclosing declaration matches; so is a named local function with type parameters of its own (`instance_here`, see "Named local generic functions keep the instance's bindings"); two matching instances (phantom arguments, callback signatures) give the same layouts. A linear scan, run only for a generic owner: no table keyed by instance and declaration is added.
- **Fixed**: `parameter_place` (`lower/references.rs`: a reference parameter captured by a local function was bound as a copy, not as the row of a columnar it designates) uses `enclosing_function`; the asynchrony of a frame's owner (`lower/collection_storage.rs`) is read from `analysis.functions` (an async generic instance took frame collection storage in synchronous mode, unlike its non-generic twin).
- **Checked, already instance-aware**: `lambda_value` and `function_value` (`closures.rs`, through `lambda_instance`), `function_in` (`program.rs`), `declared_arity` (wasm-generic-indirect), `function_to_lower` and every lookup by an instance key (`calls.rs`, `generic_values.rs`, `units.rs`, `compose.rs` for a generic step); the frame owner comparisons (`frozen.rs`, `destination.rs`, `inlining.rs`, `union_inlining.rs`, `collection_budget_for`) compare source declarations on purpose; `readonly_collections` is keyed by layout. **Not reachable from a generic body**: the exported functions (`c_library.rs`) and the entry function (`call_entry_function`, `program.rs`), `destroy` (`foreign.rs`, `program.rs`: a generic type's `destroy` never runs on any engine, a pre-existing defect in `design/todo.md`), a captured `mutable use` (`REF011`). **Indifferent**: the capture lists patched by source key at indexing (`index_functions`, `copy_cleanup_captures`) before any instance exists: an instance computes its captures from the analysis (`find_captures`), and a `watch` cleanup escapes, so it copies in every instance; the tree arenas (`trees.rs`) don't wrap a generic builder's instances (no region, not a wrong result). **Refused, not wrong**: a C callback that is a local function of a generic function (`foreign.rs`, "a callback of another file").

## `destroy` in a `CStruct` is refused: `FFI015` (cstruct-destroy, 2026-12-06)

- **A new code, `FFI015`, the next free number of the foreign-code family**, reported at the `destroy` function of the `CStruct`, in every file (foreign or not). It replaces the other checks of that `destroy` (`FFI003` outside foreign files, `FFI011` for its signature): one diagnostic per declaration, and the type stays a `CStruct` (never a `Resource`), so nothing after it is refused because of the declaration.
- **The message names the type** and shows the documented fix with it: `type VertexOwner = { value: Vertex, function destroy = (self) => … }`.

## The borrows of tasks follow the task (decided by Fable, 2026-12-06)

Report: `/home/castor/fa-lead/reports/architect-task-borrows.md` (probes kept in `/home/castor/fa-lead/reports/repros/architect-task-borrows/`). **A borrow belongs to the task, not to the name that holds it. It lives until the longest-lived value that may hold the task dies, and ends earlier only where the operand certainly gives that task. Which values may hold a task is a question about their type.**

1. `may_carry_task(type)` (a `Task`, a type parameter, or any object, tuple, union, optional or collection holding one) replaces every `TypeKind::Task` test of `check/tasks.rs`; it is not an ownership category.
2. May designation inherits: `tasks_from` follows every local whose type may carry a task; an unknown name of such a type designates every pending task; an unknown call borrows as a `start` of it would.
3. Each borrow has a holder (unplaced, a scope, outside), raised monotonically by stores and exits; the end of a scope ends the tasks it holds.
4. Ends are certain forms only (`certain_tasks`): an `await` whose value may carry a task ends nothing, the borrow passes to the awaited value.
5. A task given to a call goes where the call's outputs go (its result, the places it writes); a call without facts keeps every task-carrying argument; module-level effects of a factory's task are the callee's effects (no new interface fact).
6. A detached `start` consumes each argument by the store's rule (as `push` does), so a unique field moves out of its owner.

Tasks in order: certain-ends, holder, every-holder, call-outputs, module-effects; detached-arguments-move beside the first. Each never accepts more than `main`; new false refusals are sound and listed (follow-ups in the report).

## A function a call runs reads after the call took its arguments (call-argument-captures, 2026-12-06)

- **The rule** (decided by the lead): a call takes its arguments in written order, and a lambda written as an argument runs inside the call, after every argument was evaluated and taken; so does a local function given to the call, and the local function it calls. What one of them reads of a value taken in the call (an argument it consumes, `reduce`'s initial value, or what an argument's own evaluation took: `identity(pair)`, `Box { pair }`, a branch of an `if`), a whole value or a field moved out, directly or through a local function it calls, is a read after a move: `MEM002`, whatever the positions of the arguments. One check for every call, once the call is checked (`after_call`, `check/tasks.rs`): `refuse_reads_after_taking` (`check/moves.rs`) takes what the flow took inside the call's span (`consumed`, `moved_fields`) and walks the functions the call runs: `called_closures` plus the lambdas written as arguments (given or variadic). The `reduce`-specific `consume_reduce_initial` is deleted: its callback is one of these functions, and its initial value one of the values taken.
- **Only what a run executes** (`read_when_run`): a function's body, the defaults of the parameters its call doesn't give (the callee's, from the call's arguments; every default of a function given or written, whose calls are unknown), and a local function declared inside it only once that code names it (a call, or the function given as a value); never a node the checker found unreachable (`UNREACHABLE`). A lambda written as the callee knows its call's arguments, as a declared callee does; any other function value walks every default. A read there is reported at the read; one report per call (`reported_once`, shared with `check_captured_references`, which reports a local function given by name that captures a value taken whole at the call, as before).
- **Through a called local function, conservative**: what a function the call runs reaches through a local function it calls is known by captured local (`called_captures`), not by field, so a sibling field read through a call is refused, and so is a capture a called local function reads only in a default its call gives (design/todo.md). Following the called bodies would need every function a capture is reached through, and `called_captures` keeps only the outermost one per capture.

## JavaScript destroys what iterator chains, `for` loops and a failed `map` leave (js-iterator-drops, 2026-12-06)

- **Native is the reference for when.** A value an iterator's `map` makes belongs to the chain until the end of its round; a temporary array (a call's result, a literal, an array's `map`) until the end of its statement, after a `for` loop over it. Bun, Node and web now print the same `destroy` lines in the same order (fixtures `iterator-for-resources`, `iterator-chain-drops`, `map-failure-drops`, also run natively at -O0 and -O3 with the leak check by `both_levels.rs`).
- **Which values are made is read from the syntax, as natively.** `made_items_drop` (`generate/resources.rs`) follows the chain through `filter`, `firstValues` and the locals naming a chain to a `map` whose values hold a resource, as `iterator_plan` does in `codegen-llvm`. An iterator given as a parameter, and a local that can be reassigned (`mutable`: it may name another chain, review round 4), are not followed: their made values are left (a leak, never a second destroy), and `toArray` of them copies (`MEM003`). The analyzer's `made_by_map` (`check/iterators.rs`) decides the `MEM003` exemption by the same walk as the generator's `made_items_drop`.
- **Three runtime helpers, no new ownership protocol.** `faHeld` lends each made value to the rest of the chain and destroys it when the next one is read, when the consumer stops (`return()`: a `break`, a decided `some`) or when a callback fails: a `for` loop, a later `map`, `some`, `every` and `reduce` read through it. `faFilterMade` destroys the values its predicate refuses or fails on, and passes the others on, still owned. `faToArray` takes what reaches it and destroys it when a callback fails before the end; an array's `map` of values holding a resource is `faToArray(array.values().map(callback), drop)`. A chain whose values are a collection's elements keeps the host's iterator helpers.
- **A temporary is a new value, read through its conditionals** (review rounds 1 and 2): `temporary_resource_drop` (a `for` loop's array, a printed value, an argument a parameter borrows) counts a literal, a call's result but not a call returning a reference (`call_returns_reference`), `pop`, `take`, an array's `map`, `toArray` and an iterator's `find` (since native-find-map-drop); an `if`, a `when`, a `catch`, a `??` or a block is one when each of its results is (`result_inputs` of `lower/copies.rs`), a branch of type `Never` aside. Anything else is borrowed: at worst a leak, never a second destroy.
- **`find` of a `map`'s values was left as it was** on JavaScript: natively the found value was destroyed at the end of its round and again by its owner. Superseded by native-find-map-drop (2026-12-09): `find` takes it on every engine.
- **`MEM003` is lifted for `toArray` of the values a `map` makes** (after a `filter`, a `firstValues` or another `map` too, through locals never reassigned: `made_by_map`): nothing is copied.

## Named local generic functions keep the instance's bindings (local-generic-bindings, 2026-12-06)

- **One mechanism for every local function of an instance.** `instance_here` (`lower/calls.rs`) asks `inside_generic_function(declaration)`: a named local function with type parameters of its own, inside a generic function (or a method of a generic type), keeps the type, method and value bindings in effect, adds its own, and is declared and keyed by `lambda_instance`, like a lambda (the key: every bound parameter's representation and type, the value bindings, the methods). It reads the instance's reference parameters (`enclosing_function` finds the owner's instance), the outer type parameters, the outer constraint's methods and value parameters; two instances of the outer function get their own local function. A top-level generic function keeps its own bindings only (`instance_with_values`): its instances stay shared by every caller.
- **The key of a `lambda_instance` counts the callback instances**, as `instance_with_values` and `callback_instance` do: a node key past the tree is unique across the three kinds (before, a lambda instance declared after a callback instance could take its key).

## A capturing local generic function value carries its environment (native-generic-declaration-value, 2026-12-09)

- **A local generic declaration whose instances read an environment or the outer bindings produces like a generic lambda** (`produces_like_a_lambda`, `lower/generic_values.rs`: it captures locals, or it sits inside a generic function and keeps the bindings of its instance, the predicate `instance_here` already asks). Used as a generic function value, it takes `generic_lambda_value`: its table under the bindings of the instance around it (`ProducerKind::Lambda`), the environment of its captures built at the value, in the frame or copied by the escape fact of its lambda, the one its instances were declared with. Its entries come from `instance_here`, as its direct calls do (one instance for both), and an entry is the thunk only when the instance is no lambda (`!function.lambda`), so the decision is the instance's, not the producer kind's.
- **Given where an instance is expected** (`apply(local)`, `return local`, `Shower { show = local }`), `function_value` takes the instance and then the common path: a lambda instance gets its environment (built, or copied when it escapes and owned by the value), a declaration's instance its thunk with a null environment, as before.
- **An escaping one takes its copies where it is declared** (review round 1), as a local function without type parameters (`copies_at_declaration` no longer asks for no type parameters): `copy_local_function` keeps in the slot of its name a closure with its environment and no table (only the environment is read: its values take the producer's table, its direct calls their instance), and `generic_lambda_value` copies that environment when it is in reach (`copied_environment`), as `function_value` and the calls do.
- A local generic declaration that captures nothing outside a generic function keeps the thunk path: the IR of `generic-declaration-value-plain.fa` is byte-identical to the base's.

## Task certain ends (task-borrows-certain-ends, 2026-12-06)

Part 4 of "The borrows of tasks follow the task" (the architect's task 1).

- **`may_carry_task`** (`types/store.rs`) is one more `Holds` of `holds_move_only`: a `Task`, a type parameter (explicit or implicit), or an object, tuple, union, optional or collection holding one; a resource's own `destroy` doesn't count (unlike `is_move_only`). This task uses it at the ends only; the other `TypeKind::Task` tests of `check/tasks.rs` move to it with the every-holder task.
- **`certain_tasks(value)`** replaces `gives_one_task` and the may-set at the ends: a `start`; a call whose result borrows its arguments (`groups[call] == [call]`); a combinator over an array literal, the certain tasks of its items (an item that isn't certain adds nothing: the others still end); a `Task`-typed `let`, or `mutable` never assigned again, declared from a certain form; groups and `try`; a `do` block's last statement; an `await` whose value may carry a task, the certain tasks of its operand (`let task = await outer`, then `await task`, ends `outer`'s borrow, which is the one covering the inner task). The "call that moves its task arguments in" form of the architect's part 4 is left out: no fixture needs it, and it needs the places the call writes.
- **An `await` ends nothing when its value may carry a task** (`check_await`), and excuses no temporary: for `await start f(…)` the start's value is the call's type (`start_task_borrows`); for an awaited call whose result is a borrowing `Task` (`borrow_call_result`), the value is that `Task` when the callee is `async`, else the task's value.
- **`task.cancel()` ends the certain tasks of its receiver**, whatever their value: the cancelled task's value, a task included, is dropped with it.
- **An argument given to a parameter that ends in the call** ends its certain tasks, and leaves the call's result only when it has some (`tasks.ending`), as `gives_one_task` did for a `start` or a local.
- `end_task_borrow` stays for the end of a block (the holder task removes it).

## A detached `start` moves each argument by the store's rule (task-borrows-detached-move, 2026-12-06)

Item 6 of "The borrows of tasks follow the task". The detached branch of `start_task_borrows` (`check/tasks.rs`) called `note_copy_site` only for an argument that was a whole local (`read_local`): a unique field (`start one(other.resource)`) was neither moved nor refused, so its owner destroyed it while the task still read it (Bun printed `drop 4` before `one 4`), and natively the task destroyed a copy too. It now calls it for every argument and receiver value, as a store does (`push`): a unique field moves out of the owned local that holds it (a later read is `MEM002`), and an item of a collection or a field of a borrowed value is refused (`MEM002`). No rule special to `start`. Natively nothing changes in `take` (`lower/calls.rs`): the field read the analyzer moves (`moved_reads`) gives its place up where it is lowered (`objects.rs`, `give_up_place`), and `take` unregisters the fresh value as it does a temporary; the six LLVM configurations print `drop 4` once, without leak. Bun still never destroys a detached task's resource arguments (pre-existing, `todo.md`), so the positive program is an LLVM program (`codegen-llvm/tests/programs/detached-unique-field.foreign.fa`).

## A borrowed lambda's effects on its own parameters are effects of the call (borrowed-lambda-effects, 2026-12-06)

- **The rule** (decided by the lead): a lambda given to a parameter that only calls it "may have any effect: its effects become effects of the call" ("Functions as parameters", `documentation/functions/defining-functions.md`). Its writes of captured places were already applied where it is created (`check_lambda`); its writes through its own parameters were dropped (its type carries none). They now become effects of the call it is given to, on every argument of that call (the receiver included) that the lambda's parameter could designate: an argument accepted as the parameter (`TypeStore::assignable`, `Mode::Read`: the same type, or a larger record under structural typing) gets the same path (`lists.other`: a reference into `lists.text` stays valid), one that may hold such a value (`TypeStore::holds`: an `Array<Lists>`, a `Lists?`, a recursive type holding itself) gets the whole argument, with the effect's `mutates` or `invalidates`. Sound by construction: when the callee might pass the argument, the effect applies; a false refusal at worst. Not chosen: requiring the function type to declare them (the page says a parameter that isn't stored may have any effect), or following what the callee passes (interprocedural; a later refinement if false refusals matter).
- **One mechanism, the callee's own paths**: `lambda_argument_effects` (`check/effects.rs`) rebases each inferred path of a lambda argument (`Walker::lambda_effects`, recorded by `check_function` for every lambda without written effects) from the lambda's parameter onto the call's parameter of each matching argument, and `apply_call_effects` adds them to the callee's declared paths: the substitution, `EFF007` for an immutable argument, the alias rule, the invalidation of references and the narrowings all apply unchanged. A built-in method given a lambda (`all.map((lists) => lists.other.clear())`) does the same with its receiver as an argument. `EF012` (a temporary given to a mutated parameter) stays the callee's own: the lambda sees its change of a temporary.
- **What the lambda's function type declares stays the callee's** (`set_covers` against the declared set of `lambda_effects`): the callee's calls of it carry those effects already, and a callee that only stores the lambda (`keep(lists, (lists) => { lists.other.clear() })` into a `(lists: Lists) => Void mutates lists.other`) doesn't run it at the call. Only what the type doesn't declare is applied, which also leaves a stored lambda refused by `E-TYPE-1` without a second diagnostic at its call.
- **`TypeStore::holds` with an empty flag enters every type** (the flags only prune walks for one property; "may hold a value of this type" has no flag).
- **A lambda's `throws` already becomes the call's** (`E-ERR-3` on `apply(lists, (lists) => { lists.other.push(try lists.text[5]) })` without `try`): checked, unchanged.

## Effects reach the values of a variadic parameter and the module values a callee uses (variadic-module-effects, 2026-12-09)

- **A variadic parameter's path is its values'** (`substitute_places`, `check/effects.rs`): the array the callee receives is its own, so `all[..].other` (any item step: `[..]`, `[0]`, `[i]`, `[i..]`, `last`) is `other` of every value given, `all` every value whole, and `all.length` nothing of the caller's (`variadic_value_path`, the one place of this rule). A bare `all` (a declared `mutates all`, which `push` onto the array needs too) covers both the array and its values: it changes every value that can change, and no value of a primitive type (`largest(...values: Integer) mutates values` with `values.push(0)` takes `let` integers; the twin of `EFF005`). A spread gives the items of its collection (`Step::Index(Unknown)` below its places): Bun and Node pass the items themselves, so a change reaches them. `[0]` is not told apart from the other values (one value given twice, or a later one, may be it). The checks that read the callee's path from the argument (the type of the effect, `readonly` fields, what the callee may assign, the root a reference keeps) read it from each value (the parameter's item type). The alias rule follows: one value given twice to a variadic parameter the callee changes is `REF013`, as for two parameters.
- **A borrowed lambda's effects on its parameters also reach the module-level values its callee uses** (decided by the lead): `lambda_argument_effects` treats each value of `module_values_used` like an argument (`assignable`: the same path; `holds`: the whole value), with the root `PathRoot::ModuleValue`, so the substitution, `EFF001` (the caller declares `mutates shared`), the invalidation and the alias rule are a declared module-value effect's. It over-approximates: the callee may use the value without passing it to the lambda. A variadic argument's values count one by one, of their item type (a spread's: its collection's item type): the same path under `[..]`, or the whole value when the lambda's parameter may hold one (the callee passing its array itself: `action(all)` to an `(all: Array<Lists>) => Void`).
- **`module_values_used` is read only when final** (architect's report `fa-lead/reports/architect-module-values-used.md`, implemented by module-values-final, 2026-12-09). Functions are analyzed on demand, from the first call that reaches them, and no earlier phase resolves the names (a method through its receiver's type, another file's function, what an on-demand analysis reaches): a set read before every function it reaches is analyzed is partial, and anything built from partial names depends on the order of analysis (`fa-lead/reports/repros/variadic-module-effects/module-values-order.fa`, accepted on `98cadb5f`; the `later-name-*` and `lower-ancestor` programs of the reviews). So `module_values_used(function)` returns the set only once it is final, else `None`: a worklist over the functions it reaches (direct names by one walk of each function's tree, `function_module_uses`; a function with a final set is a leaf), kept per function (`module_values_final`); the first function still analyzed it meets ends the walk with `None` and is kept as a mark, its position on `decl_stack` and its symbol (`module_values_open`), valid while it is analyzed, so a repeated call of the same callee into the group costs a lookup (another member walks the group again: quadratic in the length of a cycle, `design/todo.md`). (The architect's Tarjan pass, one shared set per group, was replaced by this worklist in the slimming round: 70 lines fewer, `parser 800` 3.47 s against 5.53 s on `integrate/o` under the same load.) `None` happens exactly for a call into the caller's own recursion group, a property of the program, not of the order of analysis: the call is checked as if the callee used no module value, and records a check (`ModuleValuesSite`, once per call and kind, from the call's last walk, never in a quiet walk) that `finish_module_values` makes when the walk of the file ends, with the final set, before the interface is published (which reads the same sets): `REF013` of a changed argument the callee reads, `REF013` of a given function changing what the callee uses (both flow-independent: the same diagnostic as at the call), and `EFF021` for a given function with undeclared effects on its parameters.
- **`EFF021` (decided by Fable, 2026-12-09)**: inside a recursion group, a function given with undeclared effects on its parameters is refused when the group uses a module-level `mutable` value that parameter may receive (`lambda_argument_effects` with the final set gives a path rooted at a module value); the effects are declared in the function type instead (`type Plain = (lists: Lists) => Void mutates lists`), which travel through signatures, known before any body. Exactness would need a second walk of the body (the invalidation happens at the call, the `REF001` at a later use); the case is narrow and the fix one declaration. Same family as `EFF020`. The message names the recursive callee, the value, and the `mutates` clause the function's type needs.
- **Check time** (debug builds, user time, the reviewer's `generate-large.py`, against `integrate/o` `01733f79`, same load, slimming round): `parser 800` 3.47 s against 5.53, `parser 400` 1.76 against 2.19, `recursive 2000` 0.33 against 0.40, `chain 2000` 0.56 against 0.57, `values 3000` 7.14 against 9.26 s (114 against 125 MB). `values 3000` was 3.0 s and 78 MB on `98cadb5f` because its sets were partial (computed at the first need, before most functions were analyzed); complete sets of a chain of n values are quadratic by nature, and the interface maps each value of each set to its key.
- **Not done here**: a `let` module-level value the callee passes is not in the fact (it lists `mutable` values), so a mutating lambda changes it without `EFF007` (`design/todo.md`).

## Load-proof time limits and one feature set for every build (test-harness-load, 2026-12-06)

Cleanup audit D3 and D2 (`/home/castor/fa-lead/reports/cleanup-2026-12-06.md`).

- **A harness's time limit follows the load.** `time_limit(base)` (`packages/analyzer/tests/support/time_limit.rs`, included with `#[path]`) is `base` times the load per core when it is above one. It gives the LLVM programs their limit (`FA_PROGRAM_TIMEOUT`, else 120 s), every program run of the CLI programs harness its 20 seconds (`fa run`, Bun, Node, web, the string differential), and the `fa develop` waits of the workspaces tests theirs. A limit that only bounds a program which never ends can be generous: the `fa test` timeout tests hang on `loop { await sleep(60000) }` with `FA_TEST_TIMEOUT` = 5 s scaled by the load, and still check that the hung file is reported stopped and that the other file's test passes.
- **`-p <crate>` and `--workspace` resolve the same features.** Cargo's feature unification follows the selected packages (`resolver.feature-unification = "workspace"` is still unstable in cargo 1.100: ignored), so `fa-analyzer`'s manifest names the features the workspace resolves for the dependencies whose features differed: `once_cell` (default: the language server's `dashmap` and `tracing-core` ask for `std`) and `bitflags` with `std` in every build; for its tests, `serde` with `derive` and `memchr` (trybuild's), and as build-dependencies `syn` (`extra-traits`, `fold`, `full`, `visit`, `visit-mut`), `proc-macro2` and `quote`, which resolve the features of the procedural macros (host dependencies unify only with build-dependencies); an empty `build.rs` keeps cargo from warning about unused build-dependencies. The analyzer is the lowest crate whose selection differed, so every crate above it inherits the fix. Check after a dependency change: `cargo tree -e all -f '{p} [{f}]' --prefix none` for `--workspace` and for `-p fa`, `-p fa-analyzer`, `-p fa-codegen-llvm`, `-p fa-codegen-js` list the same packages with the same features.

## The object caches are keyed by the emission code and the LLVM loaded (object-cache-key, 2026-12-06)

- **Two fingerprints** (`packages/codegen-llvm/fingerprint.rs`, shared by `build.rs` and its test):
  `FA_BACKEND_FINGERPRINT` (every file of `src/`, `shim/`, `runtime/`, the build script and
  `Cargo.lock`) keeps keying the caches of units and of the runtime, which are keyed by facts,
  not by bitcode; `FA_EMISSION_FINGERPRINT` (`compile.rs`, `optimize.rs`, `options.rs`,
  `target.rs`, `split.rs`, `units.rs`, `shim/`, the build script, `Cargo.lock`: the files that
  name the target machine, the pass builder, the pipelines or the object writer, and the keys
  themselves) keys the cache of whole modules (`units::EMISSION_VERSION`), whose key already
  holds the module's bitcode: an edit of `lower/`, the facts or the runtime changes the bitcode
  of the modules it affects and keeps the others' objects. A file whose code runs between the
  verified module and its object must be in `EMISSION`.
- **The audit of the inputs of the optimization and the emission** (`compile.rs::with_module`
  after `verify`, `emit_and_link`): the module and the pass markers (the `fa.aggregate.snapshot`
  metadata, the frozen-ASCII function attribute) are in the bitcode; `options.size` and
  `opt_level` (the pipeline, `codegen_level`, the ASCII and tail-recursion passes), the target
  (CPU, features, relocation model) and its triple (`FA_NATIVE_TRIPLE`), the asynchronous mode
  (the coroutine pipeline) are in the key; `emit_ir`, the JIT (emulated thread-local variables)
  are not cached; a C library changes the bitcode (dynamic thread-local variables) and forces
  the synchronous mode.
- **The LLVM loaded** (B2): `units::loaded_llvm` is the GNU build identifier (the hash of the
  contents the linker writes in a note) of the loaded object that defines `LLVMContextCreate`,
  found with `dlsym` (where the loader bound it) and `dl_iterate_phdr` (the notes of that
  object, in memory): the shared library the loader selected, or the executable when LLVM is
  linked statically (every rebuild then misses: conservative). `options_key` hashes it, so all
  three caches do, and returns `None` without one (no build identifier, or not Linux): no
  object is then stored or reused across processes, never a weaker key. It replaces the hashed
  LLVM version, which it subsumes. Measured (debug build, load 21): 34 µs the first time in a
  process, 10 ns after; hashing the 123 MB library instead took 70 to 230 ms.

## Task holders (task-borrows-holder, 2026-12-06)

Part 3 of "The borrows of tasks follow the task" (the architect's task 2).

- **`Borrow::holder`**: unplaced, a scope, or outside the function. It only rises (`hold_tasks`: the innermost scope holding both; outside holds everything), and a `start` walked again (a loop's round) keeps it (`add_task`).
- **A store places or raises it** (`hold_stored`; a declaration is a store into its root, `task_declared`): into a `Task`-typed local, to that local's scope, the only values whose tasks `tasks_from` follows wherever they go; into anything else (a collection, an optional, a record, a parameter, a capture, a module value), outside the function, since where that value goes next isn't followed (review 1: `let held: Task<Integer>? = do { let task = start …; task }` then `tasks.push(held)` would otherwise end the task with the block around). An unplaced task (a temporary given to a call) never ends by scope, as before. The every-holder task widens "followed" with `may_carry_task`, which lifts the false refusal of a task pushed into a collection of its own block.
- **Exits raise**: a returned task goes outside (`task_returned`); a block's value or a `break` value goes to the scope around only when the code there stores it (`arrival`: through groups, `do`, branches, a block's value, a loop, up to a declaration or an assignment's value), and outside otherwise (a call's argument, an operand: `keep(do { let task = start …; task })` would otherwise end the task at the end of the scope around while `keep` holds it, which `main` refused by accident).
- A value whose type can't carry a task holds none (`do { let task = start …; await task }`: the block's `Integer` value doesn't raise the task, which the block's end ends).
- **`end_block_tasks` ends the pending tasks whose holder is the block's scope or a scope inside it**; the `kept` symbol, `end_task_borrow` and `starts_of_symbol` are gone.
- New refusals, all accepted on `main` and unsound: a task stored or assigned outside its block, moved out of an inner block into an outer local, a loop's `break` value or a branch's value stored outside the block, directly or through an optional local (`task-holder-errors.fa`). New false refusals, sound: a task moved into a shorter-lived local without being awaited keeps its first holder; a task stored into a collection (or any value but a `Task` local) of its own block is held outside the function until every-holder. No other fixture of `packages/` changes its diagnostics.

## The reactivity gaps: three decisions and three questions (architect, wave K, 2026-12-09)

> **Its three questions are answered (2026-12-10).** Q1: "`watch` blocks run per turn, like Svelte and Vue"; Q2 and Q3 are refusals: "The owner's answers of 2026-12-10", "Three reactive refusals". Where decision C names a statement end or a call as a flush point, read "an `await`": "`watch` blocks run per turn in the compiler".

Decided by Fable (`/home/castor/fa-lead/reports/architect-reactivity-gaps.md`; programs in `/home/castor/fa-lead/reports/repros/architect-reactivity-gaps/`). None of the five recorded gaps was fixed on `main` (`98cadb5f`).

- **A. A reference carries its source** (the element-reference, several-places and found-element gaps): whatever makes a reference (a place expression, `use`, `reuse`, a `for` round, a parameter, a call result, a link) also makes its source and keeps it next to the reference, as D24 does for parameters (`ReactiveRoot::Reference` beside `ReactiveRoot::Param`, a hidden local on every engine). The source follows the steps of what the reference was made from (`source(values).index(i)`); a maker that can't name the key keeps the collection's source (extra runs, never a missed one). The static sets (`REA003`, purity, cycles) take one static path per possible origin. `declared_chain` and `designated_place` go once every reference has a source.
- **B. Flush points**: an `await` is a flush point at any depth, after its operand is evaluated (lexical: every engine prints the same), and a task that ends flushes. The depth rule of the `:::implementation` section applies to statement ends only. (B.2, the depth as the logical call depth of the running task, waits for the owner's answer to Q1.)
- **C. Observer bodies and flush points drop the facts of reactive places** (an unsound acceptance found by the architect: `x_fact3`, `x_fact5`: a `watch` body accepted `names[0]` without `try` from the facts of its declaration; after `names.clear()` Bun throws a `TypeError` and native reads a cleared slot): (a) the body of a `watch` or `derived` starts with the facts of the values it copies only; (b) after a statement that writes a reactive place or declares a `watch`, and at an `await`, no fact about a `state` value or below a `state` field survives, in any code.
- **Questions for the owner** (not settled by the specification; the report gives options): Q1, do `watch` blocks run after each statement of a task or platform callback (the page), or when it waits or ends; Q2, is a `derived` over a `mutable` local that can't be copied refused (recommended) or does Bun read the live binding; Q3, is a `watch` reading an element reference made outside it refused like `REF023` (recommended) or does it keep its copy.
- Tasks, in order: X1 (C), F1 (B.1, B.3), R1 (analyzer roots), R2 (JavaScript), R3 (native), R4 (references typed `in` a collection), F2/F3 after Q1, R5 (a call hands back the source of its returned reference), R6 (cleanup), then Q2 and Q3 by their answers.

## `find` hands the found value over once (native-find-map-drop, 2026-12-09)

- **`find` takes the value a `map` made, as `toArray` does.** Natively the found value leaves the holder of its round (its flag cleared, `take_made` in `lower/iterators.rs`, shared with `toArray`) instead of being copied out of it (`owned_as`), so its owner destroys it once; JavaScript's `faFindMade` (`runtime/collections.js`) destroys the values the predicate refuses or fails on at their round and returns the found one, as `faFilterMade` does. An iterator's `find` result is a new value on JavaScript (`is_temporary`, `generate/resources.rs`), as natively: lent to a parameter that borrows it, it is destroyed at the end of its statement. Every engine prints the same `drop` lines (`iterator-find-made.foreign.fa`).
- **`find` over values that are not made copies the found one: `MEM003` for a value that can't be copied** (`copies_items`, `copy_built_items`), with the same exemption as `toArray` for the values a `map` makes (`made_by_map`). `resources.values().find(…)` was accepted and destroyed the found resource twice on every engine (by its new owner and by the array); `Array#find` already refused it (`MEM002`). A copyable value (a string, an array of numbers) is still copied.

## The engines agree on iterator chains (iterator-chains-agree, 2026-12-09)

- **An iterator is used once** (decided by the lead, from the page's "consumed"): the first read of a local naming one (a terminal method, an adapter that wraps it, a `for` loop, a copy into another local, an argument) uses it up, and a later read is `MEM002` ("an iterator is read once; call `values()` again, or collect it with `toArray()` first"). JavaScript's iterators are spent after one pass and the native lowering ran the chain again: the refusal makes both agree. The analyzer pushes the local onto the flow's consumed locals at the read of its name (`check_consumed_read`, `check/iterators.rs`), the mechanism of a stopped subscription and an awaited task; the target of an assignment is written, not read (neither checked nor consumed: `check_consumed_read`), and an assignment gives a `mutable` local a new iterator (`chain = chain.filter(…)`, or a new chain after a read). A name declared in a loop (its variable, the names of its body, a pattern's) is a new one in each round: `run_loop` (`check/control.rs`) starts each round with those names not consumed, for every kind of consumed value. This also accepts a loop variable naming a subscription stopped once per round (`MEM002` on the base, about another round's subscription; right on Bun, native and wasm with the leak check: `reports/repros/iterator-chains-agree/review-2/subscription-loop-variable.fa`). A local of an enclosing function (a closure reading the iterator of the code around it) is not consumed by the closure: left as before. Natively a reassigned iterator local stays refused as unsupported.
- **A zero-argument member call is not a generic application**: `generic_function_application` (`check/generics.rs`) walked the callee of `values.toArray()` before `check_runtime_call` walked it again (an empty argument list passed "every argument is a type"); a call without `<…>` and without arguments is now left to `check_runtime_call`. The double walk made the read consume the iterator twice.
- **Natively a full `firstValues` stops the chain at the start of a round** (`stop_when_full`, `lower/iterators.rs`), before the element is read and any stage runs: `firstValues(0)` reads nothing, and a `map` before `firstValues(n)` makes n values, also when a `for` body `continue`s (which skipped the check after the stage). The stage itself only counts.
- **Native `find` returns the call's representation** (`node_repr`): an optional element (`map(maybe)` with `maybe` returning `Resource?`) is found as is, its refused values destroyed in their round and the found one handed over (`take_made`).

## The diagnostic registry is the Rust tables (tooling-leftovers)

Decided by the lead (2026-12-09). The statics of `packages/analyzer/src/diagnostics/codes/*.rs` are the source of truth of the diagnostic codes: `extract-codes.py` is deleted, since it read the three briefs now archived (`design/archive/implementation/`), and about thirty entries had been edited by hand since its last run. A new code is added by hand to the file of its area. The test `every_code_named_is_registered` (`codes/mod.rs`) checks that every code-shaped word (`E-NUM-10`, `W-ERR-1`: `E-` or `W-`, capitals, a number; `REF013`: two to five capitals and three digits) of the Markdown of `documentation/` and of the Rust sources of every package (`packages/*/src`, the registry excepted) is a code or an alias of the registry; the words `INT128`, `UINT128` and `LEB128` are listed as not codes. It replaces the parser-only test of `session.rs`, and found `CLI008` and `CLI009`, emitted by `fa` without a registry entry (added). A code of the registry that the documentation never names is allowed. A code joined to another word by a hyphen (`REF013-REF015`) or of another shape (`E-UTF8-1`) is not seen: no code of the registry has such a shape, and none is written so today.

## Native leftovers: a global is a constant; a `CArray` owns its items (native-leftovers, 2026-12-09)

- **The reactive lowering tells a global by `is_const`** (`lower/reactivity.rs`): the slots, derived values, sources and reference holders kept when a function or an observer is lowered inside another are the constant pointers. "Not an instruction" also held for an argument of the function around (a started block's), which an observer then referred to from another function (LLVM's verifier refused it); `is_global` is gone.
- **A `CArray` literal is lowered as a tuple literal** (`lower/arrays.rs` calls `tuple_literal`): its items are moved in and the `CArray` is a temporary, dropped like a tuple (`needs_drop` already followed its items). The literal's own path neither took its items nor made the `CArray` a temporary, so owning items leaked.
- **A loop over a `CArray` iterates its storage in place**, as an inline array's (`inline_view_at`, `lower/inline_arrays.rs`: a stack header over its items, its length the count): `for_c_array` is gone. It copied the items into a heap array, looped over that copy and wrote it back after the loop, so a write through the loop variable followed by `return` or `throw`, a read of the place, or an index write of the place in the body saw the other copy (review of native-leftovers, round 1); with owning items, one of the two copies dropped what the other held.
- A `CArray` of owning items stays accepted: `documentation/advanced/foreign-code.md` gives it the category of its items and makes it the fixed-count array of non-foreign code too. Whether C may receive one (a `CStruct` field, an `@extern` parameter) is open: `design/todo.md`, "A `CStruct` field or an `@extern` parameter can be a `CArray` of owning items".

## Task borrows: kept (task-borrows-kept, 2026-12-09)

Two critical acceptances of `design/todo.md` §2, both in `check/tasks.rs`.

- **A store through a reference or a shared handle is judged as a store outside the function** (`stores_outside`, used by `task_stored` and `task_leaves`): `guard.value = start upload(local)`, `shared.send(start upload(local))`. The task isn't followed into the mutex or the channel the guard or the copy designates, and any copy of that mutex or channel (given to a call, stored in a module value, before or after the store) may keep it, so its destination is outside the function (at the top level, the module), as its holder already was (`hold_stored`): a local or a parameter it uses is `CONC018`. A destination without a root (`(await slot.lock()).value = …`, `pick(channel).send(…)`) may keep it anywhere (`Exit::Kept`, held outside). At the top level, the scope it leaves is the one inside the module's (a module-level value doesn't die). Costs a refusal when the mutex is a local the task's values outlive (`task-every-holder-errors.fa` lines 161 and 171, `scores` declared before `slot`: now `CONC018` too); following a mutex's copies is not worth a mechanism. The message of a store says "destroyed before the task stored through `guard`" (it said "before `guard`", wrong when the guard dies first).
- **A call whose effects write a module value whose type may carry a task leaves a task pending in the caller** (`keep_module_task`, after a call of a declared function or a function value): it changes the module values the call's effects change (`TaskState::written`), is held outside, and has the callee's node. Nothing in the caller ends it, as for the direct twin (`kept.push(start increment())`, then popping and awaiting the task leaves `total` refused on the base too): a read of `total` after `spawnKept()` is `REF013` until the function ends. What the caller can do: let the callee return the task (`await spawn()` ends it, "Task borrows: module effects") or start the task itself and keep it in a local. Over-approximation: the call's own write of `kept` counts as the task's, so a second `spawnKept()` or a read of `kept` after the first is `REF013` (`design/todo.md` §2); without it, a kept task that writes `kept` while the caller iterates it would be accepted. The type asked is the written place's, else its root's (a place's type isn't always known: `pair[1]` of an optional tuple): `mutates state.count` keeps nothing, `mutates state` may store a task into `state.worker`. The writes are those of the call's span, so a callback given to a declared function or a function value counts (`callIt(() => spawnKept())`).

## Task borrows: module effects (task-borrows-module-effects, 2026-12-09)

Part 5 of "The borrows of tasks follow the task" (the architect's task 5), and the loop-variable rule of the call-outputs review.

- **The task of a call's result changes the module values the call's effects change** (`borrow_call_result`): no new fact. The effects the call applies are in `TaskState::written` (now filled whether or not a task is pending), and those of the call and of its arguments (by span: a callback's effects are recorded at its creation, `[1, 2].map((_index) => spawn())`; a call inside another one leaves the writes outside its span to the call around it, `runCount(() => spawn(), number())`; a declaration analyzed on demand (a function, a type, a value) has a list of its own, `symbol_type` saving the caller's) whose root is module-level (`is_module_level`) become the borrow's `writes`, so a call making a task borrows even when it borrows no argument: `let task = spawn()` then `console.log(total)` is `REF013` as `start increment()` is. It over-approximates (a factory's own synchronous write counts; at the top level a callee's effect on a parameter writes a top-level local): false refusals, recorded in `design/todo.md`; an exact published fact only if a fixture needs it.
- **A `for` variable designates the tasks of its iterable** (`tasks_from`, `loop_iterable`), not every placed pending task: a generic helper calling a function-value parameter in a loop (`for item in items { results.push(transform(item)) }`, `items` a parameter) gives away no pending task of its own. A pattern, `catch` or `use` binding still designates every placed pending task.

## Task borrows: call outputs (task-borrows-call-outputs, 2026-12-09)

Part 5 of "The borrows of tasks follow the task" (the architect's task 4); every-holder had already made a call hold outside the placed tasks it is given (`hold_given_tasks`).

- **A call through a function value borrows every argument** (`borrow_call_result`): `Callee::Value` without an interface (a local, a parameter, a field) has no fact, so when its result may carry a task it borrows every argument as a `start` would (`Reads`), except a function (its tasks use its own parameters only: below), a value moved in (`consumes_parameter`: a task, a collection of tasks, whose tasks the result designates), and nothing at all for a generic function value returning its own type parameter (`<Value>(value: Value) => Value` returns what it is given). A declared function's calls keep their facts, computed from its body, where a call of a parameter is such a call (`apply(spawn, scores)` borrows `scores`).
- **A built-in given a function whose result may carry a task borrows its receiver** (`gives_task_function`): `rows.map((row) => start upload(row))` borrows `rows`, also through `rows?.map`. Only the receiver, and only when it lends its callbacks items they may borrow (`lends_items`: not loaded copies, `[1, 2].map((index) => start page(index))` borrows nothing); the other arguments are moved in (`reduce`'s accumulator, owned by the call and its callbacks). An iterator may carry the tasks of its items (`may_carry_task`), so `rows.values().map(spawn)` borrows `rows`.
- **A task leaving a function over a capture is `CONC018`** (`task_leaves`, `is_capture`): returned or stored outside the function, a task that uses a local or a parameter of a scope around the function (a function around it, a block of the top level: lexically, not a local of a callee walked meanwhile) ("destroyed with the code around this function (a capture); give it to the function as a parameter"). The facts speak of parameters only, so the caller of a local function can't follow a capture. A module value is not a capture.
- **A task given to a call is stored into the places its effects write that may carry a task** (`hold_given_tasks`, by `task_stored`); a task given to a function value without an interface leaves the function (`Exit::Kept`: `CONC018` over a local or a parameter, through a parameter, a field or a local copy alike), since its effects needn't say where it keeps it: `keep(start upload(local))` with `keep` pushing into a module value is `CONC018`; `put(holder, start upload(local))`, `put` writing its parameter, places the task in `holder`'s scope. The places come from the effects the call applies (`TaskState::written`, taken at each call's end), so a temporary is placed too, not only a named task (every-holder's `hold_given_tasks`).
- New refusals, all accepted on `integrate/o` and unsound: `task-call-outputs-errors.fa`, and three `CONC018` of `task-every-holder-errors.fa` (a task over a local of the function kept in a module value).

## Task borrows: every holder (task-borrows-every-holder, 2026-12-09)

Parts 1 and 2 of "The borrows of tasks follow the task" (the architect's task 3).

- **Every value whose type may carry a task holds its tasks** (`may_carry_task`): `task_leaves` (a block's value, a value returned or stored), `task_stored` (`assigned`), `hold_stored` and `borrow_call_result` ask it instead of a `Task` type. A collection, record, optional, mutex or generic value returned over a parameter records `borrowed` (`spawn(values)` then `values.push(4)` is `REF013`), one leaving a block over a local of the block is `CONC018`.
- **Designation** (`tasks_from`): every `let` or `mutable` local whose type may carry a task is followed (its value and what was stored into it); a loop, pattern, `catch` or `use` binding of such a type, and a `let` bound by a pattern (`while let`), designates every pending task placed in a scope (an unplaced temporary stays unplaced: a later store would end it by scope); a type's name designates nothing. A local that a function captures holds its tasks outside: a store into it once the function exists (`hold_stored`), and its placed tasks when the function is created (`hold_captured_tasks`, after a lambda or a local function is walked): calling the function may move them out (reviews 1 and 2).
- **A store places the task in the local's scope** when the local is a `let` or `mutable` of the function that may carry a task and owns what it holds: not a type that may share storage (`may_share_storage`: a reference, a guard, which writes into its mutex, or a mutex's or channel's handle, whose copies share one value), which is held outside as before. Lifts `storedInBlock` (a task pushed into a collection of its own block, then a write after the block) and `p14` (a collection declared in a loop's body ends with each round, so a write after the loop is accepted).
- **A call of a declared function or a function value holds outside the placed tasks of its task-carrying arguments** (`hold_given_tasks`) unless they end in it: the callee may keep them (`keep(inner)` pushing into a module value). Without it, a collection of a block given to such a call would end with the block, which `main` refused (it held every collection's tasks outside). It also closes a named `Task` given to a keeping call (`p1`, `p24` line 22), refused now; a temporary stays unplaced (the call-outputs task).
- **Certain ends**: a combinator over a certain collection (`Task.all(spawn(values))`), and a `let` local of any task-carrying type (nothing leaves a `let` collection) declared from a certain form, so a returned collection awaited before the write stays accepted.
- New refusals, all accepted on `main` and unsound: `task-every-holder-errors.fa`. No other fixture of `packages/` changes its diagnostics.

## Native generic values and started blocks (native-generic-captures-critical, 2026-12-09)

- **A generic function value given as a generic function type of another class** (more errors: `<U>(U) => String` as `<U>(U) => String throws Failure`, or `throws Failure` as `throws Failure | Other`; or a parameter of the same representation and another type: `Integer` as `Integer<min = 0>`) is converted like a function value that isn't generic (`adapt_function_errors`): a closure whose environment holds a copy of the value, and whose table is of the target's class. That table's entry for an instance calls the value's own table at the index of the same instance in the value's class, through the adapter of the non-generic path (`function_errors_adapter`, with the index, in the convention of the instance of the target type: `{ value, null }` when only the target throws, else the result as is). The table is a producer (`ProducerKind::ClassAdapter`), recorded where `convert` runs (`class_adapter_table`, which has no mutable access) and filled with the others; the instances of the value's class it needs are added there. Types of the same class (renamed parameters) stay retagged. Compiled per unit, it is reported unsupported and the package is compiled as one module (`design/todo.md`).
- **A `start do` block captures what the local functions it names need** (`start_captures`, `lower/tasks.rs`, through `named_functions_captures`, `lower/closures.rs`): their captures (`find_captures` of their lambda), or their closure when they copy where declared, as a lambda naming them does; borrowed by a kept block, copied by a detached one, like the locals it names.

## `module_values_used` is read only when final; undeclared lambda effects in a recursion group (architect, wave K, 2026-12-09)

Decided by Fable (`/home/castor/fa-lead/reports/architect-module-values-used.md`), after variadic-module-effects made the fact follow the analysis and left recursion holes and a 2–3× cost on large files. There is no phase before the check walk that resolves the names the fact needs (methods by receiver type, other files' functions, on-demand analysis). So: `module_values_used` returns a set only when every function reachable from the callee is analyzed (one Tarjan pass, one shared set per recursion group); a call into the caller's own unfinished group records an obligation, checked with the final set when the file's walk ends (both `REF013` sites stay exact). **Language rule:** inside a recursion group, a function given with undeclared effects on its parameters is refused when the group uses a module-level `mutable` value that parameter may receive: declare the effects in the function type (a new `EFF` code, in the family of `EFF020`). Task: module-values-final.

## Observer bodies and flush points drop reactive facts (reactive-observer-facts, 2026-12-09)

> **Superseded in part (2026-12-10).** The flush points at the end of a statement and at the declaration of a `watch` block are deleted (`reactive_written`, `after_statement`, `flush_after`): as flush points, the facts are forgotten at an `await`, at the back-edge of a loop in code that waits, and at the start of an observer body. See "`watch` blocks run per turn in the engines" and "`watch` blocks run per turn in the compiler".

Decision C of "The reactivity gaps" above, in `check/reactivity.rs`.

- **What a run of the `watch` blocks may change** (the kinds of a place, `place_kinds`, computed once per place in `Walker::reactive_places`, then through the references the flow says a place may designate, with a worklist; `FLUSHED` is the first two):
  - `REACTIVE`: below a `state` or `derived` value (both are the page's reactive values), or below a field declared `state`;
  - `SHARED`: below a module-level `mutable` value (`is_shared_place` of `tasks.rs`). A `watch` block may write one: accepted on `main` and unsound (`observer-facts-module-value.fa`).
- **Flush points.** `Walker::reactive_written` is set by `record` on a write of a `REACTIVE` place (`note_reactive_write`), which covers a direct write, a call's effects, and a closure's effects at its creation. `check_stmt` saves and clears it around each statement and passes it up to the statement around it, then calls `after_statement`, which replaces `after_outer_statement` (the `watch_writes` set is gone).
  - **Where the facts are forgotten.** `forget_reactive_facts` drops the facts of every place with a change (`drop_place_facts`: the relations `i < c.length` to them go too). It runs at the end of a statement that set the flag and is a statement of a body: of the top level, of a function, a lambda, a test or a `watch` block (`observer-facts-top-level.fa`). It does not run for a statement nested in another statement of the same body (an `if`, a loop): the engines flush only when the outermost one ends (`observer-facts-nested.fa`, round 1's finding 4). `after_statement` decides from `Walker::outer_statement`, the innermost statement being walked that is not the module or a block: the statement is nested when that one is strictly inside the span of the innermost function (any one at the top level).
  - It also runs at each `await` of an async context (`tasks.rs`, next to `forget_module_facts`), and at once at the declaration of any `watch` block. Its declaration also sets the flag: the engines flush after it (`flush_after`'s `creates_watch`), which runs the blocks already pending, such as one a task made pending (`observer-facts-declared-watch.fa`).
  - A statement that writes no reactive place keeps the facts (`observer-facts-kept.fa`, `observer-facts-state-field.fa`). A call of a function that declares a `watch` block counts through its effects (the block's writes are the function's).
- **`derived` values.** A write of a `REACTIVE` place, or of a place below a parameter (`PARAMETER`: the caller may bind it to a `state` value), drops the facts of every `derived` value (`DERIVED`) at once, when the file declares one (`derived_declared`). A `derived` value is computed again at its next read, with no flush in between: the write and the read may be in one statement (`observer-facts-derived.fa`).
- **Observer bodies** (`reactive_closure`). The body of a `watch` block and the value of a `derived` declaration start with `forget_reactive_facts(FLUSHED | UNIQUE)`: no fact about a place with a change, nor about a local of a unique type (`UNIQUE`), which the body refers to (`observer-facts-unique-local.foreign.fa`). The copied locals keep theirs.
- **Conservative by choice.**
  - The checker flushes at the end of every body-level statement, while the engines flush only in the outermost running code: a function's statements are flush points whoever calls it.
  - A statement that declares a lambda writing a reactive place counts as a write: its closure effects are recorded at its creation, as before.
  - An `await` forgets the facts of local `state` values that no other code can reach.
  - A write of a `state` value in code without any `watch` block still forgets (`count += 1`, then `values[0]`).
  
  Narrowing the flush to what some `watch` may write needs the `watch` blocks of other files (the architect's follow-up, only if the counts ask for it).
- **Cost.** One pass over the facts of the flow per flush point, with the classification of each place cached: about 1.6 times base on 1000 facts and 1000 flushes (debug build), against 5.5 times when it was computed per fact.

## The reactive facts in one classification (slim-reactive-observer-facts, 2026-12-09)

> **Superseded in part (2026-12-10).** The nesting test (`Walker::outer_statement`) went with the statement-end flush point: "`watch` blocks run per turn in the compiler". The classification (`place_kinds`, `forget_reactive_facts`) stands.

The section above, rewritten with the same verdicts in 100 non-test lines instead of 167: one cached bit set per place (`place_kinds`: `REACTIVE`, `SHARED`, `PARAMETER`, `DERIVED`, `UNIQUE`), one drop (`forget_reactive_facts(kinds)`) for the flush points, the observer bodies and the writes that change `derived` values, and one nesting test (`Walker::outer_statement`). Through a reference, `place_kinds` takes only the changes of what it designates (`FLUSHED`, `PARAMETER`), not `DERIVED` nor `UNIQUE`, as before: taking those too refused correct programs (a loop variable over a `derived` value narrowed, then a write; review 1 of the task). No fixture, documentation block or reviewer program changes its diagnostics.

## A narrowed optional local moved out owns its payload (native-narrowed-move, 2026-12-09)

A read that moves an optional local narrowed to its value (`if given is not none { all.push(given) }`, a `when` arm, a `none` case that leaves) registers the payload, not the whole optional, as the statement's temporary when the payload is the optional's value in its own representation (`{ i1, T }`'s `T`, a nullable pointer's pointer, a union's box): the site that takes it then takes everything the local held, and nothing is left to destroy. A member `unbox`ed from a union, and the value of a recursive edge (`unfold_rec`'s view of its block), keep the old registration (the whole union or edge): taking them would leave the block to free, a mechanism of its own (`design/todo.md`, "Native destroys twice a local narrowed from a union to one of its members, or from a recursive edge…"). The analyzer's move facts were right (`moved_reads`, `MOVE`); only native's name read was wrong.

- A `CArray` of owning items stays accepted: `documentation/advanced/foreign-code.md` gives it the category of its items and makes it the fixed-count array of non-foreign code too. C never receives one: see the next heading.

## C never sees a `CArray` of owning items (c-array-owning-boundary, 2026-12-09)

- **Decided by the lead**: C copies what it sees freely (a `CStruct` can't own anything, `FFI015`), so a `CArray` whose items own storage (the item type isn't `TRIVIALLY_COPYABLE`: strings, arrays, records holding them, resources) is not a C type: refused as a `CStruct` field, an `@extern` parameter or result, and a callback's parameter, with `FFI009` (the code the page names for a non-C field or parameter type; no new code).
- **One predicate at the one place**: `is_c_type` (`check/foreign.rs`) asks the item's `TRIVIALLY_COPYABLE` flag, computed once at interning. Nesting follows: `CArray<CArray<String, 2>, 2>`'s item isn't trivially copyable. An item that is a `CStruct`, or a `CArray` of C types, is a C type whatever its flag: its fields were checked at its declaration, so a `CStruct` holding an owning `CArray` is refused once, at its field, and not again where it is a field, a `CArray`'s item or a parameter (review of c-array-owning-boundary, round 1). A C library's API takes no `CArray` (`FFI014`) and its `CStruct`s are refused at their field.
- **A type parameter may own storage**: a generic `CStruct`'s field `CArray<Item, 4>` is refused at the declaration, as a field `Item` already was (a type parameter is not a C type); `Pointer<Item>` stays the way to hold one.
- **The flag is conservative where it doesn't follow the parts**: a named union (its payloads aren't walked) and a function type (a closure owns its environment) are never `TRIVIALLY_COPYABLE`, so a `CArray` of them is refused where C sees it; neither is a C type (C has no tagged unions, the page lists no union). `Pointer<CArray<String, 2>>` stays accepted: C holds an address, not a copy.
- Inside Fa (a local, a Fa function's parameter or result) nothing changes.

## One fact: a new temporary or a borrowed value (js-temporary-fact)

- **The analyzer answers once whether an operand is a temporary of its statement or borrowed: `lower::copies::is_temporary`.** A temporary is a literal; a call of a function of the program not returning a reference; a built-in that makes or hands over its result (`pop`, `take`, a channel's `tryReceive`, `reduce`, a collection's `map`, an iterator's `toArray` and `find`); an awaited value (not a call returning a reference: is-temporary-await); a group or `try` of one; a conditional, block or loop each of whose reachable results is one. Everything else (a place, an element view, a conversion, a call returning a reference) is borrowed. `made_by_map` lives next to it (one copy: the checker's `MEM003` exemption and JavaScript's `made_items_drop` read it). Native needs no such fact: its cleanup stack registers what a statement computes and unregisters what an owner takes (`lower/ownership.rs`), which is the same partition.
- **JavaScript reads it for every operand it destroys**: an argument lent to a parameter, a printed value, a loop's iterable, a method receiver, a field read out of a new value, a `when` subject and the base of an optional access (`statement_temporary`, `generate/resources.rs`: kept in a variable that the statement's guard frame destroys and clears at its end). The syntactic lists of `is_temporary`, `temporary_access`, `temporary_receiver` and the statement guard's scan are gone; a call returning a reference used as `firstBox(boxes).resource` is no longer destroyed (`temporary-returned-reference.foreign.fa`).
- **The moment is native's: the end of the statement, or of the region computing it.** Each operand of `??` is a region on JavaScript as natively (`region`, `generate/objects.rs`), so `give(2)?.value ?? 0` destroys `give(2)` before the statement goes on; the declaration of a local owning a resource gets its own statement guard (it was generated inside the guard of the statement enclosing its block, which destroyed its call's temporaries at the end of the block). `temporaries-statement-end.foreign.fa` prints the same lines on every engine.

## An `await` flush, corrected: the waits flush, the calls don't (architect, wave K, 2026-12-09)

Decided by Fable (`/home/castor/fa-lead/reports/architect-await-flush.md`) after reactive-await-flush (F1) went through four review rounds, each finding a disagreement between the engines at an awaited call, and was parked (`fix/reactive-await-flush`, `92fd66e9`).

- **The pending `watch` blocks run before each wait of an async instance (the `await` of a task, `sleep`, `Task.yield`, a lock, a channel, I/O, a worker call) and when a task ends; an awaited call is not a flush point** (its callee's waits are, and its caller's). The page says "before the current task suspends at an `await`": a call that returns is not a suspension. This corrects B.1 of "The reactivity gaps". The analyzer keeps forgetting facts at every `await`.
- **A task cancelled or dropped while it runs ends at its next wait**: natively it is marked, and the scheduler destroys it when the resume returns, as JavaScript does by nature (`self-cancel-plain.fa` crashes natively on `main` with no reactive value at all).
- **A parameter keeps its facts; the lender answers for the blocks**: a place lent to a call that may suspend, or to a started task, must not be written by a `watch` block of the file: the lending call reports it (`REF013`), with the `watch` effects set of the write-sets decision, read when final. The callee forgets nothing about its parameters at an `await` or a back-edge.
- Tasks, in order: N (native runtime, the deferred drop), F1′ (the parked branch without the call flushes and `suspends`), P (the lender rule, after the write-sets task). Q1 changes nothing here.

## The waits and a task's end flush (reactive-wait-flush, 2026-12-09)

The first point of "An `await` flush, corrected", implemented from the parked `fix/reactive-await-flush` without its awaited-call flushes and the native `suspends` field.

- **Where**, in an async instance only (a blocking instance runs no other task): an awaited task once evaluated, before the join (native: before `take_task`; JavaScript: `faFlushed` around the task given to `faJoin`), except a task awaited at once (`await start …`, any form), which flushes at its first wait or its end on both engines: JavaScript starts its body in a microtask, natively it runs at once (review 1, finding 1); a primitive's wait after its arguments, before the runtime attempts it (`fa_reactive_flush` in each wait of `await_primitive` and `io.rs`; JavaScript: `faFlushed` around the last argument, of the immediate attempt for a lock or a channel); a worker call and `WorkerPool.submit` when they return; a task's end, by a return or an error (native: before `fa_task_finish` when the coroutine's mode has `MODE_LAZY` or `MODE_TASK`, the bit of a `start do`, a function value or `Task.all` awaited at once; JavaScript: `faRunTask`, not `faSettle`, which a join settles with too: review 1, finding 2). An awaited call and `await start f()` run as a direct call (A15) don't flush, on both engines.
- **The analyzer** forgot below the parameters at every `await` (`FLUSHED | PARAMETER`, until lender-watch-rule), the reactive values at a back-edge of an async function (other tasks' waits run the blocks; at the top level `forget_facts` already counts the `watch` blocks as other tasks' code, review 1, finding 4), and treats a `watch` block as code other tasks run, and as a start, since a task of any file may flush (`View::Watch` in the scan of `tasks.rs`, review 5b); at every back-edge of async code it marks the flushed references and iterations (`mark_flushed_references`, review 5): the parked branch's three hunks on `check/tasks.rs`, on the base's `forget_reactive_facts(kinds)`.
- **JavaScript without `watch` blocks** carries no `faFlush`: the flush points call `faFlushed()`, which calls `faReactive.flush`, set by `faWatch`.

## A running task dropped is destroyed by the scheduler (native-deferred-task-drop, 2026-12-09)

- **The rule** (second point of "An `await` flush, corrected"): natively, `fa_task_drop` of a task that is running (the frame `turn` resumed, or a task that awaits it through the `parent` links and the waiters of join nodes) only marks it; it runs on to its next suspension or to its end, and `turn` destroys it with `fa_task_drop` when `fa_resume` returns. If the frame the trampoline would resume next is the marked task or is awaited by it, the trampoline stops there: the marked task owns it.
- **One mark**: the tasks on the running chain are linked by `parent`, and each awaits (and owns) the one below it: an awaited task was moved out of its place, and a `Task` argument must be moved (`MEM002`). So only the top of the chain, which no task owns, can be reached by a `cancel()` or a drop, and `frame_to_drop` holds one frame. The drops that the marked task's destroy edges make run after `running_frame` is cleared, so they destroy at once. Every drop during a resume walks the chain (a few frames in practice; a chain of 20000 awaits whose leaf drops 20000 tasks spends about 5 s on the walks: review round 1, `deep.fa`).
- **A lender of the running chain is destroyed after it** (native-lender-cancel, decided by Fable: `/home/castor/fa-lead/reports/architect-lender-cancel.md`): a task dropped during a resume is destroyed at once unless the running task depends on it: it is on the running chain (above), or it is a lender of a frame of that chain; then it is destroyed after the chain stops. Every kept `start` records its lender, the top of the running chain at the `start` (`lend`); each task lists its borrowers, which `release` re-points to its own lender when it finishes (`fa_task_finish`) or is destroyed (`fa_task_drop`), so a link never outlives its target and the generated code says nothing about what the task uses. A dropped lender goes to `lenders_to_drop` (linked through its `parent`, which nothing reads any more), before the lenders on its own lender path, and `turn` destroys the list when its trampoline loop ends (not between two resumes: a lender may not own the frame resumed next). Drops of the tasks the running code owns stay immediate: deferring every drop made while a started task runs (option B) is unsound (a reader waiting on a local channel would be destroyed after the channel, `repros/native-lender-cancel/architect/p5-scope-end.fa`, `p6-helper.fa`). The header of a task grows by four pointers, to 64 bytes: it must stay a multiple of 16 bytes, since a pool job's result is copied right after it (`TASK_AT + sizeof(FaTask)`) and read as the promise's second field (review 1, `UInt128` job of `async-worker-pool.fa`). **Costs**: a kept `start` climbs from the resumed frame to the top of the running chain once per resume (`running_top`); a drop walks the running chain, and the lender path of each of its frames when the dropped task has borrowers (chain length times lender depth: `repros/native-lender-cancel/review-1/deep-lenders.fa`, 2000 by 2000, 5 s against 0.01 s). `deep.fa` (a chain of 20000 awaits whose leaf drops 20000 tasks) takes about 27% longer than on the base (0.85 s against 1.09 s at -O3), from the larger frames; a chain of 4000 is within about 10%.
- **A wait, not an `await`**: the task stops at its next suspension. An `await` that doesn't suspend (a callee that doesn't wait, a channel holding a value) is passed, on every engine; the `await` of a task, even a done one, is a suspension point (native-cancel-order, below).
- **A task that clears its own holder** (`workers.clear()` inside the task) is refused by `REF013` ("`workers` is modified by the task started on line …"); only `cancel()`, which is not an effect on the holder, reaches the runtime rule.

## A cancelled task stops where Bun stops it (native-cancel-order, 2026-12-09)

- **The trampoline waits for the lenders**: when a resume lists lenders to drop and its end hands the trampoline a next frame, `turn` queues that frame (`ready_push`) and ends, destroying the lenders first. A frame a lender owns is destroyed with it (`fa_task_drop` takes it out of the queue), any other runs in a later turn; resumed at once, the awaiter of the task that cancelled its lender ran on to its next suspension (`task-cancels-lender-of-awaiter.fa`).
- **Every `await` of a task is a suspension point** (decided by the lead; the page: "a task stops at a suspension point (an `await`)"): `await_frame` asks `fa_task_dropped()` whether the running chain is marked (`frame_to_drop`: during a resume only the resumed frame and the calls it awaits run, all on the marked task's chain, even a callee not yet linked to its caller), and then suspends as for a task not done (`fa_task_await`); `turn` destroys the marked task, whose destroy edges drop the awaited one. A task whose lender was cancelled (`lenders_to_drop`) is not stopped there (`design/todo.md` §1). As on JavaScript, where `faAlive` throws after the `await`. An awaited call that doesn't wait (`await quick()`) and a `receive()` of a buffered value don't check, on either engine (`task-cancelled-awaits-done-task.fa`). Cost: one call per `await` of a task, a load and a compare when nothing is marked.

## A generic callee's change is read with the call's type arguments (references-flush-and-generic, 2026-12-09)

- **One substitution, where the effect's type is recorded** (`type_arguments_given`, `check/effects.rs`): the declared type of the effect's path keeps its shape (a structural parameter `{ value: Item }` stays that shape), and its type parameters are bound by unifying the declared type of the path's root parameter with the type of the argument given to it, resolved as the call's inference does (`resolve_candidates`). The argument's type is the narrowed one (`bump(holder.inner)` under `holder.inner != none` binds `Item` to `Bigger`), and a method's receiver is `a.b` in `a.b.method()` (`callee_receiver_type`). The call's recorded type arguments (`generic_call_bindings`) are not used: the arguments of a method's owner (`Cell<Item>` of `cell.set(…)`) are recorded apart (`method_instantiations`), and binding them needs the callee's parameter list with the owner's first, which only `async_parameters` builds, while the root argument's type gives the bindings without it; binding less only leaves a parameter, which invalidates. `mutation_invalidates` then walks the substituted type: below `.value` of a `Cell<Lists?>` an optional, of a `Cell<Lists>` an array (`generic-field-owner-changed.fa`); below a `Cell<Point>` a flat field (`narrowed-optional-owner-changed-generic-valid.fa`).
- **A type parameter left in the walk is never flat** (the page: "Inside a generic body, a value of a type parameter is never flat"): one not bound by the substitution (a rigid parameter of the generic body being checked, or one the argument doesn't determine) invalidates every reference below it, as a union does. Refuses `use number = cell.value.count` across `replace(cell, value)` inside `<Item: Counted>` (`review-3/g05`), which the page asks for. It also refuses, inside the methods of `Cell<Item>`, a sibling call on another instance (`points.set(…)` on a `Cell<Point>`, then a flat alias below it): the callee's parameters are rigid there, so nothing binds them (a sound false refusal, rare: `review-1/q18-own-method-body.fa` of this task).

## References across a flush point (references-flush-watch, 2026-12-09)

> **Superseded in part (2026-12-10).** The only flush points left are an `await` and a loop's back-edge; a statement that writes a reactive place and the declaration of a `watch` block no longer mark the references (the declaration is a call of the block's body): "`watch` blocks run per turn in the compiler". The conditional `REF001` read when final stands.

Decided by Fable (`fa-lead/reports/architect-watch-write-sets.md`).

- **A flush point is a call of the file's `watch` blocks: it invalidates a reference exactly as a call with the effects of their bodies would.** The effects of a block are those its body's walk records (`cx.effects` when `reactive_closure` ends a `watch` body: direct writes, the effects of the functions it calls, of the lambdas and tasks it creates), collected file-wide in `Walker::watch_effects`, a field read when the walk ends (the lender rule P of "An `await` flush, corrected…" can read it too).
- **Read only when final.** A flush point (after a statement that writes a reactive place, the declaration of a `watch` block, an `await`) invalidates nothing during the walk: it marks the valid references (`RefState::flushed`; a join keeps either side's mark). A read of a marked reference makes a conditional `REF001` (`Condition::Flushed` of `report_when`, beside the cycle parameter, so it follows the flow rounds) and clears the mark on its path. When the walk ends (`finish_flushed_references`), it is reported if an effect of some `watch` block of the file reaches the reference, by the test a call takes (`change_reaches`, extracted from `invalidate_references`); dropped otherwise. Every block of the file counts, wherever and whenever declared: a block declared after the last read still refuses it (`c3`, a false refusal by choice: declare the reference again).
- Kept valid: the references below a `state` value the blocks only read, written through or not (`adv-8.10-22.fa`, `adv-8.10-24.fa`, `reactivity-aliases.fa`); refused: below what a block clears, through a module-level `use` alias or a local function it calls (`reference-flush-watch.fa`, `reference-flush-watch-order.fa`).
- **The facts keep rule C (b)**, coarse: they type the code after them and can't wait for the final set.
- A precise `invalidates self[key]` effect loses its key at a flush point (no arguments): a block that deletes one element invalidates every reference into the collection (false refusal only). Other files: `design/todo.md`.

## Flush points: a callee's `watch` block, an iteration (flush-watch-leftovers, 2026-12-09)

> **Its first rule is superseded (2026-12-10).** A call of a function that declares a `watch` block is no flush point: the function has the effects of its blocks (`flush_at_call` and `Walker::watch_declarers` are deleted): "`watch` blocks run per turn in the compiler". The iteration rule stands, at an `await`.

- **A call of a function that may declare a `watch` block is a flush point for its caller** (decided by the lead: the block runs at once where it is declared). `Walker::watch_declarers` holds the bodies that may declare one: the declaration of a block adds the body around it, a call of a declarer adds the caller's, as effects propagate. At such a call (`flush_at_call`, after the call's effects), the caller forgets its reactive facts and marks its references, as at the declaration of a block. A call of a function whose walk hasn't ended (recursion) is a flush point too, when a `watch` block of the file is written inside a function (`FileScan::watch_in_function`; the orchestrator's choice): the order of the walk can't hide a block, and a file whose blocks are all at the top has no declarer. A call of itself doesn't make a function a declarer (its body does or not); a call of another function being walked (mutual recursion, or a recursion through a lambda: `tree.children.map((child) => total(child))`) does, in such a file: a false refusal there, none in the corpus. A lambda that declares a block is a flush point where it is created (`check_lambda`), as its effects happen there: so the function around it is a declarer. A declarer called as a value: below (flush-points-values). A block of another file: `design/todo.md` §2, "A reference across a flush point, through another file's `watch` blocks".
- **At a flush point inside a loop, the iteration rule applies to the `watch` blocks' effects as to a call's**, read when final: `mark_flushed_references` holds a `REF012` per collection iterated (`Condition::Iterated`), and `finish_flushed_references` reports it if an effect of a block of the file breaks the iteration, by the test of `check_iteration` (`iteration_breaks`, extracted). Inside a loop, only an `await`, a declared block and a call of a declarer flush (a nested statement doesn't).

## Flush points: a function value, a loop over a `derived` value (flush-points-values, 2026-12-09)

> **Its first rule is superseded (2026-12-10).** A call through a function value is no flush point (`FileScan::watch_in_function` is deleted): "`watch` blocks run per turn in the compiler". The rule of the `derived` value stands.

- **A call through a function value is a flush point in a file where a function may declare a `watch` block** (decided by the lead: the second option, which refuses nothing; refusing a declarer used as a value was set aside, as passing a setup function as a callback is common). "A function that may declare a block is used as a value" is approximated by the scan's `FileScan::watch_in_function` (a block written inside a function): the walk may meet a call through a value (`action()` in `run`) before the declarer is used as a value (`run(install)` in a later function), and every lambda is a value, so a set filled during the walk can't decide the call. So in such a file (`flush_at_call`): a call through a value (`Callee::Value`: a local, a parameter, a field, and also a function or a method of another file and an `@extern` function, which may call a function value this file gave them, in this call or earlier: `hooks.register(install)` then `hooks.runRegistered()`), and a call of a built-in given a function value that is not a lambda written there (`[1].map(install)`; a lambda written there is a flush point where it is created when it declares a block, `check_lambda`), are flush points, and make the function around them a declarer (`run(install)` then flushes as a call of a declarer). A file whose blocks are all at the top keeps its facts and references across calls through values. A false refusal (facts; and a reference or a loop a block's effect reaches) in a file with a block inside a function, at calls through values and calls of other files' and C functions that run no block: `design/todo.md` §2. Narrowing the calls of other files' functions to those given a function value (proposed in review round 1, tried in round 2) reopened holes: a value registered by an earlier call, a variadic argument. A lazy iterator adapter given a declarer calls it later, where nothing is given: `design/todo.md` §2.
- **A `derived` value that reads what a `watch` block writes is changed by the blocks**: when the reactivity pass ends, `finish_reactivity` adds such a value to `watch_effects` (an `invalidates` effect on its place), by the test `report_derived_loop_writes` applies (the roots it reads, through the `derived` values it reads: `Pass::sources`, extracted). The conditional `REF012` of a flush point inside a loop over it (`Condition::Iterated`) is then kept by the existing iteration test, with the flush point's message. A reference into a `derived` value doesn't exist (`REF004`), so the added effect changes only loops.

## A module's held `watch` blocks live as long as the program (native-element-subscription-stop, 2026-12-09)

- **The defect was not `stop()`**: `let subscriptions = [watch { … }, watch { … }]` at the top level crashed natively at the end of the program with or without `subscriptions[0].stop()`, as did `{ subscription = watch { … } }`. A `watch` that is not itself a statement of the top level (`is_module_statement`) registers a `dispose` cleanup in its scope; the outermost scope's cleanups run after `fa_reactive_release` has freed every observer, so `fa_dispose` read freed memory.
- **The rule**: the `watch` blocks the program's outermost scope still holds when the program releases its reactive graph live as long as the program, as a top-level `watch` statement does; `release_reactivity` drops their `dispose` cleanups, and `fa_reactive_release` frees them. Their cleanup functions don't run at the end of the program, as on JavaScript and as for a top-level `watch` statement. A `watch` in an inner scope (a block, a function) is still disposed at the end of that scope.
- **Stopping through a holder** (`subscriptions[0].stop()`, `holder.subscription.stop()`, `table["a"].stop()`) disposes the block. A field's `stop()` consumes the local holding it (`MEM002` on a later use); through an element or a map entry nothing is consumed, so a second `stop()` is accepted and does nothing on every engine (`fa_dispose` and the JavaScript `faDispose` skip a disposed block).

Decided by Fable (`/home/castor/fa-lead/reports/architect-module-values-used.md`), after variadic-module-effects made the fact follow the analysis and left recursion holes and a 2–3× cost on large files. There is no phase before the check walk that resolves the names the fact needs (methods by receiver type, other files' functions, on-demand analysis). So: `module_values_used` returns a set only when every function reachable from the callee is analyzed (one Tarjan pass, one shared set per recursion group); a call into the caller's own unfinished group records an obligation, checked with the final set when the file's walk ends (both `REF013` sites stay exact). **Language rule:** inside a recursion group, a function given with undeclared effects on its parameters is refused when the group uses a module-level `mutable` value that parameter may receive: declare the effects in the function type (`EFF021`, in the family of `EFF020`). Task: module-values-final (implemented: see "`module_values_used` is read only when final" under variadic-module-effects).

A read that moves an optional local narrowed to its value (`if given is not none { all.push(given) }`, a `when` arm, a `none` case that leaves) registers the payload, not the whole optional, as the statement's temporary when the payload is the optional's value in its own representation (`{ i1, T }`'s `T`, a nullable pointer's pointer, a union's box): the site that takes it then takes everything the local held, and nothing is left to destroy. A member `unbox`ed from a union, and the value of a recursive edge (`unfold_rec`'s view of its block), keep the old registration (the whole union or edge): taking them would leave the block to free, a mechanism of its own (done by native-moves-leftovers, below). The analyzer's move facts were right (`moved_reads`, `MOVE`); only native's name read was wrong.

## A moved narrowed value owns what it narrows to; a `mutates` variadic parameter changes items only (native-moves-leftovers, 2026-12-09)

A read that moves a narrowed local registers what it narrows to (`narrow_to`) as the statement's temporary; when that is a member of a union, the box's block is freed without its data (`free_holder`: `fa.box_block` with `owned`, which frees a block by its id and gives a constant box back). The payload of an optional in its own representation is the case with no block to free. A temporary recursive edge converted to its value (`convert`: a push into `Array<Chain>`, a `return` as `Chain?`) moves the value out: its block is freed without it (`free_block`) and the registration moves to the value (`transfer`); an arena's edge (a compressed link, an arena object) keeps its node in the arena and gives a view, as before.

Decided by the lead: through a `mutates` variadic parameter only the items' contents may change (each item designates the caller's argument); changing the variadic array itself (push, pop, sort, item assignment, anything that changes its length or order) is refused by the analyzer: on JavaScript it would change only a fresh array the caller never sees, natively it would move or destroy borrowed values. Natively the follow-up passes the array by pointer and writes the items back by index; until then native refuses the call (`design/todo.md`, §1). (Since variadic-write-back, 2026-12-10: written back, below.)

## Through a `mutates` variadic parameter only the items change: `EFF016`, and natively the items written back (variadic-items-only, 2026-12-09; native part: variadic-write-back, 2026-12-10)

- **`EFF016`** (the smallest free number of the `EFF` family; `EFF010`, `EFF012`, `EFF015` are aliases of other codes): a change whose place is the variadic parameter itself (`all.push`, `all.pop()`, `all.sortInPlace()`, the array given to a callee that mutates it), or at most one step below it (an item replaced or removed, `all[0] = value`, `all.take(0)`, `all.delete(0)`, its length) other than a call that changes an item in place, is refused where it is recorded (`check_variadic_array` in `record`, `check/effects.rs`), for a block body and an inferred one alike. A change below an item (`all[0].other.push(5)`, `lists.text = [7]` in `for lists in all`) is accepted.
- The values given are changed during the call, so `REF013` checks them as it checks a parameter's argument: `changed_arguments` takes the variadic values, a spread's change is attributed to the spread node (as the argument lists name it), and `places_of` looks through a spread (the same array spread twice is refused).
- **Natively** the callee takes the array by pointer (a stack slot holding it); the array holds each given value as loaded from its place (`argument_place`, as a parameter passed by pointer: a view or a temporary slot when the value isn't a place of the item's representation) and the spread arrays' items; after the call each item is stored back into its value's place, then that place's own write-back runs, and a spread's items are copied back into its array (`write_back_items`, `lower/calls.rs`). Sound because the length and the order can't change (`EFF016`), and because the code the call runs can't read a given value by another name while the call changes it (`REF013`, "A call's changed places are reachable only through the parameter"; what remains is exclusive-unknown-functions, `design/todo.md` §1). A started call through such a parameter stays refused (the task would outlive the array).
- **A changed view other than an object's is refused natively** (variadic-write-back): `argument_place` gives a value of a member type to a `mutates` parameter or item of a union or optional type, or an optional of a wider object to an optional parameter (`Wide?` to `(item: Small?) mutates item`), as a converted copy, which `WriteBack::Fields` (objects only) never wrote back: the changes were lost, or the leak-check executable crashed. Plain parameters and variadic items alike now get "changing a value through a parameter of a wider type is not supported by the native backend yet" (`changed-member-of-wider-type.fa`); writing the member back is in `design/todo.md` §1.

## A function value given as a function type of another representation (native-function-value-conversion, 2026-12-09)

- **One adapter for every function value given as a function type of another convention** (`adapt_function_value`, `lower/closures.rs`): more errors (`(x) => T` as `(x) => T throws E`), a parameter or a result of another representation (`(x: Integer) => String` as `(x: Integer) => String?`, `String | Integer`; `(x: String | Integer) => …` as `(x: Integer) => …`; a record as an optional one). The value becomes a closure of an adapter whose environment holds a copy of it; a generic value of another class gets a table of the same adapters, one per instance, each calling the value's entry of the same instance (`class_adapter_table`). Types whose parameters (those the value declares) and result have the same representations, and the same error convention, stay retagged: their code is unchanged.
- **The adapter is lowered as a function, not written by hand** (`function_adapter` declares it where `convert` runs, which has no mutable access; `lower_next_adapter` lowers it with the functions still to lower): its body calls the value through `call_closure_lending` with its own arguments, which converts each one to the value's parameter as any call does, and returns the result through `build_return`, which converts it to the type's result and keeps its error convention (`{ value, null }`, an error passed on, a return slot). So the conversions are those of any call and any return, not a table of cases.

## The long-turn warning keeps elapsed time; the strict tests share one filter (dev-loop-g2-g3, 2026-12-09)

The dev profile's warning "a task kept the thread for N ms" keeps measuring elapsed time (`fa_clock` around a turn). Thread processor time (`CLOCK_THREAD_CPUTIME_ID`) would spare a descheduled process on native, but wasm has no such clock (its host's `performance.now()` also counts its compiler's latency), so the tests that want an empty standard error would still need a filter there; and the change needs the C runtime regenerated with clang. So `both_levels.rs` and `inline_array_matrix.rs` share the one filter (`packages/codegen-llvm/tests/support/long_turns.rs`): at `O0` only, lines of that warning are accepted, every other line (a leak, another warning) stays fatal.

## A change of what a `derived` value reads is a change of it, during a loop over it (derived-loop-change, 2026-12-09)

Decided by the lead: a change of a value a `derived` value reads is a change of that `derived` value; during a `for` loop over a `derived` value, it is refused like any change of the collection walked (`REF012`: "this call changes `kept` (through `names`, which it reads) while the loop iterates over `kept`: collect the changes, and apply them after the loop"). Natively the loop walks the storage of the value computed when it started, which the recomputation frees; `let snapshot = kept` walks a copy.

Implementation: what a `derived` value reads is known only after the walk (the reactivity pass, `finish_derived`), so `check_iteration` notes every write made during a loop over a `derived` value (the value, the root written, the write) in `derived_loop_writes`, and `finish_reactivity` refuses those whose root the value reads, directly or through the `derived` values it reads (the pass's edges now keep every root a `derived` value reads, not only the `derived` ones). A write through a parameter or `self` is not refused (a function filling an output parameter while it walks a `derived` value is ordinary): the caller giving it what the value reads is the `REF013` gap of `design/todo.md` §0 item 5. The comparison is by root: a write of a part of a value it reads is a change of it (`box.label` while the value reads `box.items`: a false refusal, todo §0 item 9). A `derived` value is never exported (`REA005`): the loops over it are in its file.

## A test file's values are initialized with the others; an optional member is narrowed by conversion (native-crash-leftovers, 2026-12-09)

`fa test --target=native` initializes the module-level values once per test through `initialize_modules` (`Program::init_order`, whose roots include the test files): a test file's own values are among them, so `lower/testing.rs` no longer lowers the test file's statements again. As on Bun, a value nothing reaches is not initialized. A read of the value of an optional union local narrowed to an optional member (`Resource?` of `Thing?`: the `else` arm after `String`) is the conversion of the optional (`convert_optional`: the member unboxed when present, `none` otherwise); moved, its box's block is freed by `free_holder` (a null box when `none`, which `fa.box_block` keeps). Its place (`payload_place`: a borrowed argument, a narrowed field) is not done yet (`design/todo.md` §1).

## The async entry of an adapter (native-async-adapter, 2026-12-09)

- **An adapter of a value given as an `async` function type has an async entry, lowered by the adapter's own body** (`function_adapter` declares `<adapter>.async` next to it in an asynchronous program, `lower_next_adapter` lowers both): the async entry is a coroutine (`begin_adapter_task`) that waits for its first turn when started and awaits its call of the value, which runs the value's async entry (or its synchronous one when it has none, a non-async value). Without it, an `await` through the adapter ran the value's synchronous entry, a blocking call that stopped with a deadlock when the value awaited a task it was given. The adapter's arguments are read at its first turn, as a direct async instance reads its borrowed parameters; a value reached through a function value is never started detached (`async_value_call`), so the adapter never owns its arguments.

## A narrowed read of a `derived` value is narrowed natively (native-derived-optional-text, 2026-12-09)

Natively, the read of a `derived` value (`derived_read`, `lower/reactivity.rs`) ends as the read of a local does, with `narrow_to` to the representation of the read node: a read the analysis narrowed (`if first != none`, `is`) is its payload, borrowed from the observer's block.

## A method called through `?.`; a type parameter in its own body (effects-optional-receiver, 2026-12-09)

- **The receiver of `a?.method(…)` is read as that of `a.method(…)`** (`callee_access`, `check/pools.rs`): its places, its `EFF007` and its effects, for a method of the program and a built-in one. Its type is the payload's for any method of a `?.` chain (`Box`, not `Box?`, for `a?.method` and `a?.b.method`), so a method of another file reads `mutates self` on the same type as in one file. A receiver of `?.` may designate nothing (`REF022` is not reported for it): the call doesn't run then.
- **Inside a generic body, its own type parameters stand for themselves** in the check of written types (`check_written_types`, `check/structural.rs`): only a free parameter (`free_params`, one the call left unbound) leaves a type unsettled. `replace<Item?>(cell, none)` on a `Cell<Item>` is `STR004`, as `replace<Point?>` on a `Cell<Point>`.

## `value is A | B` tests its alternatives one by one natively (native-union-is-alternatives, 2026-12-09)

The analyzer types the pattern `A | B` of an `is` as its test (`Boolean`, `pattern_test` in `check/ops.rs`), not as a union type: natively, `is_test` (`lower/mod.rs`) is the disjunction of the tests of the alternatives for every subject, a union value included, as `when` arms of alternatives already were.

## Tasks started through a function value (native-started-value-arguments, 2026-12-09)

- **A started call through a function value lends its arguments as a direct started call does**: every argument of a parameter passed by pointer gets its place from `argument_place` (`lower/calls.rs`), the direct call's mechanism, instead of one slot per call site that `async_value_call` filled at each call: the tasks a loop starts from one call site read the slot at their first turn, the last value. A value of a generic function type is resolved to its instance (`generic_instance_value`) before its arguments, for its signature. A temporary argument is refused by the analyzer (`CONC018`), so a place is what a kept task borrows.
- **A started task copies what it reads from its value's environment before its first turn** (`started_copy`, `lower/tasks.rs`): the captures of a closure owning its environment (`bind_captures`, bit-copied into the frame already) and the value an adapter converts (`begin_adapter_task`) are copied under `MODE_STARTED` and dropped when the task ends (`Cleanup::Flagged`, a cancelled task included), as `initial_suspend` copies a lent union box. The environment may be a temporary of the starter's statement (`launch(make("f{3}"))` returning `start callback(4)`, an adapter of an adapter made of declared functions). An awaited call and a borrowed environment (a closure of its frame, `fa.share_environment`) copy nothing. The cost: an environment has no shared ownership, so a started task through a closure owning its environment deep-copies every capture, even when the closure outlives it (200 tasks over a captured array of 1,000,000 integers: 6.34 s and 1.5 GB instead of 0.09 s and 17 MB, `reports/repros/native-started-value-arguments/review-1/cost.fa`). The adapter's value can't be named by the program (an adapter of an adapter of a declared function), but the closure can: the analyzer refuses the `start do { await callback(5) }` twin of `start callback(5)` with `CONC018` when the closure is a temporary (`review-1/start-do.fa`). Refusing the started call the same way would make the capture copy unnecessary: the orchestrator's question (`design/todo.md` §1).
- **The copy stays (decided by the lead, 2026-12-09)**: of the three options the engineer gave (keep the per-task copy of an owned environment; have the analyzer refuse `start callback(…)` as it refuses `start do { await callback(5) }` with `CONC018`, then delete the copy; share immutable environments), the copy stays for now: it is sound, and the phase is correctness first. Its cost (the reviewer's `cost.fa`: 6.34 s and 1.5 GB against 0.09 s, a closure that outlives many tasks) is recorded in `design/todo.md` §4; the refusal is the candidate when the owner reopens performance.

## `is` on the members of an anonymous union, on JavaScript and at compile time (js-union-is, 2026-12-09)

- One fact, `TypeStore::distinguishing_field(member, other)`: the field of an object member that tells it apart from another object member, a **required** field the other lacks (its presence decides), else a discriminant (its value decides). The checker (`TY040`) requires it both ways, so a pair told apart by optional fields only is refused now, as the unions page states ("a required field"). JavaScript tests each distinct field once.
- JavaScript tests an object member as `typeof value === "object"`, then, for each other object member of the subject's union, its distinguishing field (`"x" in value`, or `value.kind === "up"`), and `!Array.isArray(value)` when the union holds an array; an alias of a union tests each member; an enumeration is `typeof value === "number"` (the only kind of number its union may hold).
- At compile time the subject's type is not at hand, so an object member is an object holding every required field of the type, a field of a literal type holding one of its values (`TypeTest::Object`).

## `REF013` covers `state` values, and `derived` values through what they read (ref013-reactive-values, 2026-12-09)

Decided by the lead: a module-level `state` value is a module-level value for "Arguments that alias", and a `derived` value is read through the values it reads. Implementation: one set, `module_values_used`. `module_uses_of` counts a module-level `state` value as it counts a `mutable` one (and a `state` value of another file, from its interface's kind), and a `derived` value it names as a callee: its declaration is walked like a function's body, so what it reads (its `state` values, the `derived` values it reads in turn) joins the set. The set is the fact every consumer already reads (the read aliasing, a function given to a call, the interface's `values_used`), so no second list. A `derived` value given as an argument designates the values of its own set (`check_aliasing`): `walk(kept)` is refused when `walk` changes `names`, which `kept` reads. The set is static: `finish_derived`'s edges are computed after the walk, too late for these checks. A local `derived` value given with the local `state` value it reads to a callee that changes the second, or given with a function that changes it, is not covered (the set holds module-level values only): `design/todo.md` §2. The same expansion serves a function given to the call (`argument_places`): `each(kept, () => { names.clear() })` is refused; it applies to a part of a `derived` value (`walk(view.items)`), not to its length. One set means a callee that only reads a `derived` value counts as one that may pass its `state` values to a function given (`EFF001` for a lambda changing its parameter: a false refusal, todo §0 item 9), as for a `mutable` value it names. A `state` value of another file counts from its interface's kind, for a function of that file too (`external_module_values`).

## A `cancel()` through a place reaches the task read from it (await-cancelled-element, 2026-12-09)

`workers[0].cancel()` or `holder.task.cancel()` notes the local the place starts from (`workers`, `holder`) as cancelled, as `task.cancel()` notes `task` (A11; by a function, a closure or the task itself, through the closure's cancels). An `await` of a local task may throw `Cancelled` (`may_be_cancelled`, `check/tasks.rs`) when the local is cancelled; else, by what its `let` reads: a `start`, never; a local or a place (`let task = other`, `let task = holder.task`), as that local (a parameter: always, as `await given`); anything else (`workers.pop()`, a function's result, a pattern's binding, a `mutable` local), when a `cancel()` reached a place in the flow (a cancelled symbol whose type is not a `Task`; any `cancel()` would refuse `let both = Task.all([first, second])` after an unrelated `cancelled.cancel()`, `task-borrows.fa`). The cancel notes the roots of every place its receiver may designate (`places_of`: `workers` for `worker` of `for worker in workers`, the place of a `use` reference). Over-approximated (any element, a cancel after the read, another collection's): a false "may throw" costs a `catch`, a missed one crashed natively.

## `Cancelled` from outside the function's flow: only a proven fresh task can't be cancelled (architect, wave K, 2026-12-09)

Decided by Fable (`/home/castor/fa-lead/reports/architect-cancelled-outside-flow.md`; probes and the prototype `prototype.diff` in `fa-lead/reports/repros/architect-cancelled-outside-flow/`). After await-cancelled-element, a function awaiting a task cancelled outside its own flow (a module-level `workers[0].cancel()`, `await take()`) was taken as unable to fail and crashed natively. **An `await` is free of `Cancelled` only when its operand is proven fresh: a task made in the function's own flow (`start`, a `let` of one, a block, `if` or loop value, a direct call of a function whose every returned task is fresh) that no `cancel()` of that flow reached. Every other task is received and may throw.** The per-function fact is "its result is fresh", carried by the existing `FnSig::fresh` flag, not "what it may cancel" (the cancel can be in module-level code, in another task while the function waits, or in an importing module: a miss would be a crash). Native needs nothing new. Cost: 83 new `E-ERR-3` in 28 fixture files (about 30 honest: a task taken out of a received holder). Not closed: `await Task.all([first, second])` over a cancelled task (its own question). Task: cancelled-fresh-tasks (implemented, below).

## A fresh task, from the analysis (cancelled-fresh-tasks, 2026-12-10)

Implements the decision above and supersedes the unknown-place part of "A `cancel()` through a place reaches the task read from it" (`may_be_cancelled` is deleted). `fresh_task` (`check/tasks.rs`) is the positive proof: a `start`; a `let` local of the function itself (not of the code around it, `is_outer_value`: that flow's cancels are not this one's) not noted cancelled in the flow, by its value; a `do` or block value; both branches of an `if`; every `break` value of a loop (`loop_results`); `await` of a call of an `async` function, by the call (the `await` of a non-`async` call gives the value of a task of a task: received); a call of a `Task.` or `WorkerPool` built-in (`await pool.submit(…)` gives a task the pool makes, which fails with its function's errors and `WorkerTimeout` only; a collection's built-ins hand back a task they hold: `pop`, `take`); a direct call (`direct_reference_callee`) of a function whose signature is `fresh` and returns a `Task`. Anything else is received, and `await_task` adds `Cancelled` to its errors (`AwaitInfo::cancelled`, which native already reads). The function's fact is `FnSig::fresh`, now set for a `Task` result too: `task_returned` (the value of the body and every `return`) ands `fresh_task(value)` into `FnCx::ref_fresh`, the field a reference result already uses (a result is a reference or a value, never both; a function without a reference result no longer clears it). The value of the body is walked in a clone of the function's context, so the flag is copied back (`check_function`). `fresh` stays out of a function's values: a union (the join of an `if`'s branches, an array literal's items) holds its function members without it, so a fresh function and another of the same written type make one type (`types/union.rs`; review 1). Not inside another type (`{ make = spawn }` against `{ make = stopped }`): `design/todo.md` §1, a fresh function nested in a value. The cancel site also matches `View::OptionalAccess`, so `current?.cancel()` notes `current`. 115 new `E-ERR-3` over the repository's fixtures: the architect's 83, file by file, 3 on lines already refused with `MEM002` (an outer task awaited), 3 in multi-file cases (a parameter handed back across files), and 26 in four files added since (`await tasks.take(0)`, a popped task: a non-`async` call returning a task was taken as new); each handled with a `catch` that keeps the output, or `try` with `throws Cancelled` where a borrow is checked after the `await` (`await … catch` doesn't end the task's borrows, `design/todo.md` §1).

`fa test --target=native` initializes the module-level values once per test through `initialize_modules` (`Program::init_order`, whose roots include the test files): a test file's own values are among them, so `lower/testing.rs` no longer lowers the test file's statements again. As on Bun, a value nothing reaches is not initialized. A read of the value of an optional union local narrowed to an optional member (`Resource?` of `Thing?`: the `else` arm after `String`) is the conversion of the optional (`convert_optional`: the member unboxed when present, `none` otherwise); moved, its box's block is freed by `free_holder` (a null box when `none`, which `fa.box_block` keeps). Its place: native-optional-union-places, below.

## Optional unions natively: `when` arms, the narrowed place, a mutating `?.` call (native-optional-union-places, 2026-12-09)

`type_test` of an optional union tests the box's member first; "present" answers only a type of the optional's whole representation that is not a union (a member of a union has the union's representation). The place of an optional union narrowed to an optional member (`Resource?` of `Thing?`) is the optional union's own slot (`payload_place`): no place has the member optional's layout, so a parameter passed by pointer gets a view converted from it (`argument_place`), and after a call that changes it, `write_back` stores the changed member back into the box when present (a boxed union; the callee can change the member's fields, never replace it, `EFF006`). The receiver of `local?.method()` passed by pointer is the local's payload place (`receiver_place`, the payload of the local's narrowed type), as `local.method()` is; the call runs only when the local is present. A longer chain (`holder?.item.bump()`) or a target that is not a local still passes a copy (`design/todo.md` §1).

## The name of a `while let` owns a temporary, natively (native-popped-task-await, 2026-12-09)

> **Superseded in part (2026-12-10).** A place is no longer a view: the name holds a copy, or the value at its last read, as `let` does: "The head of a `while let` is a `let`'s value (while-let-place)".

`while let task = tasks.pop()` then `await task` (or `task.cancel()`) crashed natively: the name was stored without owning its value, and the optional stayed a temporary of the round, dropped at its end, so a task moved out by `await` (or marked by `cancel()`) was destroyed a second time. `while_let_loop` (`lower/mod.rs`) now gives the name the value when the head is a temporary (`unregister`, then `own_local`); a moved name is zero and its drop does nothing. A place stays a view, as before: copying it would destroy a resource or a task twice, since the analyzer accepts a unique value taken from a place by `while let` (review 1; `design/todo.md` §1). `take(index)` already bound with `let`, and a `for` over tasks can't move one out (`MEM002`); `shift` and `removeAt` don't exist.

Decided by the lead: a module-level `state` value is a module-level value for "Arguments that alias", and a `derived` value is read through the values it reads. Implementation: one set, `module_values_used`. `module_uses_of` counts a module-level `state` value as it counts a `mutable` one (and a `state` value of another file, from its interface's kind), and a `derived` value it names as a callee: its declaration is walked like a function's body, so what it reads (its `state` values, the `derived` values it reads in turn) joins the set. The set is the fact every consumer already reads (the read aliasing, a function given to a call, the interface's `values_used`), so no second list. A `derived` value given as an argument designates the values of its own set (`check_aliasing`): `walk(kept)` is refused when `walk` changes `names`, which `kept` reads. The set is static: `finish_derived`'s edges are computed after the walk, too late for these checks. A local `derived` value given with the local `state` value it reads is covered since reactive-aliasing-leftovers ("A local `derived` value designates the local `state` values it reads"). The same expansion serves a function given to the call (`argument_places`): `each(kept, () => { names.clear() })` is refused; it applies to a part of a `derived` value (`walk(view.items)`), not to its length. One set means a callee that only reads a `derived` value counts as one that may pass its `state` values to a function given (`EFF001` for a lambda changing its parameter: a false refusal, todo §0 item 9), as for a `mutable` value it names. A `state` value of another file counts from its interface's kind, for a function of that file too (`external_module_values`).

## Reactive values can't be exported through a namespace (reactive-aliasing-leftovers, 2026-12-09)

> **Extended (2026-12-10).** `REA005` refuses a `state` or `derived` value in every namespace, exported or not (`is_exported_scope` is deleted): "Three reactive refusals".

Decided by the lead (the page): a `state` or `derived` value declared in an exported namespace, or in a namespace inside one, is refused with `REA005`, the code of a top-level `export state` (the parser's). The check is the analyzer's, where a namespace's members are checked (`check_namespace_members`): a namespace scope is exported when its chain of namespace scopes reaches the block of the file's `export namespace` (`is_exported_scope`). A namespace that isn't exported keeps them: no other file reaches it. This closes both holes of the entry: another file can't name the value, so it can't change it while a function of its file reads it, and no `derived` value of another file needs a `values_used`.

## A local `derived` value designates the local `state` values it reads (reactive-aliasing-leftovers, 2026-12-09)

The lead's rule: a local `derived` argument (or capture) designates the local `state` values its declaration reads, as a module-level one designates its module values, through the same `argument_places` and `module_values_used`. `module_uses_of` counts a local `state` value as it counts a module-level one, and `module_values_used` keeps a local value only when the scope that declares it encloses the declaration the set is computed for: a capture of a local function or `derived` value. A function's own locals, and those of the functions it reaches (a recursion: they make new ones), are not in its set, so a top-level function's set, the one its interface publishes, stays module-level only. The price is the module-level one: a local function that only reads a local `state` value counts as one that may pass it to a function given (`EFF001`-class false refusals, todo §0 item 9); the gain, a local function passing a captured `state` value to a function given that changes it is checked (`REF001`). So `walk(short, values)`, `each(short, () => { values.clear() })` and a local function reading `short` given a function that clears `values` are `REF013`. A `when … as` binding of a part of a `derived` value is not covered: a `derived` read is not a place, so the binding carries no root to expand (`design/todo.md` §2).

`type_test` of an optional union tests the box's member first; "present" answers only a type of the optional's whole representation that is not a union (a member of a union has the union's representation). The place of an optional union narrowed to an optional member (`Resource?` of `Thing?`) is the optional union's own slot (`payload_place`): no place has the member optional's layout, so a parameter passed by pointer gets a view converted from it (`argument_place`), and after a call that changes it, `write_back` stores the changed member back into the box when present (a boxed union; the callee can change the member's fields, never replace it, `EFF006`). The receiver of `local?.method()` passed by pointer is the local's payload place (`receiver_place`, the payload of the local's narrowed type), as `local.method()` is; the call runs only when the local is present. A longer chain or another target: native-optional-union-arguments, below.

## A narrowed argument given as its union, a mutating call through an optional chain (native-optional-union-arguments, 2026-12-09)

A local narrowed to a member (or to an optional member), given to a parameter that has its slot's own representation (`Thing?` narrowed to `Resource`, given to `look(thing: Thing?)`), is read as the slot's value (`name` skips the narrowing for the node `call_function` names in `argument_repr`): reading it as the member and converting it back built a box the call dropped with the borrowed member in it. Every early return of `name` keeps its path (a derived value, a moved read, an alias read through `optional_element`); a narrowed `use` alias of the parameter's representation is read as its place's value too. Not covered: a member that is not a narrowed local of the parameter's representation (an object or an optional object given to `Thing?`) and a callee called as a function value still box and drop it (`design/todo.md` §1). The receiver passed by pointer of `target?.a?.method()`, `target.a?.method()` and `items[index]?.method()` is the place of each present payload and member (`receiver_place`), as `target.a.method()` is: the target is evaluated again in the present branch, so only a pure one (`pure`, `lower/edits.rs`, which now also counts a value of another file, an indexing of pure operands and a `try` of a pure node: `(try items[index])?.bump()`); another target (`(try items[next()])?.bump()`) still passes a copy (`design/todo.md` §1). `target?.a.method()` with `a` not optional stays refused natively (E5 of `design/todo.md` §0).

## A started task's own view of a converted place (native-started-view, 2026-12-09)

- **A started task lent a view copies the parameters it reads before its first turn** (`initial_suspend`, `lower/tasks.rs`): a started call lends a parameter passed by pointer its argument's place, but a place of another representation (a `String` given to `String?`, a record given to its optional) is lent as a view converted into one slot of the starter's frame per call site (`argument_place`): the tasks a loop starts read the last view, and a task handed back to the starter's caller reads a freed frame. `argument_place` records the started call that made a view (`Tasks::views`), whose mode then carries `MODE_VIEWS` (16, beside reactive-wait-flush's `MODE_TASK`, 8; `started_mode`; a detached, immediate or eager start leaves its entry, so a later call of another file with the same node number may copy without a view: more copying, never less); under it the task snapshots each parameter it only reads into its frame, the detached task's snapshot (`detached_parameter`) without the ownership (`given_parameter` stays `MODE_OWNS`): a bit copy, nothing dropped. It is the place's value: the analyzer refuses a change of a place a running task reads (`REF013`), and the storage the bits point to belongs to the place's owner, which outlives the task. Direct calls and calls through a value of the function's own type alike (both enter the instance's `initial_suspend`; an adapter copies the same way before its own first turn: native-started-views-leftovers). A started call without a view copies nothing: its parameters stay the starter's places, which a block or local function the task hands back may still read (the review's `block-escaping.fa`); nor does a function whose result or parameters may carry a task (`may_carry_task` of the signature, a type parameter read as the type its instance binds: native-started-views-leftovers): a block or a task it hands back may read its parameters after it ended (the review's `block-escaping-view.fa`, a fixture of `packages/codegen-llvm/tests/programs/`), so they stay the starter's places, as on the base (the analyzer refuses any other way out, a module-level holder: `CONC018`). Not copied either: a parameter the function changes (its type's effects, and a lambda's inferred ones: native-started-views-leftovers) and a reference parameter (`param.reference`: the reference it may give back designates the starter's place).

## Every started task reads its own copy of what it is lent and only reads (native-started-views-leftovers, 2026-12-10)

The leftovers of native-started-view, one mechanism (the bit copy of `initial_suspend`, `snapshot_parameter`), extended; each piece lands alone.

- **An adapter's task** (`lower_next_adapter`) copies each parameter passed by pointer that the type it is given as only reads (not in its `mutates`/`invalidates`, not a reference) when its started call lent a view (`MODE_VIEWS`), then waits for its first turn: the wait moved from `begin_adapter_task` to after the parameters are read, so its arguments are loaded before the first turn (equal to the place's value: `REF013`); a union parameter given by value gets its own box when started (`own_block`, as `initial_suspend`).
- **A lambda's task** copies like a function's: the analysis records the effects a lambda without written effects infers (`Analysis::lambda_effects`, with those its expected type declares; its type carries none, `check/functions.rs`), and the parameters they change are left out (`reads_only`, shared with `start do`).
- **An optional union parameter**'s box is copied for a started task like a union's (`fa.box_block` keeps a null box).
- **A generic instance** asks `may_carry_task` of the types its type parameters are bound to (`type_bindings`), not of the signature as written: an instance over numbers copies; a type parameter can't take a task built in the body (the analyzer refuses every way found: `CONC018`), so the rule stays sound.
- **A `start do` block** (not detached) copies, before its first turn, the bits of each captured parameter its function only reads (`only_read_parameter`: borrowed or given by value, not changed, not owned, not a reference) into its own frame: that parameter's place may be a view lent per call site, or a value in the frame of a function that hands the block back (`Integer`, a function value: freed storage at native -O0 on the base). A bit copy, nothing dropped: the storage it points to belongs to the place's owner, which the analyzer keeps alive as long as the task; but a union's box or a variadic array may be the starter's statement's (`lend_box`), so the block gets its own copy of that block, freed when it ends (`own_block`, `holds_block`: the copy of `initial_suspend`, one helper).
- Left open (`design/todo.md` §1): a function converted to an adapter for a started call is a temporary the analyzer doesn't see, freed before the task's first turn (no view involved).

## The owner's answers of 2026-12-10 (reactivity Q2, Q3; `state` in namespaces; `Cancelled`)

Decided by the owner, 2026-12-10, on the questions of wave K (`design/todo.md` §0).

- **Q2: a `derived` value over a `mutable` local that can't be copied is refused** ("ça peut créer trop de confusion"): a reassignment of the local is not a reactive change, so the cached value would stay stale against "always up to date"; the local is made `let` or `state`. This is the architect's option (1) of "The reactivity gaps" (`REA002`, the code the page uses for the same refusal of a module-level `mutable`): entry 5 of the reactivity gaps needs no engine work.
- **Q3: a `watch` reading a reference to an element made outside it is refused**, like `REF023` at module level, with the message "read `values[0]` in the block" (the architect's option (2)); today the block silently copies the value and never runs again.
- **`state` and `derived` values are refused in every namespace**, exported or not (simpler; a `state` in a namespace that isn't exported doesn't load on the JavaScript targets today): extends `REA005` of reactive-aliasing-leftovers.
- **An `await` may throw `Cancelled` unless its task is proven fresh**: confirms the architect's decision "`Cancelled` from outside the function's flow" (task cancelled-fresh-tasks).
- Still open with the owner: Q1 (per statement or per wait/end; the owner leans to batching like Svelte and Vue and asked an architect), P (an explanation and an architect's view asked), G4 (the disk: an explanation asked).
- **Working rules from the same message**: at most four agents at once (nine used too much processor time); no fast mode; the next decisions go to a Fable 5.2 architect.

## `watch` blocks run per turn, like Svelte and Vue (Q1; architect, wave L, 2026-12-10)

Decided by Fable (`/home/castor/fa-lead/reports/architect-watch-batching.md`; probes in `fa-lead/reports/repros/architect-watch-batching/`), as the owner leaned ("je ferais comme Svelte et Vue, ce n'est pas pour rien qu'ils font ça"). **Changing a `state` value makes the `watch` blocks that read it pending; they run when the running code gives the thread back: before it waits at an `await`, and when it ends (the program, a task, a test, an event handler). A statement end is not a flush point, in the engines and in the compiler. The declaration of a block runs that block once, at once (its effects are the declaring code's: "A function has the effects of the `watch` blocks it declares", below; this entry first said the function already carried them, which the code did not). A `derived` value stays up to date at once.** Why: a block never sees a half-made change (`d_helper.fa` printed a rectangle the program never meant), one run per burst of writes, and blocks run at safe points, so the `await` keyword is the only flush point the compiler needs (it already forgets facts there): the false refusals of statement-end and call flush points go. To see a block's work mid-run: `await Task.yield()`. Rejected: a microtask after each write (the awaited-call flush that made the engines disagree in wave K), a run at each write. Deleted: `flush_after`, the depth counter (F2/F3 cancelled), and in the compiler the statement-end and call flush points (`watch_declarers`, `flush_at_call`, `watch_in_function`). Tasks: T1 (engines and page, watch-batching-engines), T2 (compiler, after T1). Q1b, a synchronous `flush()`: not now (the architect's recommendation; for the owner).

## P: a module-level value that can change can't be lent to code that waits (architect, wave L, 2026-12-10)

Decided by Fable (`/home/castor/fa-lead/reports/architect-lender-parameters.md`, written for the owner, who asked for an explanation; probes in `fa-lead/reports/repros/architect-lender-parameters/`). A function receives the caller's value itself, not a copy; a module-level `mutable` or `state` value can be changed by any task while the function waits, and **`main` accepts such programs today** (a loop or a reference over the parameter across an `await`: Bun stops early, native reads cleared items); the forget at each `await` hid only one shape. **Rule: a place bound to a parameter of an awaited `async` call or of a kept task is refused at the lending call (`REF013`) when it is below a module-level `mutable` or `state` value (this file or another); the forget of parameters at an `await` is deleted.** Not a lending: a value given by copy (a number, `copy`, a detached `start`, a worker's call, a shared handle: `Mutex`, `Channel`, `AtomicInteger`, `AtomicBoolean`), and the top level lending a value only it names. Measured over `packages/`: 1 accepted statement newly refused (a name collision). Cost: inside a function, `await save(items)` / `await cache.reload()` on a module-level value is refused; the ways out: a local, a `Mutex`, a copy, or naming the value in the function. Task: lender-module-values, on the parked branch `fix/lender-watch-rule` rebased on `main` (after cancelled-fresh-tasks, which works in `check/tasks.rs`).

## `watch` blocks run per turn in the engines (watch-batching-engines, wave L, 2026-12-10)

T1 of "`watch` blocks run per turn, like Svelte and Vue". **Deleted**: `Analysis::flush_after`, its producer (`entry_function` and `outer_statement` of `check/reactivity.rs`, and the `writes_reactive`/`creates_watch` flags of its `Effects`, read by nothing else: the code outside of the functions is visited in place), the JavaScript `flushes_after`/`flush` (the `faFlush();` after a statement, and the `try … finally { faFlush(); }` around a returned last statement), the native `flush_after` (in blocks and top-level statements). **Added**: the entry code flushes when it ends, by returning or by an error, a stop excepted, as a task does. Native: `flush_watches` (`fa_reactive_flush` when a file of the program declares a `watch` block) at the three places that release the reactive state (the end of `main`, of a unit's entry, of a test), so the pending blocks run before their observers are released, and before `fa_uncaught` (an error that escapes the entry code or a test), after it destroys the blocks of the scopes the error leaves (their `Cleanup::Dispose` entries; at the release they are already gone), as JavaScript's `finally` does (review 1). A `watch` with no block, function or test between it and the top level gets no `Cleanup::Dispose` (`is_module_statement` walks up to the root), held by a value or not, as on JavaScript: it lives as long as the program on both exit paths, and `release_reactivity` no longer removes entries (review 2). JavaScript: `faRun` flushes after `main` returns or throws a Fa error; an asynchronous program's root task already flushes in `faRunTask`. `faRun` now depends on `faReactive` (one small object in every program run by `faRun`, as `faRunTask` already brings it to every asynchronous program) rather than the generator passing `faFlush` to it. The `watch` blocks of the scope that ends are destroyed first (as at a task's end), so the end flush runs only the blocks that outlive it: the module-level ones, and on JavaScript those a module-level value holds (natively a block is destroyed with the scope that declared it, held or not: `design/todo.md`, the held-block lifetime). Fixtures that checked which write runs which block wait after each step (`await Task.yield()`); where a reference into a pool or below a `state` value can't live across the wait, a step finds its elements in a function (`adv-8.10-22`, `adv-8.10-24`) or the reference is declared again (`field-references`); the fixtures about the flush points themselves (`async-reactive-*`, `reference-flush-watch-valid`, `observer-facts-nested`, whose function can't wait: a loop of an async instance may suspend) print per turn. F2/F3 (the depth of the running task) are cancelled: no statement end flushes, so `reports/repros/reactive-observer-facts/parameter-in-task.fa` stays right (`first 38`, `done` on Bun and native: the block runs when the task ends).

## Three reactive refusals (reactive-refusals, 2026-12-10)

- **A `derived` value over a unique `mutable` local** (Q2 above): `finish_derived` walks the expression and refuses (`REA002`) a read of a `mutable` local declared outside it, not at the top of the file, whose type is unique (`TypeStore::is_unique`); a module-level one keeps the existing rule (a module-level `mutable` read is impure unless reactive). Every read is refused, a `state` field of it too: a reassignment gives the local a new object whose field has a new source, so the value would stay stale as well. A local declared inside the expression is the value's own. Nothing of the engines is deleted: native's `observer_captures` refers to a unique local for a `watch` block too, which keeps referring to it.
- **A `watch` block reading a reference made outside it** (Q3 above): `watch_reads_outer_reference` (`check/references.rs`) refuses a read, in a `watch` block, of a `use` declared outside the block that something can invalidate (`module_reference_invalidatable`, the predicate of the module-level rule, so a reference into a `let` value stays accepted), with `REF023` and the message of the module-level rule ("Get it inside the block instead: `use head = names[0]`"). A `mutable use` is already `REF011` when captured. A pool element is refused too: the lead's earlier exception (a block refers to a pool element and tracks its relation sides) was withdrawn after review 1, whose `reports/repros/reactive-refusals/review-1/q3-pool-deleted.fa` reads an element deleted before the block runs again (Bun prints the deleted element, native the element added in its slot). `packages/cli/tests/packages/reactiveRelations` now finds its elements with a `for` over `town.people` in each block, with the same output on Bun and native. A `derived` value reading such a reference is left as it is (not decided by the owner; `design/todo.md`).
- **`state` and `derived` values in every namespace** (above): `REA005` no longer asks whether the namespace is exported (`is_exported_scope`, which only it used, is deleted); its message says "in a namespace", and to read the value in a function of the namespace. `export-namespace-state-errors.fa` had an unexported namespace as its accepted part: it is refused now, and its comment says so.

## The lender answers for the `watch` blocks (lender-watch-rule, 2026-12-09)

The third point of "An `await` flush, corrected". `borrow_arguments`, which every kept task goes through (a `start` of a call, a call whose result is a task borrowing its arguments) and which an awaited call of an `async` function (a declaration or a function value, not a primitive) now calls too, lends the places of the arguments that aren't loaded (a receiver: its target; a spread: its source). A place lent is kept (`Tasks::lent`) when a `watch` block may change it (`place_kinds & FLUSHED`, what a flush point forgets), and reported with `REF013` when the file's walk ends if an effect of a `watch` block of the file may overlap it (`may_overlap`, the predicate of a task's `REF013`), or always when it is another file's value (a proxy) or an export of the file that can change (`is_shared_place`), which another file's blocks may change (door (a) of `design/todo.md` §2, "A reference across a flush point, through another file's `watch` blocks"; the diagnostic counts over `packages/` don't change). The callee then keeps its facts about its parameters at an `await`: `forget_reactive_facts` no longer takes `PARAMETER` there. Any `async` callee counts, whether or not it suspends. A detached `start` copies its arguments and lends nothing. The positive twin `flush-point-facts-checked.fa` lent `names` and checked it again after the wait: it is refused now, and reads the module-level value directly instead. Kept apart from the conditional diagnostics, the places lent cost nothing at the end of a flow round (review 1, finding 3).

## A module-level value lent to code that waits (lender-module-values, 2026-12-10)

P of the architect (above), on the lender rule of lender-watch-rule. `lend` keeps a place always (`REF013` when the file's walk ends, whatever the `watch` blocks change) when it is below a module-level `mutable` or `state` value (`is_shared_place`), unless the top level of a program or a test lends it and only the top level names it (`top_level_only`, by `Walker::top_level`, which `loop_back_edge` now uses too and which fills `other_code_names`); `top_level_only` is false for another file's value (a proxy or an alias), which replaces lender-watch-rule's `elsewhere`; the back-edge rule of the top level now forgets the facts of an imported value too (review 1). Not lent, in `borrow_arguments`: a shared handle (`SyncKind::is_handle`: a copy is the same object) beside a loaded value; and a worker's call (`start_task_borrows` drops what its arguments lent: they are copied to the worker's thread). One message for both writers: "`names` may be changed by another task or a `watch` block while the code it is lent to waits: give it a copy". Measured with `fa check` over every `.fa` file of `packages/`, against the `integrate/w` binary: only `flush-point-facts.fa` (its accepted twin lent a module-level `state`: now a local `state`), `flush-point-facts-checked.fa` (the branch's) and `task-borrows-escape.fa` (`scores` named by a parameter of the file: renamed `totals`) differ.

## A loop over a module-level value doesn't wait (module-loop-wait, 2026-12-10)

Follow-up 1 of the architect's lender-module-values: the iteration rule (`REF012`) across a wait. At an `await` (`forget_module_facts`, `check/tasks.rs`), a loop of the current function still iterating a place below a module-level `mutable` or `state` value (`is_shared_place`) is refused at the `await`, unless the top level of a program or a test waits and only the top level names the value (`top_level_only`), as for lending; the lender rule's other exception, a shared handle, can't occur (no loop iterates a `Mutex`, a `Channel` or an atomic). Only an `await`, as the task states (a `while let` reads its head again each turn, so it isn't concerned); a loop's back-edge in async code may let other tasks run too (`concurrency.md`, "Tasks take turns"): the same hole without an `await`, left to the orchestrator (`design/todo.md`). **A loop over a copy (`for name in copy names`) iterates the copy** (`check_for`): `copy` kept its operand as the origin, so the iteration rule refused `names.push(name)` in such a loop, on the base too, and the copy the message proposes would have been refused. Measured with `fa check` over every tracked `.fa` file, against the base binary: three new `REF012`, all in repros already refused (`named-loop.fa`, now `-- refused: REF012`; `task-borrows-kept/twice.fa`, a loop over a module array of tasks awaiting each; `task-borrows-kept/review-1/f1-top-level-parameters.fa`, a false refusal of `other_code_names` by text, recorded in its `design/todo.md` entry); nothing else differs.

## A call's changed places are reachable only through the parameter (architect, wave L, 2026-12-10; decided by Fable)

Natively, a place that isn't laid out as its `mutates` parameter expects (a wider object: a view; the items of a variadic parameter) is copied in and written back after the call; code the call runs that reads the caller's value by its own name (a nested function capturing the local given, a function given to the call) sees the old value or freed memory, while JavaScript, passing the object itself, sees the new one. **The rule, the same on every engine: while a call changes a place through an argument, the code the call runs (the callee and every function given to it) must not use that place by another name** (`REF013`, as `numbers.push(numbers[0])` already is). What a function uses from outside itself is one set, `module_values_used` extended from module-level values and local `state` values to every captured local that can designate changed storage; closure escape (2026-12-02) makes the set complete for locals. The fix in user code is one line: copy what the function needs first with `let`, or let the callee pass the value to the function. It reverses one recorded choice of task 41 (a function given to a call may read the other argument: `function-argument-changes-other.fa` line 10), which was the hole; the specification already said "inside the callee, two parameters are distinct roots" (`reference-checking.md`, "Arguments that alias"). Rejected: the engines stop copying (four mechanisms, none for variadic items), and the rule only where a copy is made (the engine's layout facts in the analyzer, not modular). Measured on a prototype (+22 −1): over the 2,817 Fa files, 4 more `REF013` in 3 files, none in the benchmarks. Tasks: exclusive-call-functions (the set and the check for functions given), exclusive-unknown-functions (a stored function reading a module-level value the call changes; measure first), then the variadic write-back (`fix/variadic-items-only`) lands after the first. Report `fa-lead/reports/architect-written-back-copies.md`, probes `fa-lead/reports/repros/architect-written-back-copies/`.

## A function given uses nothing the call changes through an argument (exclusive-call-functions, wave L, 2026-12-10)

The rule of the entry above, implemented in `check/effects.rs`. **The set**: `module_uses_of` counts every local that can designate changed storage (`mutable`, `state`, `use`, `mutable use`, a parameter, `self`, a loop item, a pattern binding), and `module_values_used` keeps the captured ones. **The check**: `check_aliasing` compares, for each function given (a literal, a function of this file named, one of another file through its interface), its set with the places the call changes through its arguments (`read_aliasing`, deferred as `ModuleValuesSite::Read` when the set is not final; the deferred checks are now keyed by function too, so two functions of one call are both checked). Implementation choices: **the receiver counts as an argument** (`numbers.sortInPlace((a, b) => … numbers.length)`, `item.bumpWith(() => … item.count)` with `item` a columnar loop item are refused), but a method's change of a module-level value carries its receiver as origin too, so a change from the receiver counts only when it may overlap the receiver's own places (`counter.addWith(() => … total.count)`, `addWith` declaring `mutates total`, stays accepted; review 1). **A change of a module-level value by its own name is not compared** with what the function given uses: `apply(() => user.name)`, `apply` declaring `mutates user`, stays accepted (no copy can be made; with every change compared it was refused), and with it the false refusal of a field alias read by a callback (`design/reviews/repros/module-references/f11-field-alias-callback.fa`, a §2 entry) closes; a module-level reference the callee may invalidate stays refused by `REF002`/`REF023`. **A `derived` argument of a primitive type designates nothing** (`numbers.push(next)`, `reactivity.fa`), as the page says of a value with nothing below it. The scan of the references a function given reads is deleted (the references are in the set); its message is replaced by the rule's ("… and the function given to it uses `ana` too: …"). The larger set also closes "a borrowed lambda's effects don't reach a module-level `use` its callee passes, nor a local its local callee captures" (§2; `function-given-changes-what-callee-passes.fa`).

## `watch` blocks run per turn in the compiler (watch-batching-compiler, wave L, 2026-12-10)

T2 of "`watch` blocks run per turn, like Svelte and Vue". **A function has the effects of the `watch` blocks it declares (decided by Fable, 2026-12-10; `/home/castor/fa-lead/reports/architect-watch-declarer-effects.md`).** Declaring a block runs it once, at once, and nothing else (both engines), so it is a call of its body: its effects are effects of the declaring code, under the existing rule ("Who declares effects": a `function` with a block body writes `mutates` for the module-level values its blocks change, a one-expression function, a lambda, a test and the top level infer). It is the end of an exception, not a new rule: the block's writes were dropped from its function, and the call flush points patched one consequence of that with false refusals while accepting programs that crash (`flush-watch-leftovers/review-1/p01`, `p03`). **Deleted**: the statement-end flush point (`after_statement`, `Walker::outer_statement`, `reactive_written`), `flush_at_call`, `flush_point`, `Walker::watch_declarers`, `FileScan::watch_in_function` and its scan, the declarer mark at a lambda's creation. **Added**: at a declaration the block's `cx.effects` are recorded as a call's (`record`, `call: true`), in `check/reactivity.rs`; `EFF001` and `REF012` at a declaration say "this `watch` block" (`Walker::call_word`). A `derived` value that declares a block, directly or through a call, is impure (`REA002`): it is computed where it is read, so the block would run there (review 1). The compiler forgets the facts of reactive and module-level places only at an `await`. A function type can't declare a change of a module-level value (`AN001`), so a declarer whose block changes one is not given as a function value (`E-TYPE-1`): the fixtures of the call flush points keep their negatives that way, the others through the effect (`REF001`, `REF013`, `E-ERR-3`, `REF012`). Two fixtures whose subject was the declaration as a flush point became positives (`observer-facts-declared-watch`, the block declared in a loop of `iteration-flush-watch`).

## A changed argument through an async function value (native-state-through-value, 2026-12-10)

The cause of "Natively, a `state` value given to a `mutates` parameter of an async function called through a function value crashes": not the D24 sources, nor `state` (a local `mutable` crashed the same way). A function value passes the value of a parameter its function changes when its representation isn't borrowed (an array: a pointer), and the function's synchronous thunk gives the target the place it expects in a slot of its own (`thunk_of`); the async thunk (`async_value_entry`) passed the value itself where the async instance reads a place, so the task read the array's header as the place. **Fix**: both thunks build their arguments with `thunk_arguments` (the slot for `thunk_slot`, a changed parameter that `signature_borrows` doesn't borrow); the async thunk's slot dies with its call while the task lives on, so the thunk sets `MODE_VIEWS` (a started task lent a temporary place, from native-started-views-leftovers) and `initial_suspend` copies such a parameter's value (the handle: the changes reach the caller's object, as through the synchronous thunk) into the frame before the first suspend (`snapshot_parameter`, not owned). A direct call never sets the bit for those parameters, so it keeps the caller's place; its async instance gains only the branch. Fixture `async-value-mutates-argument.fa` (awaited, started, a local `state`, a lambda; a wait between two changes).

## A detached block's local functions read its copies (js-start-captures, 2026-12-10)

A detached `start do` block copies at the `start` what it captures, the captures of the local functions it calls included (the analysis's `StartInfo::copies`). Natively those functions read the copies because the task's frame lends them; in JavaScript a local function is a closure over the enclosing variables, so it read the live ones (Bun `t5`, native `t1`). The generator now declares again, at the top of the task's body, every local function declared outside the block that the block calls, directly or through one another, that doesn't escape and captures one of the copies (`Analysis::functions_reading`, called by `generate/tasks.rs`; none declared inside the block, nor, when the name that reaches it is outside the block, inside a function found, which isn't visible from there; the function around the block too, once: "A detached block calling the function around it" below): the declaration shadows the outer one while the copies' aliases are in force, so it reads the copies. A function that escapes is left alone: it copied its captures where it was declared, on every engine. Nothing else of the generated JavaScript changes (the goldens are unchanged). A started local function copies where it is declared (decided by Fable, below).

- **The analysis names the functions (start-reached-functions, 2026-12-10).** The walk moved from the generator, where it read the raw tree (the first engine walk since the boundary of `design/resolved-forms.md` §5.1), to a query of the analysis, `Analysis::functions_reading(tree, root, copied)` (`analysis.rs`, beside `generic_application_site`, which takes the tree too), unchanged; the generator calls it at its two call sites. A query and not a record filled at the end of the file (`StartInfo`, or a map per root, the first version): only a copy's generator needs the list, and only the generator knows an escaping function's copies (`copy_captures`: the captures that may change); computed for every check with the captures instead, it made `fa check` of a chain of 1 000 local functions called by 1 000 escaping lambdas 5 times slower (review 1). The JavaScript is unchanged (the goldens, and the `fa build --target=bun` output of the 1 279 program fixtures and single-file analyzer cases that build, byte-identical to the base).

## An escaping function's copies reach the local functions it calls (js-escaping-copies, 2026-12-10)

- **The other copy point.** An escaping function (a lambda, or a local function stored or started) copies where it is created the captures that may change (`copy_captures`), its captures through the local functions it calls included; natively its frame lends those copies to the functions it calls, while in JavaScript they were closures over the live variables (`show v40 10` on Bun, `show v10 10` natively). `function_parts` now declares again, at the top of an escaping function's body, the local functions `functions_reading` gives for its body and its copies (the captures `copy_captures` aliased): the walk of a detached block's path (js-start-captures), shared, not a second one. They are declared before the parameters are, so a default argument that needs one is evaluated in the body after them (a JavaScript default can't see the body's declarations). The walk doesn't descend into an escaping function nested in what it walks: that one copies for itself where it is created and declares again what it calls (descending made the output exponential in the nesting of escaping functions, review 1). So an escaping function and every local function it calls read the copies taken where it was created, on every engine; nothing else of the generated JavaScript changes (the goldens are unchanged).
- **A variant's integer bindings hold after a local function declared in it.** `function_declaration` cleared the bindings of the integer variant being generated (`numeric_bindings`) after a local function, so the rest of the variant computed as a `Float` (no overflow check on JavaScript: `numeric-union-nested-function.fa`); it now restores them. Pre-existing for an ordinary nested declaration; the redeclarations made it reachable from any escaping function of a variant.
- **A detached block calling the function around it** is declared again too, once (js-recursive-starter, "A detached block calling the function around it" below): an escaping function reaching the function around it alike (`lambda-value`).

## A started local function copies where it is declared (architect, wave L, 2026-12-10; decided by Fable)

What outlives its creation owns copies taken where it is written: a lambda at its expression, a local function at its declaration, a detached `start do` block at its `start`; a detached `start` of a function takes its arguments at the `start` and the closure as it is. So `start show()` after writes of 20 and 30 to a `mutable` local `show` captured prints `10 10` on every engine, as `launch(show)` does when `launch` starts its parameter: one capture time per function. It is the rule decided twice already (task 45, "what outlives its creation holds a copy taken at its creation"; CE1b, "a copying local function takes its copies where it is declared"); the implementation note of `concurrency.md` described LLVM before CE1b. Copying at the `start` instead would change the three engines and add a third kind of function beside "escapes" and "doesn't", while `launch(show)` couldn't follow. No code changes: `concurrency.md`, `reference-checking.md` and `defining-functions.md` (a function escapes when it is started as a detached task; a kept task borrows) now say it. Report `fa-lead/reports/architect-started-function-captures.md`, programs `fa-lead/reports/repros/architect-started-function-captures/`.

## A function's inferred effects reach its callers in a recursion cycle (cycle-effects, 2026-12-10)

- **Walked again, not an obligation.** A function whose effects are inferred (no `mutates`/`invalidates` written, no annotation) has no effects in its type while its body is walked, so a function of its cycle walked from it (`even` walks `odd`, which calls `even` back) applied none at that call: no `EFF001` in `odd`, a stale `EFF011`, a pending task's `REF013` missed, and `odd`'s published effects partial, depending on which function the walk reached first. The rule of module-values-final (an obligation checked when the file's walk ends) can't serve here: the callee's effects flow into the caller's own inferred effects, its type and the flow facts at the call (a task's pending writes), which only a walk produces. So the existing mechanism of `check_named_function`, which walks a recursive local function again once its captured effects are known, also walks a function again when the effects applied at its calls during its walk (`Walker::cycle_effects`) are not those it ends with; its type in the walk carries those of its previous walk (`known_effects`), and the functions walked from it are walked again with it (at most three walks, as before).
- **What a call reads.** The type of a name is memoized from the first walk, so `apply_call_effects` reads a declared function's current type (its symbol's), and walks it first when it is set to be walked again (`Pending`).
- **`EFF011` inside a cycle.** A call into another function still walked in the walk's cycle marks the caller's effects as not all known (`FnCx::uncovered`): its walk may be done before the callee's effects are, and is done again if they grow. A call into a function the cycle walked earlier, finished with partial effects, still gets a false `EFF011` in some orders (`design/todo.md`; never an unsound acceptance).
- **One walk of the cycle, from its lowest function.** A function walked inside the cycle of a function walked below it (one with a call recorded in `cycle_effects`) does not walk itself again when stale: it marks the lowest one (`None`), which walks the whole cycle again. Otherwise each level loops on its own and a cycle whose functions call back each other costs k² to k³ walks (review 1: `gen2.py 160 all`, 102.8 s; now 1.5 s, the base 0.8 s). Every function keeps at most three walks: an effect that needs more (a chain of back edges, rotated parameters, a growing path) is left open in `design/todo.md`, since any bound above a constant is exponential on a cycle that branches over a growing path (review 5).
- **A diagnostic once.** A function walked from another one keeps its own diagnostics, and is walked again with the cycle: the sorted output of a file drops a diagnostic identical to the previous one (code, location, message).
- **Left open** (`design/todo.md`): parameter effects that move to another parameter at each call along a cycle need one walk per position, more than three.

## The tasks dropped by a removal or started after a cancel, on JavaScript (js-task-drops, 2026-12-10)

- **The scope end's drop, at the removal.** `clear()` and `delete(index)` of an array whose items hold a resource or a task drop each item they remove, as `deleteWhere` already did and as the end of a scope does: its `destroy` (`drop_function`), or else the cancel of the tasks it holds (`faDropTasks`), chosen once by `removed_entry_drop`. The helpers of the inline arrays (`faInlineClear`, `faInlineDelete`) did it for an inline array of resources only: they became `faArrayClear` and the optional `drop` of `faArrayDelete`, for every array. So `workers.clear()` cancels the tasks it drops on Bun, Node and the web as natively, and `holders.clear()` destroys its items (`reports/repros/reactive-await-flush/review-1/clear-destroys.foreign.fa`): the same path closes both. Maps are left (`design/todo.md`).
- **A task started by a task already cancelled.** `faCancel` ends a task at once (`faEnd` cancels the tasks it owns then), but the task runs on to its next wait, and may start tasks meanwhile. Natively it is destroyed at that wait, which comes before the first turn of what it started, and its frame cancels them: they never run. On JavaScript `start` runs a task in a microtask, so `faRunTask` cancels at its first turn a task whose owner (`parent`: the task that started it, or the join that combined it) is cancelled, and `faCombine` cancels a join made by a cancelled task (and through it the tasks it combines: review 1); one test each, no new state. A detached task has no owner and runs, as natively. A task the cancelled task moved elsewhere (pushed into a module-level array) is cancelled too, as when its starter ends normally: the runtime's ownership ignores moves (`design/todo.md`).

## A local function given as a value goes through its thunk (native-function-value-crashes, 2026-12-10)

A local function using locals around it, given as a function value, has the same entry as a declaration: its thunk (`thunk_of`, and the async thunk of `async_value_entry`), which gives it its environment first and then the arguments as `thunk_arguments` makes them (a changed array in a slot of its own, the default flags). Its own entry types a changed parameter as a place, which the indirect convention gives by value: the crash of the entry recorded in `design/todo.md`. One convention for every function value, at the cost of a call the optimizer inlines (the IR oracle's benchmarks have none: byte-identical).

## A function value converted for a started call is the task's copy (native-function-value-crashes, 2026-12-10)

A function value converted for a parameter of a started (not detached) call, an adapter or a local function's fresh closure, is a temporary of the starter's statement the analyzer doesn't see (it sees a function's name, so `CONC018` doesn't apply). The starter sets `MODE_VIEWS` on that call, as `argument_place` does for a converted view, and the task's `initial_suspend` replaces such a parameter by its own copy before the first suspend, dropped when the task ends (`started_copy`, under the mode bit it is given; `lend_converted` sets it, for a direct call and a call through a function value). A constant adapter for a function without environment was the other direction: it would fix declarations only, not a local function's closure.


## A function read from storage is unknown code in the existing set (architect, wave L, 2026-12-10; decided by Fable)

Task 2 of "A call's changed places are reachable only through the parameter" was blocked at its measurement: a flag "runs unknown code" carried beside the set refused 24 files for about +95 lines, and with two refinements 4 files for +110, with holes left (a forwarded parameter function, a built-in running a stored callback, a place reached through a local reference). **No flag: what a function value may use is the set of what the expression it comes from names** (`module_values_used`, for any expression): a declared function and a function literal stand for what their body names, a `let` or `derived` value for what its initializer names; **any other value whose type holds a function (a `mutable` or `state` value, a parameter, a loop item, a pattern binding, a value of another file) is unknown code: it overlaps every place not proved local** (a local value owning its storage, a temporary, or a parameter, discharged at the caller). The call's check is the existing `read_aliasing`, on the callee expression and on every argument whose type holds a function, counted only when the callee declares a parameter whose type holds a function (before instantiation), so `handlers.push(kept)` runs nothing. Two tasks: function-values-by-set (a `let` walked like `derived`, value callees and function arguments checked by node, `check_external_read_aliasing` deleted; at most +10 lines), then unknown-code-is-everything (the type test in `read_aliasing`; at most +30 lines, measure first, stop above ten files). Report `fa-lead/reports/architect-unknown-functions.md`, probes `fa-lead/reports/repros/architect-unknown-functions/probes/`, the engineer's measurement `fa-lead/reports/exclusive-unknown-functions.md`.

## A started call's arguments, natively (native-started-arguments, 2026-12-10)

- **A detached call takes every argument passed by pointer**, a value it changes too (an array, a map: a handle the borrowed aggregates' rule left out): copied, or moved at its last use, into a slot (`given_place`), which `initial_suspend` moves into the task's frame before its first suspend, owned (`given_parameter`). The thunk's slot of a changed value (`thunk_slot`) goes through the same branch, copied under `MODE_VIEWS` and not owned, as before. `calls.rs` reads `detached` where it read `taken_value`.
- **A detached start through a function value is not fixed here**: it runs at once (the synchronous entry, as a blocking call), so it changes the starter's array and prints before the starter's next line. A lazy detached start through a value would take its arguments and its function value's environment: another mechanism, recorded in `design/todo.md`.
- **An optional function value converted for a started call** (an adapter, a local function's closure, then its optional) is a temporary of the statement passed by pointer: `argument_place` calls `lend_converted` (which accepts `Optional(Function)`), and `initial_suspend` gives the snapshot of such a parameter the task only reads its own copy (`started_copy(snapshot, MODE_VIEWS)`), dropped when the task ends. Only an optional function value: another view is its place's bits, whose owner outlives the task (`REF013`), so a deep copy would only cost.

## A wider object given through a function value, natively (native-value-call-view, 2026-12-10)

- **A call through a function value lends a changed parameter as a direct call does**: `argument_place` with the parameter's representation, so a wider object (`Named` to `item: Lists`, `mutates item`) gets a view of its fields, written back after the call (`WriteBack::Fields`); the call passed the wider object's own place, whose layout the function read as a `Lists`. The view is written back right after the call instruction, before its error is raised (`call_closure_lending`, and each call of `async_value_call`), as the direct call writes back before `call_result`.
- **An adapter is not changed here**: a declared function converted to a function type with a wider parameter (`(item: Named) => Void mutates item` given `change`) gives its own place where the target reads a `Lists` view; recorded in `design/todo.md` §1.

## A map's removals, a discarded temporary and a replaced value drop what they let go, on JavaScript (js-task-drops-leftovers, 2026-12-10)

One choice for every place an owner lets a value go: `owned_drop` (`generate/resources.rs`) gives the type's drop function (its `destroy`), or else `faDropTasks` when it holds a task, as the end of a scope does. Its users:

- **A map's `clear()` and `delete(key)`** (`removed_entry_drop`): `clear()` is `faDeleteWhere` of every entry; `delete(key)` is `faMapDelete`, which drops the value it removes and returns whether the key was there (`Map#delete` is a `Boolean`: dropping what `faMapTake` returns lost it).
- **A discarded value** (`finish`, `Dest::Discard`): dropped with `owned_drop` when its statement owns it: a temporary by the analyzer's `is_temporary` (`lower/copies.rs`: a removal such as `pop` or `take`, a call of the program's functions not returning a reference, a literal, an awaited value and a channel's `tryReceive()` since is-temporary-await, which states the exception). Before, a syntactic test took every call for one. So a discarded `pop()`, `take(index)`, `take(key)`, `receive()`, an awaited task or a call returning a task cancels it as natively; a `start` statement is not a temporary (it is detached); and a discarded read (`holders.get(0)`, `find`, `getOrInsert`, a function returning a reference) no longer destroys or cancels the item it reads, which it did on Bun for a resource (pre-existing: `destroy first` three times).
- **A replaced value** (`drop_replaced`, and the write at a normalized index): `workers[index] = start …`, `workers = […]`, `slot = start …`, `holder.task = start …` cancel the task they replace. A whole local whose value moved can't be assigned again (`MEM002`), so a local needs no drop flag for its tasks; a task field moved out of its local leaves `undefined` in its object, as a resource field does (`field_moved_out`), so the replaced object no longer holds it.

## Function values checked by their set (function-values-by-set, wave L, 2026-12-10)

Task 1 of the entry above, in `check/effects.rs`. A `let` of this file whose type is a function is walked like a `derived` value in `module_uses_of`: it stands for what its initializer names, **its module-level values only** (`module_values_used`), and so does a call's result checked as a function value (`changeWith(measure(local), local)`): a function value held by a `let` or returned copied the locals it captures (closure escape), and a local its expression only passes along is not used by it (review 1); the same holds for everything the walk reaches from there (a local function named by the `let` or given to the call copied its captures at its declaration; review 2), so `held` is carried along each path of the walk, and applies to the cached sets it reaches. A `let` record that only holds a function is not walked: a function reading its data doesn't use what its initializer named (`let config = Config { action = report, count = lists.text.length }`, review 1); its functions are task 2. The callee of a call through a function value (`Callee::Value`), and every argument whose type is a function that is not a literal, are checked by `check_module_read_aliasing` with the set of the expression itself (`module_values_used` of the node: a name, a `let`, a call's result, a function of another file through its interface); a function given that is a literal or a local function keeps its node too, so `check_aliasing` no longer tells them apart except for what they change. `check_external_read_aliasing` is deleted. So `let changeIt = change; changeIt(named)`, `changeWith(stored, named)` with `let stored = report`, and `changeWith(make(), named)` are refused like the call by name (`function-value-uses-changed.fa`); the `let`-bound fixtures stay accepted. A `let` can't hold a literal (`E-DECL-6`), so a local `let` holds a function named elsewhere.

## An adapter's changed parameter, natively (native-value-conversions, 2026-12-10)

- **An adapter lends a changed parameter as a call does**: when the function it converts reads a narrower type (`change = (item: Lists) mutates item` given as `(item: Named) => Void mutates item`), it gives the function the view of `argument_place` over its own parameter (`place_view`, the part of `argument_place` from the place on), written back right after the call (`call_closure_lending`'s write-backs). It gave a converted copy, whose fields the function replaced and freed while the caller still held them.
- **The adapter compares layouts, not representations**: a generic declaration's instance used as a value has a function type naming its parameter's object type by another id (`substitute_params`), so `==` failed on the same `Lists` and the adapter gave a copy, whose change was lost. `same_layout`, as `argument_place` does. The adapter itself remains (`adapt_function_value` still compares with `==`): it costs a call, not a result.

## An awaited value and a channel's `tryReceive()` are temporaries of their statement (is-temporary-await, 2026-12-10)

- **`is_temporary` (`lower/copies.rs`) counts an `await` and a channel's `tryReceive()`**: both hand their result over to the statement (a task's result is its own, the received value left the channel), as `pop` and `take` do; except an awaited call returning a reference (an `async` function type may declare one and hold a plain function returning it), in parentheses or not, which borrows as the same call without `await` does (review 1 and 2). Before, `await` was a temporary only when its operand was one, so `await task` and `await channel.receive()` were taken for borrowed. JavaScript, its only reader, now destroys such a value printed, lent to a parameter, read through a field (`(await task).value`, a leak until now) or as a receiver, at the end of its statement as natively (`awaited-results-destroy.foreign.fa`); the discard reads `is_temporary` again and `discarded_owned`, js-task-drops-leftovers' stopgap, is deleted. Native keeps its own registry (`lower/ownership.rs`), and the goldens of `fa-codegen-js` are unchanged.

## A detached start's leftovers, natively (native-detached-leftovers, 2026-12-10)

- **A detached call gives a reference parameter a copy of what it refers to** (superseded: since detached-reference-parameters the analyzer refuses such a call, and the copy is deleted) (a string, a record, a number, an array): `calls.rs` copies the referenced value into a slot of its own (`given_place`), which `initial_suspend` moves into the task's frame and owns, as any argument passed by pointer to a detached call (its by-pointer branch takes a reference parameter as it takes a borrowed aggregate); the place keeps its own value. When the detached call runs at once (a blocking call), the copy is dropped with the other arguments it took (`owned_arguments`). The copy is the specified meaning of a detached argument (`concurrency.md`, "Detached calls store their arguments at the `start`"). It read the place's bits and owned them, so the pool and the task both destroyed a string; and a reference to a number or an array kept the address into its starter's pool, which the task read after its starter destroyed it (review 1).
- **A started local function's environment is released by its starter** at the end of the statement that starts it (`calls.rs`: a temporary, a closure with no entry: after the `await` of an immediate `await start`, which reads it until then, review 1): an environment built for the call, or the copy an escaping (copying) local function gives a started call (`copied_environment`). The task copies each captured value before its first suspend (`bind_captures`, `started_copy`), which a kept start did (`MODE_STARTED`) and a detached one now does too (`MODE_STARTED | MODE_OWNS`), so neither reads the environment after its starter continues. The environment was released by nobody: detached or kept, its block and its values leaked. A detached task could take the environment over instead of copying from it, but that needs a flag for whether its starter owns it: one copy of the captures is less code.

## A detached task owns values, never the starter's places (architect, wave L, 2026-12-10; decided by Fable)

native-detached-leftovers made a detached call copy what a reference parameter refers to (`item: String in values`), which stopped a double free natively, and its review found the language question: a detached task writing through such a parameter changes its copy natively, the pool on Bun. The divergence is wider than `mutates`: Bun never copies what a reference argument designates (a read-only `label: Label in labels` sees the starter's later write on Bun, not natively), a copy can't satisfy `in labels` at all (`labels.delete(label)` in the task deletes nothing on Bun and crashes natively), and a plain place given to a parameter the function changes loses the change on every engine. **The rule: a detached `start` is refused when the function needs a place of the starter.** (1) An argument given to a reference parameter (`x: T in owner`) is `CONC017`, for every type. (2) A place the `start` copies, given to a parameter the function changes (the receiver included), is `REF021`: the change would be lost; still accepted: `copy counter`, a unique value (moved), a synchronization handle. Rejected: Bun copying too (the lost write stays silent and the crash in place) and a borrow of the element by the detached task (a detached task reserves nothing). Tasks (analyzer, `check/tasks.rs`, the detached branch of `start_task_borrows`): detached-reference-parameters first (unsound today; then the referent copy of native-detached-leftovers can likely go), then detached-lost-changes (measure first, stop above ten files that aren't fixtures giving an array or a record to a function that changes it). Report `fa-lead/reports/architect-detached-reference-writes.md`, probes `fa-lead/reports/repros/architect-detached-reference-writes/`.

## A detached start given a reference (detached-reference-parameters, wave L, 2026-12-10)

Rule (1) of the entry above, in the detached branch of `start_task_borrows` (`check/tasks.rs`): `reference_argument` finds the first argument whose parameter of the callee's signature has a `reference` (`ParamSig::reference`, so a call through a function value whose type declares `in owner` is refused too) and reports it through `report_detached_use`, once per `start`, after the captures and the requirements. The referent copy native-detached-leftovers added for such an argument (`lower/calls.rs`, and the reference disjunct of `initial_suspend`'s by-pointer branch in `lower/tasks.rs`) is deleted: replaced by a panic, the complete suite never reached it. The fixture `async-detached-reference-arguments.fa` became the analyzer case `references/detached-reference-parameters-errors.fa`; its positive twin `async-detached-use-arguments.fa` gives `use` references to plain parameters (a string, a record, a number, an array).

## A detached start can't lose a change (detached-lost-changes, wave L, 2026-12-10)

Rule (2) of "A detached task owns values, never the starter's places", in `check/effects.rs` (`lost_by_detached_start`, called by `apply_call_effects` for each place an effect path of the callee changes, before the writability check): the call is the operand of a `start` statement, the path's root is a parameter or the receiver, the argument is not a `copy` expression (whose places are those of its operand) and its type's ownership is not `Unique` (it moves into the task), `SharedHandle` (shared) or `Unresolved` (error recovery); a `Dependent` type (`Array<T>` in a generic function) is copied, so it is refused. The place is then marked checked: a `let` local reports `REF021` alone, not `EFF007` too, and the change still counts for the caller (a function relaying its parameter needs its `mutates`, no `EFF011` beside the `REF021`; as for a kept task, a caller that doesn't declare the change gets `EFF001` beside it, and a reference into the place is invalidated, `REF001`). One diagnostic per `start` with a reference argument: `CONC017` (detached-reference-parameters) wins, `lost_by_detached_start` asks `reference_argument` first (merge of integrate/ad, the lead's decision). A temporary needs nothing new (no place; an object literal stays `EF012`). Measured: one tracked `.fa` file newly refused, `packages/cli/tests/programs/async-detached-changed-arguments.fa`, which now gives `copy` of each argument (prints unchanged; the copies are temporaries moved into the native frame).

## A value holding a function is unknown code (unknown-code-is-everything, wave L, 2026-12-10)

Task 2 of "A function read from storage is unknown code in the existing set", in `check/effects.rs`:

- **`holds_function(type)`**, over `TypeStore::holds`: a function type in the value or in what it holds, or a type parameter whose constraint holds one (one level: the constraint's own parameters are not entered).
- **`read_aliasing`**: a symbol of the set whose type holds a function overlaps every changed place not proved local (`proved_local`: the root is a temporary, or a value of a function that is not a `use` reference: a local, a local `state` value or a parameter; a value of a module-level block is module-level, recorded in `design/todo.md`); the message names the value and says to change a copy and assign it back. A place reached through a local reference or a loop item has the root of what it designates (a module-level value: not local).
- **An argument that is itself the changed argument** (`register(callbacks)`, `counter.increment()`) is tested only as unknown code, not by overlap with its own change: `read_aliasing` takes the argument checked (`given`, which was a flag) and skips the overlap test for the places changed through it. Without this, a local `readers` given to a callee that pushes into it was refused (`shared-bindings-soundness.fa`).
- **Rule 4, the callee runs what it is given** (`runs_given`): a parameter of the callee's type holds a function (the type of a generic function's name is its declared one, before instantiation: `keep<Item>(list, item)` given a function runs nothing; a parameter constrained by a type holding a function counts), a built-in's is a callback (`ParamSig::callback`, set only by `callback_with`: `push(item: Item)` instantiated with a function type is not one, `sortInPlace(compare)` is). Only then is an argument whose type holds a function checked with its set (it was: whose type is a function, always).
- **A `let` of this file is walked when its type holds a function** (it was: is one), so a `let` record or array of functions stands for what its initializer names (`let hooks = Hooks { report = () => … }`): the review-1 finding of function-values-by-set (a function reading only the data of such a record inherits its initializer's values) becomes this rule's cost, as any value naming a function would be unknown code anyway. Along a path walked through a `let` (`held`), a local holding a function is kept, not only module-level values: `let alias = action` of a parameter `action` is unknown code.
- **A `let` of another file** (`Resolution::External`, also for a name of the same folder) counts as a value when its type holds a function; the proxy symbol carries the type. No case reaches a proxy of a `let` through `Resolution::Local`, so that arm is unchanged.
- **Measured** (`fa check` over the 3,337 `.fa` files, base `0b743f93`): 8 files gain `REF013`: the expected `mutating-function-values.fa:25`; true positives `recursive-module-values-errors.fa:49` and `-order-errors.fa:48` (`action(third)`, a parameter called with a module-level value); and values holding a function the callee never runs ("named but not called", the architect's risk): `me-1.fa:14` (`counter.increment()`, `Counter` has a `format` field), `fp-3.fa:10`, `kept-parameter-recursion.fa:42,45,46`, `function-value-uses-changed-accepted.fa:34` the repro `design/reviews/repros/links-1a-2/closure-store-param.fa:11`, and two programs embedded in Rust tests (`codegen-js/tests/shared_moves.rs`, `codegen-llvm/tests/checks.rs`: a module-level `readers` of functions given to a callee that pushes into it). The fixtures are rewritten to a local value or a parameter (`me-1.fa` keeps its prints in a `main`).

## A map's value is dropped exactly once, when it is replaced or not kept, on every engine (map-value-drops, 2026-12-10)

- **A key the assignment adds replaces nothing, natively** (`map[key] = value`, `lower/mod.rs` `assignment_as_written`): the entry of a new key is appended with a zero value, which the drop of the replaced value took for a value; a zero of a type with `destroy` is not nothing (`destroy` ran on an empty `Holder`). `table_entry_for` (`lower/tables.rs`) gives whether the key was there, and the assignment drops the replaced value only then (`map-insertion-destroys-nothing.foreign.fa`).
- **On JavaScript, the assignment to a map's key drops the value it replaces** (`generate/statements.rs`, the `map.set` / `faMapAssign` branch): with the type's `owned_drop` (its `destroy`, else `faDropTasks`), the map, the key and the value are kept, then `if (map.has(key)) drop(map.get(key))` before the write, as `drop_replaced` does for the other places, after the value (`map-overwrite-drops-value.foreign.fa`: `destroy first`, the first task cancelled as natively).
- **The value given to `getOrInsert` for a key already there is dropped, on every engine**: the page (`collections/maps.md`, "Default values") gives `getOrInsert` an ordinary argument, evaluated before the call, so a value the map doesn't keep is let go as a removed one is. Natively `table_entry_for` owns the value once, before the key is looked up (a value read from a place is copied, as for the insertion), and drops it when the key is there; on JavaScript `faMapGetOrInsert` takes the map's `owned_drop` as a fourth argument, in the expression and in the reference form (`use kept = map.getOrInsert(…)`) (`get-or-insert-drops-unused.foreign.fa`).

## The call matrix (call-matrix, wave L, 2026-12-10)

`generated_call_matrix` (`packages/cli/tests/programs/call_matrix.rs`, cleanup audit 2026-12-10b, proposal A7) is the reference matrix's harness for calls; its pairwise generator (`pairwise`) and engine runner (`engines`) are now shared functions of `reference_matrix.rs` (the reference matrix's rows are unchanged). Implementation choices:
- **The oracle is derived from the row**, as the reference matrix's, rather than taken from the compile-time evaluation: the callee returns the measure of its argument (taken before it changes it), and the caller prints it with the measure of its own place after the call, changed when the parameter changes (a detached task, which may only read, prints its result itself). The compile-time evaluation is one more engine (`static`), for the synchronous rows (an async call can't be evaluated at compile time: `AN001`).
- **Feasible rows**: a lambda is reached through a parameter, an adapter or a field only (it has no name, and `let` refuses a lambda, `E-DECL-6`); a method is called on its receiver only (an instance method value is not a form of the language, `design/todo.md` WP11). The adapter widens the result to `Integer?`, and narrows the parameter to the wider object when that is the argument. A `state` argument holds an `Array<Integer>` (a primitive `mutates` parameter is refused); a default is a second parameter `extra: Integer = 0`, omitted by a call by name and given by a call through a value (defaults don't go through function values).
- **Refusals** come from the documented rules: a changed primitive parameter (`EFF005`, with `EFF006` for a replaced one; `EFF016` for a variadic item, with `EFF005`), a changed temporary (`EF012`), a detached `start` given a place its function changes (`REF021`, "A detached task owns values, never the starter's places"), a temporary borrowed by a kept task started where it is made (`CONC018`). Any other code, or a missing one, is a failure of the `check` engine.
- **The ratchet** lists (row, engine) by name, with the `design/todo.md` entry of each; the rows it lists run alone, the others in batches of eight (a failing batch runs again row by row). The rows the rules accept form their own covering array (50 rows cover the 288 pairs they hold; the regular tier runs the first 24, 210 pairs), so that every accepted pair reaches the engines; the refused rows form a second one (60 rows covering their 256 pairs, checked only, in both tiers). A batch failure that no row reproduces alone is reported; without LLVM, the native engines' lines are not judged.

## A fixture's printed order follows from events, never from a timer's margin (architect, wave L, 2026-12-10; decided by Fable)

Cleanup audit 2026-12-10b, G7; report `fa-lead/reports/architect-test-timing-and-recursive-starter.md`. Three validations failed today on fixtures whose printed order depended on millisecond timers under load.

- **The rule**: the order of a fixture's expected lines follows from events (an `await` of the task, a channel, a lock, the program's end), never from one timer ending before another task's progress. A `sleep` stays where the wait is the subject (a task cancelled while it waits, a timeout); nothing printed may depend on it ending before or after something else.
- **The check is a run under stalls**, not a lint of the literals and not a virtual clock: `scripts/stall-fixtures.sh` builds each single-file fixture that calls `sleep` for Bun and runs it under a CPU quota (`systemd-run --user --scope -p CPUQuota=1%`, stalls of about 100 ms); an engineer runs it on the fixtures it adds or changes, the cleanup audit on all of them; it is not in the gate. Measured: 9 of the 57 runnable fixtures change their output at 1 %, none at 5 %; a lint of the literals flags 19 fixtures and misses 4 of the 9 (the race is between a chain of waits and one timer); widening a margin is not a proof (a stall between two registrations moves one deadline, not the other).
- **Rejected**: a virtual clock in the test harnesses (four schedulers to change, test-only code shipped in every program, and the cancellation fixtures test the real timer path; fake time for users' tests under `fa test` would be a feature of its own); fixing each fixture when it fails (a validation per failure).

### stall-fixtures (engineer, 2026-12-10)

- The script also compares the free run with the fixture's `-- prints:` lines (the text after the marker, the notation of the sleep fixtures needing nothing more), so a free run that is already wrong is not taken as the reference; it skips multi-file fixtures and those that don't build for Bun alone, and names them.
- The four fixtures: the code that cancels (`stop()`, `stopBoth()`) sends to a module `Channel` (`trySend`, no wait) and the main program receives instead of sleeping; it resumes once the running chain has suspended, so every line the cancelled task prints before its next wait comes first. A sleep cancelled while it waits is long (10 s). A sleep reached after the task was cancelled *while running* stays 1 ms: on JavaScript such a task arms its next timer in full before stopping (todo §1). The main program then awaits the cancelled task (`await workers.take(0) catch _ => {}`, where it cleared `workers`): a cancel that does nothing shows its next line before the program goes on, where a `clear()` would have cancelled it again and the program's end doesn't wait for a task a module value holds (review 1).
- `discarded-removals-cancel-tasks.fa` lets the started tasks take their first turn with `Task.yield()` instead of `sleep(1)`; the three that must end sleep 1 ms and send their name, received three times before the last line.

**Amendment (lead, 2026-12-10, stall-fixtures):** a line that must never print is proven by awaiting the cancelled task, not by the program's end: the end doesn't wait for a task held in a module-level value, so a cancel that does nothing went unseen in the first rewrite (review 1 of stall-fixtures). `design/agents/engineer.md` says so.

### stall-fixtures-rest (engineer, 2026-12-10)

- Nine more fixtures, the same patterns. The main program receives the signal of the cancel before it awaits the cancelled task: a `take(0)` alone empties the array the task cancels through, so the cancel finds nothing.
- A line a regression would print may also be shown by two equal delays, which end in the order they were armed: `task-cancels-two-lenders.fa` ends with a `sleep(1)` armed after the running borrower's, so a lender left running natively lets the borrower print its next line first (the lender itself can't be awaited: `REF013`); `map-overwrite-drops-value.foreign.fa` sees a replaced task that isn't cancelled end first; the three detached tasks of `async-detached-copies.fa` print in start order.

### stall-fixtures-last (engineer, 2026-12-10)

- A detached block that must print before its starter goes on sends its line through a module `Channel<String>`, and the starter receives and prints it (`escaping-function-calls-local-function.fa`, `detached-block-calls-local-function.fa`): the block still computes the line, so its copies are still what the line shows. A line holding an `await` is computed with `let` first (`REF013` otherwise: the `await` may change the channel).
- `FA_STALL_TARGET=native` runs the script on the native executable (`fa build --target=native`), not on `fa run --target=native`: the JIT would compile under the quota (about one second of CPU, 100 s at 1 %). The native run at 1 % × 3 listed one fixture, `while-let-popped-task.fa` (a 50 ms sleep a stall let end before the cancel); its cancelled task now sleeps 10 s.

## A detached block calling the function around it, in JavaScript: declared again once (architect, wave L, 2026-12-10; decided by Fable)

`fa-lead/reports/architect-test-timing-and-recursive-starter.md`, question 2; the §1 entry of `recursive-starter.fa` (Bun `t1 t5 t5`, native `t1` three times). Neither a refusal nor per-call copies: what copies (a detached block, an escaping function) declares again the functions it reaches that read its copies, **the function around it included**; while a function is being declared again, a block inside it that reaches it again calls that declaration instead of declaring it once more, and a function declared again keeps its own locals. Exact because a copy is a constant (`REF021` refuses every write of a captured name by a detached block or an escaping function, direct or through a call): a deeper task reading the first task's copy reads the value native reads in its own. A prototype (+37 −11 in `codegen-js`) matched native on six programs, goldens unchanged, 134 of 135 task fixtures byte-identical. Rejected: a refusal (the reach walk a second time in the analyzer, a rule in the specification, and programs every native engine runs refused); hidden per-call arguments (a second calling convention, two variants of each function). Not covered: an escaping *named* function calling the function around it (its `FnInfo::captures` lacks the capture: fixed by named-function-captures, below).

- **Implemented (js-recursive-starter, 2026-12-10).** `Analysis::functions_reading(tree, root, copied, again)` takes the functions being declared again (`TasksCx::declared_again`, the innermost last): a candidate is kept when it is not declared in the root, not found already, nested in a function found only if the name that reaches it is in the root, and, around the root, not the innermost of `again` that contains it. `Generator::declare_again(root, copied)` (`generate/tasks.rs`), called at the two sites (`task_body`, `function_parts`), asks for them and declares each with the aliases of the symbols declared inside it lifted for the time of its text (`HashMap::extract_if`, then `restore_captures`). Fixtures: `detached-block-calls-function-around.fa` (five programs of the architect's `q2/`) and `lambda-value` in `escaping-function-calls-local-function.fa`, on the six engines.
- **A named function's captures reach the function around it (named-function-captures, 2026-12-10).** The case "not covered" above was an analyzer gap: a named function is walked in a body of its own (`check_named_function`, `check/functions.rs`), and unlike a lambda's (`check_lambda`) its captures reached the enclosing function only where that function called it, so a function around that returns it uncalled (`made` in `around`) didn't capture `total`, and the generator found no copy to declare it again with. After its walk, `capture_in_enclosing_function` now gets its captures, as a lambda's. Other readers of `FnInfo::captures` (validity at calls, moves, tasks, compile time, native closures) see the captures a lambda in that place gives them, which changes three things: a named function returned uncalled that reads a reference invalidated before the call of the function around it is now `REF001` at that call (natively `10`, Bun `undefined` on the base); the shape now evaluates at compile time (`AN001` on the base: `comptime/lower.rs` makes the function around a closure); and a named function declared and never used, in a detached block or a local function, is refused as its lambda form is (`CONC017`, `REF001`: dead code). The diagnostics of every tracked `.fa` file, the IR oracle and the JavaScript of the program fixtures are the base's. Fixtures: `aroundNamed` and `aroundChanged` (the architect's `named-value.fa`, `lambda-around.fa`) in `escaping-function-calls-local-function.fa`; `returned` in `references/captured-reference-parameter-invalidated.fa`; `aroundNamed` and `nestedThree` in `comptime/local-function-captures.fa` (review 1).

## A function type's `mutates` names its variadic parameter (variadic-function-type-mutates, wave L, 2026-12-10)

In a function type (`check/type_expr.rs`), a variadic parameter's name is read through its spread, as a declaration's (`parameter_syntax`): it is in the names the `mutates` paths must start from, and is declared with its array type (`Array<Counter>` for `...values: Counter`), the type a declaration gives it, so `declared_effects` judges `mutates values` as it does in `function bump = (...values: Counter) mutates values`. The rest is the existing mechanism: assigning a function whose effects the type doesn't declare is `E-TYPE-1`, a `let` item given through the value is `EFF007`. Natively the call through such a value is still refused (its own entry in `design/todo.md`), and compile-time evaluation loses a variadic change even on a direct call (a new entry): the call matrix's ratchet names both.

## `check/tasks.rs` in modules (split-check-tasks, wave L, 2026-12-10)

Code motion only (A5 of the cleanup audit 2026-12-10). `check/conditional.rs` holds the conditional diagnostics (`Condition`, `Conditional`, `report_when`, the flow rounds, `finish_flushed_references`) and `CycleParameter`, which `Condition::Cycle` names; `check/tasks/borrows.rs`, a submodule of `tasks.rs` as `moves/graph.rs` is of `moves.rs`, holds the borrows of kept tasks (`Borrow`, `Holder`, `Exit`, `CycleArgument`, the holders, `certain_tasks`, the call fact, `finish_result_borrows`, the worker checks). A child module reads the private items of `tasks.rs` (`TaskState`'s fields, `Target`), so only what crosses a boundary was widened: the methods of `borrows.rs` that `tasks.rs` calls are `pub(super)`, those that were `pub(super)` in `tasks.rs` (used by `check`) are `pub(crate)`, and the fields of `TaskState` and `Conditional` that `conditional.rs` and `borrows.rs` read are `pub(super)`. Imports stay explicit, as in the rest of the crate.

## A change through a variadic `mutates` parameter is never lost (variadic-mutates-leftovers, wave L, 2026-12-10)

- **At compile time the items are written back, as natively** (`changed_items` and `written_back`, `comptime/lower.rs`): each item given to a variadic parameter the signature `mutates` (`TypeStore::param_mutated`) goes to a slot of the caller (a place borrowed, as a plain `mutates` argument), the array of their values is passed by reference, and after the call, whether it returns or throws, the items are taken back from the front of the array in order: an item into its slot (so into its place), a spread's items into its array; a borrowed result stays a reference, and a `?.` callee's signature is found through its optional type. Sound because the array's length and order can't change (`EFF016`). The interpreter is unchanged: it is a lowering of existing expressions.
- **A temporary item is `EF012`, as a temporary argument** (`temporary_mutated`, `check/effects.rs`): each item given to a variadic `mutates` parameter is judged alone, as a plain argument, so a temporary beside a place (`bumpAll(first, Counter { … })`) is refused too, directly or started. Over the tracked `.fa` files nothing else is newly refused.

## The reproductions the records cite are checked (cited-reproductions, wave L, 2026-12-10)

R7 of the cleanup audit 2026-12-10b. The programs `design/todo.md` cited under `fa-lead/reports/repros/` moved to `design/reviews/repros/<same path>`, and `packages/cli/tests/cited_reproductions.rs` checks every cited one with the `fa` binary, one `fa check` process per program (not in process: `fa::main` prints instead of returning the diagnostics; 249 programs take a few seconds). A program an entry names by its bare name after a full path is cited by that path's folder: the move wrote it as a full path, so that the test reads it. A refused program says so on its first line, `-- refused: <code>` (the code the entry is about, else the first reported); the test reads the citations, not a list, so an entry's new program is checked as soon as it is cited. Kept outside: the corpora of the diagnostics and tooling audits and of generic-constraints-everywhere (folders of hundreds of programs, outputs and Git repositories, cited as an audit's material; the generic one's cases are already analyzer cases), and `format-not-idempotent.fa`, an open defect of `fa format`: as a `.fa` file of the repository it would fail the formatter's corpus, which checks every one. The entries cited with the shorter `reports/repros/` form and the bare `repros/` form moved the same way (cited-reproductions-rest, below).

## The reproductions cited in the shorter forms (cited-reproductions-rest, wave L, 2026-12-10)

The 104 paths `design/todo.md` cited as `reports/repros/…` and the 6 as `repros/…` moved to `design/reviews/repros/<same path>` like the others, with the bare names that follow a full path in its folder; a wildcard citation became the explicit files (`unevaluated*.fa`), or the folder holding only the cited generators (`review-10/*.py`); a cited `main.fa` came with the files next to it. A refused program is marked with the code its entry is about; where a later rule refuses a detail the entry is not about (mostly `E-ERR-3`: an index in a `watch` block since the observer bodies drop the facts, an `await` of a task not proven fresh), the smallest repair is a `catch` at that place, unless that refusal is the entry's subject (the architect's `x_fact*` programs, whose `E-ERR-3` is decision C). Three programs `fa format` does not format idempotently were reshaped (a lambda's object body in a block, an `if` body in a block, a call laid over lines), the same output on Bun. Section 0 of `design/todo.md` is the orchestrator's, so its three lines citing moved programs keep the old prefix until the orchestrator rewrites them (the programs are in the repository and pass with the rewrite).

## A call through a function value collects its variadic argument as a direct call (native-variadic-value-calls, 2026-12-10)

- **One path for both calls**: a call through a value whose type has a variadic parameter builds the array with the direct call's `variadic_array` (`lower/calls.rs`), owned when the type says the callee consumes the parameter (`callee_owns_parameter`), and passes it as the value's convention says (by value: the entry of a declared function takes it into its slot); a started call's task copies the array in `initial_suspend`, as for a direct start (`started-borrowed-variadic.foreign.fa`).
- **The items' write-back is a `WriteBack`** (`WriteBack::Item`, `lower/references.rs`): `variadic_array` records, for each value given to a changed variadic parameter, its place and its offset in the array (a spread: the array and its length), then the place's own write-back. So the items go back wherever a call's other write-backs run: after a direct call, after the call through a value (`call_closure_lending`) or its `await` (`async_value_call`), before the call's error is raised (`variadic-value-calls.foreign.fa`). The separate `write_back_items` pass is gone.
- A started call changing items through a variadic parameter stays refused natively, through a value as directly ("changing values through a variadic parameter"; the check moved into `variadic_array`): the task would write into the array after its starter's statement wrote the items back (`design/todo.md` §1).

## A write through a parameter given a reactive place (reactive-parameter-writes, wave L, 2026-12-10)

- **A flat parameter declared `mutates` receives the place** (`is_copied`, `check/reactivity.rs`): only a flat parameter without `mutates` receives a copy, so a field write through `counter: Counter` declared `mutates counter` is a write of the `state` value given to it; `mutates self` is the method's first parameter (`TypeStore::param_mutated`). A `watch` block that writes what it reads through such a parameter is now `REA003`, as for any other type (the write was missed before).
- **On JavaScript, the reactive instance of a function has its task modes** (`function_instance`, `generate/functions.rs`): it is emitted once per mode of the plain instances (`instance_modes`: an `async` one keeps its `await`s and takes its task), named after each with `$r`; a call that gives sources takes the `$r` names of the instances (`reactive_calls`, `finish_call_of`), without the variants' suffixes, which the reactive instance doesn't have.
- **Natively, a `start do` block gets the sources of its starter's parameters** (`start_do`, `lower/tasks.rs`): after its captures, the block takes a pointer to the slot of the source of each parameter of its starter it borrows, as an observer's `Capture::Param` does, so a write in the block notifies the `state` value given to the starter; the slot lives as long as the parameter's own, which the block already borrows. A detached block copies its captures and gets none.

## Every literal given to a `mutates` parameter is `EF012` (literal-temporaries-ef012, wave L, 2026-12-10)

Decided by the lead: every temporary is refused, as an object literal is. `temporary_mutated` (`check/effects.rs`) judges an array literal (which is also how a set or a map literal is written) as an object literal, and a spread item of a variadic parameter by its operand, so `grow([Counter { … }])`, `addTo([1, 2])`, `put([("one", 1)])`, `growAll([1])` and `bumpAll(...[Counter { … }])` are `EF012`, directly or started. A call's result is not judged, as before (`grow(make())` is accepted; its change is lost with it). Measured over the tracked `.fa` files: four newly refused, each now giving a local (`comptime/variadic-mutates.fa`, `spread`; the cited reproductions `reactive-aliasing-leftovers/review-1/p08-local-effects.fa`, `variadic-items-only/review-1/generic-callee.fa`, and `variadic-items-only/review-2/spread-node-diagnostics.fa`, `generic`; its `fieldSpread` keeps `...[make()]`, now also `EF012`, beside the diagnostics it lists). Two programs written in Rust tests too: `add([name])` of `mutated_arguments_must_be_mutable` (`check/effect_tests.rs`, the case the old comment cited as allowed) now expects `EF012`; the IR test `disjoint_array_metadata_needs_a_non_wrapping_offset` (`codegen-llvm/tests/checks.rs`) gives a local.

## `just test --light` leaves out the heavy binaries (light-gate, wave L, 2026-12-10)

- **Heavy is a recorded duration above 60 seconds** in `target/test-workspace-times.tsv` (cleanup audit 2026-12-10c, G10: four binaries of 83 to 384 s, the next at 52 s), read in the scheduling pass of `scripts/test-workspace.sh`; a binary without a recorded time is not heavy (it runs), and without a times file `--light` says so on stderr and runs everything. Superseded by light-suite-named (below): the heavy binaries are named.
- **The left-out binaries are named on the last line before the failures** ("left out (heavy): <keys>", the keys that rerun each one with `cargo test`), next to the summary an engineer reads.
- **A `--light` run never writes the times**: the light binaries' durations would be recorded from a run sharing the machine differently, and the heavy ones keep theirs for the next complete run.

## The light suite leaves out the heavy binaries by name (light-suite-named, wave L, 2026-12-10)

- **Heavy is a list of five keys in `scripts/test-workspace.sh`** (cleanup audit 2026-12-10d, G16): the binaries the engineer's gate runs under the machine's lock (`fa-codegen-llvm`: `--test main`, `--test programs`, `--test both_levels`; `fa`: `--test programs`, `--test packages`). A recorded duration followed the load of the last complete run (`fa-language-server --test memory`: 37 s on a quiet machine, 157 s under load, then in no light suite and no locked run); a name doesn't. `--light` no longer needs a times file; the times only order the binaries.
- **A complete run replaces the times** (no option before `--` but `--workspace`, no test argument): the file holds one line per binary that ran, so a removed binary leaves it (95 lines for 55 binaries before). A partial run still merges its own lines under the lock, so it never drops the others'.

## A type that requires a method is a constraint only (architect, wave L, 2026-12-10; decided by Fable)

A required method exists only for a type parameter. A type that requires a method (an object type with a `(self) => …` field, alone or among data fields) is written only as the constraint of a generic parameter, the right side of a `type` alias, or a spread into another object type; written anywhere else (the type of a parameter, a variable, a return, a field, a type argument, an optional, a union or tuple member, a pattern, a typed literal `Named { … }`) it is `GN019`, and a required method is read only on a receiver whose type is a type parameter (`GN019` otherwise). The diagnostic gives the rewrite: `<Item: Named>`, and `Item` at the use; a value that must carry a function has a function field (`name: () => String`), which works today.

**Why.** `structural-typing.md` already says that no conversion happens when a value satisfies a type and that a method call is resolved from the type written at the use site: a value typed `Named` has nothing to call. Attaching bound methods at each conversion (B) contradicts it and the no-boxing rule of the JavaScript compilation; implicitly generic parameters (C) would be a new language rule for the owner (follow-up, not queued). The hole was wider than the two reproductions (a return type, a field inside a constraint, recursive and mutually recursive constraints, `<Item: Named | Integer>`, `<Item: Named?>`: all passed `fa check` and stopped on Bun). Two checks, because the written type's check can't see a type inside its own declaration; the read check is the proof that every engine only meets a required method on a type parameter. A only turns programs into errors, so it closes neither B nor C. Report: `fa-lead/reports/architect-structural-method-values.md`.

## More writes through a parameter given a reactive place (reactive-parameter-writes-2, wave L, 2026-12-10)

- **On JavaScript, a method call takes the reactive instance** (`find_reactive_instances`, `generate/reactivity.rs`; the method branch of `call`, `generate/functions.rs`): a method given a reactive place (its receiver, declared `mutates self`, or an argument) gets its `$r` instance like any function of the file, and its call `Type$method$r(receiver, …, sources…)`, the receiver's source first.
- **A local function that doesn't escape writes its enclosing function's parameter as that function does** (`param_function`, `check/reactivity.rs`): a parameter of a function around it that it captures (`FnInfo::captures`) is a reactive root in it, judged copied or not by its own function. On JavaScript the local function, generated inside the reactive instance, reads its source; natively a borrowed environment holds, after the captured places, the slot of the source of each captured parameter of a function that may receive reactive places (`captured_sources`, `lower/reactivity.rs`), bound in `param_sources` by the local function (a slot holding no source where the caller has none). An escaping one copies its captures: its writes notify nothing.

## An observer copies a `mutates` parameter given a plain value (architect, wave L, 2026-12-10; decided by Fable)

A parameter is the place it was given, and an observer captures it as it would capture that place. A `derived` value or a `watch` block that reads a parameter its function may write (declared `mutates`) tracks it when the argument is a reactive place (unchanged: `observe(stateArray)` prints `1 2`), and otherwise copies it when the observer is declared, by the rule that copies a `mutable` local (not when it is read for its `state` fields; a value that can't be copied is `REA002` in a `derived` value, and referred to by a `watch` block). So `1 1` is right for a plain argument; no source is made for a plain value; a non-`mutates` parameter needs nothing (a concurrent writer of it is already `REF013`).

**Why.** `advanced/reactivity.md` already says a `derived` value copies the other local values it uses, and the analyzer already treats such a parameter inside a `watch` block as captured by copy (`REF021`); a copy can't go stale, while a source of the function's own would depend on every write path notifying (the other-file gap of §1 would become a stale read). The engines implemented neither rule (they referred to the plain place without tracking it: `2` when first read after the write), so the decision comes with a fix of both engines. Report: `fa-lead/reports/architect-derived-over-parameter.md`.

## structural-methods (implementation of the decision above, 2026-12-10)

- **One flag, taken at entry**: `Walker::method_type` is set right before the constraint of a generic parameter, the right side of a `type` alias (the arm of `declare_type` that resolves a type expression) and the type of a spread, and taken by `type_expr_inner` like `parameter_type`, so it covers the type written there and not its parts (`<Item: { lead: Named }>`, `<Item: Named | Integer>` are refused). Every other written type goes through `check_value_type`, as does the target of a typed literal (`Named { … }`), which doesn't go through the resolver.
- **The read** is checked in `member_of`, the only caller of `find_member`: a `METHOD` field found on a receiver that is not a `TypeKind::Param` is `GN019`; the union arm of `find_member` doesn't take a `METHOD` field as a common field (a union holding such a type can only come from a type inside its own declaration). `relate.rs` and the backends are unchanged.

## The light tests of `fa-codegen-llvm` are one executable (llvm-test-executable, wave L, 2026-12-10)

- **`tests/main.rs` declares every test file of `packages/codegen-llvm/tests/` but `programs.rs` and `both_levels.rs`** as a module (cleanup audit 2026-12-10c, D5): a backend edit links one test executable instead of 21. `Cargo.toml` sets `autotests = false` and names the three targets, so a new test file is a module of `main.rs` (said there), never an executable of its own. A light test runs with `cargo test -p fa-codegen-llvm --test main <module>::`.
- **A test that runs itself again in a child** (`current_exe()` with `--exact`) names its whole path (`abi::with_llvm::…`, `inline_array_matrix::with_llvm::matrix_case`): an `--exact` filter that matches nothing passes without running.
- **Measured** (after `touch packages/codegen-llvm/src/lib.rs`, `cargo test -p fa-codegen-llvm --no-run` on `taskset -c 7`, a loaded machine): 17.6 to 18.3 s and 2,199 MiB written before, 6.9 to 9.9 s and 772 MiB after. `split-debuginfo = "unpacked"` on top (measured, not adopted; the lead decides): 673 MiB written, the executable 80.5 MB instead of 97.6 MB, backtraces keep their lines.
- **The executable is heavy for `just test --light`**: 110 s alone (`cargo test -p fa-codegen-llvm --lib --test main` on `taskset -c 0-6`, a load average of 25), 215 s within `just test --light` (load 29); the longest light binary before was 21 s in `target/test-workspace-times.tsv`. Once a complete run records it above 60 s, `--light` leaves it out and names it: the gate line of `packages/codegen-llvm/src` (`design/agents/engineer.md`) names `--test main` beside the two heavy ones, and the analyzer line ("both pairs") with it.

## The light tests of the analyzer, the JavaScript generator and the language server are one executable per crate (test-executables-rest, wave L, 2026-12-10)

- **Each crate's `tests/main.rs` declares its light test files as modules** (cleanup audit 2026-12-10c, D5, as for `fa-codegen-llvm` above), `autotests = false` and the targets named in `Cargo.toml`; a light test runs with `cargo test -p <crate> --test main <module>::` (`--test main golden::`, `FA_UPDATE_GOLDEN=1` unchanged). A test file stays an executable of its own when it is heavy (above 20 s in `target/test-workspace-times.tsv`, so that `main` stays light), or when sharing the process would change what it checks: the analyzer's `cases`, `corpus` (heavy) and `boundary` (trybuild, run by name by the landing); the JavaScript generator's `long_when` (heavy); the language server's `memory` (heavy), `package` (it asserts the peak memory of its whole process), `dependencies` and `disk` (each sets `FA_CACHE` for its whole process, to a folder of its own).
- **One `fixture_notation` module per executable**: `fa-codegen-js`'s `main.rs` declares it once (two modules read it); the analyzer's `workers.rs` names the support file it tests `support` (`workers::workers` is clippy's `module_inception`).
- **Measured** (after a `touch` of the crate's `src/lib.rs`, `cargo test -p <crate> --no-run` on `taskset -c 7`, a loaded machine; two to four runs): the analyzer 10.8 to 13.7 s and 1,149 MiB written before, 8.2 to 11.5 s and 690 MiB after; the JavaScript generator 5.9 to 7.9 s and 791 MiB before, 4.5 to 6.6 s and 294 MiB after; the language server 7.2 s and 830 MiB before, 5.2 to 7.0 s and 741 MiB after (runs of 29 to 212 s on both sides: CPU 7 shared). `cargo test --workspace --no-run` after a `touch` of `packages/analyzer/src/lib.rs`: 253 s and 4,424 MiB before, 240 s and 3,269 MiB after.

## A started call lending a changed view of a wider object, natively (native-started-wider-object, 2026-12-10)

- **Refused natively for now (the lead's decision)**: a started call (kept, detached, awaited at once or run at once) that gives a parameter its callee changes a view, by name or through a function value: a wider object, or a columnar element (gathered into a view of its type, review 1), stops the native build with "a started call changing a copy of its argument (a wider object or a columnar element) is not supported by the native backend yet" (`place_view`, `lower/references.rs`); JavaScript is unchanged and the analyzer refuses nothing new. Its view was written back at the start while the task kept changing it, so the place's fields were freed under it. The fix, a started task that writes back what it changes when it ends or is cancelled, is shared with the started variadic write-back and deferred to one later task (design (a) in `design/todo.md` §1). A function value of the wider function type is an adapter, whose own task awaits the call and writes back after it: it runs on every target.

## A narrowed reference argument keeps its stored layout (narrowed-optional-reference, wave L, 2026-12-10)

- **The callee's place decides the layout, not the argument's narrowed type.** A `use` local narrowed by `is not none`, `!= none`, `when` or an early exit (or to a member of a union) still designates the stored item; given to a reference parameter (a direct call or a function value), the caller asks `parameter_place_repr` for the layout of the callee's place and passes the local's stored place when that is its layout (`Lowering::reference_argument`, through `argument_repr`, the mechanism that already reads a narrowed local as its slot's value for a parameter of the slot's representation), its payload otherwise (`item: Integer in values` over `Array<Integer?>`). `parameter_place_repr` takes the function type instead of its `FnInfo` so that the call through a value asks it too; a direct call asks it under the callee's generic bindings (`under_callee`, the swap `concrete_call_repr` already made), and the key is the name inside parentheses or `try`.

**Implementation (observer-parameter-copy, 2026-12-10).** One analyzer predicate, `lower::copies::is_mutated_param` (the parameter's function, found by its scope, declares it `mutates`), read by both engines and by `REA002`. JavaScript: `copy_values` copies such a parameter like a `mutable` local, for an observer, an escaping closure and a detached `start do` alike (which also gives the copy at creation an escaping closure over a parameter promised, `functions/defining-functions`, as native did); in a reactive instance an observer copies it only when it has no source (`value$s ? value : copy`). Native: `Capture::Copy` in an instance with no source slot; with a slot, `Capture::Either`, a field holding the address the observer reads (the place, or the copy after it when the source is null at the declaration) and the copy, the zero value when none is made, which the release destroys like any copy (every drop accepts a zero value). A whole assignment of a parameter is refused (`EFF006`), so the address can't go stale. A unique parameter is never copied (referred to, as a unique `mutable` local; JavaScript checks `is_unique` for this term only). `is_mutated_param` finds the function by scanning the functions for the parameter scope (the scope's owner may be the body, whose function only the tree's parents give): a cost per captured parameter, small beside the rest of a closure's generation (review round 1 measured 26 s for `fa build` against 22 s for `fa check` on 8000 closures, most of it pre-existing). A callee of another file has only its plain instance, so given a `state` value its observer now reads a copy (§1, the other-file entry).

## A loop over a shared module-level value keeps the thread (architect, wave L, 2026-12-10; decided by Fable)

A loop over a module-level value that other tasks may change (the places `REF012` refuses a wait over: `is_shared_place`, minus the top level's own values) keeps the thread: no back-edge yields while it runs, neither its own nor those of the loops inside it. The analyzer is the only one that decides: `loop_back_edge` flags the loop nodes whose back-edge is an interleaving point, and the engines' cooperative check (`coop_point`) is emitted only at a flagged loop; a loop the analyzer did not flag never yields, so a disagreement can only cost latency, never a read of a changed collection. A back-edge that doesn't yield forgets no fact.

**Why.** The hole was real: with 2,000 names and an `await` in the loop's function, Bun stopped after 322 names while native and wasm read about 1,700 freed names (the engines check the clock every 128 iterations). Refusing every such loop in async code would refuse ordinary shapes (four loops of the tracked files, among them a `start do` in a loop) and buy nothing: the same loop in a synchronous function blocks as long. A JavaScript `for … of` without `await` runs to its end too. Report: `fa-lead/reports/architect-back-edge-preemption.md`; for the owner: whether back-edge preemption is worth the refusals it causes in loops of async code.

## A callee of another file given a reactive place: a program fact natively, an exported instance in JavaScript (architect, wave L, 2026-12-10; decided by Fable)

Natively, the functions that receive argument sources are given by a program fact, `reactive.callees` (one of the kinds of `facts::KINDS`: a cached object depends only on the facts its lowering consulted, so an edit of a caller recompiles the callee's unit only when it adds the first or removes the last reactive call of that function). In JavaScript, every function other modules may call that has a `mutates` parameter gets its reactive instance (`name$r`), exported, as exported integer variants already are (a fact is impossible there: a module is generated before its callers are known); it costs code size only. The analyzer records a place for each `mutates` parameter of a call to another file's function. And `fa_argument_source_get` clears the slot it returns, so that a callee never reads the sources an earlier call left (stale slots, also seen in one file through a function value).

**Why.** Over-approximating natively makes every plain call of such a function pay the instrumented body: about 7 ns per call, 7× on a hot `mutates self` method that never sees a `state` value. Passing the sources through the signature costs the same and changes the ABI of function values, thunks and async instances. Report: `fa-lead/reports/architect-other-file-callee.md`; tasks: native-argument-sources-taken (the take, alone, first), then reactive-other-file-callee.


## A source exists only in a function that receives: the receivers are a fixpoint over the calls' edges (architect, wave L, 2026-12-10; decided by Fable)

The analyzer publishes, once per file in `finish_reactivity` (`check/reactivity.rs`), two facts the engines read instead of deciding again: **"this call passes these sources"** (`Analysis::reactive_args`, pruned to the places that can hold, and `Analysis::reactive_passes`, one edge `(from, to)` per entry and place: `from` is `None` for a place rooted at a `state` value or field, else the function of the root parameter) and **"this function receives them"** (`Analysis::reactive_receivers`: the least set reached from the seeds `(None, G)` through the edges, plus the functions other files may call with a `mutates` parameter and no variadic one, in a program with reactivity; that entry predicate is the one `external_places` applies from the caller's side, one function for both). Across files natively, `reactive.callees` collects each unit's edges and closes them (as `proofs.claims`); in JavaScript, the functions with a `$r` instance are the file's receivers (an over-approximation of the entries only: code size). Function-level, as today; per parameter only with a measure. A10 (a parameter knows its function: `Analysis::param_function(symbol)`, the declaration a call names) comes first: it is the start of each edge.

**Why.** The five routes by which a parameter's source reaches a reader (a direct call, a method, a local function, an observer, another file) are one edge, decided until now twice per engine; the two sides already diverged (a variadic callee given a `state` value: native notifies, Bun doesn't), and the cross-file landing made every parameter a reactive root, so a hot same-file call passing a parameter on took sources in any program with one `state` (1.1–1.9 s instead of 0.2–0.3 s for 300 M calls). Receivers derived from the very entries the callers read make "the caller has a source" imply "the callee takes" on every route, and a chain rooted at nothing passes nothing. Report: `fa-lead/reports/architect-parameter-sources.md`; tasks, in order: param-knows-function (A10), reactive-receivers (analyzer), then js-reactive-receivers and native-reactive-receivers in parallel, then js-variadic-reactive-instance. Deleted by them: natively `reactive_callee`, `given_by_other_files`, the guard of `pass_argument_sources`, the tree walk of `facts::reactive_callees`; in JavaScript `find_reactive_instances`, `calls_reactive_instance`, `reactive_instances`; in the analyzer `function_of_param`, `param_function`, `is_param_of`, the scan of `is_mutated_param` (about −55 non-test lines in all, estimated).
## A started call changing a union argument, natively (native-started-union-argument, 2026-12-10)

- **A started task copies only the union boxes it is lent** (`initial_suspend`, `lower/tasks.rs`): the copy (`own_block`) protects a box its starter lent by value (`lend_box`), which the starter's statement may free before the task's first turn. A parameter the task changes is passed by pointer: its slot is the starter's place, which outlives the task as any changed place does, so the task changes it there. Copying that box stored the task's copy into the starter's place, leaked the starter's box, and freed the copy when the task ended (the place then read freed storage). Parameters passed by pointer are left out of the copy, and an adapter's task (a started call through a function value of a wider type, `adapter_block`, `lower/closures.rs`) leaves the parameters it changes out of it likewise (review 1); a detached start of a changed parameter is refused by the analyzer, and a parameter can't be replaced (`EFF006`). Fixture: `packages/cli/tests/programs/started-union-argument.fa`.

## The head of a `while let` is a `let`'s value (while-let-place, wave L, 2026-12-10)

The page says the value "is copied into a new name"; a place head (a local, a field, `get`) was a view natively, so a place changed in the body left the name on freed storage, and a task or a resource in it was shared. The analyzer now records the head as a `let` records its value (`note_copy_site` in `check_while_let`): a value that can't be copied moves out of its local or field (`MEM002` out of a collection, and on the next round when nothing assigned the local again: the codes `let` gives in the same loop), a copyable one is copied or moved at its last read. Natively the name owns what it holds: the temporary of a call, else `take` of the place's value (a copy, or the local given up at a move); in JavaScript it drops a resource at the end of the round as a `let` does (`own_resource`, a `try`/`finally`), which also gives Bun the `drop` of a popped resource it never printed. The cost is a `let`'s: a place read again each round is copied each round (`design/reviews/repros/native-popped-task-await/review-1/copies.fa`: 0.53 s at -O3, the chain walk moving its local).


## A `Fields` type has the box id of its integer storage natively (native-fields-union-is, wave L, 2026-12-10)

A value boxed where its union item isn't known (`box_value`, `lend_box`) gets the id of the type of its representation (`canonical_type`): a `Fields` value got the id of its storage (`UInt8` for a few flags), while `is Permissions` compared with an id of `Permissions` of its own, so the value was taken for another member. `type_id` (`lower/objects.rs`) now gives a `Fields` type the id of its storage, so every boxing path and every test agree. No union holds both (the unions page: one member per runtime kind, a `Fields` type being a number or a big integer like its storage), and printing a boxed `Fields` value prints its integer, as Bun does. IR byte-identical on the 26 benchmarks of the oracle.

## On JavaScript, `is` tells an object from a collection or `Bytes` (js-union-is-collections, 2026-12-10)

A set, a map, a pool or a columnar is tested with `instanceof` the class its literal builds (`collection_class`, `codegen-js/src/generate/collections.rs`, which `collection_literal` now reads too: `Map` or `FaHashMap`, `Set` or `FaSet`, `FaValuePool` or `Set`), every other collection and a tuple with `Array.isArray` (an inline or growing array and an ordered columnar are JavaScript arrays too). The test of an object member ands, for each other member of the subject's union whose value is also `typeof "object"` (an array, a tuple, a collection, `Bytes`), the negation of that member's own test, as it already did for an array: one rule, no new helper. A `Set` beside a pool of objects is still not told apart (both a JavaScript `Set`): `design/todo.md` §1.

**Implementation (loop-keeps-thread).** The flag is `NodeFlags::YIELDS` on the loop node (`for`, `while`, `while let`, `loop`), set at every round of the analyzer's loop fixpoint that reaches the interleaving point (`loop_back_edge`, `check/tasks.rs`); the test is `other_tasks_change`, the predicate `forget_module_facts` and the lender rule already used, now one helper. `coop_point(node)` takes the loop's node in both backends (no call site can skip it). A loop the analyzer does not walk as an interleaving point (synchronous code, a parallel body, a reactive context) is never flagged.

**The take (native-argument-sources-taken, 2026-12-10).** `fa_argument_source_get` returns the slot and clears it; `pass_argument_sources` sets nothing for a call that has no `reactive_args` entry and, for one that has, only the slots of the arguments with a place (the unconditional null sets of every call of a reactive callee are gone). The 16 slots are null outside a call, so a callee entered by a caller that gives no source (another file, a function value's thunk) reads null and behaves as plain. Fixture: `11-reactivity/argument-sources-taken.fa` (a package, per unit too).

A set, a map, a pool or a columnar is tested with `instanceof` the class its literal builds (`collection_class`, `codegen-js/src/generate/collections.rs`, which `collection_literal` now reads too: `Map` or `FaHashMap`, `Set` or `FaSet`, `FaValuePool` or `Set`), every other collection and a tuple with `Array.isArray` (an inline or growing array and an ordered columnar are JavaScript arrays too). The test of an object member ands, for each other member of the subject's union whose value is also `typeof "object"` (an array, a tuple, a collection, `Bytes`), the negation of that member's own test, as it already did for an array: one rule, no new helper. A `Set` beside a pool of objects: see js-union-set-pool below.

## On JavaScript, a pool or a columnar of objects is an `FaPool` (js-union-set-pool, 2026-12-10)

A pool or a columnar of objects is built as an `FaPool`, an empty subclass of `Set` of the runtime (`collections.js`): `collection_class` names it, and every place that builds one reads it (a literal, `Pool.from` with `Set.from` in one arm, a constant, the generated copy) or copies the class of its source (`faCopyShell`, `faSetEmptyLike`: `new source.constructor()`). Every helper that tests `instanceof Set` keeps working, and its `Symbol.toStringTag` is still `"Set"` (`faFormat`). `is` of a set, a map or a pool tests the exact class (`value?.constructor === <class>`) instead of `instanceof`, since an `FaPool` is also a `Set`. A relation side stays a plain `Set` (`relations.rs`, `relations.js`): it is not accepted as a member of an anonymous union (`E-TYPE-1`), so no `is` reads it. A value sent to a worker loses its class (structured clone), as `FaSet` and `FaHashMap` already do.

## A union of integers of two runtime kinds is a box natively (native-integer-kinds-union, wave L, 2026-12-10)

`Integer | Large` (`Large` a `Fields` type of more than 32 flags) is accepted because its members differ by runtime kind (a number and a big integer, the unions page). Natively `repr_of` merged every integer member into one integer (the representation of `0 | 1` or of disjoint ranges, told apart by value), so `is` had no id to compare and answered `true` to both. Members of two runtime kinds (the analyzer's `runtime_kind`) now always make a box, even of one representation (`Integer | Int64`); and `inject` takes the item of the value's own runtime kind before the first integer item, so the box keeps the member's id (`Large` has the id of its storage `UInt64` since native-fields-union-is, `Integer` its own). Where the item isn't known (`box_value`: an `if` branch, a union with `none`; `lend_box`: a lent argument), the box took the type of its representation, and a signed 64-bit integer is both `Integer` and `Int64`: `canonical_type` now prefers the storage of the runtime kind of the value's node (a branch's block: its last statement), so an `Int64` keeps its own id, in `Int64 | String` too (wrong on the base). Kept over a refusal: the language accepts the union and Bun tells the members apart. IR of the 26 benchmarks of the oracle unchanged.

## The temporaries of a `while let` head at `none` (while-let-head-temporaries, wave L, 2026-12-10)

Natively, a round of a `while let` drops the temporaries of its head at its end (`end_scope` of the loop's mark), a `break` or a `return` before jumping out (`drop_to` of the same mark); the `none` case jumped straight to the loop's exit and leaked them (`make(count).pop()`: the array). It now goes through a block `while_let_none` that emits `drop_to(mark)`, the drops a `break` emits, then branches to the exit: the optional itself is among them and holds nothing there. The block exists for every `while let`, with or without temporaries (an empty block at -O0, folded by LLVM): one rule rather than a test of the registrations. `present_or_exit` is unchanged (optional chains keep their exit).

**The callee of another file (reactive-other-file-callee, 2026-12-10).**
- Analyzer (`external_places`, `check/reactivity.rs`): a call whose callee names a function declaration of another file (its interface's `parameters`), not variadic, gets `reactive_args`: the place of each argument (the receiver first) given to a parameter its type `mutates`. A file of a reactive program that declares no reactivity now takes its parameters as reactive roots too (the `objects_only` restriction is gone): another file may give them places. Natively this makes a same-file callee given such a parameter a reactive callee even when no `state` value reaches it (slot calls and null tracking on every call: `design/todo.md` §1, "Natively, a function a same-file call gives a parameter of its caller…"). No write effect is added for the caller: the arguments stay read whole, as before.
- JavaScript: every exported function with an effect on a parameter, not variadic, gets its `$r` instance, exported as `name$r` (`$sync$r`/`$async$r` for one that may suspend); a call giving sources imports it (`external_reactive_instance`).
- Native: the fact `reactive.callees` holds the callees of the other-file calls of `reactive_args`, keyed by module path and declaration node (`facts::callee_key`: shorter than the unit symbol, which needs the interface's `keys` scanned; a callee's node changes only with its own source, which recompiles its unit anyway); `reactive_callee` holds for a function with an effect on a parameter whose key is in it (one module computes the set from every file's analysis). A caller of another file's function sets the sources when its call has `reactive_args` (the fact then names the callee). Fixture: `11-reactivity/other-file-callee.fa`.
