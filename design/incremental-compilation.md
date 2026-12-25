# Incremental compilation

After each edit, a build that reuses work must give the same answer as a clean build of the same inputs. A private implementation change can require new executable code while leaving every caller's type check valid.

**Status at level 2.** [Project compilation](driver.md#project-compilation) starts afresh. [Parsing](../packages/parser/src/parsing/parse.rs) puts the loaded files into one arena with consecutive byte offsets. When lookup requests another module, the [driver](../packages/driver/src/project.rs) parses and checks the expanded set again. Adding a file can renumber functions and move spans in untouched files.

The [architecture step before level 3](tasks/Define%20incremental%20compilation%20boundaries.md) fixes the boundaries below. [Reuse starts after level 4](tasks/Reuse%20compilation%20results%20across%20edits.md). The current compiler remains the clean reference.

## Identity across edits

Keep identity separate from the revision of the contents. Use the following keys between compilations.

| What | Key |
| --- | --- |
| File and its module | Resolved package origin, source root and normalized relative file path. Scope a standalone file to its project root. Retain physical `(group)` folders in the path. |
| Declaration | Module, chain of declaring namespaces and types, declaration kind and name. The file's single export has a reserved slot. A re-export records its binding and the original declaration it denotes. |
| Generic instance | Template declaration, enclosing instance and ordered, fully resolved type and value arguments, including defaults. Track the template body and the facts used to specialize it as inputs. |

Two aliases of one package resolve to the same origin. A rename removes the old key and introduces a new one. Recheck lookups on both paths. Determine a file's revision from its contents so that replacing it at the same path and timestamp is safe. Keep anonymous functions and block locals within the enclosing body's revision.

Use dense indices inside a stage. For example, [`FunctionId`](../packages/checker/src/checked.rs) is a position in one program's function table. Translate references to declaration keys at the boundary and assign fresh indices on assembly. Keep pointers, arena indices and offsets out of these keys.

Keep locations as file, text revision and file-relative range. When a file changes, refresh the locations it supplies or recompute their consumers. This includes diagnostic notes and runtime checks in a default evaluated at a distant call. Render against the current source map.

## What crosses a module boundary

Each [pipeline stage](compiler-architecture.md#pipeline) publishes the facts it decides. A consumer records which facts it read. Compare their canonical values using declaration keys, preserving significant order such as field order. Separate these dependencies so a change can stop at the right stage.

| Producer | What another unit can observe |
| --- | --- |
| Checker | Export and member bindings, visibility, mutability, types, field order, parameter names and modes, defaults, generic bounds, result, errors and [typed contracts](contracts.md#fit-with-the-existing-crates) including transitive predicate definitions. |
| Checker at level 3 | [Parameter ownership](decisions.md#who-owns-an-argument), copy restrictions, destructor identity, requirements, writes and invalidations, callback escape and effects, [reference owners](decisions.md#reference-results-carry-their-owner-contract) and any proven freshness. Express paths from a parameter position, `self` or a module declaration. Substitute the caller's places at the call. |
| Ownership analysis at level 3 | Record transfers and cleanup in IR on normal and error exits. Liveness, individual moves and cleanup flags stay local to the body. |
| Lowering and native generation at level 4 | An IR unit names its imports and exports. Generate an object against the target layout and calling convention, including private storage that affects size or destruction. When either changes, regenerate affected callers. A compatible change to a callee's code requires relinking. |

Track bodies separately wherever a consumer uses them, including generic specialization, omitted defaults and later compile-time evaluation. A caller that only needs the interface can retain its check. Engine inputs still come entirely from the IR.

## Processing a revision

The driver owns the session. Start with an in-memory cache that can evict results to stay within the [checking budget](compiler-architecture.md#requirements-kept-for-later). Separate CLI invocations will still start cold until a versioned cache can be shared across processes.

Look up a result by stage, unit and settings. Reuse it only after verifying its direct inputs and the fingerprints of all facts it read against the current revision. On a miss or an unknown dependency, recompute. Keep separate fingerprints for the interface, implementation and source locations.

1. **Freeze the inputs.** Capture the source and directory revisions, package resolution, configuration, selected entry and role. Include the compiler and cache format versions. Record options where they matter. Target integer bounds enter checking, [overflow mode](driver.md#arithmetic-overflow) enters lowering and JavaScript style enters emission. Track configuration helpers and, at level 7, every [static input](decisions.md#compile-time-execution-has-explicit-inputs-and-bounds) read.
2. **Resolve names.** Reparse changed files. Refresh affected folder, group, root and dependency tables, including collision checks. Record every scope consulted during [lookup](../documentation/architecture/modules.md#name-lookup), even when the name is absent. Under [explicit module paths](decisions.md#make-references-between-modules-explicit), track the selected namespace and member. Adding `tools/count.fa` can repair a failed `folder.count` lookup in `tools/reader.fa`. It cannot redirect `root.count`. A [suggestion](../conformance/modules/level-2/bare-neighbor/) depends on the names in the table for diagnostic purposes only. It creates no dependency on the suggested file’s contents.
3. **Check affected units.** Start with one module per file. Group mutually dependent modules into a single unit (a strongly connected component). Process dependencies first and publish the group's interfaces together. If edges change, revisit both old and new groups until lookup and membership settle. Keep [package cycles](decisions.md#resolve-dependencies-for-the-whole-workspace) illegal.
4. **Follow readers.** Replace the unit's old read set and reverse edges even if its interface is unchanged. Propagate changes only to readers of changed facts. Include program-wide facts such as the alternatives of `Error`. Recompute [startup dependencies](checker.md#71-files-and-startup) through calls and defaults for each affected entry or test. An initializer cycle still produces `MOD007`.
5. **Assemble and publish.** Refresh affected IR and locations. Assemble and validate the program before generating and linking code. Publish diagnostics in clean-build order for this revision, including failures. Withdraw failed interfaces and retain the reads needed to detect a repair. An erroneous revision supplies no executable. Discard superseded work before publication.

## Clean build comparisons

For a baseline, work on copies of the projects below. Run `fa compiler interpret main.fa` and `fa run main.fa` after each edit and its undo. The [driver tests](../packages/driver/tests/conformance.rs) show how to exercise both JavaScript styles and compile for both target layouts.

Once the session exists, replay the same edits without restarting it. Compare each result with a fresh project loaded from disk. Check diagnostics and related locations, exported facts, validated IR after consistent renumbering, output, error stream and exit status. Count work by stage and unit to detect a full rebuild that happens to give the right answer.

| Edit to a copy of a level 2 project | Expected observation |
| --- | --- |
| [Private helper](../conformance/modules/level-2/private-helpers/) · Change the helper in `first.fa` from `1` to `2`. | Output changes from `1 21 3` to `2 22 3`. Reuse the checks of `second.fa` and `main.fa`. |
| [Contract](../conformance/modules/level-2/contract/) · Use `console.log(folder.sampleAt([3], 0))` as `main.fa`. Tighten `index >= 0` to `index > 0` in `isPosition.fa`, then prepend a comment there. | `3` becomes `E-CONTRACT-1` at `main.fa:1:13`. The position survives the comment. The intervening `sampleAt.fa` is unchanged. |
| [Shadowing](../conformance/modules/level-2/shadowing/) · Remove `tools/count.fa` and restore it. | `5 11` becomes `E-DECL-1` at `tools/reader.fa:1:22` for `folder.count`. Restoring the file brings back `5 11`. A [reader of `root.count`](../packages/cli/tests/command/module_paths.rs) keeps its original binding throughout. |
| [Re-export](../conformance/modules/level-2/reexport/) · Redirect `index.greet` to a copy of `greet.fa` that says `bye`. | Both greetings change, including the one reached through `welcome`. A syntax error in the selected file disappears on repair. |
| [Generic function](../conformance/modules/level-2/generic-exports/) · Log `"call"` before returning `input` in `tools/id.fa`. | Both specializations change. Two lines saying `call` precede `hello 10`. |
| [Default](../conformance/modules/level-2/parameter-location/) · Insert a comment line before the namespace, then disable overflow checks. | The JavaScript stop moves from `example.fa:2:43` to `example.fa:3:43`. With checks disabled, JavaScript prints `9007199254740992`. The native integer range admits the value either way. |
| [Initialization](../conformance/modules/level-2/cycle/) · Replace `b.fa` with `export = 1`, then restore it. | Both `MOD007` errors disappear, the program prints `2`, then both errors return. |

At level 3, the [driver changes an exported effect or a returned owner](../packages/driver/tests/ownership.rs) and checks that the unchanged caller reports it. At level 4 change a source and the target together, then change a layout without editing the importer. Exercise repeated builds, deletion, invalid syntax, recovery and cache eviction before measuring performance.
