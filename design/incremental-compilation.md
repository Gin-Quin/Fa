# Incremental compilation

After each edit, a build that reuses work must give the same answer as a clean build of the same inputs. A private implementation change can require new executable code while leaving every caller's type check valid.

**Status.** The two compilers reuse work in different ways. In the Rust compiler, a [session](driver.md#sessions) of the driver keeps its results in memory, so each command starts cold: most of this page describes it. The compiler written in Fa keeps its results [on disk](#between-commands), for the next commands. In both, the compiler with nothing to start from is the clean reference: it is the same code.

## Identity across edits

Identity is separate from the revision of the contents. These keys hold between compilations.

| What | Key |
| --- | --- |
| File and its module | Resolved package origin, source root and normalized relative file path. Scope a standalone file to its project root. Retain physical `(group)` folders in the path. |
| Declaration | Module, chain of declaring namespaces and types, declaration kind and name. The file's single export has a reserved slot. A re-export records its binding and the original declaration it denotes. |
| Generic instance | Template declaration, enclosing instance and ordered, fully resolved type and value arguments, including defaults. |

Two aliases of one package resolve to the same origin. A rename removes the old key and introduces a new one. The revision of a file is its contents, so replacing it at the same path and timestamp is safe. Anonymous functions and block locals belong to the revision of the enclosing body.

A stage uses dense indices. For example, [`FunctionId`](../packages/checker/src/checked.rs) is a position in one program's function table. What passes from one build to the next holds [identities](../packages/checker/src/portable.rs) and gets fresh indices. These keys contain no pointer, arena index or offset.

A location is a file and a range relative to its start. When a file changes, the consumers of its locations are compiled again. This includes a runtime check in a default evaluated at a distant call.

## What crosses a module boundary

Each [pipeline stage](compiler-architecture.md#pipeline) publishes the facts it decides. The table lists what an edit of one file can change for another one. The checker compares the first two rows as [one promise for each file](#processing-a-revision).

| Producer | What another unit can observe |
| --- | --- |
| Checker | Export and member bindings, visibility, mutability, types, field order, parameter names and modes, defaults, generic bounds, result, errors and [typed contracts](contracts.md#fit-with-the-existing-crates) including transitive predicate definitions. |
| Checker at level 3 | [Parameter ownership](decisions.md#who-owns-an-argument), copy restrictions, destructor identity, requirements, writes and invalidations, callback escape and effects, [reference owners](decisions.md#reference-results-carry-their-owner-contract) and any proven freshness. Express paths from a parameter position, `self` or a module declaration. Substitute the caller's places at the call. |
| Ownership analysis at level 3 | Record transfers and cleanup in IR on normal and error exits. Liveness, individual moves and cleanup flags stay local to the body. |
| Lowering and native generation at level 4 | An IR unit names its imports and exports. Generate an object against the target layout and calling convention, including private storage that affects size or destruction. When either changes, regenerate affected callers. A compatible change to a callee's code requires relinking. |

Track bodies separately wherever a consumer uses them, including generic specialization, omitted defaults and later compile-time evaluation. A caller that only needs the interface can retain its check. Engine inputs still come entirely from the IR.

## What a session keeps

The rule is short: **only function bodies are reused**. They are most of the work. The declarations, the signatures, the initializers of modules, the entry and the tests are read again in every build, so they never need a rule to forget them.

| Stage | Kept from the last program without error | Used again when |
| --- | --- | --- |
| Answer | The compilation and the list of the files that it read | These files have the same text, and the codebase has the same paths |
| Parse | Nothing | |
| [Check](../packages/checker/src/memory.rs) | A record for each file: what it promises, the files that it uses, what its functions call, read and infer, and its warnings | The file is not [selected](#processing-a-revision) |
| [Lowering](../packages/lowering/src/assembly.rs) | The IR of each function, after the ownership analysis | The check did not read its body |
| Validation | The valid program | The function is the same object at the same position |
| JavaScript | Nothing | |
| [Native code](../packages/codegen-native/src/toolchain.rs) | The object of each unit, by its LLVM text and options | The text is the same |

A record holds [identities](#identity-across-edits), never a position in a table. A place in a warning is relative to its file.

A session keeps the last 8 entries, and the objects of the last 8 executables. An entry is a file with its target and its overflow checks. A new entry starts from the program of another one with the same target, so two test files check their common modules once. A build with errors replaces the answer and leaves the last program in place: the repair starts from there.

## Processing a revision

1. **Compare the inputs.** The driver reads the files of the last answer. When nothing changed, it gives this answer and no stage runs.
2. **Load and parse.** Files are discovered like in a clean build, from the entry. A path that appears, disappears or moves, or another target, discards the records: the names that a lookup did not find need no tracking.
3. **Read the declarations** of all the files.
4. **Select the files whose bodies need a check**, with the table below. The other ones give their functions back from their record.
5. **Check the selected bodies**, then compare what they infer. When it changed, select more files and start again from the declarations.
6. **Finish on the whole program.** The order of the initializers, the recursion rules and the exclusive arguments follow the calls and the reads of every function, checked or not. Then lower, validate and generate what changed.

| A file is selected when | Because |
| --- | --- |
| Its text changed, or no record holds it | |
| A file that it uses promises something else | The promise is the text without the comments and without the bodies that tell nothing, and what the bodies infer: a result, errors, effects, a returned owner. The body of a predicate and that of a generic function without a block are part of it. |
| A file that it uses is selected, and it holds code of this file | A default argument and a generic function are compiled in the file that uses them. |
| One of its functions follows a rule on the bodies of the whole program | An argument that a callee changes through a module value, for example. |
| It becomes the entry, or stops being it | The entry runs its statements. |

A file that promises something else because of what it uses passes the change on. A use inside the body of a function that infers nothing stops it: nobody sees what this body uses. An alias counts as the path that it stands for, where it is used: `use orders = folder.orders` at the top of a file passes nothing on by itself, and who goes through the alias of a re-export depends on each file that it crosses.

**When in doubt, everything is checked again.** The check starts from nothing when a function that a record names is missing, when an error is found in a file that was not read, when the nesting could reach the limit, or when [`Error`](../documentation/values/errors.md) is used and a body specializes a generic error. These builds cost a clean build and cannot give another answer.

## A clean build in parts

A check reads bodies one after the other, and its tables hold the whole program. Sharing them between cores would need locks in every rule. A clean build of a large program instead uses what a session already knows how to do:

1. **[Split](../packages/checker/src/parts.rs) the files** into groups of neighbors with about the same text, one for each core.
2. **Check each group at the same time**, as if an earlier check knew the bodies of the others. Each check reads all the declarations, and only its own bodies and those that its calls infer from. It gives the functions of its files with the closures and the generic functions that they need, never those of another body that it read: the lowering must see a closure beside the code that creates it.
3. **Join the records of the files**, then check the whole program as after an edit where no body changed. The rules on the whole program run here, once.
4. **Lower each part** at the same time. The assembly takes each function from the part that read it. The parts [share the types](../packages/lowering/src/types.rs) that they give to the IR, so that two equal types of two parts are the same object: the later passes compare types all the time, and a union of 100 members is long to read.

The joined records are [the same](../packages/driver/tests/recall.rs) as those of a single check, so the next build of a session starts from them.

A part reads the declarations of the whole program again, so it needs enough bodies: a program has one part for each 128 KB of text, and at most one for each core. Test entries, and builds that start from an earlier one, have a single part.

A program with [values of the compiler](compile-time.md) is checked in parts too. Its first rounds only ask for files and folders: the driver answers all the parts at once. When a part needs a value that the interpreter computes, the round starts again with a single part, because the code to run can stand in the files of the others. A function that reads a constant with a storage, a list for example, is read again by the check of the whole program, which makes this storage at the first use.

**When in doubt, the program is checked at once.** This happens when a part finds an error, cannot finish, or knows something about a file that the check of this file did not find. The number of cores then never changes an answer: the errors of the checker always come from a single check, and those of the [ownership](lowering.md) of each part are put in the order of the files. While files are still missing, each part reads all its bodies even after an error, so that the parts ask for the same files as a single check.

## Between commands

This section is about the compiler [written in Fa](../compiler/README.md). Its results are files of a cache, so a command starts from those of the one before, without a resident process. Several work trees, and the jobs of a continuous integration, can share them.

Each stage has a key made of everything that it reads, and looks it up before it works. A result is never invalidated: an edit gives another key.

| Result | Key | Gives |
| --- | --- | --- |
| Answer of an entry | [What the files that its compilation read say](#the-answer-of-an-entry), and the list of the files that it could have read | The diagnostics, the tests and what each one reaches |
| [Record of a file](#what-a-session-keeps) | Its text, what the files that it uses promise, and the values of the compiler that it reads | Its warnings, what its functions promise and call, and their IR |
| Native object | The IR of its functions, with the layouts, the signatures and the names that they use | The object, without writing any LLVM IR |
| JavaScript | The name of the answer | The script and its source map |
| Executable | Its objects, its libraries and the runtime. For an optimized one, the name of the answer | The program to run |
| Passed test | The IR that the test can reach | That it passed |

Every key also holds the **identity of the compiler**, the target and the options that the stage reads. This identity is the build number that the linker writes in the executable, with that of the native runtime and of the tools beside it. A compiler without one, such as the one that runs on Bun, uses no cache.

**Nothing depends on a place.** No key holds an absolute path, a date or a position in a table: files are named by their package and their path in it. So two work trees, and two machines of the same kind, share the results.

### What a command reads

The cost of an edit must follow the edit, not the program. So a stage reads the keys and the summaries of what it does not do again, never the results:

1. The answer of an entry needs the digests of its files. Nothing else runs when they are the same, so a package that an edit does not reach costs a few milliseconds.
2. The check starts with all that the last one asked for, one thing after the other: the files that it read, parsed on several threads, and the [files that the code reads while compiling](compile-time.md). Then it reads all the declarations, like a clean check. It takes the records of the files that nothing changed, and reads the bodies of the others.
3. The lowering only lowers the functions of these other files. For the others, a record gives the signature, the digest and the references of each function, and its code only when something asks for it.
4. The generator writes the units that have no object. A unit holds the functions of one file, so an edit of a body writes one unit. The linker also keeps the units that it finished.
5. `fa test` runs the tests whose key has no result.

### The answer of an entry

A command reads the files of the last compilation, and gives each one two digests of its tokens:

- **`meaning`** stays the same when only the comments change, the empty lines or the spaces between two tokens;
- **`placed`** also counts the line and the column of each token.

The name of the answer uses `placed`, and so do the executable and the script, whose stops give places. Another text in a comment therefore builds nothing again. A comment on a new line moves the code, so the answer has a second name, for the programs that only need a check: it uses `placed` for the files that the answer gives a place of, those of its messages and of its tests, and `meaning` for the others. The digests of a file whose text did not change come from the last command.

### The records of the check

A session compares each file with the last program. A [record of the compiler in Fa](../compiler/packages/checker/library/memory/core.fa) can come from another entry or another work tree, so it says by itself what it saw. It is good when four things are the same:

- the text of its file;
- its role: the target, whether it is the entry, and the renderers of the program;
- **what it reaches**, as one digest: what the files that it uses promise, then what the files behind these promises promise. When the file holds code of another one, this also counts the whole text of the other file and what that code needs;
- the values that the compiler computed for these files, such as the text that `@readFile` gives.

A file promises its interface, what its bodies infer, and one more thing that a session does not need: **what its names lead to**. A new path only matters to the files that write its name. So a file is compared with the paths that start from one of its folders and whose steps are words that it writes. A digest of all these paths says at once that nothing moved.

**The programs of several packages share the records of the files that they have in common.** The key of a record only names the directories of the packages that its file can reach, since the messages give their paths. So nothing in a record can depend on what the program reads first. It lists the files that it uses in the order of their identities, otherwise each program would write again the records of the others. Types that hold each other are [cut at the same place](checker.md#recursive-types) in every program.

The code of a generic function or of a default argument belongs to the files that use it. A check always reads the specialized functions that its bodies need, so the record of a file holds all of them, whichever records were there before. The nesting is a fact of each file, while the specialized errors are one of the program: a second body that needs the same error does not make it again.

**An error in a body stays in its file.** The function still tells its callers the [result that it writes and whether it can fail](checker.md#4-diagnostics), so their files keep their records. A program with an error leaves no new record: the next check starts again from the last program without error.

A record is never an error: when it is missing, damaged or from another program, the bodies of its file are read. The whole check starts again without records [in the same cases as in a session](#processing-a-revision), and when the program goes through a folder that holds two files in conflict. Two kinds of files are read by every check: those with a rule on the bodies of the whole program, and those whose bodies ask the compiler for a value.

`conformance edits` [compares both checks](../compiler/packages/conformance/application/edits.fa) on random edits of the conformance programs: the diagnostics, the functions, the order of the modules and the records. It also keeps the code that each clean check found in a file: wherever a file has the same record again, it must have the same code.

### Several programs at the same time

`fa check` compiles one program for each source root, target and package, and `fa test` one for all the test files of a root. They share most of their files. [A command](../compiler/packages/fa/application/schedule.fa) first looks for all the answers, then compiles the programs without one on all the threads:

- **Those that a small edit changed start at once.** The cache has almost all that they need: waiting for the same file would cost more than checking it twice. An edit is small when it changes 16 files of the program at most.
- **The others start by level**: a package waits for those that it uses, to find their records in the cache instead of making them too.

What several programs say is written once.

### Tests that are not run again

A test that passed gives the same result as long as its code, and the code that it can reach, is the same. Its key is the digest of this code: the functions, the initializers of the modules and the layouts that they need. Places in the source are not part of it, so a comment runs nothing again. A test that did not pass leaves no result, and runs in the next command.

A test runs again every time when its result can depend on something else: when it can reach the files, the clock, the network, another process, the variables of the environment or C.

The other tests see nothing that another one changes, so they are also the ones that run at the same time inside a file. A program whose tests are all known is not linked.

### The cache

The cache is `builds/` in the [folder of Fa](../documentation/architecture/dependencies.md#cache). Each result is a file, named by its key.

- **A result is written once**, under another name, then moved to its place. Two commands can write the same one: both are right.
- **A missing, cut or damaged result is a miss.** Each file starts with its format and the digest of its contents.
- **The size is bounded.** The results are in two generations. A command looks in the young one, then in the old one, and moves what it finds there to the young one. Its size counts whole blocks of the disk, because most results are smaller than one. When the young one passes its limit, it becomes the old one and the previous old one is deleted. No date and no index is needed.
- **It can be deleted at any time**, also while a command runs.
- The cache holds code that the compiler runs, so it belongs to the user, like the compiler. A repository never provides one.

### Decisions of the compiler in Fa

Decided on 2027-01-02.

- **Files, not a resident process.** A process would save the reading of the declarations, but it needs memory all the time, a protocol and a way to stop, and a continuous integration could not use it.
- **Keys of contents, not dates.** Reading all the sources of the compiler takes a few milliseconds. A date says nothing after a checkout.
- **Files for the check, functions for what comes after.** The bodies of one file are checked in about 20 ms. Following the functions inside a file would save a part of it, and need a rule for each thing that a body can read.
- **No typed body is kept.** The lowering is the only reader of a typed body, and its IR is kept. When a body is needed again, its file is checked again.
- **Tests that did not change are not run again by default**, like in Go. The line of such a test says it, and `--all` runs all of them.
- **One program for the test files of a root.** With one program for each file, the files that they share were checked and compiled as many times. Each test still starts alone, with the module values that it needs.

Not done, by decreasing interest:

- keep the loans between two commands: following them is the longest part of the lowering of an unchanged program;
- stop a change of an interface at the names that it changes. Today each file that uses the edited one is read again;
- keep the declarations of a file: every check reads those of the whole program.

## Cost

### The compiler in Fa

On the workspace of the compiler itself, 180,000 lines in 20 programs with 456 tests, with 4 cores and 8 threads. The first column is the compiler of 2027-01-01, which did the same work for every edit. The edit changes one body of `checker`, unless the line says otherwise.

| Command | Before | Empty cache | One edit | Nothing changed |
| --- | ---: | ---: | ---: | ---: |
| `fa check` | 182 s | 50 s | 11 s | 0.4 s |
| `fa check`, an error in a body of `foundation` | 182 s | | 4.9 s | |
| `fa check`, one more function in `foundation` | 182 s | | 26 s | |
| `fa check`, another comment in `foundation` | 182 s | | 0.4 s | |
| `fa check checker` | 85 s | | 2.5 s | |
| `fa check fa` | 12.5 s | | 3.2 s | |
| `fa test --target=native` | 133 s | 36 s | 9.2 s | 0.7 s |
| `fa test --target=native`, one more function in `foundation` | 133 s | | 12 s | |
| `fa test --target=native checker` | 94 s | | 5.0 s | |
| `fa test checker`, on Bun | 202 s | | 62 s | |
| `fa build fa --target=bun` | 14 s | | 5.2 s | |
| `fa build fa --target=native`, optimized | 34 s | 46 s | 11 s | 0.1 s |

The sources grew by 6 % in the meantime, and the optimized build with an empty cache takes as long with both compilers on the same sources.

The check and the tests of the workspace leave 220 MB in the cache. The whole check uses up to 5 GB of memory: its programs run at the same time.

### The sessions of the Rust compiler

Release build on 8 cores, 26 December 2026. The programs are generated: 50 and 200 modules that use one another.

| Program | Clean build | Nothing changed | One body changed | One signature changed |
| --- | ---: | ---: | ---: | ---: |
| 38,500 lines, 4,050 functions | 0.5 s | 1 ms | 65 ms, 1 file checked | 65 ms, 3 files checked |
| 192,000 lines, 20,200 functions | 2.5 s | 4 ms | 0.3 s, 1 file checked | 0.3 s, 3 files checked |

The clean build of the second program took 5 s before this work. It now finds a declaration by its place and its name, and follows the calls of the program once. Since 27 December a clean build is also checked in parts, and [takes less than half of the time](journal.md#clean-builds-in-parts) on programs of this size. The compiler written in Fa, 160,000 lines that embed files with `@readFile`, is checked in parts since 31 December: 1.2 s instead of 3.0 s for each target.

From the IR to a development executable:

| Program | First build | Nothing changed | One body changed |
| --- | ---: | ---: | ---: |
| 38,500 lines | 0.35 s, 51 units | 65 ms | 80 ms, 1 unit |
| 192,000 lines | 1.7 s, 201 units | 0.3 s | 0.35 s, 1 unit |

An edit still costs a part of the size of the program: all the text is parsed, all the declarations are read and all the objects are linked.

## Clean build comparisons

The [session tests](../packages/driver/tests/session.rs) compile every revision twice, in the session and alone, for both targets. The diagnostics, the text of the IR and the generated code must be the same. The tests then read the [work of the session](driver.md#sessions), because a complete build in disguise gives the right answer too.

- **Written edits.** The table below, with a change of layout, an unreadable file, more entries than a session keeps and the objects of an executable.
- **Random edits.** Copies of the [projects of the conformance suite](../conformance/modules/) receive 24 random edits: a line, a word, a type or a number changes, a file disappears or comes back. The build goes from one entry to another. An edit can introduce an error, and its repair must agree too.
- **Every program four times.** Each program and project of the conformance suite is [checked alone, in parts, and again from both memories](../packages/driver/tests/recall.rs). The diagnostics, the IR and the memories must be the same.

| Edit to a copy of a level 2 project | Expected observation |
| --- | --- |
| [Private helper](../conformance/modules/level-2/private-helpers/) · Change the helper in `first.fa` from `1` to `2`. | Output changes from `1 21 3` to `2 22 3`. Only `first.fa` is checked. |
| [Contract](../conformance/modules/level-2/contract/) · Use `console.log(folder.sampleAt([3], 0))` as `main.fa`. Tighten `index >= 0` to `index > 0` in `isPosition.fa`, then prepend a comment there. | `3` becomes `E-CONTRACT-1` at `main.fa:1:13`. The position survives the comment. The intervening `sampleAt.fa` is unchanged. |
| [Shadowing](../conformance/modules/level-2/shadowing/) · Remove `tools/count.fa` and restore it. | `5 11` becomes `E-DECL-1` at `tools/reader.fa:1:22` for `folder.count`. Restoring the file brings back `5 11`. A [reader of `root.count`](../packages/cli/tests/command/module_paths.rs) keeps its original binding throughout. |
| [Re-export](../conformance/modules/level-2/reexport/) · Redirect `index.greet` to a copy of `greet.fa` that says `bye`. | Both greetings change, including the one reached through `welcome`. A syntax error in the selected file disappears on repair. |
| [Generic function](../conformance/modules/level-2/generic-exports/) · Log `"call"` before returning `input` in `tools/id.fa`. | Both specializations change. Two lines saying `call` precede `hello 10`. |
| [Default](../conformance/modules/level-2/parameter-location/) · Insert a comment line before the namespace, then disable overflow checks. | The stop moves from `example.fa:2:39` to `example.fa:3:39`. With checks disabled, the program prints `-2147483648`. |
| [Initialization](../conformance/modules/level-2/cycle/) · Replace `b.fa` with `export = 1`, then restore it. | Both `MOD007` errors disappear, the program prints `2`, then both errors return. |

The [ownership tests](../packages/driver/tests/ownership.rs) change an exported effect and a returned owner, and the unchanged caller reports it.

## Decisions

Decided with the implementation on 2026-12-26.

- **Reuse bodies, not modules.** A cached interface would need its own form, its own invalidation and a second way to declare every kind of type. Reading the declarations again is a small part of a clean build and keeps one way.
- **Do not cache the parse of a file.** The whole program is parsed in 12 ms for 38,500 lines. The files share one arena with consecutive places, so a cached file would be copied and moved node by node.
- **Forget everything when a path changes.** Adding or removing a file is rare beside an edit. This replaces the tracking of each scope that a lookup consulted.
- **Records of files, not of groups.** A cycle of modules needs no unit of its own: a change passes along the uses until nothing new is selected.
- **Cores share a clean build through records**, not through tables with locks. Decided on 2026-12-27. The rules of a session already say what a check needs from a body that it did not read, and the same tests cover both uses. The cost is memory: each part holds its own types and declarations.
- **Compare what is inferred after the check, and start again if it changed.** The alternative is to order the files by their uses before the check, which cycles prevent.
